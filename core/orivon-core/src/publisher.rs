//! Phase 6: real publishing to YouTube, TikTok, Instagram and Facebook through their official APIs.
//!
//! Flow: an approved episode is *planned* (one queue row per enabled platform, at the next free
//! slot of that platform's posting hours), the owner approves it (or `approval_mode = auto`), and a
//! background worker uploads it when it is due, with retries and exponential backoff. Afterwards the
//! worker pulls the official metrics back into `metrics_windows`, which feeds the learning loop.
//!
//! Platform notes the owner has to know about (shown in the UI as well):
//! * YouTube: projects that have not passed Google's API audit get their uploads locked to private.
//! * TikTok: unaudited apps can only post to private accounts, so the default mode is "inbox"
//!   (the video lands in the creator's TikTok drafts and the owner taps Post).
//! * Instagram/Facebook: need a Business/Creator IG account linked to a Facebook Page and a Meta app
//!   using Facebook Login for Business; that is what allows uploading a local file (resumable upload).

use crate::analytics::{self, MetricWindowRecord};
use crate::db::DbPool;
use crate::production::{self, ProductionProject};
use crate::{security, vault};
use anyhow::{Context, Result};
use chrono::{DateTime, Duration, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const META_GRAPH: &str = "https://graph.facebook.com/v23.0";
pub const PLATFORMS: [&str; 4] = ["youtube", "tiktok", "instagram", "facebook"];
#[cfg(not(test))]
const POLL_SECS: u64 = 10;
#[cfg(test)]
const POLL_SECS: u64 = 0;
const AI_LINE: &str = "Contenido creado con ayuda de inteligencia artificial.";

// ---------------------------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlatformPlan {
    pub platform: String,
    pub enabled: bool,
    /// public | unlisted | private. TikTok maps it onto the creator's allowed privacy options.
    pub privacy: String,
    /// Local hours (in `PublishConfig::timezone`) at which this platform may receive a post.
    pub hours: Vec<u32>,
    pub max_per_day: u32,
}

impl Default for PlatformPlan {
    fn default() -> Self {
        Self { platform: String::new(), enabled: true, privacy: "public".into(), hours: vec![12, 18, 21], max_per_day: 3 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PublishConfig {
    /// Background worker that uploads due posts.
    pub worker_enabled: bool,
    /// The autonomous loop queues every approved episode on the enabled platforms.
    pub auto_schedule: bool,
    /// "owner": each post waits for the owner's approval. "auto": queued posts go out on their own.
    pub approval_mode: String,
    pub timezone: String,
    pub platforms: Vec<PlatformPlan>,
    /// "short" uploads the 9:16 cut as a YouTube Short, "long" uploads the 16:9 cut.
    pub youtube_format: String,
    pub youtube_category_id: String,
    /// "inbox": TikTok puts the video in the creator's drafts (works before the API audit).
    /// "direct": posts directly (needs the Content Posting audit to be public).
    pub tiktok_mode: String,
    /// Label posts as AI-assisted (YouTube containsSyntheticMedia, TikTok is_aigc, a line in captions).
    pub ai_label: bool,
    pub default_hashtags: Vec<String>,
    pub max_attempts: u32,
    /// Let the brain write titles, descriptions and hashtags (falls back to a template).
    pub ai_metadata: bool,
}

fn plan(p: &str, enabled: bool, hours: &[u32]) -> PlatformPlan {
    PlatformPlan { platform: p.into(), enabled, hours: hours.to_vec(), ..Default::default() }
}

impl Default for PublishConfig {
    fn default() -> Self {
        Self {
            worker_enabled: true,
            auto_schedule: true,
            approval_mode: "auto".into(),
            timezone: "America/Costa_Rica".into(),
            platforms: vec![
                plan("youtube", true, &[13, 17, 20]),
                plan("tiktok", true, &[12, 18, 21]),
                plan("instagram", true, &[12, 18, 21]),
                plan("facebook", true, &[12, 18, 21]),
            ],
            youtube_format: "long".into(),
            youtube_category_id: "23".into(),
            tiktok_mode: "inbox".into(),
            ai_label: true,
            default_hashtags: vec!["humor".into(), "animacion".into()],
            max_attempts: 4,
            ai_metadata: true,
        }
    }
}

fn normalize(mut c: PublishConfig) -> PublishConfig {
    if !["owner", "auto"].contains(&c.approval_mode.as_str()) {
        c.approval_mode = "owner".into();
    }
    if c.timezone.parse::<Tz>().is_err() {
        c.timezone = "America/Costa_Rica".into();
    }
    if !["short", "long"].contains(&c.youtube_format.as_str()) {
        c.youtube_format = "short".into();
    }
    if !["inbox", "direct"].contains(&c.tiktok_mode.as_str()) {
        c.tiktok_mode = "inbox".into();
    }
    c.max_attempts = c.max_attempts.clamp(1, 10);
    let defaults = PublishConfig::default().platforms;
    let mut out = Vec::new();
    for d in defaults {
        let mut p = c.platforms.iter().find(|p| p.platform == d.platform).cloned().unwrap_or(d.clone());
        p.platform = d.platform.clone();
        if !["public", "unlisted", "private"].contains(&p.privacy.as_str()) {
            p.privacy = "public".into();
        }
        p.hours.retain(|h| *h < 24);
        p.hours.sort_unstable();
        p.hours.dedup();
        if p.hours.is_empty() {
            p.hours = d.hours.clone();
        }
        p.max_per_day = p.max_per_day.clamp(1, 6);
        out.push(p);
    }
    c.platforms = out;
    c.default_hashtags = c
        .default_hashtags
        .iter()
        .map(|h| h.trim().trim_start_matches('#').to_string())
        .filter(|h| !h.is_empty())
        .take(10)
        .collect();
    c
}

pub fn get_config(db: &DbPool) -> PublishConfig {
    let raw: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT publish_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
            .unwrap_or_else(|_| "{}".into())
    };
    normalize(serde_json::from_str(&raw).unwrap_or_default())
}

pub fn set_config(db: &DbPool, cfg: &PublishConfig, actor: &str) -> Result<PublishConfig> {
    let c = normalize(cfg.clone());
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET publish_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_publish_config", "publish", true, &serde_json::to_string(&c)?)?;
    Ok(c)
}

fn tz(cfg: &PublishConfig) -> Tz {
    cfg.timezone.parse::<Tz>().unwrap_or(chrono_tz::America::Costa_Rica)
}

// ---------------------------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------------------------

fn secret(ws: &Path, key: &str) -> Option<String> {
    vault::get_secret(ws, key).filter(|s| !s.trim().is_empty())
}

#[cfg(test)]
static TEST_BASE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Request URL hook: in tests every official host is redirected to a local mock server.
fn u(url: impl Into<String>) -> String {
    let url = url.into();
    #[cfg(test)]
    if let Some(base) = TEST_BASE.lock().unwrap().clone() {
        if let Some(rest) = url.strip_prefix("https://") {
            return format!("{base}/{rest}");
        }
    }
    url
}

fn client(timeout_secs: u64) -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(std::time::Duration::from_secs(timeout_secs)).build()?)
}

/// Stores an OAuth token response (`access_token`, `refresh_token`, `expires_in`, `open_id`).
pub fn store_token_response(ws: &Path, platform: &str, j: &Value) -> Result<()> {
    let access = j
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("No access_token in the provider response"))?;
    vault::store_secret(ws, &format!("oauth_{platform}_access_token"), access)?;
    if let Some(r) = j.get("refresh_token").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        vault::store_secret(ws, &format!("oauth_{platform}_refresh_token"), r)?;
    }
    let expires_in = j.get("expires_in").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
    let exp = expires_in.map(|s| Utc::now().timestamp() + s).unwrap_or(0);
    vault::store_secret(ws, &format!("oauth_{platform}_expires_at"), &exp.to_string())?;
    if let Some(o) = j.get("open_id").and_then(|v| v.as_str()) {
        vault::store_secret(ws, &format!("oauth_{platform}_open_id"), o)?;
    }
    Ok(())
}

async fn refresh_oauth(ws: &Path, platform: &str) -> Result<String> {
    let refresh = secret(ws, &format!("oauth_{platform}_refresh_token"))
        .ok_or_else(|| anyhow::anyhow!("{platform}: la sesión expiró y no hay refresh token; vuelve a conectar la cuenta"))?;
    let id = secret(ws, &format!("oauth_{platform}_client_id")).unwrap_or_default();
    let sec = secret(ws, &format!("oauth_{platform}_client_secret")).unwrap_or_default();
    let c = client(30)?;
    let resp = match platform {
        "youtube" => {
            c.post(u("https://oauth2.googleapis.com/token"))
                .form(&[("client_id", id.as_str()), ("client_secret", sec.as_str()), ("refresh_token", refresh.as_str()), ("grant_type", "refresh_token")])
                .send()
                .await?
        }
        "tiktok" => {
            c.post(u("https://open.tiktokapis.com/v2/oauth/token/"))
                .form(&[("client_key", id.as_str()), ("client_secret", sec.as_str()), ("refresh_token", refresh.as_str()), ("grant_type", "refresh_token")])
                .send()
                .await?
        }
        _ => anyhow::bail!("refresh not supported for {platform}"),
    };
    let status = resp.status();
    let j: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() || j.get("access_token").is_none() {
        anyhow::bail!("{platform}: no se pudo renovar la sesión ({status}): {}", short(&j.to_string(), 300));
    }
    store_token_response(ws, platform, &j)?;
    Ok(j["access_token"].as_str().unwrap_or_default().to_string())
}

/// Returns a valid access token for the platform, refreshing it when it is about to expire.
pub async fn access_token(ws: &Path, platform: &str) -> Result<String> {
    match platform {
        "youtube" | "tiktok" => {
            let tok = secret(ws, &format!("oauth_{platform}_access_token"))
                .ok_or_else(|| anyhow::anyhow!("{platform}: cuenta no conectada"))?;
            let exp: i64 = secret(ws, &format!("oauth_{platform}_expires_at")).and_then(|s| s.parse().ok()).unwrap_or(0);
            if exp > 0 && exp - Utc::now().timestamp() < 300 {
                return refresh_oauth(ws, platform).await;
            }
            Ok(tok)
        }
        "instagram" => {
            maybe_refresh_meta(ws).await;
            secret(ws, "meta_user_token").ok_or_else(|| anyhow::anyhow!("instagram: cuenta no conectada"))
        }
        "facebook" => secret(ws, "meta_page_token").ok_or_else(|| anyhow::anyhow!("facebook: página no conectada")),
        _ => anyhow::bail!("plataforma desconocida: {platform}"),
    }
}

