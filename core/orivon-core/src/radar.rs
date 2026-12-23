//! Radar of viral videos: which videos of other channels went far beyond what those channels
//! usually get, and what formula they share. Orivon learns the formula — the kind of situation, how
//! it opens, why it is shared — and never their jokes, images or texts.
//!
//! Source: the public feed every YouTube channel has (latest 15 videos with their views). No key.

use crate::brain::TaskKind;
use crate::db::DbPool;
use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Channel {
    pub id: String,
    pub name: String,
    /// humor | info | novela
    pub kind: String,
}

const DEFAULTS: [(&str, &str, &str); 14] = [
    ("UCoGDh1Xa3kUCpok24JN5DKA", "enchufetv", "humor"),
    ("UCh78F0yEEeFWKoo4aNvCqgg", "enchufeplus", "humor"),
    ("UCrueQugJZKCPQUpnAb1LxIg", "CasiCreativo", "humor"),
    ("UCUAL--p3qAa27luR0IYbjZA", "Pencilmation", "humor"),
    ("UCo8bcnLyZH8tBIH9V1mLgqQ", "TheOdd1sOut", "humor"),
    ("UCUjrDJokSX8JavRwy5iUOkA", "Franco Escamilla", "humor"),
    ("UCbdSYaPD-lr1kW27UJuk8Pw", "QuantumFracture", "info"),
    ("UC52hytXteCKmuOzMViTK8_w", "CdeCiencia", "info"),
    ("UCaVPhFg-Ax873wvhbNitsrQ", "El Robot de Platón", "info"),
    ("UCZcvCpFcLxOKGbMocVgLjEA", "En Pocas Palabras – Kurzgesagt", "info"),
    ("UCdwdFOhBP9CoAOlHDTmTxaw", "Un Mundo Inmenso", "info"),
    ("UCX16cLWl6dCjlZMgUBxgGkA", "CuriosaMente", "info"),
    ("UCYDli2cqXJahEj0hQMmmrGQ", "Las Estrellas", "novela"),
    ("UChWnoLaxm7JDzbCTm7aidbw", "tlnovelas", "novela"),
];

pub fn channels(db: &DbPool) -> Vec<Channel> {
    let raw: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT radar_channels_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_default()
    };
    serde_json::from_str::<Vec<Channel>>(&raw)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULTS.iter().map(|(i, n, k)| Channel { id: i.to_string(), name: n.to_string(), kind: k.to_string() }).collect())
}

fn save_channels(db: &DbPool, v: &[Channel]) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute("UPDATE company_state SET radar_channels_json = ?1 WHERE id = 1", [serde_json::to_string(v)?])?;
    Ok(())
}

fn valid_id(s: &str) -> bool {
    s.len() == 24 && s.starts_with("UC") && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).user_agent("Mozilla/5.0 (Orivon)").build()?)
}

/// Adds a channel the owner wants studied: its id, its address or its @name.
pub async fn add_channel(db: &DbPool, text: &str, kind: &str) -> Result<Channel> {
    let t = text.trim();
    let kind = if ["humor", "info", "novela"].contains(&kind) { kind } else { "humor" };
    let direct = t.rsplit('/').next().unwrap_or("").to_string();
    let id = if valid_id(&direct) {
        direct
    } else {
        let handle: String = t.rsplit('@').next().unwrap_or("").chars().take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-')).collect();
        anyhow::ensure!(!handle.is_empty(), "Escribe el @nombre o la dirección del canal de YouTube");
        // the public page of the channel says its id
        let page = http()?.get(format!("https://www.youtube.com/@{handle}")).send().await?.error_for_status().map_err(|_| anyhow::anyhow!("No encontré el canal @{handle}"))?.text().await?;
        let mark = "https://www.youtube.com/channel/";
        page.match_indices(mark).map(|(i, _)| page[i + mark.len()..].chars().take(24).collect::<String>()).find(|x| valid_id(x)).ok_or_else(|| anyhow::anyhow!("No encontré el canal @{handle}"))?
    };
    let (name, videos) = feed(&http()?, &id).await?;
    anyhow::ensure!(!videos.is_empty(), "Ese canal no tiene videos públicos");
    let c = Channel { id, name, kind: kind.into() };
    let mut v = channels(db);
    v.retain(|x| x.id != c.id);
    v.push(c.clone());
    v.truncate(60);
    save_channels(db, &v)?;
    Ok(c)
}

pub fn remove_channel(db: &DbPool, id: &str) -> Result<()> {
    let mut v = channels(db);
    v.retain(|c| c.id != id);
    save_channels(db, &v)
}

