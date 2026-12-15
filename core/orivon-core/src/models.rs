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
