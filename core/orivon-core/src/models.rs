use crate::db::DbPool;
use crate::hardware::{HardwareProfile, HardwareSnapshot};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRecord {
    pub id: String,
    pub name: String,
    pub family: String,
    pub provider: String,
    pub capability: String,
    pub size_mb: u64,
    pub min_ram_mb: u64,
    pub min_vram_mb: u64,
    pub license: String,
    pub commercial_allowed: bool,
    pub sha256_expected: String,
    pub local_path: Option<String>,
    pub status: String,
    pub benchmark_tps: f64,
    pub version: String,
    pub previous_version: Option<String>,
    pub updated_at: String,
}

pub fn seed_default_models(db: &DbPool) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let defaults = [
        ("qwen2.5-3b-instruct-q4", "Qwen 2.5 3B Instruct GGUF", "Qwen2.5", "llama.cpp", "llm_fast", 2100, 4096, 0, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("qwen2.5-7b-instruct-q4", "Qwen 2.5 7B Instruct", "Qwen2.5", "ollama", "llm_reasoning", 4700, 8192, 6000, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("qwen2.5-14b-instruct-q5", "Qwen 2.5 14B Instruct", "Qwen2.5", "ollama", "llm_reasoning_pro", 9800, 16384, 12000, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("qwen2.5-vl-7b", "Qwen 2.5 VL 7B Multimodal", "Qwen2.5-VL", "ollama", "vision_eval", 5400, 12288, 8000, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("mlx-qwen2.5-7b-4bit", "MLX Qwen 2.5 7B (Apple Silicon)", "Qwen2.5", "mlx", "llm_reasoning", 4300, 16384, 0, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("flux1-schnell-fp8", "FLUX.1 Schnell FP8", "FLUX", "comfyui", "image_gen", 11500, 16384, 8192, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("wan2.2-1.3b-t2v", "Wan 2.2 1.3B Text-to-Video", "Wan2.2", "comfyui", "video_gen", 3200, 16384, 8192, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("ltx-video-2b", "LTX-Video 2B DiT", "LTX", "comfyui", "video_gen", 4600, 16384, 10240, "LTX-Community", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("kokoro-82m-v1", "Kokoro 82M TTS", "Kokoro", "local_tts", "tts_voice", 350, 2048, 0, "Apache-2.0", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("faster-whisper-small", "Faster Whisper Small INT8", "Whisper", "faster_whisper", "stt_subtitles", 480, 2048, 0, "MIT", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("bge-small-en-v1.5", "BGE Small Embeddings", "BGE", "local_embed", "embeddings", 130, 1024, 0, "MIT", 1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
    ];

    let conn = db.lock().unwrap();
    for (id, name, family, provider, cap, size_mb, min_ram, min_vram, lic, comm, sha) in defaults {
        conn.execute(
            "INSERT OR IGNORE INTO models
            (id, name, family, provider, capability, size_mb, min_ram_mb, min_vram_mb, license, commercial_allowed, sha256_expected, status, updated_at)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,'catalog',?12)",
            params![id, name, family, provider, cap, size_mb, min_ram, min_vram, lic, comm, sha, &now],
        )?;
    }
    Ok(())
}

pub fn list_models(db: &DbPool) -> Result<Vec<ModelRecord>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, name, family, provider, capability, size_mb, min_ram_mb, min_vram_mb,
                license, commercial_allowed, sha256_expected, local_path, status, benchmark_tps,
                version, previous_version, updated_at
         FROM models ORDER BY capability, size_mb",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ModelRecord {
            id: r.get(0)?,
            name: r.get(1)?,
            family: r.get(2)?,
            provider: r.get(3)?,
            capability: r.get(4)?,
            size_mb: r.get::<_, i64>(5)? as u64,
            min_ram_mb: r.get::<_, i64>(6)? as u64,
            min_vram_mb: r.get::<_, i64>(7)? as u64,
            license: r.get(8)?,
            commercial_allowed: r.get::<_, i32>(9)? != 0,
            sha256_expected: r.get(10)?,
            local_path: r.get(11)?,
            status: r.get(12)?,
            benchmark_tps: r.get(13)?,
            version: r.get(14)?,
            previous_version: r.get(15)?,
            updated_at: r.get(16)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub capability: String,
    pub selected_model_id: String,
    pub provider: String,
    pub reason: String,
    pub local_only_enforced: bool,
}

/// Model Intelligence Router: picks the optimal local model for a capability and hardware profile.
pub fn route_model(
    db: &DbPool,
    hw: &HardwareSnapshot,
    capability: &str,
    local_only_enforced: bool,
) -> Result<RoutingDecision> {
    let models = list_models(db)?;
    let compatible: Vec<&ModelRecord> = models
        .iter()
        .filter(|m| {
            m.capability.starts_with(capability)
                && m.min_ram_mb <= hw.total_ram_mb
                && (m.min_vram_mb == 0 || hw.vram_mb >= m.min_vram_mb || hw.unified_memory)
                && (m.provider != "mlx" || hw.backends.iter().any(|b| b == "MLX"))
        })
        .collect();

    if let Some(best) = compatible.iter().max_by_key(|m| m.size_mb) {
        return Ok(RoutingDecision {
            capability: capability.into(),
            selected_model_id: best.id.clone(),
            provider: best.provider.clone(),
            reason: format!("Matched {} profile ({} MB RAM / {} MB VRAM)", hw.profile.as_str(), hw.total_ram_mb, hw.vram_mb),
            local_only_enforced,
        });
    }

    // Light-profile deterministic programmatic fallback when neural video/image does not fit VRAM
    let fallback_id = match hw.profile {
        HardwareProfile::Light => "programmatic-engine-b",
        _ => "qwen2.5-3b-instruct-q4",
    };
    Ok(RoutingDecision {
        capability: capability.into(),
        selected_model_id: fallback_id.into(),
        provider: "builtin_local".into(),
        reason: "Hardware resource budget triggered lightweight local/programmatic fallback".into(),
        local_only_enforced,
    })
}

pub fn verify_model_sha256(file_path: &Path, expected_hex: &str) -> Result<bool> {
    let bytes = std::fs::read(file_path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual = hex::encode(hasher.finalize());
    Ok(actual.eq_ignore_ascii_case(expected_hex))
}

pub fn update_model_status(db: &DbPool, model_id: &str, status: &str, local_path: Option<&str>) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE models SET status = ?1, local_path = COALESCE(?2, local_path), updated_at = ?3 WHERE id = ?4",
        params![status, local_path, &now, model_id],
    )?;
    Ok(())
}

pub fn restore_previous_model_version(db: &DbPool, model_id: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE models
         SET version = COALESCE(previous_version, version),
             previous_version = version,
             updated_at = ?1
         WHERE id = ?2",
        params![&now, model_id],
    )?;
    Ok(())
}

/// The AIs this computer really uses, what each one does and whether it is installed.
pub async fn in_use(ws: &Path) -> Vec<serde_json::Value> {
    use crate::local_llm::{FALLBACK_MODEL, PREFERRED_MODEL, WRITER_MODEL};
    let mut sizes: Vec<(String, u64)> = Vec::new();
    if let Ok(c) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build() {
        if let Ok(r) = c.get("http://127.0.0.1:11434/api/tags").send().await {
            let j: serde_json::Value = r.json().await.unwrap_or_default();
            for m in j["models"].as_array().into_iter().flatten() {
                sizes.push((m["name"].as_str().unwrap_or("").to_string(), m["size"].as_u64().unwrap_or(0) / 1_000_000));
            }
        }
    }
    let size = |id: &str| sizes.iter().find(|(n, _)| n == id || n.strip_suffix(":latest") == Some(id)).map(|s| s.1);
    let row = |id: &str, name: &str, es: &str, en: &str, ok: bool, mb: u64| serde_json::json!({ "id": id, "name": name, "job_es": es, "job_en": en, "installed": ok, "size_mb": mb });
    let mut out = Vec::new();
    for (id, name, es, en) in [
        (WRITER_MODEL, "Gemma 4 12B", "Escribe los guiones, los critica y aprende de tus comentarios", "Writes and criticises scripts, learns from your comments"),
        (PREFERRED_MODEL, "Qwen 3.5 9B", "Mira los videos terminados: es la vista de los auditores", "Watches the finished videos: the auditors' eyes"),
        ("orivon-writer", "Guionista de Orivon", "Tu guionista: el modelo de guiones con lo aprendido de tus videos", "Your writer: the script model plus what it learned from your videos"),
        (FALLBACK_MODEL, "Qwen 2.5 7B", "Suplente para equipos con menos memoria de video", "Stand-in for computers with less video memory"),
    ] {
        let s = size(id);
        out.push(row(id, name, es, en, s.is_some(), s.unwrap_or(0)));
    }
    let v = crate::visuals::status(ws);
    out.push(row("z-image-turbo", "Z-Image-Turbo", "Dibuja las escenas en tu tarjeta gráfica", "Draws the scenes on your graphics card", v.engine_installed && v.models_installed, 0));
    let m = crate::media::status(ws);
    out.push(row("piper", "Piper", "Voces locales rápidas", "Fast local voices", m.piper_installed, 0));
    let c = crate::voiceclone::status(ws);
    out.push(row("chatterbox", "Chatterbox", "Habla con tu voz grabada", "Speaks with your recorded voice", c.engine_ready, 0));
    out
}
