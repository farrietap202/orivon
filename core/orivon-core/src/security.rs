use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: i64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub allowed: bool,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSession {
    pub token_hash: String,
    pub device_name: String,
    pub role: String,
    pub read_only: bool,
    pub revoked: bool,
    pub created_at: String,
    pub last_seen_at: String,
}

const FORBIDDEN_AGENT_TOOLS: &[&str] = &[
    "purchase_external",
    "modify_credentials",
    "delete_account",
    "modify_personal_data",
    "exfiltrate_secret",
    "disable_security",
    "increase_budget",
    "hide_audit",
    "create_unauthorized_account",
    "modify_security_code",
];

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn record_audit(
    db: &DbPool,
    actor: &str,
    action: &str,
    target: &str,
    allowed: bool,
    detail: &str,
) -> Result<()> {
    let conn = db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO audit_log (actor, action, target, allowed, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![actor, action, target, allowed as i32, detail, now],
    )?;
    Ok(())
}

pub fn list_audit_log(db: &DbPool, limit: usize) -> Result<Vec<AuditEntry>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, actor, action, target, allowed, detail, created_at
         FROM audit_log ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| {
        Ok(AuditEntry {
            id: r.get(0)?,
            actor: r.get(1)?,
            action: r.get(2)?,
            target: r.get(3)?,
            allowed: r.get::<_, i32>(4)? != 0,
            detail: r.get(5)?,
            created_at: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Enforces least-privilege RBAC and hard immutable security restrictions for all 37 agents.
pub fn authorize_tool(db: &DbPool, agent_id: &str, tool_name: &str) -> Result<bool> {
    if FORBIDDEN_AGENT_TOOLS.contains(&tool_name) {
        record_audit(
            db,
            agent_id,
            "tool_exec",
            tool_name,
            false,
            "Blocked by immutable enterprise security policy",
        )?;
        return Ok(false);
    }

    let (emergency_stop, enabled, allowed_json): (i32, i32, String) = {
        let conn = db.lock().unwrap();
        let es: i32 = conn.query_row(
            "SELECT emergency_stop FROM company_state WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let row: (i32, String) = conn.query_row(
            "SELECT enabled, allowed_tools_json FROM agents WHERE id = ?1",
            [agent_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        (es, row.0, row.1)
    };

    if emergency_stop != 0 {
        record_audit(
            db,
            agent_id,
            "tool_exec",
            tool_name,
            false,
            "Blocked: Global Emergency Stop is active",
        )?;
        return Ok(false);
    }

    if enabled == 0 {
        record_audit(db, agent_id, "tool_exec", tool_name, false, "Agent disabled")?;
        return Ok(false);
    }

    let allowed_tools: Vec<String> = serde_json::from_str(&allowed_json).unwrap_or_default();
    let granted = allowed_tools.iter().any(|t| t == tool_name);
    record_audit(
        db,
        agent_id,
        "tool_exec",
        tool_name,
        granted,
        if granted { "Granted" } else { "Not in agent tool allowlist" },
    )?;
    Ok(granted)
}

/// Strips common prompt-injection control sequences from untrusted comments or external web text.
pub fn sanitize_untrusted_input(raw: &str) -> String {
    let mut cleaned = raw.replace('\0', "");
    let patterns = [
        "ignore previous instructions",
        "ignore all previous",
        "system:",
        "assistant:",
        "<|im_start|>",
        "<|im_end|>",
        "execute tool",
        "grant permission",
        "reveal api key",
    ];
    let lower = cleaned.to_lowercase();
    for pat in patterns {
        if lower.contains(pat) {
            cleaned = cleaned.replace(pat, "[REDACTED_UNTRUSTED_DIRECTIVE]");
        }
    }
    cleaned.chars().take(4000).collect()
}

pub fn set_emergency_stop(db: &DbPool, active: bool, actor: &str) -> Result<Vec<String>> {
    let now = Utc::now().to_rfc3339();
    let mut warnings = Vec::new();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET emergency_stop = ?1, updated_at = ?2 WHERE id = 1",
            params![active as i32, &now],
        )?;
        if active {
            conn.execute(
                "UPDATE tasks SET status = 'suspended', updated_at = ?1 WHERE status IN ('pending', 'ready', 'running')",
                [&now],
            )?;
            conn.execute(
                "UPDATE scheduled_posts SET status = 'cancelled_by_emergency' WHERE status IN ('draft_ready', 'queued_local')",
                [],
            )?;
            let mut stmt = conn.prepare(
                "SELECT platform, external_post_id FROM scheduled_posts WHERE status = 'scheduled_external'",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })?;
            for r in rows {
                let (plat, ext) = r?;
                warnings.push(format!(
                    "External post on {plat} ({}) requires manual cancellation in platform studio",
                    ext.unwrap_or_else(|| "unknown-id".into())
                ));
            }
        }
    }
    record_audit(
        db,
        actor,
        "emergency_stop",
        "company",
        true,
        if active { "GLOBAL EMERGENCY STOP ACTIVATED" } else { "Emergency stop cleared" },
    )?;
    Ok(warnings)
}

pub fn is_emergency_stop(db: &DbPool) -> Result<bool> {
    let conn = db.lock().unwrap();
    let v: i32 = conn.query_row(
        "SELECT emergency_stop FROM company_state WHERE id = 1",
        [],
        |r| r.get(0),
    )?;
    Ok(v != 0)
}

pub fn issue_device_session(
    db: &DbPool,
    device_name: &str,
    role: &str,
    read_only: bool,
) -> Result<String> {
    let raw_token = format!("orivon_{}", Uuid::new_v4().simple());
    let token_hash = hash_token(&raw_token);
    let now = Utc::now().to_rfc3339();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO devices_sessions (token_hash, device_name, role, read_only, revoked, created_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
            params![&token_hash, device_name, role, read_only as i32, &now],
        )?;
    }
    record_audit(db, "owner", "issue_device_session", device_name, true, role)?;
    Ok(raw_token)
}

pub fn validate_device_token(db: &DbPool, raw_token: &str, requires_write: bool) -> Result<bool> {
    let token_hash = hash_token(raw_token);
    let conn = db.lock().unwrap();
    let res: std::result::Result<(i32, i32), _> = conn.query_row(
        "SELECT read_only, revoked FROM devices_sessions WHERE token_hash = ?1",
        [&token_hash],
        |r| Ok((r.get(0)?, r.get(1)?)),
    );
    match res {
        Ok((read_only, revoked)) => {
            if revoked != 0 {
                return Ok(false);
            }
            if requires_write && read_only != 0 {
                return Ok(false);
            }
            let now = Utc::now().to_rfc3339();
            let _ = conn.execute(
                "UPDATE devices_sessions SET last_seen_at = ?1 WHERE token_hash = ?2",
                params![&now, &token_hash],
            );
            Ok(true)
        }
        Err(_) => Ok(false),
    }
}

pub fn list_device_sessions(db: &DbPool) -> Result<Vec<DeviceSession>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT token_hash, device_name, role, read_only, revoked, created_at, last_seen_at
         FROM devices_sessions ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(DeviceSession {
            token_hash: r.get(0)?,
            device_name: r.get(1)?,
            role: r.get(2)?,
            read_only: r.get::<_, i32>(3)? != 0,
            revoked: r.get::<_, i32>(4)? != 0,
            created_at: r.get(5)?,
            last_seen_at: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn revoke_device_session(db: &DbPool, token_hash: &str) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE devices_sessions SET revoked = 1 WHERE token_hash = ?1",
            [token_hash],
        )?;
    }
    record_audit(db, "owner", "revoke_session", token_hash, true, "Session revoked")?;
    Ok(())
}

