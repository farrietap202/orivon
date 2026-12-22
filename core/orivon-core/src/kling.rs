//! Kling AI video clips (official developer API, https://kling.ai/document-api/).
//!
//! - Global endpoint `https://api-singapore.klingai.com`.
//! - Model chosen by path: `POST /text-to-video/{model}`, `POST /image-to-video/{model}`.
//! - Status: `GET /tasks?task_ids={id}` -> data[].status submitted|processing|succeeded|failed,
//!   data[].outputs[].url (kept 30 days, so clips are downloaded right away).
//! - Auth: console API key (`kling_api_key` in the vault) sent as Bearer, or the legacy
//!   AccessKey/SecretKey pair (`kling_access_key` + `kling_secret_key`) signed as an HS256 JWT.
//!
//! API usage is billed by Kling separately from the web subscription (prepaid packages), so
//! every clip is recorded in `kling_jobs` with an estimated cost and a monthly budget is enforced.
use crate::db::DbPool;
use crate::{security, vault};
use anyhow::Result;
use chrono::{Datelike, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

pub const BASE_URL: &str = "https://api-singapore.klingai.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KlingConfig {
    pub enabled: bool,
    /// Path segment, e.g. "kling-3.0", "kling-2.6", "kling-2.5-turbo", "kling-4.0".
    pub model: String,
    pub resolution: String,
    pub duration_sec: u32,
    /// Aspect of generated clips. Shorts/Reels/TikTok first: 9:16; the 16:9 master gets a
    /// blurred-fill version of the same clip.
    pub aspect_ratio: String,
    /// How many scenes per episode get a Kling clip (from the hook onwards). The rest use
    /// animated stills.
    pub clips_per_video: u32,
    pub monthly_budget_usd: f64,
    /// Estimate used for budgeting before Kling reports real billing.
    pub est_usd_per_second: f64,
}

impl Default for KlingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "kling-3.0".into(),
            resolution: "720p".into(),
            duration_sec: 5,
            aspect_ratio: "9:16".into(),
            clips_per_video: 1,
            monthly_budget_usd: 15.0,
            est_usd_per_second: 0.09,
        }
    }
}

pub fn get_config(db: &DbPool) -> KlingConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT kling_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn set_config(db: &DbPool, cfg: &KlingConfig, actor: &str) -> Result<KlingConfig> {
    let mut c = cfg.clone();
    c.duration_sec = c.duration_sec.clamp(3, 15);
    c.clips_per_video = c.clips_per_video.min(6);
    c.monthly_budget_usd = c.monthly_budget_usd.clamp(0.0, 1000.0);
    if !["16:9", "9:16", "1:1"].contains(&c.aspect_ratio.as_str()) {
        c.aspect_ratio = "9:16".into();
    }
    if !["720p", "1080p"].contains(&c.resolution.as_str()) {
        c.resolution = "720p".into();
    }
    let model_ok = !c.model.is_empty() && c.model.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-');
    if !model_ok {
        c.model = KlingConfig::default().model;
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET kling_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(
        db,
        actor,
        "set_kling_config",
        "kling",
        true,
        &format!("enabled={} model={} budget=${:.2}/month", c.enabled, c.model, c.monthly_budget_usd),
    )?;
    Ok(c)
}

pub fn credentials_set(workspace_dir: &Path) -> bool {
    vault::has_secret(workspace_dir, "kling_api_key")
        || (vault::has_secret(workspace_dir, "kling_access_key") && vault::has_secret(workspace_dir, "kling_secret_key"))
}

// ---------------------------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------------------------

fn b64url(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

/// HMAC-SHA256 (RFC 2104) on top of the sha2 crate already in the tree.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(msg).finalize();
    let outer = Sha256::new().chain_update(opad).chain_update(inner).finalize();
    outer.into()
}

/// Legacy AccessKey/SecretKey auth: HS256 JWT with iss=AK, exp=now+1800, nbf=now-5.
pub fn jwt_hs256(access_key: &str, secret_key: &str, now_unix: i64) -> String {
    let header = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = serde_json::json!({"iss": access_key, "exp": now_unix + 1800, "nbf": now_unix - 5});
    let payload = b64url(claims.to_string().as_bytes());
    let signing_input = format!("{header}.{payload}");
    let sig = b64url(&hmac_sha256(secret_key.as_bytes(), signing_input.as_bytes()));
    format!("{signing_input}.{sig}")
}

fn bearer(workspace_dir: &Path) -> Result<String> {
    if let Some(key) = vault::get_secret(workspace_dir, "kling_api_key").filter(|k| !k.trim().is_empty()) {
        return Ok(key.trim().to_string());
    }
    let ak = vault::get_secret(workspace_dir, "kling_access_key");
    let sk = vault::get_secret(workspace_dir, "kling_secret_key");
    match (ak, sk) {
        (Some(ak), Some(sk)) if !ak.trim().is_empty() && !sk.trim().is_empty() => {
            Ok(jwt_hs256(ak.trim(), sk.trim(), Utc::now().timestamp()))
        }
        _ => anyhow::bail!("Kling credentials not set (API key, or AccessKey + SecretKey)"),
    }
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(Duration::from_secs(60)).user_agent("Orivon").build()?)
}

