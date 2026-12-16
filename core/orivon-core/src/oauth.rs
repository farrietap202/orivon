use crate::db::DbPool;
use crate::security;
use crate::vault;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use uuid::Uuid;

/// Meta (Facebook Login for Business): Page + Instagram professional account publishing and insights.
pub const META_SCOPES: &str = "instagram_basic,instagram_content_publish,instagram_manage_comments,instagram_manage_insights,pages_show_list,pages_read_engagement,pages_manage_posts,business_management";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthStartResponse {
    pub platform: String,
    pub state: String,
    pub auth_url: String,
    pub redirect_uri: String,
}

fn base64url(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 { out.push(TABLE[((n >> 6) & 63) as usize] as char); }
        if chunk.len() > 2 { out.push(TABLE[(n & 63) as usize] as char); }
    }
    out
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn save_oauth_app_credentials(
    db: &DbPool,
    workspace_dir: &Path,
    platform: &str,
    client_id: &str,
    client_secret: &str,
) -> Result<()> {
    let p = platform.to_lowercase();
    anyhow::ensure!(matches!(p.as_str(), "youtube" | "tiktok" | "facebook" | "instagram"), "Unsupported platform");
    vault::store_secret(workspace_dir, &format!("oauth_{p}_client_id"), client_id.trim())?;
    vault::store_secret(workspace_dir, &format!("oauth_{p}_client_secret"), client_secret.trim())?;
    security::record_audit(db, "owner", "save_oauth_client", &p, true, "Saved OAuth2 client credentials to OS Vault")?;
    Ok(())
}

pub fn begin_oauth_pkce(db: &DbPool, workspace_dir: &Path, platform: &str) -> Result<OAuthStartResponse> {
    let p = platform.to_lowercase();
    let client_id = vault::get_secret(workspace_dir, &format!("oauth_{p}_client_id"))
        .ok_or_else(|| anyhow::anyhow!("OAuth Client ID not configured for {p} in OS Vault"))?;

    let state = format!("st_{}", Uuid::new_v4().simple());
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let digest = hasher.finalize();
    // TikTok desktop PKCE wants the hex SHA-256 of the verifier; everyone else uses RFC 7636 base64url.
    let challenge = if p == "tiktok" {
        digest.iter().map(|b| format!("{b:02x}")).collect::<String>()
    } else {
        base64url(&digest)
    };

    let redirect_uri = format!("http://127.0.0.1:47821/api/v1/oauth/{p}/callback");
    let (auth_base, scopes) = match p.as_str() {
        "youtube" => (
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.force-ssl https://www.googleapis.com/auth/yt-analytics.readonly",
        ),
        "facebook" => (
            "https://www.facebook.com/v23.0/dialog/oauth",
            META_SCOPES,
        ),
        "instagram" => (
            "https://www.facebook.com/v23.0/dialog/oauth",
            META_SCOPES,
        ),
        "tiktok" => (
            "https://www.tiktok.com/v2/auth/authorize/",
            "user.info.basic,video.publish,video.upload,video.list",
        ),
        _ => anyhow::bail!("Unsupported platform: {p}"),
    };

    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO oauth_states (state, platform, code_verifier, created_at) VALUES (?1,?2,?3,?4)",
            params![state, p, verifier, Utc::now().to_rfc3339()],
        )?;
    }

    let auth_url = if p == "tiktok" {
        format!(
            "{auth_base}?client_key={}&response_type=code&scope={}&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256",
            pct_encode(&client_id),
            pct_encode(scopes),
            pct_encode(&redirect_uri),
            pct_encode(&state),
            pct_encode(&challenge),
        )
    } else {
        let extra = if p == "youtube" { "&access_type=offline&prompt=consent" } else { "" };
        format!(
            "{auth_base}?client_id={}&response_type=code&scope={}&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256{extra}",
            pct_encode(&client_id),
            pct_encode(scopes),
            pct_encode(&redirect_uri),
            pct_encode(&state),
            pct_encode(&challenge),
        )
    };

    Ok(OAuthStartResponse {
        platform: p,
        state,
        auth_url,
        redirect_uri,
    })
}