pub fn is_connected(ws: &Path, platform: &str) -> bool {
    match platform {
        "youtube" | "tiktok" => secret(ws, &format!("oauth_{platform}_access_token")).is_some(),
        "instagram" => secret(ws, "meta_user_token").is_some() && secret(ws, "meta_ig_user_id").is_some(),
        "facebook" => secret(ws, "meta_page_token").is_some() && secret(ws, "meta_page_id").is_some(),
        _ => false,
    }
}

fn meta_app_credentials(ws: &Path) -> Option<(String, String)> {
    for p in ["instagram", "facebook"] {
        if let (Some(i), Some(s)) = (secret(ws, &format!("oauth_{p}_client_id")), secret(ws, &format!("oauth_{p}_client_secret"))) {
            return Some((i, s));
        }
    }
    None
}

async fn exchange_meta_long_lived(ws: &Path, token: &str) -> Option<(String, i64)> {
    let (id, sec) = meta_app_credentials(ws)?;
    let c = client(30).ok()?;
    let j: Value = c
        .get(u(format!("{META_GRAPH}/oauth/access_token")))
        .query(&[("grant_type", "fb_exchange_token"), ("client_id", id.as_str()), ("client_secret", sec.as_str()), ("fb_exchange_token", token)])
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let t = j.get("access_token")?.as_str()?.to_string();
    let exp = j.get("expires_in").and_then(|v| v.as_i64()).map(|s| Utc::now().timestamp() + s).unwrap_or(0);
    Some((t, exp))
}

