use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelStatus {
    pub cloudflared_available: bool,
    pub cloudflared_path: Option<String>,
    pub remote_endpoint_url: Option<String>,
    pub config_path: Option<String>,
}

fn find_cloudflared(workspace_dir: &Path) -> Option<String> {
    let exe = if cfg!(target_os = "windows") { "cloudflared.exe" } else { "cloudflared" };
    let local = workspace_dir.join("bin").join(exe);
    if local.exists() {
        return Some(local.to_string_lossy().to_string());
    }
    if let Ok(pv) = std::env::var("PATH") {
        let sep = if cfg!(target_os = "windows") { ';' } else { ':' };
        for d in pv.split(sep) {
            let cand = Path::new(d).join(exe);
            if cand.exists() {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }
    None
}

pub fn get_tunnel_status(db: &DbPool, workspace_dir: &Path) -> TunnelStatus {
    let cf = find_cloudflared(workspace_dir);
    let remote_url: Option<String> = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT remote_endpoint_url FROM company_state WHERE id = 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty())
    };
    let cfg_file = workspace_dir.join("cloudflared_config.yml");
    TunnelStatus {
        cloudflared_available: cf.is_some(),
        cloudflared_path: cf,
        remote_endpoint_url: remote_url,
        config_path: cfg_file.exists().then(|| cfg_file.to_string_lossy().to_string()),
    }
}

pub fn set_remote_endpoint(db: &DbPool, remote_url: &str, actor: &str) -> Result<()> {
    let clean = remote_url.trim().trim_end_matches('/').to_string();
    if !clean.is_empty() {
        anyhow::ensure!(
            clean.starts_with("https://"),
            "Remote endpoint must use encrypted HTTPS (e.g. Cloudflare Tunnel URL)"
        );
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET remote_endpoint_url = ?1, updated_at = ?2 WHERE id = 1",
            rusqlite::params![clean, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_remote_tunnel", &clean, true, "Updated remote HTTPS endpoint")?;
    Ok(())
}

pub fn generate_cloudflared_config(workspace_dir: &Path, hostname: &str) -> Result<String> {
    let clean_host = hostname.trim();
    anyhow::ensure!(
        !clean_host.is_empty() && !clean_host.contains(' '),
        "Invalid tunnel hostname"
    );
    std::fs::create_dir_all(workspace_dir)?;
    let cfg_path = workspace_dir.join("cloudflared_config.yml");
    let yaml = format!(
        "# Orivon Zero-Open-Port Cloudflare Tunnel Configuration\ntunnel: orivon-ceo-remote\ningress:\n  - hostname: {clean_host}\n    service: http://127.0.0.1:47821\n  - service: http_status:404\n"
    );
    std::fs::write(&cfg_path, yaml)?;
    Ok(cfg_path.to_string_lossy().to_string())
}