#[derive(Debug, Clone, Default)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub views: f64,
    pub age_days: f64,
}

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let j = s[i..].find(b)? + i;
    Some(&s[i..j])
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">")
}

/// (channel name, videos) of a public feed.
pub fn parse_feed(xml: &str) -> (String, Vec<Video>) {
    let mut parts = xml.split("<entry>");
    let name = parts.next().and_then(|h| between(h, "<title>", "</title>")).map(unescape).unwrap_or_default();
    let now = Utc::now();
    let videos = parts
        .filter_map(|e| {
            let published = DateTime::parse_from_rfc3339(between(e, "<published>", "</published>")?).ok()?;
            Some(Video {
                id: between(e, "<yt:videoId>", "</yt:videoId>")?.to_string(),
                title: unescape(between(e, "<title>", "</title>")?),
                views: between(e, "views=\"", "\"")?.parse().ok()?,
                age_days: (now - published.with_timezone(&Utc)).num_hours() as f64 / 24.0,
            })
        })
        .collect();
    (name, videos)
}

async fn feed(c: &reqwest::Client, id: &str) -> Result<(String, Vec<Video>)> {
    let t = c.get(format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}")).send().await?.error_for_status()?.text().await?;
    Ok(parse_feed(&t))
}

/// Videos far above what their channel usually gets: (video, how many times the usual).
pub fn outliers(videos: &[Video]) -> Vec<(Video, f64)> {
    // the first two days a video is still growing: it is compared with its peers of any age
    let mut v: Vec<f64> = videos.iter().filter(|v| v.age_days > 2.0).map(|v| v.views).collect();
    if v.len() < 5 {
        return vec![];
    }
    v.sort_by(f64::total_cmp);
    let usual = v[v.len() / 2].max(1.0);
    let mut out: Vec<(Video, f64)> = videos.iter().map(|x| (x.clone(), x.views / usual)).filter(|(x, k)| *k >= 1.8 && x.views > 1500.0).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pattern {
    pub kind: String,
    pub formula: String,
    pub why: String,
    pub example: String,
    pub times: f64,
    pub created_at: String,
}

pub fn patterns(db: &DbPool, n: usize) -> Vec<Pattern> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT kind, formula, why, example, times, created_at FROM viral_patterns ORDER BY created_at DESC, times DESC LIMIT ?1")
        .and_then(|mut s| {
            s.query_map([n as i64], |r| Ok(Pattern { kind: r.get(0)?, formula: r.get(1)?, why: r.get(2)?, example: r.get(3)?, times: r.get(4)?, created_at: r.get(5)? }))
                .map(|i| i.flatten().collect())
        })
        .unwrap_or_default()
}

/// The formulas that are working now, for a writer's prompt.
pub fn patterns_for(db: &DbPool, kind: &str) -> String {
    let v: Vec<Pattern> = patterns(db, 60).into_iter().filter(|p| p.kind == kind).take(4).collect();
    if v.is_empty() {
        return String::new();
    }
    format!("\nFÓRMULAS QUE HOY SE HACEN VIRALES (usa la fórmula, inventa todo lo demás):\n{}\n", v.iter().map(|p| format!("- {} Funciona porque {}", p.formula, p.why)).collect::<Vec<_>>().join("\n"))
}

pub fn last_scan(db: &DbPool) -> Option<DateTime<Utc>> {
    let conn = db.lock().unwrap();
    let s: String = conn.query_row("SELECT COALESCE(MAX(created_at), '') FROM viral_patterns", [], |r| r.get(0)).ok()?;
    DateTime::parse_from_rfc3339(&s).ok().map(|d| d.with_timezone(&Utc))
}

