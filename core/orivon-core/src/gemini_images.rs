use crate::db::DbPool;
use crate::security;
use crate::vault;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_GEMINI_IMAGE_MODEL: &str = "imagen-3.0-generate-002";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiImageConfig {
    pub enabled: bool,
    pub model: String,
    pub api_key_set: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiImageOutcome {
    pub used_gemini: bool,
    pub model: String,
    pub output_path: Option<String>,
    pub bytes_written: usize,
    pub reason: String,
}

pub fn get_config(db: &DbPool, workspace_dir: &Path) -> GeminiImageConfig {
    let (enabled, model) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT gemini_image_enabled, gemini_image_model FROM company_state WHERE id = 1",
            [],
            |r| Ok((r.get::<_, i32>(0)? != 0, r.get::<_, String>(1)?)),
        )
        .unwrap_or_else(|_| (false, DEFAULT_GEMINI_IMAGE_MODEL.into()))
    };
    let api_key_set = vault::has_secret(workspace_dir, "gemini_api_key")
        || std::env::var("GEMINI_API_KEY").map(|s| !s.trim().is_empty()).unwrap_or(false);
    GeminiImageConfig {
        enabled,
        model,
        api_key_set,
    }
}

pub fn set_config(
    db: &DbPool,
    workspace_dir: &Path,
    enabled: bool,
    model: Option<&str>,
    api_key: Option<&str>,
    actor: &str,
) -> Result<GeminiImageConfig> {
    let clean_model = model
        .map(|m| m.trim())
        .filter(|m| !m.is_empty())
        .unwrap_or(DEFAULT_GEMINI_IMAGE_MODEL);

    if let Some(key) = api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            vault::store_secret(workspace_dir, "gemini_api_key", trimmed)?;
        }
    }

    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET gemini_image_enabled = ?1, gemini_image_model = ?2, updated_at = ?3 WHERE id = 1",
            rusqlite::params![enabled as i32, clean_model, Utc::now().to_rfc3339()],
        )?;
    }

    security::record_audit(
        db,
        actor,
        "set_gemini_image_config",
        clean_model,
        true,
        if enabled { "Gemini image generation ENABLED" } else { "Gemini image generation DISABLED" },
    )?;
    Ok(get_config(db, workspace_dir))
}

fn read_gemini_key(workspace_dir: &Path) -> Option<String> {
    vault::get_secret(workspace_dir, "gemini_api_key").or_else(|| {
        std::env::var("GEMINI_API_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
    })
}

/// Generates an image via official Google Generative Language API ONLY when enabled by the owner.
/// Disabled by default (`LocalOnly` image rendering) and automatically falls back on any failure.
pub async fn generate_image_if_enabled(
    db: &DbPool,
    workspace_dir: &Path,
    prompt: &str,
    aspect_ratio: &str,
    out_path: &Path,
) -> GeminiImageOutcome {
    if security::is_emergency_stop(db).unwrap_or(false) {
        return GeminiImageOutcome {
            used_gemini: false,
            model: DEFAULT_GEMINI_IMAGE_MODEL.into(),
            output_path: None,
            bytes_written: 0,
            reason: "Blocked: Global Emergency Stop is active".into(),
        };
    }

    let cfg = get_config(db, workspace_dir);
    if !cfg.enabled {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "Gemini image generation is disabled by default; using local renderer".into(),
        };
    }

    let Some(api_key) = read_gemini_key(workspace_dir) else {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "Gemini API key not set in OS Vault; falling back to local renderer".into(),
        };
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let is_imagen = cfg.model.to_lowercase().starts_with("imagen");
    let (url, body) = if is_imagen {
        (
            format!("https://generativelanguage.googleapis.com/v1beta/models/{}:predict", cfg.model),
            serde_json::json!({
                "instances": [{"prompt": prompt}],
                "parameters": {"sampleCount": 1, "aspectRatio": aspect_ratio}
            }),
        )
    } else {
        (
            format!("https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent", cfg.model),
            serde_json::json!({
                "contents": [{"parts": [{"text": prompt}]}],
                "generationConfig": {"responseModalities": ["IMAGE"]}
            }),
        )
    };

    let resp = match client
        .post(&url)
        .header("x-goog-api-key", api_key.trim())
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return GeminiImageOutcome {
                used_gemini: false,
                model: cfg.model,
                output_path: None,
                bytes_written: 0,
                reason: format!("Network error calling Gemini API: {e}"),
            };
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: format!("Gemini API HTTP {code}; falling back to local renderer"),
        };
    }

    let json: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(e) => {
            return GeminiImageOutcome {
                used_gemini: false,
                model: cfg.model,
                output_path: None,
                bytes_written: 0,
                reason: format!("Invalid JSON from Gemini API: {e}"),
            };
        }
    };

    let b64_opt = if is_imagen {
        json.pointer("/predictions/0/bytesBase64Encoded").and_then(|v| v.as_str())
    } else {
        json.pointer("/candidates/0/content/parts")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find_map(|p| {
                    p.pointer("/inlineData/data")
                        .or_else(|| p.pointer("/inline_data/data"))
                        .and_then(|d| d.as_str())
                })
            })
    };

    let Some(b64) = b64_opt else {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "No image bytes returned by Gemini API; falling back to local renderer".into(),
        };
    };

    let Some(bytes) = vault::base64_decode(b64) else {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "Failed to decode base64 image from Gemini API".into(),
        };
    };

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(out_path, &bytes) {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: format!("Failed writing Gemini image file: {e}"),
        };
    }

    let _ = security::record_audit(
        db,
        "image_generator",
        "gemini_image_generate",
        &cfg.model,
        true,
        &format!("Generated {} bytes", bytes.len()),
    );

    GeminiImageOutcome {
        used_gemini: true,
        model: cfg.model,
        output_path: Some(out_path.to_string_lossy().to_string()),
        bytes_written: bytes.len(),
        reason: "Generated via Google Gemini/Imagen official API".into(),
    }
}