pub async fn complete_oauth_callback(
    db: &DbPool,
    workspace_dir: &Path,
    platform: &str,
    code: &str,
    state: &str,
) -> Result<String> {
    let p = platform.to_lowercase();
    let code_verifier: String = {
        let conn = db.lock().unwrap();
        let ver: String = conn
            .query_row(
                "SELECT code_verifier FROM oauth_states WHERE state = ?1 AND platform = ?2",
                params![state, p],
                |r| r.get(0),
            )
            .map_err(|_| anyhow::anyhow!("Invalid or expired OAuth CSRF state"))?;
        conn.execute("DELETE FROM oauth_states WHERE state = ?1", [state])?;
        ver
    };

    let client_id = vault::get_secret(workspace_dir, &format!("oauth_{p}_client_id"))
        .ok_or_else(|| anyhow::anyhow!("Missing OAuth client_id"))?;
    let client_secret = vault::get_secret(workspace_dir, &format!("oauth_{p}_client_secret"))
        .unwrap_or_default();
    let redirect_uri = format!("http://127.0.0.1:47821/api/v1/oauth/{p}/callback");

    let token_url = match p.as_str() {
        "youtube" => "https://oauth2.googleapis.com/token",
        "facebook" | "instagram" => "https://graph.facebook.com/v23.0/oauth/access_token",
        "tiktok" => "https://open.tiktokapis.com/v2/oauth/token/",
        _ => anyhow::bail!("Unsupported platform"),
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;

    let resp = client
        .post(token_url)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri.as_str()),
            (if p == "tiktok" { "client_key" } else { "client_id" }, client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("code_verifier", code_verifier.as_str()),
        ])
        .send()
        .await?;

    if !resp.status().is_success() {
        let txt = resp.text().await.unwrap_or_default();
        anyhow::bail!("Official token exchange failed: {txt}");
    }
    let json: serde_json::Value = resp.json().await?;
    let message = match p.as_str() {
        "facebook" | "instagram" => {
            let token = json
                .get("access_token")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("No access_token in official provider response"))?;
            let mc = crate::publisher::connect_meta(db, workspace_dir, token).await?;
            format!("Meta conectado: Página «{}», Instagram @{}", mc.page_name, mc.ig_username)
        }
        _ => {
            crate::publisher::store_token_response(workspace_dir, &p, &json)?;
            crate::publisher::mark_connected(db, &p, "")?;
            let name = crate::publisher::refresh_identity(db, workspace_dir, &p).await.unwrap_or_default();
            format!("{p} conectado {name}")
        }
    };
    security::record_audit(db, "owner", "oauth_connected", &p, true, "Official OAuth2 tokens stored in OS Vault")?;
    Ok(message)
}

pub fn disconnect_oauth_platform(db: &DbPool, workspace_dir: &Path, platform: &str) -> Result<()> {
    let p = platform.to_lowercase();
    let _ = vault::delete_secret(workspace_dir, &format!("oauth_{p}_access_token"));
    let _ = vault::delete_secret(workspace_dir, &format!("oauth_{p}_refresh_token"));
    let _ = vault::delete_secret(workspace_dir, &format!("oauth_{p}_expires_at"));
    if matches!(p.as_str(), "instagram" | "facebook") {
        // One Meta login serves both; disconnecting either removes the shared tokens.
        for k in ["meta_user_token", "meta_user_expires_at", "meta_page_token", "meta_page_id", "meta_page_name", "meta_ig_user_id", "meta_ig_username"] {
            let _ = vault::delete_secret(workspace_dir, k);
        }
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE social_accounts SET connected = 0, authorized = 0, can_publish = 0,
             can_schedule = 0, can_read_comments = 0, can_reply_comments = 0,
             can_read_analytics = 0, audit_status = 'disconnected_by_owner', updated_at = ?1
             WHERE platform = ?2 OR (?2 IN ('instagram','facebook') AND platform IN ('instagram','facebook'))",
            params![Utc::now().to_rfc3339(), p],
        )?;
    }
    security::record_audit(db, "owner", "oauth_disconnected", &p, true, "Tokens revoked locally")?;
    Ok(())
}
