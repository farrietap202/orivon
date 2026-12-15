use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::Result;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

fn sanitize_key(key_name: &str) -> Result<String> {
    let clean: String = key_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    anyhow::ensure!(!clean.is_empty(), "Invalid vault key name");
    Ok(clean)
}

fn machine_fallback_key(workspace_dir: &Path) -> [u8; 32] {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "orivon-local-host".into());
    let mut h = Sha256::new();
    h.update(host.as_bytes());
    h.update(workspace_dir.to_string_lossy().as_bytes());
    h.update(b"orivon-vault-v1");
    h.finalize().into()
}

fn aes_encrypt_file(path: &Path, key: &[u8; 32], value: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let cipher = Aes256Gcm::new_from_slice(key).expect("32-byte key");
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), value.as_bytes())
        .map_err(|e| anyhow::anyhow!("vault encrypt failed: {e:?}"))?;
    let mut blob = Vec::with_capacity(12 + ct.len());
    blob.extend_from_slice(&nonce_bytes);
    blob.extend_from_slice(&ct);
    std::fs::write(path, blob)?;
    Ok(())
}

fn aes_decrypt_file(path: &Path, key: &[u8; 32]) -> Result<String> {
    let blob = std::fs::read(path)?;
    anyhow::ensure!(blob.len() > 12, "corrupt vault file");
    let cipher = Aes256Gcm::new_from_slice(key).expect("32-byte key");
    let plain = cipher
        .decrypt(Nonce::from_slice(&blob[..12]), &blob[12..])
        .map_err(|e| anyhow::anyhow!("vault decrypt failed: {e:?}"))?;
    Ok(String::from_utf8(plain)?)
}

/// Stores a secret using Windows DPAPI (CurrentUser), macOS Keychain (`security`),
/// or AES-256-GCM encrypted vault fallback. Never stores plaintext on disk.
pub fn store_secret(workspace_dir: &Path, key_name: &str, value: &str) -> Result<String> {
    let clean = sanitize_key(key_name)?;
    let vault_dir = workspace_dir.join("vault");
    std::fs::create_dir_all(&vault_dir)?;

    if cfg!(target_os = "macos") {
        let _ = Command::new("security")
            .args(["delete-generic-password", "-s", "com.orivon.vault", "-a", &clean])
            .status();
        let st = Command::new("security")
            .args(["add-generic-password", "-s", "com.orivon.vault", "-a", &clean, "-w", value, "-U"])
            .status()?;
        if st.success() {
            return Ok("macos_keychain".into());
        }
    }

    if cfg!(target_os = "windows") {
        let dpapi_path = vault_dir.join(format!("{clean}.dpapi"));
        let b64_plain = base64_encode(value.as_bytes());
        let ps = format!(
            "Add-Type -AssemblyName System.Security; \
             $bytes = [Convert]::FromBase64String('{b64_plain}'); \
             $enc = [System.Security.Cryptography.ProtectedData]::Protect($bytes, $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser); \
             [IO.File]::WriteAllBytes('{}', $enc);",
            dpapi_path.to_string_lossy().replace('\'', "''")
        );
        if let Ok(st) = crate::hardware::quiet_cmd("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            if st.success() && dpapi_path.exists() {
                return Ok("windows_dpapi_current_user".into());
            }
        }
    }

    let enc_path = vault_dir.join(format!("{clean}.enc"));
    aes_encrypt_file(&enc_path, &machine_fallback_key(workspace_dir), value)?;
    Ok("aes256_gcm_local_vault".into())
}

pub fn get_secret(workspace_dir: &Path, key_name: &str) -> Option<String> {
    let clean = sanitize_key(key_name).ok()?;
    let vault_dir = workspace_dir.join("vault");

    if cfg!(target_os = "macos") {
        if let Ok(out) = Command::new("security")
            .args(["find-generic-password", "-s", "com.orivon.vault", "-a", &clean, "-w"])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }

    if cfg!(target_os = "windows") {
        let dpapi_path = vault_dir.join(format!("{clean}.dpapi"));
        if dpapi_path.exists() {
            let ps = format!(
                "Add-Type -AssemblyName System.Security; \
                 $enc = [IO.File]::ReadAllBytes('{}'); \
                 $dec = [System.Security.Cryptography.ProtectedData]::Unprotect($enc, $null, [System.Security.Cryptography.DataProtectionScope]::CurrentUser); \
                 [Convert]::ToBase64String($dec);",
                dpapi_path.to_string_lossy().replace('\'', "''")
            );
            if let Ok(out) = crate::hardware::quiet_cmd("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                .output()
            {
                if out.status.success() {
                    let b64 = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if let Some(bytes) = base64_decode(&b64) {
                        if let Ok(s) = String::from_utf8(bytes) {
                            return Some(s);
                        }
                    }
                }
            }
        }
    }

    let enc_path = vault_dir.join(format!("{clean}.enc"));
    if enc_path.exists() {
        if let Ok(s) = aes_decrypt_file(&enc_path, &machine_fallback_key(workspace_dir)) {
            return Some(s);
        }
    }

    // Also inspect environment variable fallback for CI/headless servers
    if clean == "anthropic_api_key" {
        if let Ok(v) = std::env::var("ANTHROPIC_API_KEY") {
            if !v.trim().is_empty() {
                return Some(v);
            }
        }
    }
    None
}

pub fn has_secret(workspace_dir: &Path, key_name: &str) -> bool {
    get_secret(workspace_dir, key_name).is_some()
}

pub fn delete_secret(workspace_dir: &Path, key_name: &str) -> Result<()> {
    let clean = sanitize_key(key_name)?;
    let vault_dir = workspace_dir.join("vault");
    let _ = std::fs::remove_file(vault_dir.join(format!("{clean}.dpapi")));
    let _ = std::fs::remove_file(vault_dir.join(format!("{clean}.enc")));
    if cfg!(target_os = "macos") {
        let _ = Command::new("security")
            .args(["delete-generic-password", "-s", "com.orivon.vault", "-a", &clean])
            .status();
    }
    Ok(())
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let clean: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 4 != 0 { return None; }
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes = clean.as_bytes();
    let mut out = Vec::new();
    for ch in bytes.chunks_exact(4) {
        let a = val(ch[0])?;
        let b = val(ch[1])?;
        let c = if ch[2] == b'=' { 0 } else { val(ch[2])? };
        let d = if ch[3] == b'=' { 0 } else { val(ch[3])? };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if ch[2] != b'=' { out.push(((n >> 8) & 0xff) as u8); }
        if ch[3] != b'=' { out.push((n & 0xff) as u8); }
    }
    Some(out)
}