fn api_error(v: &serde_json::Value, status: reqwest::StatusCode) -> String {
    let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("request failed");
    let code = v.get("code").map(|c| c.to_string()).unwrap_or_default();
    format!("Kling HTTP {} code {code}: {msg}", status.as_u16())
}

// ---------------------------------------------------------------------------------------------
// Budget and jobs
// ---------------------------------------------------------------------------------------------

pub fn spent_this_month_usd(db: &DbPool) -> f64 {
    let now = Utc::now();
    let month = format!("{:04}-{:02}", now.year(), now.month());
    let conn = db.lock().unwrap();
    conn.query_row(
        "SELECT COALESCE(SUM(est_cost_usd),0) FROM kling_jobs WHERE status != 'failed' AND substr(created_at,1,7) = ?1",
        [month],
        |r| r.get(0),
    )
    .unwrap_or(0.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KlingJob {
    pub id: String,
    pub created_at: String,
    pub project_id: Option<String>,
    pub scene_index: Option<i64>,
    pub task_id: String,
    pub model: String,
    pub duration_sec: i64,
    pub aspect_ratio: String,
    pub prompt: String,
    pub status: String,
    pub video_path: Option<String>,
    pub est_cost_usd: f64,
    pub error: String,
}

pub fn list_jobs(db: &DbPool, limit: usize) -> Result<Vec<KlingJob>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, created_at, project_id, scene_index, task_id, model, duration_sec, aspect_ratio, prompt, status, video_path, est_cost_usd, error
         FROM kling_jobs ORDER BY created_at DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map([limit as i64], |r| {
            Ok(KlingJob {
                id: r.get(0)?,
                created_at: r.get(1)?,
                project_id: r.get(2)?,
                scene_index: r.get(3)?,
                task_id: r.get(4)?,
                model: r.get(5)?,
                duration_sec: r.get(6)?,
                aspect_ratio: r.get(7)?,
                prompt: r.get(8)?,
                status: r.get(9)?,
                video_path: r.get(10)?,
                est_cost_usd: r.get(11)?,
                error: r.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn update_job(db: &DbPool, id: &str, task_id: &str, status: &str, video: Option<&str>, error: &str) {
    let conn = db.lock().unwrap();
    let _ = conn.execute(
        "UPDATE kling_jobs SET task_id = ?2, status = ?3, video_path = COALESCE(?4, video_path), error = ?5 WHERE id = ?1",
        params![id, task_id, status, video, error.chars().take(400).collect::<String>()],
    );
}

// ---------------------------------------------------------------------------------------------
// Generation
// ---------------------------------------------------------------------------------------------

/// Request body. Orivon mixes its own narration and music (the clip's sound is dropped at render),
/// so audio is asked "off" where the model allows it; newer models always make sound and reject
/// the field, so there it is left out.
fn request_body(cfg: &KlingConfig, prompt: &str, silent: bool) -> serde_json::Value {
    let mut body = serde_json::json!({
        "prompt": prompt,
        "settings": {
            "resolution": cfg.resolution,
            "aspect_ratio": cfg.aspect_ratio,
            "duration": cfg.duration_sec
        },
        "options": {"watermark_info": {"enabled": false}}
    });
    if silent {
        body["settings"]["audio"] = "off".into();
    }
    body
}

fn rejects_silent(error: &str) -> bool {
    let e = error.to_lowercase();
    e.contains("audio") && e.contains("not supported")
}

/// Body of an image-to-video request: the clip starts exactly on our own drawing.
fn image_body(cfg: &KlingConfig, prompt: &str, first_frame_b64: &str, silent: bool) -> serde_json::Value {
    let mut body = serde_json::json!({
        "contents": [
            { "type": "prompt", "text": prompt.chars().take(2400).collect::<String>() },
            { "type": "first_frame", "url": first_frame_b64 }
        ],
        "settings": { "resolution": cfg.resolution, "duration": cfg.duration_sec, "multi_shot": false },
        "options": { "watermark_info": { "enabled": false } }
    });
    if silent {
        body["settings"]["audio"] = "off".into();
    }
    body
}

/// Starts a clip from a picture. A refused request costs nothing, so the fields a model does not
/// know are dropped one by one.
async fn create_image_to_video(cfg: &KlingConfig, auth: &str, prompt: &str, picture: &Path) -> Result<String> {
    let b64 = crate::auditors::b64(&std::fs::read(picture)?);
    let mut body = image_body(cfg, prompt, &b64, !cfg.model.contains("4."));
    let mut last = anyhow::anyhow!("sin respuesta");
    for _ in 0..3 {
        match submit_to(cfg, auth, "image-to-video", &body).await {
            Ok(id) => return Ok(id),
            Err(e) => {
                let m = e.to_string().to_lowercase();
                let field = ["audio", "multi_shot"].into_iter().find(|f| m.contains(f) && body["settings"].get(f).is_some());
                last = e;
                match field {
                    Some(f) => {
                        body["settings"].as_object_mut().unwrap().remove(f);
                    }
                    None => break,
                }
            }
        }
    }
    Err(last)
}

async fn create_text_to_video(cfg: &KlingConfig, auth: &str, prompt: &str) -> Result<String> {
    // a rejected request costs nothing, so asking again without the field is free
    match submit(cfg, auth, &request_body(cfg, prompt, !cfg.model.contains("4."))).await {
        Err(e) if rejects_silent(&e.to_string()) => submit(cfg, auth, &request_body(cfg, prompt, false)).await,
        r => r,
    }
}

async fn submit(cfg: &KlingConfig, auth: &str, body: &serde_json::Value) -> Result<String> {
    submit_to(cfg, auth, "text-to-video", body).await
}

async fn submit_to(cfg: &KlingConfig, auth: &str, kind: &str, body: &serde_json::Value) -> Result<String> {
    let url = format!("{BASE_URL}/{kind}/{}", cfg.model);
    let resp = client()?.post(&url).bearer_auth(auth).json(body).send().await?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    let code_ok = v.get("code").and_then(|c| c.as_i64()).map(|c| c == 0).unwrap_or(true);
    anyhow::ensure!(status.is_success() && code_ok, "{}", api_error(&v, status));
    v.pointer("/data/id")
        .and_then(|i| i.as_str())
        .map(String::from)
        .ok_or_else(|| anyhow::anyhow!("Kling create response had no task id"))
}

/// Returns (status, first video url, failure message).
async fn query_task(auth: &str, task_id: &str) -> Result<(String, Option<String>, String)> {
    let url = format!("{BASE_URL}/tasks?task_ids={task_id}");
    let resp = client()?.get(&url).bearer_auth(auth).send().await?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    anyhow::ensure!(status.is_success(), "{}", api_error(&v, status));
    let task = v
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|a| a.iter().find(|t| t.get("id").and_then(|i| i.as_str()) == Some(task_id)).or(a.first()))
        .cloned()
        .unwrap_or_default();
    let st = task.get("status").and_then(|s| s.as_str()).unwrap_or("unknown").to_string();
    let url = task
        .get("outputs")
        .and_then(|o| o.as_array())
        .and_then(|o| o.iter().find(|x| x.get("type").and_then(|t| t.as_str()).unwrap_or("video") == "video"))
        .and_then(|x| x.get("url").and_then(|u| u.as_str()))
        .map(String::from);
    let msg = task.get("message").and_then(|m| m.as_str()).unwrap_or("").to_string();
    Ok((st, url, msg))
}

/// Generates one clip, waits for it and downloads it to `out_path`. Enforces the monthly budget.
pub async fn generate_clip(
    db: &DbPool,
    workspace_dir: &Path,
    project_id: Option<&str>,
    scene_index: Option<usize>,
    prompt: &str,
    out_path: &Path,
) -> Result<PathBuf> {
    generate_clip_from(db, workspace_dir, project_id, scene_index, prompt, None, out_path).await
}

/// Same, starting on one of our own pictures when there is one: the clip keeps the protagonist and
/// the drawing style of the episode (from text alone Kling invents another character).
pub async fn generate_clip_from(
    db: &DbPool,
    workspace_dir: &Path,
    project_id: Option<&str>,
    scene_index: Option<usize>,
    prompt: &str,
    first_frame: Option<&Path>,
    out_path: &Path,
) -> Result<PathBuf> {
    anyhow::ensure!(!security::is_emergency_stop(db).unwrap_or(false), "Emergency stop active");
    let cfg = get_config(db);
    anyhow::ensure!(cfg.enabled, "Kling is disabled");
    let est = cfg.duration_sec as f64 * cfg.est_usd_per_second;
    let spent = spent_this_month_usd(db);
    anyhow::ensure!(
        spent + est <= cfg.monthly_budget_usd,
        "Kling monthly budget reached (${spent:.2} + ${est:.2} > ${:.2})",
        cfg.monthly_budget_usd
    );
    let auth = bearer(workspace_dir)?;
    let job_id = Uuid::new_v4().to_string();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO kling_jobs (id, created_at, project_id, scene_index, task_id, model, mode, duration_sec, aspect_ratio, prompt, status, est_cost_usd)
             VALUES (?1,?2,?3,?4,'',?5,?6,?7,?8,?9,'submitting',?10)",
            params![
                job_id,
                Utc::now().to_rfc3339(),
                project_id,
                scene_index.map(|i| i as i64),
                cfg.model,
                cfg.resolution,
                cfg.duration_sec as i64,
                cfg.aspect_ratio,
                prompt.chars().take(2000).collect::<String>(),
                est
            ],
        )?;
    }

    let created = match first_frame.filter(|p| p.exists()) {
        Some(p) => create_image_to_video(&cfg, &auth, prompt, p).await,
        None => create_text_to_video(&cfg, &auth, prompt).await,
    };
    let task_id = match created {
        Ok(t) => t,
        Err(e) => {
            update_job(db, &job_id, "", "failed", None, &e.to_string());
            return Err(e);
        }
    };
    update_job(db, &job_id, &task_id, "processing", None, "");

    // Clips usually take 1–5 minutes; give up after 15.
    let deadline = std::time::Instant::now() + Duration::from_secs(900);
    let video_url = loop {
        tokio::time::sleep(Duration::from_secs(10)).await;
        // JWTs expire after 30 min; rebuild per poll to be safe.
        let auth = bearer(workspace_dir)?;
        match query_task(&auth, &task_id).await {
            Ok((st, url, msg)) => match st.as_str() {
                "succeeded" => match url {
                    Some(u) => break u,
                    None => {
                        update_job(db, &job_id, &task_id, "failed", None, "succeeded without output url");
                        anyhow::bail!("Kling task succeeded without a video url");
                    }
                },
                "failed" => {
                    update_job(db, &job_id, &task_id, "failed", None, &msg);
                    anyhow::bail!("Kling task failed: {msg}");
                }
                _ => {}
            },
            Err(e) => tracing::warn!("Kling poll error (will retry): {e}"),
        }
        if std::time::Instant::now() > deadline {
            update_job(db, &job_id, &task_id, "timeout", None, "no result after 15 minutes");
            anyhow::bail!("Kling task {task_id} timed out");
        }
    };

    let bytes = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()?
        .get(&video_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, &bytes)?;
    update_job(db, &job_id, &task_id, "succeeded", Some(&out_path.to_string_lossy()), "");
    Ok(out_path.to_path_buf())
}

/// Checks the credentials without spending credits: queries a task id that cannot exist.
/// A 401/403 means bad credentials; anything else means Kling accepted the auth.
pub async fn test_credentials(workspace_dir: &Path) -> Result<String> {
    let auth = bearer(workspace_dir)?;
    let url = format!("{BASE_URL}/tasks?task_ids=orivon-credential-check");
    let resp = client()?.get(&url).bearer_auth(&auth).send().await?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        anyhow::bail!("{}", api_error(&v, status));
    }
    Ok(format!("Kling accepted the credentials (HTTP {})", status.as_u16()))
}

#[cfg(test)]
mod request_tests {
    use super::*;

    #[test]
    fn audio_field_is_left_out_when_the_model_rejects_it() {
        let cfg = KlingConfig { model: "kling-4.0".into(), ..Default::default() };
        assert_eq!(request_body(&cfg, "x", true)["settings"]["audio"], "off");
        assert!(request_body(&cfg, "x", false)["settings"].get("audio").is_none());
        assert!(rejects_silent("Kling HTTP 400 code 1201: audio mode 'off' is not supported by the current model"));
        assert!(!rejects_silent("Kling HTTP 429 code 1102: Account balance not enough"));
    }
}
