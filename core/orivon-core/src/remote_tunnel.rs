use crate::db::DbPool;
use crate::hardware;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

static TUNNEL_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
static TUNNEL_LIVE_URL: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn child_slot() -> &'static Mutex<Option<Child>> {
    TUNNEL_CHILD.get_or_init(|| Mutex::new(None))
}

fn url_slot() -> &'static Mutex<Option<String>> {
    TUNNEL_LIVE_URL.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelStatus {
    pub cloudflared_available: bool,
    pub cloudflared_path: Option<String>,
    pub remote_endpoint_url: Option<String>,
    pub config_path: Option<String>,
    #[serde(default)]
    pub tunnel_running: bool,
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

fn is_tunnel_child_alive() -> bool {
    if let Ok(mut guard) = child_slot().lock() {
        if let Some(ref mut ch) = *guard {
            match ch.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                }
            }
        }
    }
    false
}

pub fn get_tunnel_status(db: &DbPool, workspace_dir: &Path) -> TunnelStatus {
    let cf = find_cloudflared(workspace_dir);
    let alive = is_tunnel_child_alive();
    let live_url = if alive {
        url_slot().lock().ok().and_then(|g| g.clone())
    } else {
        None
    };
    let db_url: Option<String> = {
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
        remote_endpoint_url: live_url.or(db_url),
        config_path: cfg_file.exists().then(|| cfg_file.to_string_lossy().to_string()),
        tunnel_running: alive,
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

/// Ensures the official Cloudflare `cloudflared` binary is available locally inside `workspace_dir/bin/`.
pub async fn ensure_cloudflared_installed(workspace_dir: &Path) -> Result<PathBuf> {
    if let Some(existing) = find_cloudflared(workspace_dir) {
        return Ok(PathBuf::from(existing));
    }
    let bin_dir = workspace_dir.join("bin");
    std::fs::create_dir_all(&bin_dir)?;

    if cfg!(target_os = "windows") {
        let dest = bin_dir.join("cloudflared.exe");
        let url = "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe";
        let client = reqwest::Client::builder()
            .user_agent("Orivon-TunnelSetup/0.2.0")
            .timeout(Duration::from_secs(120))
            .build()?;
        let bytes = client.get(url).send().await?.error_for_status()?.bytes().await?;
        anyhow::ensure!(bytes.len() > 1_000_000, "Descarga incompleta de cloudflared");
        std::fs::write(&dest, &bytes)?;
        return Ok(dest);
    }

    if cfg!(target_os = "macos") {
        let arch_suffix = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
        let tgz = bin_dir.join("cloudflared.tgz");
        let dest = bin_dir.join("cloudflared");
        let url = format!("https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-darwin-{arch_suffix}.tgz");
        let client = reqwest::Client::builder()
            .user_agent("Orivon-TunnelSetup/0.2.0")
            .timeout(Duration::from_secs(120))
            .build()?;
        let bytes = client.get(&url).send().await?.error_for_status()?.bytes().await?;
        std::fs::write(&tgz, &bytes)?;
        let _ = hardware::quiet_cmd("tar")
            .args(["-xzf", &tgz.to_string_lossy(), "-C", &bin_dir.to_string_lossy()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_file(&tgz);
        anyhow::ensure!(dest.exists(), "No se pudo extraer cloudflared en macOS");
        return Ok(dest);
    }

    anyhow::bail!("Instala `cloudflared` en tu PATH para activar acceso remoto HTTPS");
}

fn extract_trycloudflare_url(line: &str) -> Option<String> {
    let idx = line.find("https://")?;
    let rest = &line[idx..];
    let token = rest
        .split(|c: char| c.is_whitespace() || c == '|' || c == '"' || c == '\'')
        .next()?;
    if token.contains(".trycloudflare.com") {
        Some(token.trim_end_matches('/').to_string())
    } else {
        None
    }
}

/// Starts a zero-open-port encrypted Cloudflare Quick Tunnel (`https://<id>.trycloudflare.com -> 127.0.0.1:47821`)
/// so Android CEO Remote can control Orivon from 4G/5G or any external Wi-Fi.
pub async fn start_quick_tunnel(db: &DbPool, workspace_dir: &Path) -> Result<TunnelStatus> {
    if is_tunnel_child_alive() {
        return Ok(get_tunnel_status(db, workspace_dir));
    }

    let cf_bin = ensure_cloudflared_installed(workspace_dir).await?;
    let mut child = hardware::quiet_cmd(&cf_bin)
        .args(["tunnel", "--no-autoupdate", "--url", "http://127.0.0.1:47821"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<String>();

    if let Some(err_stream) = stderr {
        std::thread::spawn(move || {
            let reader = BufReader::new(err_stream);
            let mut sent = false;
            for line in reader.lines().map_while(Result::ok) {
                if !sent {
                    if let Some(url) = extract_trycloudflare_url(&line) {
                        let _ = tx.send(url);
                        sent = true;
                    }
                }
            }
        });
    }

    {
        let mut guard = child_slot().lock().unwrap();
        if let Some(mut old) = guard.take() {
            let _ = old.kill();
        }
        *guard = Some(child);
    }

    let found_url = tokio::task::spawn_blocking(move || rx.recv_timeout(Duration::from_secs(20)).ok())
        .await
        .ok()
        .flatten();

    if let Some(url) = found_url {
        if let Ok(mut ug) = url_slot().lock() {
            *ug = Some(url.clone());
        }
        set_remote_endpoint(db, &url, "cloudflare_quick_tunnel")?;
        Ok(get_tunnel_status(db, workspace_dir))
    } else {
        let _ = stop_quick_tunnel(db);
        anyhow::bail!("No se recibió la URL HTTPS de Cloudflare Tunnel a tiempo. Verifica tu conexión a Internet.");
    }
}

pub fn stop_quick_tunnel(db: &DbPool) -> Result<()> {
    if let Ok(mut guard) = child_slot().lock() {
        if let Some(mut ch) = guard.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }
    if let Ok(mut ug) = url_slot().lock() {
        *ug = None;
    }
    security::record_audit(db, "owner", "stop_remote_tunnel", "cloudflared", true, "Stopped Cloudflare Quick Tunnel")?;
    Ok(())
}

/// Automatically restores the encrypted Cloudflare Tunnel on desktop startup once enabled locally.
pub fn spawn_auto_tunnel_if_installed(db: DbPool, workspace_dir: PathBuf) {
    let local_bin = workspace_dir
        .join("bin")
        .join(if cfg!(target_os = "windows") { "cloudflared.exe" } else { "cloudflared" });
    if local_bin.exists() {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let _ = start_quick_tunnel(&db, &workspace_dir).await;
        });
    }
}
