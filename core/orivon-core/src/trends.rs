//! Phase 4 — trend radar with a fixed editorial line.
//!
//! 1. **Signals** (`trend_signals`): what people are searching / reading / watching now.
//!    - Google Trends daily RSS per country (no key).
//!    - Wikipedia most-viewed articles of yesterday (no key).
//!    - YouTube most popular in Science & Technology (optional `youtube_api_key`).
//!    - Gemini with Google Search grounding: science/tech conversation of the week (only
//!      accepted when it really came from the grounded Gemini provider, never invented).
//! 2. **Editorial charter**: audience, pillars, tone and banned topics. Every proposal must fit it,
//!    so trends bend to the channel's line instead of the channel chasing every trend.
//! 3. **Proposals** (`topic_proposals`): the brain turns signals into episode ideas (title,
//!    pillar, angle, hook, why now); Orivon scores fit, timeliness, novelty vs. past episodes and
//!    pillar balance. The autonomous loop takes the best approved/auto-approved one, and falls
//!    back to evergreen topics when there is nothing good.
use crate::brain::{self, BrainRequest, TaskKind};
use crate::db::DbPool;
use crate::{security, vault, vector_store};
use anyhow::Result;
use chrono::{Duration as ChronoDuration, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorialCharter {
    pub channel_promise: String,
    pub audience: String,
    pub pillars: Vec<String>,
    pub tone: String,
    pub banned: Vec<String>,
}

impl Default for EditorialCharter {
    fn default() -> Self {
        Self {
            channel_promise: "La vida, pero animada: lo que a todos nos pasa contado con humor, y curiosidades reales que dan ganas de mandárselas a alguien.".into(),
            audience: "Costa Rica y toda Latinoamérica, de 13 a 50 años; español neutro con calidez tica, entendible en cualquier país".into(),
            pillars: vec![
                "Humor de la vida diaria".into(),
                "Familia, pareja y amigos".into(),
                "Trabajo, estudio y plata".into(),
                "Curiosidades que sorprenden".into(),
                "Trucos y errores cotidianos".into(),
                "Historias reales increíbles".into(),
            ],
            tone: "Cercano, pícaro y sin groserías; datos verificables y cero sensacionalismo falso".into(),
            banned: vec![
                "política partidista".into(),
                "tragedias y víctimas recientes".into(),
                "consejos médicos o financieros".into(),
                "teorías conspirativas".into(),
                "burlas a personas reales, marcas o grupos".into(),
            ],
        }
    }
}

impl EditorialCharter {
    pub fn as_text(&self) -> String {
        format!(
            "LÍNEA EDITORIAL DEL CANAL (obligatoria):\n- Promesa: {}\n- Audiencia: {}\n- Pilares: {}\n- Tono: {}\n- Prohibido: {}",
            self.channel_promise,
            self.audience,
            self.pillars.join(", "),
            self.tone,
            self.banned.join("; ")
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TrendsConfig {
    pub enabled: bool,
    /// ISO country codes for Google Trends / YouTube.
    pub regions: Vec<String>,
    /// Wikipedia language edition for most-viewed articles.
    pub wiki_lang: String,
    pub use_google_trends: bool,
    pub use_wikipedia: bool,
    pub use_youtube: bool,
    pub use_gemini_research: bool,
    pub refresh_hours: u32,
    /// The loop may use proposals with score >= this without owner approval (0 = never).
    pub auto_approve_min_score: f64,
    pub charter: EditorialCharter,
}

impl Default for TrendsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            regions: vec!["CR".into(), "MX".into(), "CO".into(), "AR".into(), "ES".into(), "US".into()],
            wiki_lang: "es".into(),
            use_google_trends: true,
            use_wikipedia: true,
            use_youtube: true,
            use_gemini_research: true,
            refresh_hours: 12,
            auto_approve_min_score: 70.0,
            charter: EditorialCharter::default(),
        }
    }
}

pub fn get_config(db: &DbPool) -> TrendsConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT trends_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn set_config(db: &DbPool, cfg: &TrendsConfig, actor: &str) -> Result<TrendsConfig> {
    let mut c = cfg.clone();
    c.regions = c
        .regions
        .iter()
        .map(|r| r.trim().to_uppercase())
        .filter(|r| r.len() == 2 && r.chars().all(|ch| ch.is_ascii_alphabetic()))
        .take(8)
        .collect();
    if c.regions.is_empty() {
        c.regions = TrendsConfig::default().regions;
    }
    if !(2..=3).contains(&c.wiki_lang.len()) || !c.wiki_lang.chars().all(|ch| ch.is_ascii_lowercase()) {
        c.wiki_lang = "es".into();
    }
    c.refresh_hours = c.refresh_hours.clamp(1, 168);
    c.auto_approve_min_score = c.auto_approve_min_score.clamp(0.0, 100.0);
    c.charter.pillars.retain(|p| !p.trim().is_empty());
    if c.charter.pillars.is_empty() {
        c.charter.pillars = EditorialCharter::default().pillars;
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET trends_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_trends_config", "trends", true, &format!("regions={:?}", c.regions))?;
    Ok(c)
}

/// Topics about what harms or cures the body. A local AI has no medical source, the platforms
/// punish the mistakes and people may believe them: they are only told when the owner chooses it.
pub fn is_health_claim(text: &str) -> bool {
    const SIGNS: [&str; 26] = [
        "colorante", "toxic", "veneno", "cancer", "hormon", "microbiota", "inflam", "cortisol", "detox", "suplement", "vacuna", "medicament", "pastilla", "ayuno", "diabet", "colesterol", "depresion", "ansiedad", "longevidad",
        "biohack", "adelgaz", "bajar de peso", "le hace a tu cuerpo", "le hacen a tu cuerpo", "enferma", " cura ",
    ];
    let t = crate::comedy::plain(text);
    SIGNS.iter().any(|s| t.contains(s))
}

/// Goes in every script.
const HONESTY: &str = "\nSALUD, CIENCIA Y PLATA: cuenta lo que se sabe, sin alarmas («hackea tu cerebro», «veneno», «te está matando»). Nunca digas que algo enferma, cura o cambia las hormonas o las emociones, ni des consejos médicos o de inversión. Lo que todavía se estudia, dilo así.\n";

/// Editorial charter text for agent prompts (empty when trends are disabled is NOT desired:
/// the charter defines the channel, so it is always returned).
pub fn charter_text(db: &DbPool) -> String {
    format!("{}{HONESTY}", get_config(db).charter.as_text())
}

// ---------------------------------------------------------------------------------------------
// Signals
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrendSignal {
    pub source: String,
    pub region: String,
    pub term: String,
    pub detail: String,
    /// Relative weight inside its source (approx. searches, views...).
    pub traffic: i64,
    pub url: String,
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent("Orivon/0.2 (desktop app; trend radar)")
        .build()?)
}

fn xml_unescape(s: &str) -> String {
    s.replace("<![CDATA[", "")
        .replace("]]>", "")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

fn tag<'a>(block: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let s = block.find(&open)? + open.len();
    let e = block[s..].find(&close)? + s;
    Some(&block[s..e])
}

/// Parses the Google Trends "trending now" RSS feed.
pub fn parse_google_trends_rss(xml: &str, region: &str) -> Vec<TrendSignal> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let term = xml_unescape(tag(item, "title")?);
            if term.is_empty() {
                return None;
            }
            let traffic = tag(item, "ht:approx_traffic")
                .map(|t| t.chars().filter(|c| c.is_ascii_digit()).collect::<String>())
                .and_then(|d| d.parse::<i64>().ok())
                .unwrap_or(0);
            let news: Vec<String> = item
                .split("<ht:news_item>")
                .skip(1)
                .filter_map(|n| tag(n, "ht:news_item_title").map(xml_unescape))
                .take(2)
                .collect();
            let url = item
                .split("<ht:news_item>")
                .nth(1)
                .and_then(|n| tag(n, "ht:news_item_url"))
                .map(xml_unescape)
                .unwrap_or_default();
            Some(TrendSignal {
                source: "google_trends".into(),
                region: region.into(),
                term,
                detail: news.join(" | "),
                traffic,
                url,
            })
        })
        .collect()
}