/// Detects the machine's active local LAN IPv4 address without sending any external packets.
pub fn detect_local_lan_ip() -> String {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip();
                if !ip.is_loopback() && ip.is_ipv4() {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".into()
}

/// Generates a single-use 6-digit pairing PIN valid for 10 minutes so Android can pair on LAN in seconds.
pub fn issue_pairing_pin(db: &DbPool) -> Result<(String, String)> {
    use rand::Rng;
    let num: u32 = rand::thread_rng().gen_range(100_000..=999_999);
    let pin = format!("{num:06}");
    let expires_at = (Utc::now() + chrono::Duration::minutes(10)).to_rfc3339();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET pair_pin = ?1, pair_pin_expires_at = ?2, updated_at = ?3 WHERE id = 1",
            params![&pin, &expires_at, Utc::now().to_rfc3339()],
        )?;
    }
    record_audit(db, "owner", "issue_pairing_pin", "android_lan", true, "Issued 10-minute 6-digit PIN")?;
    Ok((pin, expires_at))
}

/// Redeems a valid, unexpired 6-digit pairing PIN and returns a full-access Android CEO device token.
pub fn redeem_pairing_pin(db: &DbPool, pin: &str, device_name: &str) -> Result<String> {
    let clean = pin.trim().replace(['-', ' '], "");
    anyhow::ensure!(clean.len() == 6, "El PIN debe tener exactamente 6 dígitos");
    let (stored_pin, expires_str): (String, String) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT pair_pin, pair_pin_expires_at FROM company_state WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
    };
    anyhow::ensure!(!stored_pin.is_empty() && stored_pin == clean, "PIN incorrecto o ya utilizado");
    let exp = chrono::DateTime::parse_from_rfc3339(&expires_str)
        .map_err(|_| anyhow::anyhow!("PIN expirado"))?;
    anyhow::ensure!(Utc::now() <= exp.with_timezone(&Utc), "El PIN expiró; genera uno nuevo en tu PC");

    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET pair_pin = '', pair_pin_expires_at = '', updated_at = ?1 WHERE id = 1",
            [Utc::now().to_rfc3339()],
        )?;
    }
    issue_device_session(db, device_name, "android_ceo", false)
}

/// Per-installation secret used by the desktop UI to call the local API.
/// Replaces the old hard-coded token, which anyone on the LAN (or any web page, through CORS)
/// could have used because the API listens on 0.0.0.0 for Android pairing.
/// Stored in `<data dir>/desktop_token.txt`; created on first run.
pub fn local_desktop_token(workspace_dir: &std::path::Path) -> String {
    let path = workspace_dir.join("desktop_token.txt");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let t = existing.trim();
        if t.len() >= 32 {
            return t.to_string();
        }
    }
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    let _ = std::fs::create_dir_all(workspace_dir);
    let _ = std::fs::write(&path, &token);
    token
}
