use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

/// Comes from the workspace version, which `scripts/bump-version.mjs` keeps equal to the root VERSION file.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_UPDATE_REPO: &str = "farrietap202/orivon-releases";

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

pub fn detect_host_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macos-arm64"
        } else {
            "macos-x64"
        }
    } else {
        "linux"
    }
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

/// Selects the matching release asset for the target platform.
/// Uses the GitHub API asset `url` (`Accept: application/octet-stream`) when `has_token` is true
/// (required for private GitHub repositories), otherwise `browser_download_url`.
pub fn select_asset_for_platform(
    assets: &[serde_json::Value],
    platform: &str,
    has_token: bool,
) -> (Option<String>, Option<String>) {
    let p = platform.to_lowercase();
    let pick_url = |a: &serde_json::Value| -> Option<String> {
        if has_token {
            a.get("url")
                .and_then(|v| v.as_str())
                .or_else(|| a.get("browser_download_url").and_then(|v| v.as_str()))
                .map(String::from)
        } else {
            a.get("browser_download_url")
                .and_then(|v| v.as_str())
                .map(String::from)
        }
    };

    let mut fallback_dmg: Option<(String, Option<String>)> = None;

    for a in assets {
        let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let lower = name.to_lowercase();
        match p.as_str() {
            "android" => {
                if lower.ends_with(".apk") {
                    return (Some(name.to_string()), pick_url(a));
                }
            }
            "macos-arm64" | "macos_arm64" => {
                if lower.ends_with(".dmg") {
                    if lower.contains("apple-silicon") || lower.contains("arm64") || lower.contains("aarch64") {
                        return (Some(name.to_string()), pick_url(a));
                    }
                    if fallback_dmg.is_none() {
                        fallback_dmg = Some((name.to_string(), pick_url(a)));
                    }
                }
            }
            "macos-x64" | "macos_x64" | "macos" => {
                if lower.ends_with(".dmg") {
                    if lower.contains("intel") || lower.contains("x86_64") || lower.contains("x64") {
                        return (Some(name.to_string()), pick_url(a));
                    }
                    if fallback_dmg.is_none() {
                        fallback_dmg = Some((name.to_string(), pick_url(a)));
                    }
                }
            }
            _ => {
                if lower.ends_with(".exe") {
                    return (Some(name.to_string()), pick_url(a));
                }
            }
        }
    }

    if let Some((n, u)) = fallback_dmg {
        return (Some(n), u);
    }
    (None, None)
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
    let effective_platform = if platform.trim().is_empty() || platform == "auto" {
        detect_host_platform().to_string()
    } else {
        platform.to_string()
    };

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
        .user_agent("Orivon-Updater/0.1.6")
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let has_token = !token.trim().is_empty();
    let mut req = client.get(&url).header("Accept", "application/vnd.github+json");
    if has_token {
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
                platform: effective_platform,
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
        let hint = if code.as_u16() == 404 && !has_token {
            " (Private repo requires GitHub Token with Contents: Read)"
        } else {
            ""
        };
        let err_msg = format!("GitHub Releases returned HTTP {code} for {repo}{hint}");
        return UpdateCheckResult {
            current_version: APP_VERSION.into(),
            latest_version: APP_VERSION.into(),
            update_available: false,
            repo,
            platform: effective_platform,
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
                platform: effective_platform,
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

    let (matched_name, matched_url) = body
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|arr| select_asset_for_platform(arr, &effective_platform, has_token))
        .unwrap_or((None, None));

    UpdateCheckResult {
        current_version: APP_VERSION.into(),
        latest_version: latest_clean.clone(),
        update_available: is_newer_version(APP_VERSION, &latest_clean),
        repo,
        platform: effective_platform,
        asset_name: matched_name,
        download_url: matched_url,
        release_notes: notes,
        checked_at,
        error: None,
    }
}

/// For a public asset URL `https://github.com/{owner}/{repo}/releases/download/{tag}/{name}`
/// returns the URL of `SHA256SUMS.txt` in the same release.
pub fn sibling_checksums_url(download_url: &str) -> Option<String> {
    if !download_url.starts_with("https://github.com/") || !download_url.contains("/releases/download/") {
        return None;
    }
    let (base, _name) = download_url.rsplit_once('/')?;
    Some(format!("{base}/SHA256SUMS.txt"))
}

/// Parses `sha256sum` output (`<hex>  <name>` or `<hex> *<name>`) and returns the hash for `asset_name`.
pub fn expected_sha256_from_sums(sums: &str, asset_name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset_name && hash.len() == 64).then(|| hash.to_lowercase())
    })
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

    // Disable automatic redirects on the GitHub API step so we never leak Authorization header to S3/Azure
    let no_redir_client = reqwest::Client::builder()
        .user_agent("Orivon-Updater/0.1.6")
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(180))
        .build()?;

    let mut req = no_redir_client.get(download_url);
    if download_url.contains("api.github.com") {
        req = req.header("Accept", "application/octet-stream");
    }
    if !token.trim().is_empty() {
        req = req.bearer_auth(token.trim());
    }

    let first_resp = req.send().await?;
    let bytes = if first_resp.status().is_redirection() {
        let loc = first_resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| anyhow::anyhow!("Redirect missing Location header"))?
            .to_string();
        let clean_client = reqwest::Client::builder()
            .user_agent("Orivon-Updater/0.1.6")
            .timeout(std::time::Duration::from_secs(240))
            .build()?;
        clean_client.get(&loc).send().await?.error_for_status()?.bytes().await?
    } else {
        first_resp.error_for_status()?.bytes().await?
    };

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());

    // Every release published by .github/workflows/release.yml carries SHA256SUMS.txt next to
    // the assets. Refuse to save or launch an installer whose hash does not match it.
    let mut checksum_verified = false;
    if let Some(sums_url) = sibling_checksums_url(download_url) {
        let sums_client = reqwest::Client::builder()
            .user_agent("Orivon-Updater")
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        if let Ok(resp) = sums_client.get(&sums_url).send().await {
            if resp.status().is_success() {
                let sums = resp.text().await.unwrap_or_default();
                if let Some(expected) = expected_sha256_from_sums(&sums, &safe_name) {
                    anyhow::ensure!(
                        expected.eq_ignore_ascii_case(&sha256),
                        "Checksum mismatch for {safe_name}: expected {expected}, got {sha256}. Update discarded."
                    );
                    checksum_verified = true;
                }
            }
        }
    }

    let updates_dir = workspace_dir.join("updates");
    std::fs::create_dir_all(&updates_dir)?;
    // Old installers piled up (≈35–55 MB each): keep only the one being installed now.
    if let Ok(rd) = std::fs::read_dir(&updates_dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy() != safe_name.as_str() && e.path().is_file() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let out_path = updates_dir.join(&safe_name);
    std::fs::write(&out_path, &bytes)?;

    let mut launched = false;
    if launch {
        if cfg!(target_os = "windows") && safe_name.to_lowercase().ends_with(".exe") {
            Command::new(&out_path).spawn()?;
            launched = true;
        } else if cfg!(target_os = "macos") && safe_name.to_lowercase().ends_with(".dmg") {
            Command::new("open").arg(&out_path).spawn()?;
            launched = true;
        }
    }

    security::record_audit(
        db,
        "owner",
        "download_update",
        &safe_name,
        true,
        &format!("SHA256={sha256} verified={checksum_verified} launched={launched}"),
    )?;

    Ok(UpdateDownloadResult {
        file_path: out_path.to_string_lossy().to_string(),
        bytes_written: bytes.len(),
        sha256,
        launched,
    })
}