async fn fetch_google_trends(region: &str) -> Result<Vec<TrendSignal>> {
    let url = format!("https://trends.google.com/trending/rss?geo={region}");
    let body = http()?.get(&url).send().await?.error_for_status()?.text().await?;
    Ok(parse_google_trends_rss(&body, region))
}

/// Wikipedia pages that are navigation, not topics.
fn is_wiki_noise(title: &str) -> bool {
    let t = title.to_lowercase();
    t.contains(':')
        || t.starts_with("wikipedia")
        || t == "main_page"
        || t == "portada"
        || t == "-"
        || t.starts_with("especial")
        || t.starts_with("special")
}

pub fn parse_wikipedia_top(json: &serde_json::Value, lang: &str) -> Vec<TrendSignal> {
    json.pointer("/items/0/articles")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let raw = a.get("article")?.as_str()?;
                    if is_wiki_noise(raw) {
                        return None;
                    }
                    Some(TrendSignal {
                        source: "wikipedia".into(),
                        region: lang.into(),
                        term: raw.replace('_', " "),
                        detail: String::new(),
                        traffic: a.get("views").and_then(|v| v.as_i64()).unwrap_or(0),
                        url: format!("https://{lang}.wikipedia.org/wiki/{raw}"),
                    })
                })
                .take(40)
                .collect()
        })
        .unwrap_or_default()
}

