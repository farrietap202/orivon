//! The media brand Orivon publishes under. Orivon is the company/app; the channel has its own name,
//! which the owner can change in Publicación without a new version. See docs/BRAND.md.

use crate::db::DbPool;
use std::sync::RwLock;

pub const DEFAULT_NAME: &str = "Tuanimados";
pub const DEFAULT_HANDLE: &str = "tuanimados";
pub const TAGLINE_ES: &str = "La vida, pero animada";
/// Names the channel had before: a database that still uses one is moved to the current one.
pub const OLD_NAMES: [&str; 2] = ["Vórtica", "PrismaOculto"];
/// Main colours of the mark: mango, coral, turquoise, on deep blue ink.
pub const COLORS: [&str; 4] = ["#FFB400", "#FF5A5F", "#12C2B9", "#171A3D"];

static CURRENT: RwLock<Option<(String, String)>> = RwLock::new(None);

pub fn name() -> String {
    CURRENT.read().unwrap().as_ref().map(|c| c.0.clone()).unwrap_or_else(|| DEFAULT_NAME.into())
}

pub fn handle() -> String {
    CURRENT.read().unwrap().as_ref().map(|c| c.1.clone()).unwrap_or_else(|| DEFAULT_HANDLE.into())
}

/// Reads the name chosen by the owner (at start).
pub fn load(db: &DbPool) {
    let conn = db.lock().unwrap();
    let raw: String = conn.query_row("SELECT brand_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_default();
    let j: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let s = |k: &str, d: &str| j[k].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(d).to_string();
    *CURRENT.write().unwrap() = Some((s("name", DEFAULT_NAME), s("handle", DEFAULT_HANDLE)));
}

/// Changes the channel's name. The handle keeps only what the networks accept.
pub fn set(db: &DbPool, name: &str, handle: &str) -> anyhow::Result<(String, String)> {
    let name: String = name.trim().chars().take(40).collect();
    anyhow::ensure!(name.chars().filter(|c| c.is_alphanumeric()).count() >= 2, "Escribe un nombre para el canal");
    let clean = |s: &str| s.trim().trim_start_matches('@').to_lowercase().chars().filter_map(|c| match c {
        'á' => Some('a'), 'é' => Some('e'), 'í' => Some('i'), 'ó' => Some('o'), 'ú' | 'ü' => Some('u'), 'ñ' => Some('n'),
        c if c.is_ascii_alphanumeric() || c == '.' || c == '_' => Some(c),
        _ => None,
    }).take(24).collect::<String>();
    let handle = { let h = clean(handle); if h.len() < 2 { clean(&name) } else { h } };
    {
        let conn = db.lock().unwrap();
        conn.execute("UPDATE company_state SET brand_json = ?1 WHERE id = 1", [serde_json::json!({ "name": name, "handle": handle }).to_string()])?;
    }
    *CURRENT.write().unwrap() = Some((name.clone(), handle.clone()));
    crate::security::record_audit(db, "owner", "set_brand", "brand", true, &format!("{name} @{handle}"))?;
    Ok((name, handle))
}