/// Long-lived Meta user tokens last ~60 days: renew when fewer than 7 remain.
async fn maybe_refresh_meta(ws: &Path) {
    let Some(tok) = secret(ws, "meta_user_token") else { return };
    let exp: i64 = secret(ws, "meta_user_expires_at").and_then(|s| s.parse().ok()).unwrap_or(0);
    if exp == 0 || exp - Utc::now().timestamp() > 7 * 86400 {
        return;
    }
    if let Some((t, e)) = exchange_meta_long_lived(ws, &tok).await {
        let _ = vault::store_secret(ws, "meta_user_token", &t);
        let _ = vault::store_secret(ws, "meta_user_expires_at", &e.to_string());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MetaConnection {
    pub page_id: String,
    pub page_name: String,
    pub ig_user_id: String,
    pub ig_username: String,
    pub long_lived: bool,
    pub expires_at: i64,
    pub pages_found: usize,
}

/// Connects Instagram + Facebook from a Meta user token (OAuth result or one pasted from the
/// Graph API Explorer). Exchanges it for a long-lived token when the app credentials are known and
/// discovers the Page and the Instagram professional account linked to it.
pub async fn connect_meta(db: &DbPool, ws: &Path, user_token: &str) -> Result<MetaConnection> {
    let mut token = user_token.trim().to_string();
    anyhow::ensure!(token.len() > 20, "El token de Meta parece incompleto");
    let mut conn_info = MetaConnection::default();
    if let Some((t, e)) = exchange_meta_long_lived(ws, &token).await {
        token = t;
        conn_info.long_lived = true;
        conn_info.expires_at = e;
    }
    let c = client(30)?;
    let resp = c
        .get(u(format!("{META_GRAPH}/me/accounts")))
        .query(&[("fields", "id,name,access_token,instagram_business_account{id,username}"), ("access_token", token.as_str())])
        .send()
        .await?;
    let status = resp.status();
    let j: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        anyhow::bail!("Meta rechazó el token ({status}): {}", meta_error(&j));
    }
    let pages = j.get("data").and_then(|d| d.as_array()).cloned().unwrap_or_default();
    conn_info.pages_found = pages.len();
    anyhow::ensure!(
        !pages.is_empty(),
        "El token no ve ninguna Página de Facebook. Dale los permisos pages_show_list y pages_read_engagement, y vincula tu Instagram profesional a una Página."
    );
    let page = pages
        .iter()
        .find(|p| p.get("instagram_business_account").is_some())
        .unwrap_or(&pages[0]);
    conn_info.page_id = page["id"].as_str().unwrap_or_default().into();
    conn_info.page_name = page["name"].as_str().unwrap_or_default().into();
    let page_token = page["access_token"].as_str().unwrap_or_default().to_string();
    if let Some(ig) = page.get("instagram_business_account") {
        conn_info.ig_user_id = ig["id"].as_str().unwrap_or_default().into();
        conn_info.ig_username = ig["username"].as_str().unwrap_or_default().into();
    }

    vault::store_secret(ws, "meta_user_token", &token)?;
    vault::store_secret(ws, "meta_user_expires_at", &conn_info.expires_at.to_string())?;
    vault::store_secret(ws, "meta_page_id", &conn_info.page_id)?;
    vault::store_secret(ws, "meta_page_name", &conn_info.page_name)?;
    if !page_token.is_empty() {
        vault::store_secret(ws, "meta_page_token", &page_token)?;
    }
    if !conn_info.ig_user_id.is_empty() {
        vault::store_secret(ws, "meta_ig_user_id", &conn_info.ig_user_id)?;
        vault::store_secret(ws, "meta_ig_username", &conn_info.ig_username)?;
        mark_connected(db, "instagram", &format!("@{}", conn_info.ig_username))?;
    }
    if !page_token.is_empty() {
        mark_connected(db, "facebook", &conn_info.page_name)?;
    }
    security::record_audit(
        db,
        "owner",
        "meta_connected",
        "instagram/facebook",
        true,
        &format!("page={} ig=@{} long_lived={}", conn_info.page_name, conn_info.ig_username, conn_info.long_lived),
    )?;
    Ok(conn_info)
}

pub fn mark_connected(db: &DbPool, platform: &str, handle: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let can_comments = matches!(platform, "youtube" | "facebook" | "instagram");
    conn.execute(
        "UPDATE social_accounts SET connected = 1, authorized = 1, can_publish = 1, can_schedule = 1,
         can_read_comments = ?1, can_reply_comments = ?1, can_read_analytics = 1,
         audit_status = 'oauth_authorized', updated_at = ?2,
         handle = CASE WHEN ?3 = '' THEN handle ELSE ?3 END
         WHERE platform = ?4",
        params![can_comments as i32, now, handle, platform],
    )?;
    Ok(())
}

/// After connecting YouTube/TikTok, replaces the placeholder handle with the real account name.
pub async fn refresh_identity(db: &DbPool, ws: &Path, platform: &str) -> Result<String> {
    let token = access_token(ws, platform).await?;
    let c = client(20)?;
    let name = match platform {
        "youtube" => {
            let j: Value = c
                .get(u("https://www.googleapis.com/youtube/v3/channels?part=snippet&mine=true"))
                .bearer_auth(&token)
                .send()
                .await?
                .json()
                .await?;
            let sn = &j["items"][0]["snippet"];
            sn["customUrl"].as_str().or(sn["title"].as_str()).unwrap_or_default().to_string()
        }
        "tiktok" => {
            let j: Value = c
                .get(u("https://open.tiktokapis.com/v2/user/info/?fields=open_id,display_name"))
                .bearer_auth(&token)
                .send()
                .await?
                .json()
                .await?;
            j["data"]["user"]["display_name"].as_str().unwrap_or_default().to_string()
        }
        _ => String::new(),
    };
    mark_connected(db, platform, &name)?;
    Ok(name)
}

// ---------------------------------------------------------------------------------------------
// Metadata
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PostMeta {
    pub title: String,
    pub description: String,
    pub hashtags: Vec<String>,
    pub caption: String,
}

fn short(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Removes inline #hashtags (the model often adds them); hashtags are appended once, at the end.
pub fn strip_hashtags(s: &str) -> String {
    s.lines()
        .map(|l| l.split_whitespace().filter(|w| !w.starts_with('#')).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn clean_tag(t: &str) -> String {
    t.trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

pub fn fallback_metadata(project: &ProductionProject, cfg: &PublishConfig) -> PostMeta {
    let hook = project.script.get("hook").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let mut tags: Vec<String> = vec![clean_tag(&project.pillar.replace(' ', ""))];
    tags.extend(cfg.default_hashtags.iter().map(|t| clean_tag(t)));
    tags.retain(|t| !t.is_empty());
    tags.dedup();
    PostMeta {
        title: short(&project.title, 90),
        description: hook.clone(),
        hashtags: tags,
        caption: short(&hook, 280),
    }
}

/// Asks the brain (cheap "light" task) for platform-ready texts; falls back to a template.
pub async fn generate_metadata(db: &DbPool, ws: &Path, project: &ProductionProject, cfg: &PublishConfig) -> PostMeta {
    let mut meta = fallback_metadata(project, cfg);
    if !cfg.ai_metadata {
        return meta;
    }
    let narration: String = project
        .storyboard
        .iter()
        .map(|s| s.narration.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let resp = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "publisher".into(),
            task: crate::brain::TaskKind::Light,
            system: format!(
                "Eres el editor de publicación de un canal de video corto, en español latino. \
                 Escribe textos honestos: nada de clickbait falso ni promesas que el video no cumple. \
                 Responde SOLO JSON: {{\"title\": \"máx 80 caracteres, intrigante y verdadero\", \
                 \"description\": \"2 a 4 frases que resumen el dato y cierran con una pregunta al público\", \
                 \"hashtags\": [\"5 a 8 hashtags sin #, en español, relevantes\"], \
                 \"caption\": \"máx 220 caracteres para TikTok/Instagram, con gancho en la primera línea\"}}{}",
                crate::knowledge::context_for(db, crate::brain::TaskKind::Light, &project.title)
            ),
            prompt: format!("Título de trabajo: {}\nPilar: {}\nGuion: {}", project.title, project.pillar, short(&narration, 1800)),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !resp.ok {
        return meta;
    }
    if let Some(j) = crate::brain::extract_json(&resp.content) {
        let s = |k: &str| j.get(k).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if let Some(t) = s("title") {
            meta.title = short(&t, 95);
        }
        if let Some(d) = s("description") {
            meta.description = short(&strip_hashtags(&d), 3000);
        }
        if let Some(c) = s("caption") {
            meta.caption = short(&strip_hashtags(&c), 600);
        }
        if let Some(arr) = j.get("hashtags").and_then(|v| v.as_array()) {
            let mut tags: Vec<String> = arr.iter().filter_map(|v| v.as_str()).map(clean_tag).filter(|t| !t.is_empty()).collect();
            for d in &cfg.default_hashtags {
                let d = clean_tag(d);
                if !d.is_empty() && !tags.iter().any(|t| t.eq_ignore_ascii_case(&d)) {
                    tags.push(d);
                }
            }
            tags.truncate(10);
            if !tags.is_empty() {
                meta.hashtags = tags;
            }
        }
    }
    meta
}

/// Builds the (title, body) actually sent to each platform.
pub fn platform_text(meta: &PostMeta, platform: &str, cfg: &PublishConfig) -> (String, String) {
    let tags = meta.hashtags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" ");
    let ai = if cfg.ai_label { format!("\n\n{AI_LINE}") } else { String::new() };
    match platform {
        "youtube" => {
            let mut title = short(&meta.title, 100);
            if cfg.youtube_format == "short" && title.chars().count() + 8 <= 100 && !title.contains("#Shorts") {
                title.push_str(" #Shorts");
            }
            let body = format!("{}\n\n{tags}{ai}", meta.description);
            (title, short(&body, 4900))
        }
        _ => {
            let body = format!("{}\n\n{tags}{ai}", if meta.caption.is_empty() { &meta.description } else { &meta.caption });
            (short(&meta.title, 100), short(&body, 2100))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Queue
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueItem {
    pub id: String,
    pub project_id: String,
    pub project_title: String,
    pub platform: String,
    pub scheduled_at_utc: String,
    pub scheduled_local: String,
    pub status: String,
    pub title: String,
    pub caption: String,
    pub privacy: String,
    pub attempts: i64,
    pub last_error: String,
    pub external_post_id: Option<String>,
    pub external_url: String,
    pub published_at: String,
}

const ACTIVE: &str = "('awaiting_approval','queued','publishing','processing','scheduled_external','published','sent_to_inbox')";

/// Networks that keep a video in their own calendar and publish it by themselves, even with this
/// computer off.
const OWN_CALENDAR: [&str; 2] = ["youtube", "facebook"];

pub fn list_queue(db: &DbPool, cfg: &PublishConfig) -> Result<Vec<QueueItem>> {
    let zone = tz(cfg);
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT s.id, s.project_id, COALESCE(p.title, ''), s.platform, s.scheduled_at_utc, s.status,
                COALESCE(s.title,''), COALESCE(s.caption,''), COALESCE(s.privacy,''), COALESCE(s.attempts,0),
                COALESCE(s.last_error,''), s.external_post_id, COALESCE(s.external_url,''), COALESCE(s.published_at,'')
         FROM scheduled_posts s LEFT JOIN projects p ON p.id = s.project_id
         ORDER BY s.scheduled_at_utc DESC LIMIT 150",
    )?;
    let rows = stmt.query_map([], |r| {
        let utc: String = r.get(4)?;
        let local = DateTime::parse_from_rfc3339(&utc)
            .map(|d| d.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        Ok(QueueItem {
            id: r.get(0)?,
            project_id: r.get(1)?,
            project_title: r.get(2)?,
            platform: r.get(3)?,
            scheduled_at_utc: utc,
            scheduled_local: local,
            status: r.get(5)?,
            title: r.get(6)?,
            caption: r.get(7)?,
            privacy: r.get(8)?,
            attempts: r.get(9)?,
            last_error: r.get(10)?,
            external_post_id: r.get(11)?,
            external_url: r.get(12)?,
            published_at: r.get(13)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// Next free posting slot for a platform: the first configured local hour that is at least 20
/// minutes away, not already taken and within the platform's daily cap.
pub fn next_slot(taken: &[DateTime<Utc>], plan: &PlatformPlan, zone: Tz, now: DateTime<Utc>) -> DateTime<Utc> {
    let today = now.with_timezone(&zone).date_naive();
    for offset in 0..60 {
        let day = today + Duration::days(offset);
        let used_today = taken.iter().filter(|t| t.with_timezone(&zone).date_naive() == day).count() as u32;
        if used_today >= plan.max_per_day {
            continue;
        }
        for h in &plan.hours {
            let Some(naive) = day.and_hms_opt(*h, 0, 0) else { continue };
            let Some(local) = zone.from_local_datetime(&naive).earliest() else { continue };
            let cand = local.with_timezone(&Utc);
            if cand < now + Duration::minutes(20) || taken.contains(&cand) {
                continue;
            }
            return cand;
        }
    }
    now + Duration::hours(1)
}

fn find_project(db: &DbPool, id: &str) -> Result<ProductionProject> {
    production::list_projects(db)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| anyhow::anyhow!("Proyecto no encontrado: {id}"))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PlanReport {
    pub created: Vec<String>,
    pub skipped: Vec<String>,
}

/// Queues an episode on every enabled platform. `publish_now` (owner action) skips the slot
/// search and the approval step.
pub async fn plan_project(db: &DbPool, ws: &Path, project_id: &str, publish_now: bool, actor: &str) -> Result<PlanReport> {
    queue(db, ws, project_id, publish_now, None, &PLATFORMS, actor).await
}

/// Leaves an episode scheduled for a moment on some networks (the weekly calendar decides both).
pub async fn schedule_at(db: &DbPool, ws: &Path, project_id: &str, at: DateTime<Utc>, nets: &[&str], actor: &str) -> Result<PlanReport> {
    queue(db, ws, project_id, false, Some(at), nets, actor).await
}

/// "0:00 Inicio / 1:12 …": YouTube shows them as chapters of the video.
fn chapters(project: &ProductionProject) -> String {
    let mut t = 0.0;
    let mut out = vec!["0:00 Inicio".to_string()];
    let mut last = 0.0;
    for s in &project.storyboard {
        if s.role == "capitulo" && t - last >= 10.0 {
            out.push(format!("{}:{:02} {}", (t / 60.0) as u64, (t % 60.0) as u64, s.on_screen));
            last = t;
        }
        t += s.duration_sec;
    }
    if out.len() >= 3 { format!("\n\n{}", out.join("\n")) } else { String::new() }
}

async fn queue(db: &DbPool, ws: &Path, project_id: &str, publish_now: bool, at: Option<DateTime<Utc>>, nets: &[&str], actor: &str) -> Result<PlanReport> {
    let cfg = get_config(db);
    let project = find_project(db, project_id)?;
    anyhow::ensure!(!crate::production::is_demo(db, project_id), "Es un video del Modo prueba: no se publica en redes");
    let mut report = PlanReport::default();
    let enabled: Vec<PlatformPlan> = cfg.platforms.iter().filter(|p| p.enabled && nets.contains(&p.platform.as_str())).cloned().collect();
    if enabled.is_empty() && at.is_some() {
        return Ok(report);
    }
    anyhow::ensure!(!enabled.is_empty(), "No hay redes activadas en Publicación");
    let meta = generate_metadata(db, ws, &project, &cfg).await;
    let zone = tz(&cfg);
    let now = Utc::now();
    for p in enabled {
        if video_for(&project, &p.platform, &cfg).is_none() {
            let wide = crate::production::is_wide_project(&project);
            report.skipped.push(format!("{}: {}", p.platform, if wide { "es un video horizontal, solo va a YouTube" } else { "el proyecto no tiene video para esta red" }));
            continue;
        }
        let (exists, taken) = {
            let conn = db.lock().unwrap();
            let exists: i64 = conn.query_row(
                &format!("SELECT COUNT(*) FROM scheduled_posts WHERE project_id = ?1 AND platform = ?2 AND status IN {ACTIVE}"),
                params![project_id, p.platform],
                |r| r.get(0),
            )?;
            let mut stmt = conn.prepare(&format!(
                "SELECT scheduled_at_utc FROM scheduled_posts WHERE platform = ?1 AND status IN {ACTIVE}"
            ))?;
            let taken: Vec<DateTime<Utc>> = stmt
                .query_map([&p.platform], |r| r.get::<_, String>(0))?
                .filter_map(|r| r.ok())
                .filter_map(|s| DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc)))
                .collect();
            (exists, taken)
        };
        if exists > 0 {
            report.skipped.push(format!("{}: ya está en la cola", p.platform));
            continue;
        }
        let when = if publish_now { now } else { at.unwrap_or_else(|| next_slot(&taken, &p, zone, now)) };
        let status = if publish_now || cfg.approval_mode == "auto" { "queued" } else { "awaiting_approval" };
        let shape = PublishConfig { youtube_format: if is_short(&project, &p.platform, &cfg) { "short".into() } else { "long".into() }, ..cfg.clone() };
        let (title, mut caption) = platform_text(&meta, &p.platform, &shape);
        if p.platform == "youtube" && shape.youtube_format == "long" {
            caption = short(&format!("{caption}{}", chapters(&project)), 4900);
        }
        // CC BY photos need attribution wherever the video is shown.
        let credits = crate::visuals::credits_from_script(&project.script);
        if !credits.is_empty() {
            caption = short(&format!("{caption}\n\nImágenes: {}", credits.join("; ")), if p.platform == "youtube" { 4900 } else { 2100 });
        }
        // a long video says where its facts come from
        let sources = crate::visuals::sources_from_script(&project.script);
        if p.platform == "youtube" && !sources.is_empty() {
            caption = short(&format!("{caption}\n\nPara saber más: {} en Wikipedia.", sources.join(", ")), 4900);
        }
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO scheduled_posts
                 (id, project_id, platform, scheduled_at_utc, scheduled_at_cr, timezone_target, day_role, status,
                  idempotency_key, created_at, title, caption, privacy, attempts, last_error, next_attempt_at)
                 VALUES (?1,?2,?3,?4,?5,?6,'publish',?7,?8,?9,?10,?11,?12,0,'','')",
                params![
                    id,
                    project_id,
                    p.platform,
                    when.to_rfc3339(),
                    when.with_timezone(&zone).to_rfc3339(),
                    cfg.timezone,
                    status,
                    format!("{project_id}:{}:{}", p.platform, now.timestamp_millis()),
                    now.to_rfc3339(),
                    title,
                    caption,
                    p.privacy,
                ],
            )?;
        }
        report.created.push(format!("{} · {} · {}", p.platform, when.with_timezone(&zone).format("%d/%m %H:%M"), status));
    }
    security::record_audit(db, actor, "publish_plan", project_id, true, &report.created.join("; "))?;
    Ok(report)
}

fn set_status(db: &DbPool, id: &str, sql_set: &str, allowed_from: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute(&format!("UPDATE scheduled_posts SET {sql_set} WHERE id = ?1 AND status IN {allowed_from}"), [id])?;
    anyhow::ensure!(n > 0, "La publicación no está en un estado que permita esa acción");
    Ok(())
}

pub fn approve(db: &DbPool, id: &str) -> Result<()> {
    set_status(db, id, "status = 'queued'", "('awaiting_approval')")?;
    security::record_audit(db, "owner", "publish_approve", id, true, "")
}

pub fn cancel(db: &DbPool, id: &str) -> Result<()> {
    set_status(db, id, "status = 'cancelled_by_owner'", "('awaiting_approval','queued','failed','draft_ready')")?;
    security::record_audit(db, "owner", "publish_cancel", id, true, "")
}

pub fn retry(db: &DbPool, id: &str) -> Result<()> {
    set_status(db, id, "status = 'queued', attempts = 0, next_attempt_at = '', last_error = ''", "('failed')")
}

pub fn publish_now(db: &DbPool, id: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    let n = conn.execute(
        "UPDATE scheduled_posts SET status = 'queued', scheduled_at_utc = ?2, next_attempt_at = '', attempts = 0
         WHERE id = ?1 AND status IN ('awaiting_approval','queued','failed')",
        params![id, now],
    )?;
    anyhow::ensure!(n > 0, "La publicación no está en un estado que permita publicarla ahora");
    Ok(())
}

pub fn edit_text(db: &DbPool, id: &str, title: &str, caption: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute(
        "UPDATE scheduled_posts SET title = ?2, caption = ?3 WHERE id = ?1 AND status IN ('awaiting_approval','queued','failed')",
        params![id, short(title.trim(), 100), short(caption.trim(), 4900)],
    )?;
    anyhow::ensure!(n > 0, "Solo se puede editar antes de publicar");
    Ok(())
}

fn video_for(project: &ProductionProject, platform: &str, cfg: &PublishConfig) -> Option<PathBuf> {
    let there = |p: &Option<String>| p.clone().map(PathBuf::from).filter(|p| p.exists());
    let (wide, tall) = (there(&project.video_16_9_path), there(&project.video_9_16_path));
    match platform {
        "youtube" if cfg.youtube_format == "long" => wide.or(tall),
        "youtube" => tall.or(wide),
        // the other networks are watched with the phone upright
        _ => tall,
    }
}

fn is_short(project: &ProductionProject, platform: &str, cfg: &PublishConfig) -> bool {
    video_for(project, platform, cfg).map(|f| Some(f) == project.video_9_16_path.clone().map(PathBuf::from)).unwrap_or(true)
}

// ---------------------------------------------------------------------------------------------
// Platform uploads
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PublishOutcome {
    /// published | sent_to_inbox | processing
    pub status: String,
    pub external_id: String,
    pub url: String,
    pub note: String,
}

fn meta_error(j: &Value) -> String {
    j.get("error")
        .and_then(|e| e.get("message").and_then(|m| m.as_str()).map(String::from).or_else(|| Some(e.to_string())))
        .unwrap_or_else(|| short(&j.to_string(), 300))
}

async fn json_or_err(resp: reqwest::Response, what: &str) -> Result<Value> {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let j: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let msg = if j.is_null() { short(&text, 300) } else { meta_error(&j) };
        anyhow::bail!("{what} falló ({status}): {msg}");
    }
    Ok(j)
}

async fn publish_youtube(token: &str, file: &Path, thumb: Option<&Path>, title: &str, body: &str, privacy: &str, tags: &[String], cfg: &PublishConfig, at: Option<DateTime<Utc>>) -> Result<PublishOutcome> {
    let bytes = tokio::fs::read(file).await.with_context(|| format!("no se pudo leer {}", file.display()))?;
    let c = client(1800)?;
    // in YouTube's own calendar a video waits as private until its time
    let at = at.filter(|_| privacy == "public");
    let privacy = if at.is_some() { "private" } else { privacy };
    let mut meta = json!({
        "snippet": {
            "title": title,
            "description": body,
            "tags": tags,
            "categoryId": cfg.youtube_category_id,
            "defaultLanguage": "es",
            "defaultAudioLanguage": "es"
        },
        "status": {
            "privacyStatus": privacy,
            "selfDeclaredMadeForKids": false,
            "containsSyntheticMedia": cfg.ai_label,
            "embeddable": true
        }
    });
    if let Some(t) = at {
        meta["status"]["publishAt"] = json!(t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    }
    let init = c
        .post(u("https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status"))
        .bearer_auth(token)
        .header("X-Upload-Content-Type", "video/mp4")
        .header("X-Upload-Content-Length", bytes.len().to_string())
        .json(&meta)
        .send()
        .await?;
    if !init.status().is_success() {
        let st = init.status();
        anyhow::bail!("YouTube rechazó la subida ({st}): {}", short(&init.text().await.unwrap_or_default(), 400));
    }
    let location = init
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| anyhow::anyhow!("YouTube no devolvió la URL de subida"))?
        .to_string();
    let up = c.put(&location).bearer_auth(token).header("Content-Type", "video/mp4").body(bytes).send().await?;
    let j = json_or_err(up, "Subida a YouTube").await?;
    let id = j["id"].as_str().ok_or_else(|| anyhow::anyhow!("YouTube no devolvió el id del video"))?.to_string();
    let got_privacy = j["status"]["privacyStatus"].as_str().unwrap_or(privacy).to_string();
    let mut notes = Vec::new();
    if got_privacy != privacy {
        notes.push(format!(
            "YouTube lo dejó como «{got_privacy}». Si tu proyecto de Google no pasó la auditoría de la API, los videos quedan privados: solicítala o cámbialo a público en YouTube Studio."
        ));
    }
    if cfg.youtube_format == "long" {
        if let Some(t) = thumb.filter(|t| t.exists()) {
            if let Ok(img) = tokio::fs::read(t).await {
                if img.len() < 2 * 1024 * 1024 {
                    let mime = if t.extension().and_then(|e| e.to_str()) == Some("png") { "image/png" } else { "image/jpeg" };
                    let r = c
                        .post(u(format!("https://www.googleapis.com/upload/youtube/v3/thumbnails/set?videoId={id}&uploadType=media")))
                        .bearer_auth(token)
                        .header("Content-Type", mime)
                        .body(img)
                        .send()
                        .await;
                    if !matches!(&r, Ok(r) if r.status().is_success()) {
                        notes.push("No se pudo poner la miniatura (YouTube exige un canal verificado por teléfono).".into());
                    }
                }
            }
        }
    }
    let url = if cfg.youtube_format == "short" { format!("https://youtube.com/shorts/{id}") } else { format!("https://youtu.be/{id}") };
    Ok(PublishOutcome { status: if at.is_some() { "scheduled_external".into() } else { "published".into() }, external_id: id, url, note: notes.join(" ") })
}

/// TikTok chunking: files up to 64 MB go in one chunk; bigger files use 32 MB chunks and the last
/// chunk absorbs the remainder (TikTok allows the final chunk up to 128 MB).
pub fn tiktok_chunks(size: u64) -> (u64, u64) {
    const ONE_SHOT: u64 = 64 * 1024 * 1024;
    const CHUNK: u64 = 32 * 1024 * 1024;
    if size <= ONE_SHOT {
        (size, 1)
    } else {
        (CHUNK, size / CHUNK)
    }
}

fn tiktok_privacy(options: &[String], wanted: &str) -> String {
    let want = match wanted {
        "public" => "PUBLIC_TO_EVERYONE",
        "unlisted" => "FOLLOWER_OF_CREATOR",
        _ => "SELF_ONLY",
    };
    if options.iter().any(|o| o == want) {
        return want.into();
    }
    if options.iter().any(|o| o == "SELF_ONLY") {
        return "SELF_ONLY".into();
    }
    options.first().cloned().unwrap_or_else(|| "SELF_ONLY".into())
}

async fn tiktok_ok(resp: reqwest::Response, what: &str) -> Result<Value> {
    let status = resp.status();
    let j: Value = resp.json().await.unwrap_or(Value::Null);
    let code = j["error"]["code"].as_str().unwrap_or("");
    if !status.is_success() || (code != "ok" && !code.is_empty()) {
        let msg = j["error"]["message"].as_str().unwrap_or_default();
        let hint = match code {
            "unaudited_client_can_only_post_to_private_accounts" => " · Tu app de TikTok no está auditada: usa el modo «Borradores» o pon la cuenta en privado.",
            "spam_risk_too_many_pending_share" => " · Tienes 5 borradores sin publicar en TikTok: publícalos o bórralos.",
            "scope_not_authorized" => " · Vuelve a conectar TikTok aceptando todos los permisos.",
            _ => "",
        };
        anyhow::bail!("{what} falló ({status}) {code}: {msg}{hint}");
    }
    Ok(j)
}

async fn publish_tiktok(token: &str, file: &Path, caption: &str, privacy: &str, cfg: &PublishConfig) -> Result<PublishOutcome> {
    let bytes = tokio::fs::read(file).await.with_context(|| format!("no se pudo leer {}", file.display()))?;
    let size = bytes.len() as u64;
    let (chunk, count) = tiktok_chunks(size);
    let c = client(900)?;
    let source = json!({ "source": "FILE_UPLOAD", "video_size": size, "chunk_size": chunk, "total_chunk_count": count });
    let direct = cfg.tiktok_mode == "direct";
    let init = if direct {
        let ci = tiktok_ok(
            c.post(u("https://open.tiktokapis.com/v2/post/publish/creator_info/query/"))
                .bearer_auth(token)
                .header("Content-Type", "application/json; charset=UTF-8")
                .body("{}")
                .send()
                .await?,
            "TikTok creator_info",
        )
        .await?;
        let options: Vec<String> = ci["data"]["privacy_level_options"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default();
        let level = tiktok_privacy(&options, privacy);
        let body = json!({
            "post_info": {
                "title": short(caption, 2100),
                "privacy_level": level,
                "disable_duet": false,
                "disable_comment": false,
                "disable_stitch": false,
                "brand_content_toggle": false,
                "brand_organic_toggle": false,
                "is_aigc": cfg.ai_label
            },
            "source_info": source
        });
        tiktok_ok(
            c.post(u("https://open.tiktokapis.com/v2/post/publish/video/init/")).bearer_auth(token).json(&body).send().await?,
            "TikTok init",
        )
        .await?
    } else {
        tiktok_ok(
            c.post(u("https://open.tiktokapis.com/v2/post/publish/inbox/video/init/"))
                .bearer_auth(token)
                .json(&json!({ "source_info": source }))
                .send()
                .await?,
            "TikTok init (borradores)",
        )
        .await?
    };
    let publish_id = init["data"]["publish_id"].as_str().unwrap_or_default().to_string();
    let upload_url = init["data"]["upload_url"].as_str().unwrap_or_default().to_string();
    anyhow::ensure!(!publish_id.is_empty() && !upload_url.is_empty(), "TikTok no devolvió publish_id/upload_url");
    for i in 0..count {
        let start = i * chunk;
        let end = if i + 1 == count { size - 1 } else { start + chunk - 1 };
        let part = bytes[start as usize..=end as usize].to_vec();
        let r = c
            .put(&upload_url)
            .header("Content-Type", "video/mp4")
            .header("Content-Range", format!("bytes {start}-{end}/{size}"))
            .body(part)
            .send()
            .await?;
        if !r.status().is_success() {
            let st = r.status();
            anyhow::bail!("TikTok rechazó el fragmento {}/{count} ({st}): {}", i + 1, short(&r.text().await.unwrap_or_default(), 300));
        }
    }
    let mut out = tiktok_status(token, &publish_id).await?;
    if out.status == "processing" {
        for _ in 0..18 {
            tokio::time::sleep(std::time::Duration::from_secs(POLL_SECS)).await;
            out = tiktok_status(token, &publish_id).await?;
            if out.status != "processing" {
                break;
            }
        }
    }
    if !direct && out.status == "processing" {
        out.note = "Enviado a TikTok; aparecerá en tus borradores/bandeja para que lo publiques desde la app.".into();
    }
    Ok(out)
}

/// Polls a TikTok publish. External id stays the publish_id until TikTok exposes the post id.
async fn tiktok_status(token: &str, publish_id: &str) -> Result<PublishOutcome> {
    let c = client(30)?;
    let j = tiktok_ok(
        c.post(u("https://open.tiktokapis.com/v2/post/publish/status/fetch/"))
            .bearer_auth(token)
            .json(&json!({ "publish_id": publish_id }))
            .send()
            .await?,
        "TikTok status",
    )
    .await?;
    let st = j["data"]["status"].as_str().unwrap_or("PROCESSING_UPLOAD");
    let post_id = j["data"]["publicaly_available_post_id"]
        .as_array()
        .and_then(|a| a.first())
        .map(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(String::from)).unwrap_or_default())
        .unwrap_or_default();
    Ok(match st {
        "PUBLISH_COMPLETE" => PublishOutcome {
            status: "published".into(),
            external_id: if post_id.is_empty() { publish_id.into() } else { post_id.clone() },
            url: if post_id.is_empty() { String::new() } else { format!("https://www.tiktok.com/video/{post_id}") },
            note: String::new(),
        },
        "SEND_TO_USER_INBOX" => PublishOutcome {
            status: "sent_to_inbox".into(),
            external_id: publish_id.into(),
            url: String::new(),
            note: "Está en tu bandeja de TikTok: ábrela en el teléfono y toca Publicar.".into(),
        },
        "FAILED" => anyhow::bail!("TikTok no pudo procesar el video: {}", j["data"]["fail_reason"].as_str().unwrap_or("sin motivo")),
        _ => PublishOutcome { status: "processing".into(), external_id: publish_id.into(), url: String::new(), note: String::new() },
    })
}

async fn rupload(c: &reqwest::Client, url: &str, token: &str, bytes: Vec<u8>, what: &str) -> Result<()> {
    let size = bytes.len();
    let r = c
        .post(url)
        .header("Authorization", format!("OAuth {token}"))
        .header("offset", "0")
        .header("file_size", size.to_string())
        .body(bytes)
        .send()
        .await?;
    json_or_err(r, what).await?;
    Ok(())
}

async fn publish_instagram(ws: &Path, token: &str, file: &Path, caption: &str) -> Result<PublishOutcome> {
    let ig = secret(ws, "meta_ig_user_id").ok_or_else(|| anyhow::anyhow!("instagram: falta la cuenta profesional vinculada"))?;
    let bytes = tokio::fs::read(file).await?;
    let c = client(900)?;
    let created = json_or_err(
        c.post(u(format!("{META_GRAPH}/{ig}/media")))
            .form(&[
                ("media_type", "REELS"),
                ("upload_type", "resumable"),
                ("caption", caption),
                ("share_to_feed", "true"),
                ("access_token", token),
            ])
            .send()
            .await?,
        "Instagram (crear contenedor)",
    )
    .await?;
    let container = created["id"].as_str().unwrap_or_default().to_string();
    let uri = created["uri"].as_str().unwrap_or_default().to_string();
    anyhow::ensure!(!container.is_empty() && !uri.is_empty(), "Instagram no devolvió el contenedor de subida");
    rupload(&c, &uri, token, bytes, "Instagram (subida)").await?;
    let mut finished = false;
    for _ in 0..60 {
        tokio::time::sleep(std::time::Duration::from_secs(POLL_SECS)).await;
        let st = json_or_err(
            c.get(u(format!("{META_GRAPH}/{container}")))
                .query(&[("fields", "status_code,status"), ("access_token", token)])
                .send()
                .await?,
            "Instagram (estado)",
        )
        .await?;
        match st["status_code"].as_str().unwrap_or("") {
            "FINISHED" => {
                finished = true;
                break;
            }
            "ERROR" | "EXPIRED" => anyhow::bail!("Instagram no pudo procesar el video: {}", st["status"].as_str().unwrap_or("error")),
            _ => {}
        }
    }
    anyhow::ensure!(finished, "Instagram sigue procesando el video después de 10 minutos; se reintentará");
    let pubd = json_or_err(
        c.post(u(format!("{META_GRAPH}/{ig}/media_publish")))
            .form(&[("creation_id", container.as_str()), ("access_token", token)])
            .send()
            .await?,
        "Instagram (publicar)",
    )
    .await?;
    let media_id = pubd["id"].as_str().unwrap_or_default().to_string();
    let link = c
        .get(u(format!("{META_GRAPH}/{media_id}")))
        .query(&[("fields", "permalink"), ("access_token", token)])
        .send()
        .await
        .ok();
    let url = match link {
        Some(r) => r.json::<Value>().await.ok().and_then(|j| j["permalink"].as_str().map(String::from)).unwrap_or_default(),
        None => String::new(),
    };
    Ok(PublishOutcome { status: "published".into(), external_id: media_id, url, note: String::new() })
}

async fn publish_facebook(ws: &Path, page_token: &str, file: &Path, caption: &str, at: Option<DateTime<Utc>>) -> Result<PublishOutcome> {
    let page = secret(ws, "meta_page_id").ok_or_else(|| anyhow::anyhow!("facebook: falta la Página"))?;
    let bytes = tokio::fs::read(file).await?;
    let c = client(900)?;
    let start = json_or_err(
        c.post(u(format!("{META_GRAPH}/{page}/video_reels")))
            .form(&[("upload_phase", "start"), ("access_token", page_token)])
            .send()
            .await?,
        "Facebook Reels (inicio)",
    )
    .await?;
    let video_id = start["video_id"].as_str().unwrap_or_default().to_string();
    let upload_url = start["upload_url"].as_str().unwrap_or_default().to_string();
    anyhow::ensure!(!video_id.is_empty() && !upload_url.is_empty(), "Facebook no devolvió video_id/upload_url");
    rupload(&c, &upload_url, page_token, bytes, "Facebook Reels (subida)").await?;
    let time = at.map(|t| t.timestamp().to_string()).unwrap_or_default();
    let mut form = vec![
        ("upload_phase", "finish"),
        ("video_id", video_id.as_str()),
        ("video_state", if at.is_some() { "SCHEDULED" } else { "PUBLISHED" }),
        ("description", caption),
        ("access_token", page_token),
    ];
    if at.is_some() {
        form.push(("scheduled_publish_time", time.as_str()));
    }
    json_or_err(
        c.post(u(format!("{META_GRAPH}/{page}/video_reels")))
            .form(&form)
            .send()
            .await?,
        "Facebook Reels (publicar)",
    )
    .await?;
    Ok(PublishOutcome {
        status: if at.is_some() { "scheduled_external".into() } else { "published".into() },
        url: format!("https://www.facebook.com/reel/{video_id}"),
        external_id: video_id,
        note: String::new(),
    })
}

// ---------------------------------------------------------------------------------------------
// Worker
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProcessReport {
    pub attempted: usize,
    pub published: usize,
    pub failed: usize,
    pub waiting_for_connection: usize,
    pub messages: Vec<String>,
}

#[allow(dead_code)]
struct Row {
    id: String,
    project_id: String,
    platform: String,
    title: String,
    caption: String,
    privacy: String,
    attempts: i64,
    at: Option<DateTime<Utc>>,
}

fn load_row(db: &DbPool, id: &str) -> Result<Row> {
    let conn = db.lock().unwrap();
    Ok(conn.query_row(
        "SELECT id, project_id, platform, COALESCE(title,''), COALESCE(caption,''), COALESCE(privacy,'public'), COALESCE(attempts,0), scheduled_at_utc
         FROM scheduled_posts WHERE id = ?1",
        [id],
        |r| {
            Ok(Row {
                id: r.get(0)?,
                project_id: r.get(1)?,
                platform: r.get(2)?,
                title: r.get(3)?,
                caption: r.get(4)?,
                privacy: r.get(5)?,
                attempts: r.get(6)?,
                at: DateTime::parse_from_rfc3339(&r.get::<_, String>(7)?).ok().map(|d| d.with_timezone(&Utc)),
            })
        },
    )?)
}

async fn upload(db: &DbPool, ws: &Path, row: &Row, cfg: &PublishConfig) -> Result<PublishOutcome> {
    let project = find_project(db, &row.project_id)?;
    let file = video_for(&project, &row.platform, cfg).ok_or_else(|| anyhow::anyhow!("El video del proyecto ya no existe en disco"))?;
    let token = access_token(ws, &row.platform).await?;
    let privacy = if row.privacy.is_empty() { "public" } else { row.privacy.as_str() };
    let title = if row.title.is_empty() { project.title.clone() } else { row.title.clone() };
    let cfg = &PublishConfig { youtube_format: if is_short(&project, &row.platform, cfg) { "short".into() } else { "long".into() }, ..cfg.clone() };
    // still far away: it is left in the calendar of the network
    let at = row.at.filter(|t| OWN_CALENDAR.contains(&row.platform.as_str()) && *t > Utc::now() + Duration::minutes(20));
    match row.platform.as_str() {
        "youtube" => {
            let tags = fallback_metadata(&project, cfg).hashtags;
            let thumb = project.thumbnail_path.as_ref().map(PathBuf::from);
            publish_youtube(&token, &file, thumb.as_deref(), &title, &row.caption, privacy, &tags, cfg, at).await
        }
        "tiktok" => publish_tiktok(&token, &file, &row.caption, privacy, cfg).await,
        "instagram" => publish_instagram(ws, &token, &file, &row.caption).await,
        "facebook" => publish_facebook(ws, &token, &file, &row.caption, at).await,
        other => anyhow::bail!("Plataforma no soportada: {other}"),
    }
}

/// Publishes one queued post now. Used by the worker and by the owner's "publish now" button.
pub async fn publish_one(db: &DbPool, ws: &Path, id: &str) -> Result<PublishOutcome> {
    let cfg = get_config(db);
    let row = load_row(db, id)?;
    if !is_connected(ws, &row.platform) {
        let next = (Utc::now() + Duration::minutes(30)).to_rfc3339();
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE scheduled_posts SET last_error = ?2, next_attempt_at = ?3 WHERE id = ?1",
            params![id, format!("{}: cuenta no conectada; se publicará cuando la conectes", row.platform), next],
        )?;
        anyhow::bail!("{}: cuenta no conectada", row.platform);
    }
    {
        let conn = db.lock().unwrap();
        conn.execute("UPDATE scheduled_posts SET status = 'publishing' WHERE id = ?1", [id])?;
    }
    match upload(db, ws, &row, &cfg).await {
        Ok(out) => {
            {
                let conn = db.lock().unwrap();
                conn.execute(
                    "UPDATE scheduled_posts SET status = ?2, external_post_id = ?3, external_url = ?4, last_error = ?5,
                     published_at = ?6, attempts = attempts + 1 WHERE id = ?1",
                    params![id, out.status, out.external_id, out.url, out.note, Utc::now().to_rfc3339()],
                )?;
            }
            security::record_audit(db, "publisher", "post_published", &row.platform, true, &format!("{} {} {}", row.project_id, out.status, out.url))?;
            let _ = crate::orchestrator::publish_event(
                db,
                "publish.completed",
                "publisher",
                json!({ "project_id": row.project_id, "platform": row.platform, "status": out.status, "url": out.url }),
            );
            Ok(out)
        }
        Err(e) => {
            let attempts = row.attempts + 1;
            let give_up = attempts >= cfg.max_attempts as i64;
            let backoff = Duration::minutes(15 * (1i64 << (attempts - 1).clamp(0, 6)));
            let msg = short(&format!("{e:#}"), 600);
            {
                let conn = db.lock().unwrap();
                conn.execute(
                    "UPDATE scheduled_posts SET status = ?2, attempts = ?3, last_error = ?4, next_attempt_at = ?5 WHERE id = ?1",
                    params![id, if give_up { "failed" } else { "queued" }, attempts, msg, (Utc::now() + backoff).to_rfc3339()],
                )?;
            }
            security::record_audit(db, "publisher", "post_failed", &row.platform, false, &msg)?;
            Err(e)
        }
    }
}

/// Takes out of the networks and of the queue whatever of an episode has not been seen yet.
pub async fn withdraw_project(db: &DbPool, ws: &Path, project_id: &str) {
    let ids: Vec<String> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT id FROM scheduled_posts WHERE project_id = ?1 AND status IN ('awaiting_approval','queued','failed','draft_ready','scheduled_external')")
            .and_then(|mut s| s.query_map([project_id], |r| r.get(0)).map(|i| i.flatten().collect()))
            .unwrap_or_default()
    };
    for id in ids {
        if let Err(e) = withdraw(db, ws, &id).await {
            tracing::warn!("no se pudo retirar una publicación: {e:#}");
        }
    }
}

/// Cancels one post. If the network already keeps it in its calendar, it is deleted there first.
pub async fn withdraw(db: &DbPool, ws: &Path, id: &str) -> Result<()> {
    let (platform, status, external): (String, String, String) = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT platform, status, COALESCE(external_post_id,'') FROM scheduled_posts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
    };
    if status == "scheduled_external" && !external.is_empty() {
        let token = access_token(ws, &platform).await?;
        let c = client(60)?;
        let r = match platform.as_str() {
            "youtube" => c.delete(u(format!("https://www.googleapis.com/youtube/v3/videos?id={external}"))).bearer_auth(&token).send().await?,
            _ => c.delete(u(format!("{META_GRAPH}/{external}"))).form(&[("access_token", token.as_str())]).send().await?,
        };
        // 404: he already deleted it there
        anyhow::ensure!(r.status().is_success() || r.status().as_u16() == 404, "{platform} no dejó retirarlo ({}): bórralo allí", r.status());
    }
    set_status(db, id, "status = 'cancelled_by_owner'", "('awaiting_approval','queued','failed','draft_ready','scheduled_external')")?;
    security::record_audit(db, "owner", "publish_cancel", id, true, "")
}

/// Uploads every due post (and re-checks TikTok posts that were still processing).
pub async fn process_due(db: &DbPool, ws: &Path) -> ProcessReport {
    let mut rep = ProcessReport::default();
    if security::is_emergency_stop(db).unwrap_or(false) {
        rep.messages.push("Parada de emergencia activa: no se publica nada".into());
        return rep;
    }
    let now = Utc::now().to_rfc3339();
    let month = (Utc::now() + Duration::days(25)).to_rfc3339();
    {
        // the networks published these on their own
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE scheduled_posts SET status = 'published', published_at = scheduled_at_utc WHERE status = 'scheduled_external' AND scheduled_at_utc <= ?1", [&now]);
    }
    let (due, processing): (Vec<String>, Vec<(String, String, String)>) = {
        let conn = db.lock().unwrap();
        let due = conn
            .prepare(
                "SELECT id FROM scheduled_posts WHERE status = 'queued' AND (scheduled_at_utc <= ?1 OR (platform IN ('youtube','facebook') AND scheduled_at_utc <= ?2))
                 AND (COALESCE(next_attempt_at,'') = '' OR next_attempt_at <= ?1) ORDER BY scheduled_at_utc LIMIT 5",
            )
            .and_then(|mut s| s.query_map([&now, &month], |r| r.get::<_, String>(0)).map(|it| it.filter_map(|r| r.ok()).collect()))
            .unwrap_or_default();
        let processing = conn
            .prepare("SELECT id, platform, COALESCE(external_post_id,'') FROM scheduled_posts WHERE status = 'processing' LIMIT 10")
            .and_then(|mut s| {
                s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
                    .map(|it| it.filter_map(|r| r.ok()).collect())
            })
            .unwrap_or_default();
        (due, processing)
    };
    for (id, platform, publish_id) in processing {
        if platform != "tiktok" || publish_id.is_empty() {
            continue;
        }
        if let Ok(tok) = access_token(ws, "tiktok").await {
            match tiktok_status(&tok, &publish_id).await {
                Ok(out) if out.status != "processing" => {
                    let conn = db.lock().unwrap();
                    let _ = conn.execute(
                        "UPDATE scheduled_posts SET status = ?2, external_post_id = ?3, external_url = ?4, last_error = ?5 WHERE id = ?1",
                        params![id, out.status, out.external_id, out.url, out.note],
                    );
                }
                Err(e) => {
                    let conn = db.lock().unwrap();
                    let _ = conn.execute(
                        "UPDATE scheduled_posts SET status = 'failed', last_error = ?2 WHERE id = ?1",
                        params![id, short(&e.to_string(), 600)],
                    );
                }
                _ => {}
            }
        }
    }
    for id in due {
        rep.attempted += 1;
        match publish_one(db, ws, &id).await {
            Ok(out) => {
                rep.published += 1;
                rep.messages.push(format!("{id}: {} {}", out.status, out.url));
            }
            Err(e) => {
                let s = e.to_string();
                if s.contains("cuenta no conectada") {
                    rep.waiting_for_connection += 1;
                } else {
                    rep.failed += 1;
                }
                rep.messages.push(format!("{id}: {s}"));
            }
        }
    }
    rep
}

// ---------------------------------------------------------------------------------------------
// Metrics back into the learning loop
// ---------------------------------------------------------------------------------------------

pub fn window_for_age(hours: i64) -> &'static str {
    match hours {
        h if h <= 30 => "24h",
        h if h <= 80 => "72h",
        h if h <= 8 * 24 => "7d",
        _ => "30d",
    }
}

fn as_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).or_else(|| v.as_f64().map(|f| f as i64))
}

async fn fetch_metrics(ws: &Path, platform: &str, external_id: &str, published_at: DateTime<Utc>, duration_sec: f64) -> Result<MetricWindowRecord> {
    let mut rec = MetricWindowRecord {
        id: String::new(),
        project_id: String::new(),
        platform: platform.into(),
        window_label: String::new(),
        views: None,
        impressions: None,
        ctr: None,
        avg_retention: None,
        watch_time_seconds: None,
        likes: None,
        comments: None,
        shares: None,
        saves: None,
        follower_delta: None,
        data_quality: "official_api".into(),
        collected_at: String::new(),
    };
    let token = access_token(ws, platform).await?;
    let c = client(30)?;
    match platform {
        "youtube" => {
            let j: Value = c
                .get(u("https://www.googleapis.com/youtube/v3/videos"))
                .query(&[("part", "statistics"), ("id", external_id)])
                .bearer_auth(&token)
                .send()
                .await?
                .json()
                .await?;
            let s = &j["items"][0]["statistics"];
            rec.views = as_i64(&s["viewCount"]);
            rec.likes = as_i64(&s["likeCount"]);
            rec.comments = as_i64(&s["commentCount"]);
            let start = published_at.format("%Y-%m-%d").to_string();
            let end = Utc::now().format("%Y-%m-%d").to_string();
            let filter = format!("video=={external_id}");
            if let Ok(r) = c
                .get(u("https://youtubeanalytics.googleapis.com/v2/reports"))
                .query(&[
                    ("ids", "channel==MINE"),
                    ("startDate", start.as_str()),
                    ("endDate", end.as_str()),
                    ("metrics", "averageViewPercentage,estimatedMinutesWatched,shares"),
                    ("filters", filter.as_str()),
                ])
                .bearer_auth(&token)
                .send()
                .await
            {
                if let Ok(a) = r.json::<Value>().await {
                    let row = &a["rows"][0];
                    rec.avg_retention = row[0].as_f64();
                    rec.watch_time_seconds = row[1].as_f64().map(|m| (m * 60.0) as i64);
                    rec.shares = as_i64(&row[2]);
                }
            }
        }
        "tiktok" => {
            let j: Value = c
                .post(u("https://open.tiktokapis.com/v2/video/query/?fields=id,view_count,like_count,comment_count,share_count"))
                .bearer_auth(&token)
                .json(&json!({ "filters": { "video_ids": [external_id] } }))
                .send()
                .await?
                .json()
                .await?;
            let v = &j["data"]["videos"][0];
            anyhow::ensure!(!v.is_null(), "TikTok no devolvió métricas para {external_id}");
            rec.views = as_i64(&v["view_count"]);
            rec.likes = as_i64(&v["like_count"]);
            rec.comments = as_i64(&v["comment_count"]);
            rec.shares = as_i64(&v["share_count"]);
        }
        "instagram" => {
            let j = json_or_err(
                c.get(u(format!("{META_GRAPH}/{external_id}/insights")))
                    .query(&[("metric", "views,likes,comments,shares,saved,ig_reels_avg_watch_time"), ("access_token", token.as_str())])
                    .send()
                    .await?,
                "Instagram insights",
            )
            .await?;
            for m in j["data"].as_array().cloned().unwrap_or_default() {
                let val = &m["values"][0]["value"];
                match m["name"].as_str().unwrap_or("") {
                    "views" => rec.views = as_i64(val),
                    "likes" => rec.likes = as_i64(val),
                    "comments" => rec.comments = as_i64(val),
                    "shares" => rec.shares = as_i64(val),
                    "saved" => rec.saves = as_i64(val),
                    "ig_reels_avg_watch_time" => {
                        if let (Some(ms), true) = (val.as_f64(), duration_sec > 0.0) {
                            rec.avg_retention = Some((ms / 1000.0 / duration_sec * 100.0).min(100.0));
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => anyhow::bail!("sin métricas para {platform}"),
    }
    Ok(rec)
}

/// Pulls official metrics for published posts (each at most every 6 hours) and refreshes the
/// performance score the learning loop uses to rank examples.
pub async fn collect_metrics(db: &DbPool, ws: &Path) -> Result<usize> {
    let now = Utc::now();
    let cutoff_pub = (now - Duration::hours(1)).to_rfc3339();
    let cutoff_metrics = (now - Duration::hours(6)).to_rfc3339();
    let rows: Vec<(String, String, String, String, String)> = {
        let conn = db.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, platform, external_post_id, published_at FROM scheduled_posts
             WHERE status = 'published' AND COALESCE(external_post_id,'') <> '' AND platform IN ('youtube','tiktok','instagram')
               AND published_at <> '' AND published_at <= ?1
               AND (COALESCE(metrics_at,'') = '' OR metrics_at <= ?2)
             LIMIT 25",
        )?;
        let it = stmt.query_map(params![cutoff_pub, cutoff_metrics], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        it.filter_map(|r| r.ok()).collect()
    };
    let projects = production::list_projects(db).unwrap_or_default();
    let mut n = 0;
    for (id, project_id, platform, ext, published) in rows {
        let Ok(pub_at) = DateTime::parse_from_rfc3339(&published).map(|d| d.with_timezone(&Utc)) else { continue };
        let duration: f64 = projects
            .iter()
            .find(|p| p.id == project_id)
            .map(|p| p.storyboard.iter().map(|s| s.duration_sec).sum())
            .unwrap_or(0.0);
        let res = fetch_metrics(ws, &platform, &ext, pub_at, duration).await;
        {
            let conn = db.lock().unwrap();
            let _ = conn.execute("UPDATE scheduled_posts SET metrics_at = ?2 WHERE id = ?1", params![id, now.to_rfc3339()]);
        }
        match res {
            Ok(mut rec) => {
                rec.project_id = project_id.clone();
                rec.window_label = window_for_age((now - pub_at).num_hours()).into();
                {
                    let conn = db.lock().unwrap();
                    let _ = conn.execute(
                        "DELETE FROM metrics_windows WHERE project_id = ?1 AND platform = ?2 AND window_label = ?3",
                        params![rec.project_id, rec.platform, rec.window_label],
                    );
                }
                if analytics::record_metric_window(db, rec).is_ok() {
                    n += 1;
                }
            }
            Err(e) => tracing::warn!("metrics {platform} {ext}: {e:#}"),
        }
    }
    if n > 0 {
        let _ = crate::knowledge::refresh_performance(db);
    }
    Ok(n)
}

pub fn spawn_publisher_daemon(db: DbPool, ws: PathBuf) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        let mut ticks: u64 = 0;
        loop {
            interval.tick().await;
            ticks += 1;
            if !get_config(&db).worker_enabled {
                continue;
            }
            let rep = process_due(&db, &ws).await;
            if rep.attempted > 0 {
                tracing::info!("publisher: {} attempted, {} published, {} failed", rep.attempted, rep.published, rep.failed);
            }
            // Metrics every 30 minutes (each post is still only refreshed every 6 hours).
            if ticks % 30 == 5 {
                if let Err(e) = collect_metrics(&db, &ws).await {
                    tracing::warn!("publisher metrics: {e:#}");
                }
            }
        }
    });
}

/// Opens a URL in the owner's default browser (used for OAuth consent screens).
pub fn open_in_browser(url: &str) -> Result<()> {
    anyhow::ensure!(url.starts_with("https://"), "only https URLs are opened");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn()?;
    Ok(())
}

/// Overview for the UI: connection state per platform plus the owner-facing setup notes.
pub fn accounts_overview(ws: &Path) -> Value {
    let ig_user = secret(ws, "meta_ig_username").unwrap_or_default();
    let page = secret(ws, "meta_page_name").unwrap_or_default();
    let meta_exp: i64 = secret(ws, "meta_user_expires_at").and_then(|s| s.parse().ok()).unwrap_or(0);
    json!(PLATFORMS
        .iter()
        .map(|p| {
            let app = match *p {
                "instagram" | "facebook" => meta_app_credentials(ws).is_some(),
                _ => secret(ws, &format!("oauth_{p}_client_id")).is_some(),
            };
            let detail = match *p {
                "instagram" if !ig_user.is_empty() => format!("@{ig_user}"),
                "facebook" if !page.is_empty() => page.clone(),
                _ => String::new(),
            };
            json!({
                "platform": p,
                "connected": is_connected(ws, p),
                "app_configured": app,
                "detail": detail,
                "token_expires_at": if matches!(*p, "instagram") { meta_exp } else { 0 },
            })
        })
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_follow_tiktok_rules() {
        assert_eq!(tiktok_chunks(3_000_000), (3_000_000, 1));
        assert_eq!(tiktok_chunks(64 * 1024 * 1024), (64 * 1024 * 1024, 1));
        let size = 100 * 1024 * 1024 + 7;
        let (c, n) = tiktok_chunks(size);
        assert_eq!(n, 3);
        let last = size - (n - 1) * c;
        assert!(last >= c && last < 128 * 1024 * 1024);
    }

    #[test]
    fn tiktok_privacy_falls_back_to_allowed_option() {
        let opts = vec!["SELF_ONLY".to_string(), "MUTUAL_FOLLOW_FRIENDS".to_string()];
        assert_eq!(tiktok_privacy(&opts, "public"), "SELF_ONLY");
        let opts = vec!["PUBLIC_TO_EVERYONE".to_string(), "SELF_ONLY".to_string()];
        assert_eq!(tiktok_privacy(&opts, "public"), "PUBLIC_TO_EVERYONE");
    }

    #[test]
    fn next_slot_respects_hours_cap_and_taken() {
        let zone: Tz = "America/Costa_Rica".parse().unwrap();
        let plan = PlatformPlan { platform: "youtube".into(), hours: vec![12, 19], max_per_day: 1, ..Default::default() };
        // 2026-12-15 10:00 in Costa Rica (UTC-6) = 16:00 UTC.
        let now = Utc.with_ymd_and_hms(2026, 12, 15, 16, 0, 0).unwrap();
        let first = next_slot(&[], &plan, zone, now);
        assert_eq!(first, Utc.with_ymd_and_hms(2026, 12, 15, 18, 0, 0).unwrap());
        // Day already has one post: next is tomorrow at 12:00 local.
        let second = next_slot(&[first], &plan, zone, now);
        assert_eq!(second, Utc.with_ymd_and_hms(2026, 12, 16, 18, 0, 0).unwrap());
        // Two per day allowed: same day 19:00 local.
        let plan2 = PlatformPlan { max_per_day: 2, ..plan };
        assert_eq!(next_slot(&[first], &plan2, zone, now), Utc.with_ymd_and_hms(2026, 12, 16, 1, 0, 0).unwrap());
    }

    #[test]
    fn platform_text_adds_shorts_tags_and_ai_label() {
        let cfg = PublishConfig { youtube_format: "short".into(), ..Default::default() };
        let meta = PostMeta {
            title: "Por qué el cielo es azul".into(),
            description: "La luz se dispersa.".into(),
            hashtags: vec!["ciencia".into(), "fisica".into()],
            caption: "¿Azul y no violeta?".into(),
        };
        let (t, b) = platform_text(&meta, "youtube", &cfg);
        assert!(t.ends_with("#Shorts"));
        assert!(b.contains("#ciencia #fisica") && b.contains(AI_LINE));
        let (_, cap) = platform_text(&meta, "tiktok", &cfg);
        assert!(cap.starts_with("¿Azul y no violeta?"));
        assert_eq!(strip_hashtags("Mira esto 🌟 #ciencia #luz\n¿Y tú? #x"), "Mira esto 🌟\n¿Y tú?");
    }

    #[test]
    fn windows_match_comparable_labels() {
        for h in [1, 30, 50, 100, 400] {
            assert!(analytics::COMPARABLE_WINDOWS.contains(&window_for_age(h)));
        }
    }
}

#[cfg(test)]
mod mock_api_tests {
    //! Exercises the real upload code against a local fake of the YouTube, TikTok and Meta APIs,
    //! checking the requests each platform documents (headers, byte ranges, flags).
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone)]
    struct Req {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }
    impl Req {
        fn header(&self, k: &str) -> String {
            self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()).unwrap_or_default()
        }
    }

    fn route(base: &str, r: &Req) -> (u16, Vec<(String, String)>, String) {
        let p = r.path.split('?').next().unwrap_or("");
        let ok = |b: String| (200, vec![], b);
        match (r.method.as_str(), p) {
            ("POST", "/www.googleapis.com/upload/youtube/v3/videos") => {
                (200, vec![("Location".into(), format!("{base}/upload-target/yt"))], "{}".into())
            }
            ("PUT", "/upload-target/yt") => ok(r#"{"id":"VID123","status":{"privacyStatus":"private","uploadStatus":"uploaded"}}"#.into()),
            ("POST", "/open.tiktokapis.com/v2/post/publish/inbox/video/init/") => ok(format!(
                r#"{{"data":{{"publish_id":"pub_1","upload_url":"{base}/upload-target/tt"}},"error":{{"code":"ok","message":""}}}}"#
            )),
            ("PUT", "/upload-target/tt") => (201, vec![], String::new()),
            ("POST", "/open.tiktokapis.com/v2/post/publish/status/fetch/") => {
                ok(r#"{"data":{"status":"SEND_TO_USER_INBOX"},"error":{"code":"ok","message":""}}"#.into())
            }
            ("POST", "/graph.facebook.com/v23.0/IG1/media") => ok(format!(r#"{{"id":"C1","uri":"{base}/upload-target/ig"}}"#)),
            ("POST", "/upload-target/ig") => ok(r#"{"success":true,"message":"Upload successful."}"#.into()),
            ("GET", "/graph.facebook.com/v23.0/C1") => ok(r#"{"status_code":"FINISHED","status":"Finished"}"#.into()),
            ("POST", "/graph.facebook.com/v23.0/IG1/media_publish") => ok(r#"{"id":"M1"}"#.into()),
            ("GET", "/graph.facebook.com/v23.0/M1") => ok(r#"{"permalink":"https://www.instagram.com/reel/abc/"}"#.into()),
            _ => (404, vec![], format!(r#"{{"error":{{"message":"no mock for {} {}"}}}}"#, r.method, p)),
        }
    }

    fn start_mock() -> (String, Arc<Mutex<Vec<Req>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let log = Arc::new(Mutex::new(Vec::new()));
        let (b2, l2) = (base.clone(), log.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (base, log) = (b2.clone(), l2.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let mut parts = line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("").to_string();
                    let mut headers = Vec::new();
                    loop {
                        let mut h = String::new();
                        reader.read_line(&mut h).unwrap();
                        let h = h.trim_end().to_string();
                        if h.is_empty() {
                            break;
                        }
                        if let Some((k, v)) = h.split_once(':') {
                            headers.push((k.trim().to_string(), v.trim().to_string()));
                        }
                    }
                    let len: usize = headers
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, v)| v.parse().ok())
                        .unwrap_or(0);
                    let mut body = vec![0u8; len];
                    reader.read_exact(&mut body).unwrap();
                    let req = Req { method, path, headers, body };
                    let (code, extra, resp) = route(&base, &req);
                    log.lock().unwrap().push(req);
                    let mut out = format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", resp.len());
                    for (k, v) in extra {
                        out.push_str(&format!("{k}: {v}\r\n"));
                    }
                    out.push_str("\r\n");
                    out.push_str(&resp);
                    let mut s = stream;
                    let _ = s.write_all(out.as_bytes());
                });
            }
        });
        (base, log)
    }

    #[tokio::test]
    async fn uploads_follow_each_platform_protocol() {
        let (base, log) = start_mock();
        *TEST_BASE.lock().unwrap() = Some(base);
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("v.mp4");
        let payload: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&video, &payload).unwrap();
        let n = payload.len();
        let cfg = PublishConfig::default();

        // YouTube: resumable session + single PUT; synthetic-media flag set; privacy lock reported.
        let short_cfg = PublishConfig { youtube_format: "short".into(), ..cfg.clone() };
        let yt = publish_youtube("tok_yt", &video, None, "Título #Shorts", "desc", "public", &["ciencia".into()], &short_cfg, None).await.unwrap();
        assert_eq!(yt.external_id, "VID123");
        assert_eq!(yt.url, "https://youtube.com/shorts/VID123");
        assert!(yt.note.contains("privado") || yt.note.contains("private"), "note: {}", yt.note);
        // days ahead: it stays in YouTube's own calendar
        let later = Utc::now() + Duration::days(3);
        let yt = publish_youtube("tok_yt", &video, None, "Largo", "desc", "public", &[], &cfg, Some(later)).await.unwrap();
        assert_eq!((yt.status.as_str(), yt.url.as_str()), ("scheduled_external", "https://youtu.be/VID123"));

        // TikTok inbox: one chunk covering the whole file.
        let tt = publish_tiktok("tok_tt", &video, "caption", "public", &cfg).await.unwrap();
        assert_eq!(tt.status, "sent_to_inbox");

        // Instagram: resumable container, rupload with OAuth header, status poll, publish.
        vault::store_secret(dir.path(), "meta_ig_user_id", "IG1").unwrap();
        let ig = publish_instagram(dir.path(), "tok_ig", &video, "caption ig").await.unwrap();
        assert_eq!(ig.external_id, "M1");
        assert_eq!(ig.url, "https://www.instagram.com/reel/abc/");
        *TEST_BASE.lock().unwrap() = None;

        let reqs = log.lock().unwrap().clone();
        let find = |m: &str, p: &str| reqs.iter().find(|r| r.method == m && r.path.starts_with(p)).cloned().unwrap_or_else(|| panic!("missing {m} {p}: {:?}", reqs.iter().map(|r| format!("{} {}", r.method, r.path)).collect::<Vec<_>>()));

        let init = find("POST", "/www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable");
        assert_eq!(init.header("authorization"), "Bearer tok_yt");
        assert_eq!(init.header("x-upload-content-length"), n.to_string());
        let meta: Value = serde_json::from_slice(&init.body).unwrap();
        assert_eq!(meta["status"]["containsSyntheticMedia"], true);
        assert_eq!(meta["status"]["selfDeclaredMadeForKids"], false);
        assert_eq!(meta["snippet"]["categoryId"], "23");
        assert!(meta["status"]["publishAt"].is_null());
        let second = reqs.iter().filter(|r| r.method == "POST" && r.path.contains("/upload/youtube/v3/videos?uploadType=resumable")).nth(1).unwrap();
        let meta: Value = serde_json::from_slice(&second.body).unwrap();
        assert_eq!(meta["status"]["privacyStatus"], "private");
        assert_eq!(meta["status"]["publishAt"], later.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        let put = find("PUT", "/upload-target/yt");
        assert_eq!(put.body, payload);

        let tinit = find("POST", "/open.tiktokapis.com/v2/post/publish/inbox/video/init/");
        let tj: Value = serde_json::from_slice(&tinit.body).unwrap();
        assert_eq!(tj["source_info"]["source"], "FILE_UPLOAD");
        assert_eq!(tj["source_info"]["video_size"], n as u64);
        assert_eq!(tj["source_info"]["total_chunk_count"], 1);
        let tput = find("PUT", "/upload-target/tt");
        assert_eq!(tput.header("content-range"), format!("bytes 0-{}/{n}", n - 1));
        assert_eq!(tput.header("content-type"), "video/mp4");
        assert_eq!(tput.body.len(), n);

        let create = find("POST", "/graph.facebook.com/v23.0/IG1/media");
        let form = String::from_utf8(create.body.clone()).unwrap();
        assert!(form.contains("media_type=REELS") && form.contains("upload_type=resumable") && form.contains("access_token=tok_ig"), "{form}");
        let up = find("POST", "/upload-target/ig");
        assert_eq!(up.header("authorization"), "OAuth tok_ig");
        assert_eq!(up.header("offset"), "0");
        assert_eq!(up.header("file_size"), n.to_string());
        assert_eq!(up.body.len(), n);
        let publ = find("POST", "/graph.facebook.com/v23.0/IG1/media_publish");
        assert!(String::from_utf8(publ.body).unwrap().contains("creation_id=C1"));
    }
}