async fn fetch_wikipedia(lang: &str) -> Result<Vec<TrendSignal>> {
    // Daily tops are published some hours after midnight UTC: try the most recent loaded day.
    let client = http()?;
    let mut last = anyhow::anyhow!("no Wikipedia data");
    for back in 1..=3 {
        let d = Utc::now() - ChronoDuration::days(back);
        let url = format!(
            "https://wikimedia.org/api/rest_v1/metrics/pageviews/top/{lang}.wikipedia/all-access/{}",
            d.format("%Y/%m/%d")
        );
        match client.get(&url).send().await {
            Ok(r) if r.status().is_success() => return Ok(parse_wikipedia_top(&r.json().await?, lang)),
            Ok(r) => last = anyhow::anyhow!("Wikipedia HTTP {}", r.status()),
            Err(e) => last = e.into(),
        }
    }
    Err(last)
}

async fn fetch_youtube(workspace_dir: &Path, region: &str) -> Result<Vec<TrendSignal>> {
    let key = vault::get_secret(workspace_dir, "youtube_api_key").ok_or_else(|| anyhow::anyhow!("no youtube_api_key"))?;
    let client = http()?;
    // Category 28 = Science & Technology; not every region exposes it, so fall back to all.
    let mut last_err = None;
    for cat in ["&videoCategoryId=28", ""] {
        let url = format!(
            "https://www.googleapis.com/youtube/v3/videos?part=snippet,statistics&chart=mostPopular&regionCode={region}&maxResults=25{cat}&key={key}"
        );
        match client.get(&url).send().await {
            Ok(r) if r.status().is_success() => {
                let v: serde_json::Value = r.json().await?;
                let items = v.get("items").and_then(|i| i.as_array()).cloned().unwrap_or_default();
                return Ok(items
                    .iter()
                    .filter_map(|it| {
                        let title = it.pointer("/snippet/title")?.as_str()?.to_string();
                        let id = it.get("id")?.as_str()?.to_string();
                        Some(TrendSignal {
                            source: "youtube".into(),
                            region: region.into(),
                            term: title,
                            detail: it.pointer("/snippet/channelTitle").and_then(|c| c.as_str()).unwrap_or("").into(),
                            traffic: it
                                .pointer("/statistics/viewCount")
                                .and_then(|c| c.as_str())
                                .and_then(|c| c.parse().ok())
                                .unwrap_or(0),
                            url: format!("https://www.youtube.com/watch?v={id}"),
                        })
                    })
                    .collect());
            }
            Ok(r) => last_err = Some(anyhow::anyhow!("YouTube HTTP {}", r.status())),
            Err(e) => last_err = Some(e.into()),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("YouTube request failed")))
}

/// Grounded research. Returns nothing unless the answer came from the Gemini API (which can
/// search); a model without search would only make trends up.
async fn fetch_gemini_research(db: &DbPool, workspace_dir: &Path, charter: &EditorialCharter) -> Result<Vec<TrendSignal>> {
    let res = brain::think(
        db,
        workspace_dir,
        BrainRequest {
            agent_id: "trend_hunter".into(),
            task: TaskKind::Research,
            system: "Eres un investigador de tendencias. Usa la búsqueda de Google. Solo hechos de los últimos 7 días.".into(),
            prompt: format!(
                "¿Qué temas de ciencia, tecnología, espacio, naturaleza o cuerpo humano están generando conversación esta semana \
                 en internet en español (noticias, YouTube, TikTok)? Pilares de interés: {}. \
                 Devuelve SOLO JSON: [{{\"term\":\"...\",\"detail\":\"por qué es tendencia, con el dato concreto\",\"url\":\"fuente\"}}] (máximo 12).",
                charter.pillars.join(", ")
            ),
            want_json: true,
            schema: None,
        },
    )
    .await;
    anyhow::ensure!(res.ok && res.provider == "gemini_api", "grounded Gemini not available ({})", res.provider);
    let arr = brain::extract_json(&res.content)
        .and_then(|v| v.as_array().cloned().or_else(|| v.get("trends").and_then(|t| t.as_array()).cloned()))
        .unwrap_or_default();
    Ok(arr
        .iter()
        .filter_map(|t| {
            Some(TrendSignal {
                source: "gemini_search".into(),
                region: "es".into(),
                term: t.get("term")?.as_str()?.trim().to_string(),
                detail: t.get("detail").and_then(|d| d.as_str()).unwrap_or("").into(),
                traffic: 0,
                url: t.get("url").and_then(|d| d.as_str()).unwrap_or("").into(),
            })
        })
        .filter(|s| !s.term.is_empty())
        .take(12)
        .collect())
}