/// Looks at every channel and learns the formulas of what went viral. Returns what it learned.
pub async fn scan(db: &DbPool, ws: &Path) -> Result<Vec<String>> {
    crate::operation::stage("Investigación", "Buscando qué videos se están haciendo virales");
    let c = http()?;
    let list = channels(db);
    let mut found: Vec<(String, String, Video, f64)> = Vec::new();
    for group in list.chunks(6) {
        let mut set = tokio::task::JoinSet::new();
        for ch in group.iter().cloned() {
            let c = c.clone();
            set.spawn(async move { (ch.clone(), feed(&c, &ch.id).await) });
        }
        while let Some(r) = set.join_next().await {
            if let Ok((ch, Ok((_, videos)))) = r {
                found.extend(outliers(&videos).into_iter().take(4).map(|(v, k)| (ch.kind.clone(), ch.name.clone(), v, k)));
            }
        }
        crate::operation::checkpoint()?;
    }
    anyhow::ensure!(!found.is_empty(), "sin conexión o sin videos por encima de lo normal");
    let mut learned = Vec::new();
    for kind in ["humor", "info", "novela"] {
        let mut v: Vec<&(String, String, Video, f64)> = found.iter().filter(|f| f.0 == kind).collect();
        v.sort_by(|a, b| b.3.total_cmp(&a.3));
        v.truncate(14);
        if v.len() < 2 {
            continue;
        }
        crate::operation::stage("Investigación", &format!("Analizando por qué funcionaron {} videos de {kind}", v.len()));
        let listing: String = v.iter().enumerate().map(|(i, (_, ch, x, k))| format!("{}. «{}» — {ch}: {:.0} mil vistas, {k:.1} veces lo normal de ese canal\n", i + 1, x.title, x.views / 1000.0)).collect();
        let r = crate::comedy::ask(
            db,
            ws,
            "trend_researcher",
            TaskKind::Strategy,
            "Eres analista de videos virales. Recibes videos que superaron por mucho lo normal de su propio canal. Descubre la FÓRMULA que comparten varios de ellos: qué situación, cómo abre, qué emoción provoca y por qué la gente lo comparte. \
             Escribe cada fórmula como una instrucción que sirva para inventar videos nuevos de animación, sin copiar títulos, personajes ni ideas concretas. Nada de consejos generales («sé original», «buen audio»). Responde SOLO JSON."
                .into(),
            format!("Tipo de contenido: {kind}\n{listing}\nDame de 2 a 4 fórmulas, de la más fuerte a la más débil. \"ejemplo\" es el número del video que mejor la muestra."),
            json!({ "type": "object", "required": ["formulas"], "properties": { "formulas": { "type": "array", "minItems": 2, "maxItems": 4, "items": { "type": "object", "required": ["formula", "por_que", "ejemplo"], "properties": {
                "formula": { "type": "string", "minLength": 30, "maxLength": 240 }, "por_que": { "type": "string", "maxLength": 160 }, "ejemplo": { "type": "integer" } } } } } }),
        )
        .await;
        let Some((j, _)) = r else { continue };
        let conn = db.lock().unwrap();
        for f in j["formulas"].as_array().cloned().unwrap_or_default() {
            let formula = crate::comedy::tidy_line(f["formula"].as_str().unwrap_or(""));
            if formula.chars().count() < 30 {
                continue;
            }
            let ex = v.get((f["ejemplo"].as_u64().unwrap_or(1) as usize).saturating_sub(1)).or(v.first());
            conn.execute(
                "INSERT INTO viral_patterns (id, kind, formula, why, example, times, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    kind,
                    formula,
                    crate::comedy::tidy_line(f["por_que"].as_str().unwrap_or("")).trim_end_matches('.').to_string() + ".",
                    ex.map(|e| format!("{} · {}", e.2.title, e.1)).unwrap_or_default(),
                    ex.map(|e| e.3).unwrap_or(0.0),
                    Utc::now().to_rfc3339()
                ],
            )?;
            learned.push(formula);
        }
        conn.execute("DELETE FROM viral_patterns WHERE id NOT IN (SELECT id FROM viral_patterns ORDER BY created_at DESC LIMIT 90)", [])?;
    }
    anyhow::ensure!(!learned.is_empty(), "la IA no pudo analizar los videos");
    Ok(learned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(i: usize, views: u64) -> String {
        format!("<entry><yt:videoId>v{i}</yt:videoId><title>Video &amp; {i}</title><published>2026-01-0{}T10:00:00+00:00</published><media:statistics views=\"{views}\"/></entry>", i % 8 + 1)
    }

    #[test]
    fn a_feed_is_read_and_the_exceptional_videos_stand_out() {
        let xml = format!("<feed><title>Canal</title>{}</feed>", [1000, 1200, 900, 1100, 50_000, 1000, 950].iter().enumerate().map(|(i, v)| entry(i, *v)).collect::<String>());
        let (name, v) = parse_feed(&xml);
        assert_eq!((name.as_str(), v.len()), ("Canal", 7));
        assert_eq!(v[0].title, "Video & 0");
        let o = outliers(&v);
        assert_eq!(o.len(), 1);
        assert!(o[0].0.id == "v4" && o[0].1 > 40.0);
    }

    #[test]
    fn ids_are_checked() {
        assert!(DEFAULTS.iter().all(|c| valid_id(c.0)));
        assert!(!valid_id("UC123") && !valid_id("https://www.youtube.com/"));
    }
}
