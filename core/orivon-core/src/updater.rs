use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

pub const APP_VERSION: &str = "0.1.4";
pub const DEFAULT_UPDATE_REPO: &str = "farrietap202/orivon";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfig {
    pub repo: String,
    pub has_token: bool,
    pub current_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub repo: String,
    pub platform: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub release_notes: String,
    pub checked_at: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateDownloadResult {
    pub file_path: String,
    pub bytes_written: usize,
    pub sha256: String,
    pub launched: bool,
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let clean = s.trim().trim_start_matches('v');
        let core = clean.split('-').next().unwrap_or(clean);
        let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
}

pub fn get_update_config(db: &DbPool) -> Result<UpdateConfig> {
    let conn = db.lock().unwrap();
    let (repo, token): (String, String) = conn
        .query_row(
            "SELECT update_repo, update_token FROM company_state WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|_| (DEFAULT_UPDATE_REPO.into(), String::new()));
    Ok(UpdateConfig {
        repo,
        has_token: !token.trim().is_empty(),
        current_version: APP_VERSION.into(),
    })
}

pub fn set_update_config(db: &DbPool, repo: &str, token: Option<&str>, actor: &str) -> Result<UpdateConfig> {
    let clean_repo = repo.trim().trim_matches('/').to_string();
    anyhow::ensure!(
        clean_repo.contains('/') && !clean_repo.contains(' '),
        "Repository must be in 'owner/repo' format"
    );
    {
        let conn = db.lock().unwrap();
        if let Some(tok) = token {
            conn.execute(
                "UPDATE company_state SET update_repo = ?1, update_token = ?2, updated_at = ?3 WHERE id = 1",
                params![clean_repo, tok.trim(), Utc::now().to_rfc3339()],
            )?;
        } else {
            conn.execute(
                "UPDATE company_state SET update_repo = ?1, updated_at = ?2 WHERE id = 1",
                params![clean_repo, Utc::now().to_rfc3339()],
            )?;
        }
    }
    security::record_audit(db, actor, "set_update_config", &clean_repo, true, "Updated GitHub release source")?;
    get_update_config(db)
}

pub async fn check_for_updates(db: &DbPool, platform: &str) -> UpdateCheckResult {
    let (repo, token): (String, String) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT update_repo, update_token FROM company_state WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|_| (DEFAULT_UPDATE_REPO.into(), String::new()))
    };

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let client = reqwest::Client::builder()
        .user_agent("Orivon-Updater/0.1.0")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut req = client.get(&url).header("Accept", "application/vnd.github+json");
    if !token.trim().is_empty() {
        req = req.bearer_auth(token.trim());
    }

    let checked_at = Utc::now().to_rfc3339();
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return UpdateCheckResult {
                current_version: APP_VERSION.into(),
                latest_version: APP_VERSION.into(),
                update_available: false,
                repo,
                platform: platform.into(),
                asset_name: None,
                download_url: None,
                release_notes: String::new(),
                checked_at,
                error: Some(format!("Network / GitHub unreachable: {e}")),
            };
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        let err_msg = format!("GitHub Releases returned HTTP {code} for {repo}");
        return UpdateCheckResult {
            current_version: APP_VERSION.into(),
            latest_version: APP_VERSION.into(),
            update_available: false,
            repo,
            platform: platform.into(),
            asset_name: None,
            download_url: None,
            release_notes: String::new(),
            checked_at,
            error: Some(err_msg),
        };
    }

    let body: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return UpdateCheckResult {
                current_version: APP_VERSION.into(),
                latest_version: APP_VERSION.into(),
                update_available: false,
                repo,
                platform: platform.into(),
                asset_name: None,
                download_url: None,
                release_notes: String::new(),
                checked_at,
                error: Some(format!("Invalid release JSON: {e}")),
            };
        }
    };

    let tag = body.get("tag_name").and_then(|v| v.as_str()).unwrap_or(APP_VERSION);
    let latest_clean = tag.trim_start_matches('v').to_string();
    let notes = body.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let ext = match platform.to_lowercase().as_str() {
        "android" => ".apk",
        "macos" => ".dmg",
        _ => ".exe",
    };

    let mut matched_name = None;
    let mut matched_url = None;
    if let Some(assets) = body.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.to_lowercase().ends_with(ext) {
                matched_name = Some(name.to_string());
                matched_url = a.get("browser_download_url").and_then(|v| v.as_str()).map(String::from);
                break;
            }
        }
    }

    UpdateCheckResult {
        current_version: APP_VERSION.into(),
        latest_version: latest_clean.clone(),
        update_available: is_newer_version(APP_VERSION, &latest_clean),
        repo,
        platform: platform.into(),
        asset_name: matched_name,
        download_url: matched_url,
        release_notes: notes,
        checked_at,
        error: None,
    }
}

pub async fn download_and_install_update(
    db: &DbPool,
    workspace_dir: &Path,
    download_url: &str,
    asset_name: &str,
    launch: bool,
) -> Result<UpdateDownloadResult> {
    anyhow::ensure!(
        download_url.starts_with("https://"),
        "Only HTTPS release URLs are permitted"
    );
    let safe_name: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    anyhow::ensure!(!safe_name.is_empty(), "Invalid asset filename");

    let token: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT update_token FROM company_state WHERE id = 1", [], |r| r.get(0))
            .unwrap_or_default()
    };

    let client = reqwest::Client::builder()
        .user_agent("Orivon-Updater/0.1.0")
        .timeout(std::time::Duration::from_secs(180))
        .build()?;
    let mut req = client.get(download_url);
    if !token.trim().is_empty() {
        req = req.bearer_auth(token.trim());
    }
    let bytes = req.send().await?.error_for_status()?.bytes().await?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());

    let updates_dir = workspace_dir.join("updates");
    std::fs::create_dir_all(&updates_dir)?;
    let out_path = updates_dir.join(&safe_name);
    std::fs::write(&out_path, &bytes)?;

    let mut launched = false;
    if launch && cfg!(target_os = "windows") && safe_name.to_lowercase().ends_with(".exe") {
        Command::new(&out_path).spawn()?;
        launched = true;
    }

    security::record_audit(
        db,
        "owner",
        "download_update",
        &safe_name,
        true,
        &format!("SHA256={sha256} launched={launched}"),
    )?;

    Ok(UpdateDownloadResult {
        file_path: out_path.to_string_lossy().to_string(),
        bytes_written: bytes.len(),
        sha256,
        launched,
    })
}