fn store_signals(db: &DbPool, signals: &[TrendSignal]) -> Result<usize> {
    let conn = db.lock().unwrap();
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let now = Utc::now().to_rfc3339();
    let mut n = 0;
    for s in signals {
        n += conn.execute(
            "INSERT OR IGNORE INTO trend_signals (id, day, source, region, term, detail, traffic, url, fetched_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                uuid::Uuid::new_v4().to_string(),
                day,
                s.source,
                s.region,
                s.term.chars().take(200).collect::<String>(),
                s.detail.chars().take(400).collect::<String>(),
                s.traffic,
                s.url,
                now
            ],
        )?;
    }
    // Keep two weeks of history.
    let cutoff = (Utc::now() - ChronoDuration::days(14)).format("%Y-%m-%d").to_string();
    conn.execute("DELETE FROM trend_signals WHERE day < ?1", [cutoff])?;
    Ok(n)
}

pub fn recent_signals(db: &DbPool, hours: i64, limit: usize) -> Result<Vec<TrendSignal>> {
    let since = (Utc::now() - ChronoDuration::hours(hours)).to_rfc3339();
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT source, region, term, detail, traffic, url FROM trend_signals WHERE fetched_at >= ?1
         ORDER BY CASE source WHEN 'gemini_search' THEN 0 WHEN 'youtube' THEN 1 WHEN 'google_trends' THEN 2 ELSE 3 END, traffic DESC
         LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![since, limit as i64], |r| {
            Ok(TrendSignal {
                source: r.get(0)?,
                region: r.get(1)?,
                term: r.get(2)?,
                detail: r.get(3)?,
                traffic: r.get(4)?,
                url: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------------------------------------
// Proposals
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicProposal {
    pub id: String,
    pub title: String,
    pub pillar: String,
    pub angle: String,
    pub hook: String,
    pub why_now: String,
    pub signals: Vec<String>,
    pub fit: f64,
    pub timeliness: f64,
    pub novelty: f64,
    pub balance_penalty: f64,
    pub score: f64,
    pub risk: String,
    /// pending | approved | rejected | used | expired
    pub status: String,
    pub provider: String,
    pub created_at: String,
}

/// Final score: editorial fit 45%, timeliness 30%, novelty 25%, minus pillar over-use.
pub fn compute_score(fit: f64, timeliness: f64, novelty: f64, balance_penalty: f64, risk: &str) -> f64 {
    let base = 0.45 * fit.clamp(0.0, 100.0) + 0.30 * timeliness.clamp(0.0, 100.0) + 0.25 * novelty.clamp(0.0, 100.0);
    let risk_penalty = match risk {
        "high" => 40.0,
        "medium" => 10.0,
        _ => 0.0,
    };
    (base - balance_penalty - risk_penalty).clamp(0.0, 100.0)
}

/// Penalty for pillars that dominate the last 10 episodes (keeps the channel varied but on-line).
fn pillar_penalty(db: &DbPool, pillar: &str) -> f64 {
    let conn = db.lock().unwrap();
    let recent: Vec<String> = conn
        .prepare("SELECT pillar FROM projects ORDER BY created_at DESC LIMIT 10")
        .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
        .unwrap_or_default();
    let same = recent.iter().filter(|p| p.eq_ignore_ascii_case(pillar)).count() as f64;
    (same - 2.0).max(0.0) * 6.0
}

fn row_to_proposal(r: &rusqlite::Row) -> rusqlite::Result<TopicProposal> {
    let sig: String = r.get(6)?;
    Ok(TopicProposal {
        id: r.get(0)?,
        title: r.get(1)?,
        pillar: r.get(2)?,
        angle: r.get(3)?,
        hook: r.get(4)?,
        why_now: r.get(5)?,
        signals: serde_json::from_str(&sig).unwrap_or_default(),
        fit: r.get(7)?,
        timeliness: r.get(8)?,
        novelty: r.get(9)?,
        balance_penalty: r.get(10)?,
        score: r.get(11)?,
        risk: r.get(12)?,
        status: r.get(13)?,
        provider: r.get(14)?,
        created_at: r.get(15)?,
    })
}

const PROPOSAL_COLS: &str =
    "id, title, pillar, angle, hook, why_now, signals_json, fit, timeliness, novelty, balance_penalty, score, risk, status, provider, created_at";

pub fn list_proposals(db: &DbPool, include_closed: bool, limit: usize) -> Result<Vec<TopicProposal>> {
    expire_old(db)?;
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(&format!(
        "SELECT {PROPOSAL_COLS} FROM topic_proposals WHERE (?1 OR status IN ('pending','approved'))
         ORDER BY CASE status WHEN 'approved' THEN 0 WHEN 'pending' THEN 1 ELSE 2 END, score DESC, created_at DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![include_closed, limit as i64], row_to_proposal)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn expire_old(db: &DbPool) -> Result<()> {
    let cutoff = (Utc::now() - ChronoDuration::days(7)).to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE topic_proposals SET status = 'expired' WHERE status IN ('pending','approved') AND created_at < ?1",
        [cutoff],
    )?;
    Ok(())
}

pub fn set_proposal_status(db: &DbPool, id: &str, status: &str) -> Result<()> {
    anyhow::ensure!(["pending", "approved", "rejected", "used"].contains(&status), "invalid status");
    let conn = db.lock().unwrap();
    let n = conn.execute("UPDATE topic_proposals SET status = ?2 WHERE id = ?1", params![id, status])?;
    anyhow::ensure!(n > 0, "Proposal not found");
    Ok(())
}

/// Builds proposals from raw model output, applying the charter and Orivon's own scoring.
pub fn score_and_store(db: &DbPool, raw: &serde_json::Value, provider: &str, cfg: &TrendsConfig) -> Result<Vec<TopicProposal>> {
    let arr = raw
        .as_array()
        .cloned()
        .or_else(|| raw.get("proposals").and_then(|p| p.as_array()).cloned())
        .unwrap_or_default();
    let open: Vec<String> = list_proposals(db, false, 200)?.iter().map(|p| p.title.to_lowercase()).collect();
    let known_terms: Vec<String> = recent_signals(db, 72, 1000)?.iter().map(|s| s.term.to_lowercase()).collect();
    let now = Utc::now().to_rfc3339();
    let mut out = Vec::new();
    for item in arr.iter().take(12) {
        let s = |k: &str| item.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let n = |k: &str| item.get(k).and_then(|v| v.as_f64()).unwrap_or(50.0);
        let title = s("title");
        if title.is_empty() || open.contains(&title.to_lowercase()) {
            continue;
        }
        let mut pillar = s("pillar");
        if !cfg.charter.pillars.iter().any(|p| p.eq_ignore_ascii_case(&pillar)) {
            pillar = cfg.charter.pillars.first().cloned().unwrap_or_default();
        }
        let risk = match s("risk").as_str() {
            "high" | "alto" => "high",
            "medium" | "medio" => "medium",
            _ => "low",
        }
        .to_string();
        // Novelty vs. what the channel already made.
        let orig = vector_store::check_originality(db, &format!("{title} {}", s("angle")), 1.0)?;
        let novelty = ((1.0 - orig.max_similarity as f64) * 100.0).clamp(0.0, 100.0);
        let balance_penalty = pillar_penalty(db, &pillar);
        let signals: Vec<String> = item
            .get("signals")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).take(5).collect())
            .unwrap_or_default();
        // Honesty check: a proposal is only "timely" if it cites a signal Orivon actually saw.
        let grounded = signals.iter().any(|s| {
            let s = s.to_lowercase();
            s.len() >= 3 && known_terms.iter().any(|k| k.contains(&s) || s.contains(k.as_str()))
        });
        let fit = n("fit");
        let timeliness = if grounded { n("timeliness") } else { n("timeliness").min(30.0) };
        let score = compute_score(fit, timeliness, novelty, balance_penalty, &risk);
        let p = TopicProposal {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            pillar,
            angle: s("angle"),
            hook: s("hook"),
            why_now: s("why_now"),
            signals,
            fit,
            timeliness,
            novelty,
            balance_penalty,
            score,
            risk,
            status: "pending".into(),
            provider: provider.into(),
            created_at: now.clone(),
        };
        {
            let conn = db.lock().unwrap();
            conn.execute(
                &format!("INSERT INTO topic_proposals ({PROPOSAL_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"),
                params![
                    p.id, p.title, p.pillar, p.angle, p.hook, p.why_now, serde_json::to_string(&p.signals)?, p.fit,
                    p.timeliness, p.novelty, p.balance_penalty, p.score, p.risk, p.status, p.provider, p.created_at
                ],
            )?;
        }
        out.push(p);
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RefreshReport {
    pub signals_by_source: Vec<(String, usize)>,
    pub source_errors: Vec<String>,
    pub proposals_added: usize,
    pub provider: String,
    pub message: String,
}

/// Collects signals from every enabled source and asks the brain for on-brand proposals.
pub async fn refresh(db: &DbPool, workspace_dir: &Path) -> RefreshReport {
    let cfg = get_config(db);
    let mut rep = RefreshReport::default();
    let mut all = Vec::new();
    let mut add = |name: &str, res: Result<Vec<TrendSignal>>, rep: &mut RefreshReport| match res {
        Ok(v) => {
            rep.signals_by_source.push((name.to_string(), v.len()));
            all.extend(v);
        }
        Err(e) => rep.source_errors.push(format!("{name}: {e}")),
    };
    if cfg.use_google_trends {
        for r in &cfg.regions {
            add(&format!("google_trends:{r}"), fetch_google_trends(r).await, &mut rep);
        }
    }
    if cfg.use_wikipedia {
        add("wikipedia", fetch_wikipedia(&cfg.wiki_lang).await, &mut rep);
    }
    if cfg.use_youtube && vault::has_secret(workspace_dir, "youtube_api_key") {
        for r in cfg.regions.iter().take(3) {
            add(&format!("youtube:{r}"), fetch_youtube(workspace_dir, r).await, &mut rep);
        }
    }
    if cfg.use_gemini_research {
        add("gemini_search", fetch_gemini_research(db, workspace_dir, &cfg.charter).await, &mut rep);
    }
    let _ = store_signals(db, &all);
    {
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE company_state SET trends_last_refresh_at = ?1 WHERE id = 1", [Utc::now().to_rfc3339()]);
    }

    let signals = recent_signals(db, 48, 120).unwrap_or_default();
    if signals.is_empty() {
        rep.message = "No llegó ninguna señal de tendencia (¿sin internet?)".into();
        return rep;
    }
    let signal_text = signals
        .iter()
        .map(|s| {
            format!(
                "- [{}:{}] {}{}{}",
                s.source,
                s.region,
                s.term,
                if s.traffic > 0 { format!(" ({})", s.traffic) } else { String::new() },
                if s.detail.is_empty() { String::new() } else { format!(" — {}", s.detail.chars().take(140).collect::<String>()) }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let past: Vec<String> = crate::production::list_projects(db)
        .unwrap_or_default()
        .iter()
        .take(25)
        .map(|p| format!("- {}", p.title))
        .collect();
    let res = brain::think(
        db,
        workspace_dir,
        BrainRequest {
            agent_id: "trend_hunter".into(),
            task: TaskKind::Strategy,
            system: format!(
                "Eres el editor de tendencias del canal. Conviertes lo que la gente busca hoy en episodios de ciencia que \
                 respetan la línea editorial. Si una tendencia no encaja con la promesa del canal o no tiene un ángulo real y verificable, descártala. \
                 Nunca uses temas prohibidos.\n\n{}",
                cfg.charter.as_text()
            ),
            prompt: format!(
                "SEÑALES DE TENDENCIA (últimas 48 h):\n{signal_text}\n\nEPISODIOS YA HECHOS (no repetir):\n{}\n\n\
                 Propón de 4 a 8 episodios. Devuelve SOLO JSON: [{{\"title\":\"título atrapante en español\",\
                 \"pillar\":\"uno de los pilares\",\"angle\":\"la ciencia concreta que se explica\",\"hook\":\"primera frase, máx 14 palabras\",\
                 \"why_now\":\"qué tendencia lo hace oportuno\",\"signals\":[\"términos de señal usados\"],\
                 \"fit\":0-100,\"timeliness\":0-100,\"risk\":\"low|medium|high\"}}]",
                if past.is_empty() { "(ninguno)".into() } else { past.join("\n") }
            ),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !res.ok {
        rep.message = format!("El cerebro no respondió: {}", res.skipped.join(" | "));
        return rep;
    }
    rep.provider = format!("{}:{}", res.provider, res.model);
    match brain::extract_json(&res.content).map(|v| score_and_store(db, &v, &rep.provider, &cfg)) {
        Some(Ok(p)) => {
            rep.proposals_added = p.len();
            rep.message = format!("{} propuestas nuevas", p.len());
        }
        Some(Err(e)) => rep.message = e.to_string(),
        None => rep.message = "La respuesta no traía propuestas válidas".into(),
    }
    let _ = security::record_audit(db, "trend_hunter", "refresh_trends", "trends", true, &rep.message);
    rep
}

pub fn last_refresh_at(db: &DbPool) -> String {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT trends_last_refresh_at FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_default()
}

/// Refreshes when the configured interval passed. Called by the autonomous loop.
pub async fn maybe_refresh(db: &DbPool, workspace_dir: &Path) -> Option<RefreshReport> {
    let cfg = get_config(db);
    if !cfg.enabled {
        return None;
    }
    let due = chrono::DateTime::parse_from_rfc3339(&last_refresh_at(db))
        .map(|t| Utc::now() - t.with_timezone(&Utc) > ChronoDuration::hours(cfg.refresh_hours as i64))
        .unwrap_or(true);
    if !due {
        return None;
    }
    Some(refresh(db, workspace_dir).await)
}

/// Best topic for the next episode: an owner-approved proposal first, otherwise the best
/// pending one above the auto-approve threshold (never high risk). Marks it as used.
pub fn take_next_topic(db: &DbPool) -> Result<Option<TopicProposal>> {
    let cfg = get_config(db);
    if !cfg.enabled {
        return Ok(None);
    }
    let props = list_proposals(db, false, 100)?;
    let pick = props
        .iter()
        .filter(|p| p.status == "approved")
        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
        .or_else(|| {
            (cfg.auto_approve_min_score > 0.0)
                .then(|| {
                    props
                        .iter()
                        .filter(|p| p.status == "pending" && p.risk != "high" && p.score >= cfg.auto_approve_min_score)
                        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
                })
                .flatten()
        })
        .cloned();
    if let Some(p) = &pick {
        set_proposal_status(db, &p.id, "used")?;
    }
    Ok(pick)
}

/// Test helper: store signals as if fetched now.
#[doc(hidden)]
pub fn store_signals_for_test(db: &DbPool, signals: &[TrendSignal]) {
    let _ = store_signals(db, signals);
}

// ---------------------------------------------------------------------------------------------
// One viral niche chosen by the AI
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct NicheOption {
    pub name: String,
    pub promise: String,
    pub audience: String,
    pub pillars: Vec<String>,
    pub tone: String,
    pub why_viral: String,
    pub score: f64,
    pub sample_titles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NicheReport {
    pub options: Vec<NicheOption>,
    pub recommended: usize,
    pub provider: String,
}

/// Asks the brain (strategy route: Claude/Gemini when enabled, else local) for three single-niche
/// channel concepts grounded in the live trend signals and the owner's reference style.
pub async fn suggest_niche(db: &DbPool, ws: &Path) -> Result<NicheReport> {
    let signals = recent_signals(db, 72, 40).unwrap_or_default();
    let listing: String = signals.iter().map(|s| format!("- {} ({}, {})\n", s.term, s.source, s.region)).collect();
    let style = crate::visuals::get_config(db).style_notes;
    let resp = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "strategy_director".into(),
            task: crate::brain::TaskKind::Strategy,
            system: format!(
                "Eres el director de estrategia de un canal NUEVO de videos cortos verticales en español (TikTok, Reels, Shorts). \
                 El canal debe enfocarse en UN SOLO nicho para crecer rápido. Cada video es ilustrado y cambia de técnica, protagonista y mundo; \
                 lo constante es el ritmo, la voz y la estructura (estilo: {style}). \
                 Propón 3 NICHOS DE CANAL distintos con alto potencial viral y sostenible en 2026, que encajen con ese formato y no se parezcan entre sí. \
                 Un nicho es el TEMA GENERAL de todo el canal, del que saldrán cientos de videos (por ejemplo: \
                 \"IA y herramientas tecnológicas explicadas fácil\", \"Humor de pareja y vida cotidiana\", \"Historias reales que parecen película\"). \
                 NO propongas títulos de episodios sueltos como nicho, ni nichos de salud, suplementos, longevidad, inversiones o política: las plataformas limitan sus ganancias. \
                 Responde SOLO JSON: {{\"options\":[{{\"name\":\"...\",\"promise\":\"una frase\",\"audience\":\"...\",\
                 \"pillars\":[\"4 a 6 subtemas\"],\"tone\":\"...\",\"why_viral\":\"por qué funciona hoy\",\"score\":0-100,\
                 \"sample_titles\":[\"3 títulos de ejemplo\"]}}],\"recommended\":0}}{}",
                crate::skills::context_for(db, crate::brain::TaskKind::Strategy)
            ),
            prompt: format!("Señales de tendencia observadas (últimas 72 h):\n{listing}\nElige y justifica."),
            want_json: true,
            schema: None,
        },
    )
    .await;
    anyhow::ensure!(resp.ok, "la IA no respondió: {}", resp.skipped.join(" | "));
    let j = crate::brain::extract_json(&resp.content).unwrap_or_default();
    let mut options: Vec<NicheOption> = j["options"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| serde_json::from_value::<NicheOption>(v).ok())
        .filter(|o| !o.name.trim().is_empty())
        .collect();
    if options.is_empty() {
        // broken JSON from a small local model: rescue each well-formed option object
        for v in crate::brain::extract_objects(&resp.content) {
            if v.get("name").is_some() && v.get("promise").is_some() {
                if let Ok(o) = serde_json::from_value::<NicheOption>(v) {
                    if !o.name.trim().is_empty() && !options.iter().any(|x: &NicheOption| x.name == o.name) {
                        options.push(o);
                    }
                }
            }
        }
    }
    // what the instructions left out, unless it is all there is
    if options.iter().any(|o| !is_health_claim(&o.name)) {
        options.retain(|o| !is_health_claim(&o.name));
    }
    options.truncate(3);
    // small models like to decorate with **bold**
    let plain = |s: &mut String| *s = s.replace("**", "").replace('*', "").trim().to_string();
    for o in options.iter_mut() {
        plain(&mut o.name);
        plain(&mut o.promise);
        plain(&mut o.tone);
        o.pillars.iter_mut().for_each(plain);
        o.sample_titles.iter_mut().for_each(plain);
    }
    anyhow::ensure!(!options.is_empty(), "la IA no propuso nichos válidos");
    let best = options.iter().enumerate().max_by(|a, b| a.1.score.partial_cmp(&b.1.score).unwrap_or(std::cmp::Ordering::Equal)).map(|(i, _)| i).unwrap_or(0);
    let recommended = j["recommended"].as_u64().map(|r| r as usize).filter(|r| *r < options.len()).unwrap_or(best);
    Ok(NicheReport { options, recommended, provider: format!("{}:{}", resp.provider, resp.model) })
}

/// Makes the chosen niche the channel's editorial line (everything downstream follows it).
pub fn apply_niche(db: &DbPool, opt: &NicheOption, actor: &str) -> Result<TrendsConfig> {
    let mut cfg = get_config(db);
    cfg.charter.channel_promise = format!("{} — {}", opt.name.trim(), opt.promise.trim());
    if !opt.audience.trim().is_empty() {
        cfg.charter.audience = opt.audience.trim().into();
    }
    let pillars: Vec<String> = opt.pillars.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).take(8).collect();
    if !pillars.is_empty() {
        cfg.charter.pillars = pillars;
    }
    if !opt.tone.trim().is_empty() {
        cfg.charter.tone = opt.tone.trim().into();
    }
    let saved = set_config(db, &cfg, actor)?;
    crate::security::record_audit(db, actor, "set_channel_niche", "trends", true, &opt.name)?;
    Ok(saved)
}

#[cfg(test)]
mod honesty_tests {
    use super::is_health_claim;

    #[test]
    fn scares_about_the_body_are_told_apart() {
        assert!(is_health_claim("Lo que los colorantes de tu comida le hacen a tu cuerpo"));
        assert!(is_health_claim("Biohacking y Longevidad para la Generación Z"));
        assert!(!is_health_claim("Por qué la noche es oscura y no blanca"));
        assert!(!is_health_claim("El secreto de la mente colectiva de las hormigas"));
        assert!(!is_health_claim("Por qué se te olvida lo que acabas de leer"));
    }
}
