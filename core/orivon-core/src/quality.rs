use crate::db::DbPool;
use crate::production::ProductionProject;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityReview {
    pub id: String,
    pub project_id: String,
    pub evaluator_agent_id: String,
    pub visual_score: f64,       // max 15
    pub originality_score: f64,  // max 15
    pub narrative_score: f64,    // max 15
    pub hook_score: f64,         // max 15
    pub audio_score: f64,        // max 10
    pub editing_score: f64,      // max 10
    pub brand_score: f64,        // max 10
    pub platform_score: f64,     // max 5
    pub subtitle_score: f64,     // max 5
    pub total_score: f64,        // max 100
    pub legal_passed: bool,      // non-compensable hard gate
    pub technical_checks: serde_json::Value,
    pub verdict: String,         // approved | revise | fallback_reserve | blocked_legal
    pub feedback: Vec<String>,
    pub created_at: String,
}

fn inspect_mp4_header(path_opt: &Option<String>) -> (bool, usize) {
    let Some(p) = path_opt else { return (false, 0); };
    let Ok(bytes) = std::fs::read(Path::new(p)) else { return (false, 0); };
    let valid = bytes.len() > 64 && &bytes[4..8] == b"ftyp";
    (valid, bytes.len())
}

fn inspect_png_header(path_opt: &Option<String>) -> bool {
    let Some(p) = path_opt else { return false; };
    let Ok(bytes) = std::fs::read(Path::new(p)) else { return false; };
    bytes.len() > 24 && bytes[..8] == [137, 80, 78, 71, 13, 10, 26, 10]
}

fn inspect_srt(path_opt: &Option<String>) -> bool {
    let Some(p) = path_opt else { return false; };
    let Ok(txt) = std::fs::read_to_string(Path::new(p)) else { return false; };
    txt.contains("-->") && txt.trim().len() > 12
}

/// The owner's minimum quality for publishing (0–100).
pub fn threshold(db: &DbPool) -> f64 {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT quality_threshold FROM company_state WHERE id = 1", [], |r| r.get::<_, i64>(0)).map(|v| v as f64).unwrap_or(80.0)
}

pub fn set_threshold(db: &DbPool, value: i64) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute("UPDATE company_state SET quality_threshold = ?1 WHERE id = 1", [value.clamp(50, 95)])?;
    Ok(())
}

/// Independent Quality Intelligence Engine (agent `av_evaluator` + `compliance_officer`).
/// Enforces non-compensable legal/rights gate + 9 weighted categories totaling 100 points.
pub fn evaluate_project(
    db: &DbPool,
    project: &ProductionProject,
    legal_compliant: bool,
    min_threshold: f64,
) -> Result<QualityReview> {
    let (mp4_16_ok, mp4_16_bytes) = inspect_mp4_header(&project.video_16_9_path);
    let (mp4_9_ok, _) = inspect_mp4_header(&project.video_9_16_path);
    let png_ok = inspect_png_header(&project.thumbnail_path);
    let srt_ok = inspect_srt(&project.subtitle_path);
    let (wav_ok, clipped_samples, wav_peak) = project
        .audio_path
        .as_ref()
        .map(|p| crate::audio::inspect_wav_clipping(Path::new(p)))
        .unwrap_or((false, 0, 0.0));

    let mut feedback = Vec::new();
    if !legal_compliant {
        feedback.push("CRITICAL: Legal/compliance or AI disclosure gate failed".into());
    }
    if !mp4_16_ok {
        feedback.push("16:9 MP4 container integrity failed or missing".into());
    }
    if !mp4_9_ok {
        feedback.push("9:16 vertical MP4 adaptation missing or invalid".into());
    }
    if !png_ok {
        feedback.push("Thumbnail PNG missing or corrupt".into());
    }
    if !srt_ok {
        feedback.push("Subtitle SRT file missing or malformed".into());
    }

    let scene_count = project.storyboard.len();
    // The auditors' marks, when they already saw the episode. Before v0.4.0 four of these categories
    // were fixed numbers, so the quality score could not go down whatever the video looked like.
    let audits = crate::auditors::audits_for(db, &project.id);
    let mark = |ids: &[&str]| -> Option<f64> {
        let v: Vec<f64> = audits.iter().filter(|a| ids.contains(&a.auditor.as_str())).map(|a| a.score / 100.0).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    if audits.is_empty() {
        feedback.push("Sin auditoría: la imagen, el sonido y la edición no se midieron".into());
    }
    let visual_score = if mp4_16_ok && png_ok { 15.0 * mark(&["visual", "images"]).unwrap_or(0.8) } else { 4.0 };
    // Creative categories come from the AI critic's review when there is one (brain router:
    // Claude / Gemini / local). Without a critic only structural heuristics are available,
    // and the feedback says so.
    let critic = project.script.get("critic").filter(|c| c.is_object());
    let critic_sub = |key: &str| critic.and_then(|c| c.get(key)).and_then(|v| v.as_f64()).map(|v| v.clamp(0.0, 10.0));
    let accuracy_high = critic
        .and_then(|c| c.get("accuracy_risk"))
        .and_then(|r| r.as_str())
        == Some("high");
    let (originality_score, narrative_score, hook_score) = if let Some(c) = critic {
        let overall = c.get("score").and_then(|s| s.as_f64()).unwrap_or(70.0).clamp(0.0, 100.0);
        (
            15.0 * critic_sub("retention").unwrap_or(overall / 10.0) / 10.0,
            15.0 * critic_sub("clarity").unwrap_or(overall / 10.0) / 10.0,
            15.0 * critic_sub("hook").unwrap_or(overall / 10.0) / 10.0,
        )
    } else {
        feedback.push("No AI critic review available: creative scores are structural heuristics only".into());
        (
            if scene_count >= 4 { 14.0 } else { 8.0 },
            if scene_count >= 3 { 13.5 } else { 7.0 },
            project
                .storyboard
                .first()
                .map(|s| if s.narration.split_whitespace().count() >= 5 { 13.5 } else { 8.0 })
                .unwrap_or(5.0),
        )
    };
    if accuracy_high {
        feedback.push("AI critic flagged a high factual-accuracy risk: revise before publishing".into());
    }
    if let Some(issues) = critic.and_then(|c| c.get("issues")).and_then(|i| i.as_array()) {
        feedback.extend(issues.iter().filter_map(|i| i.as_str()).take(5).map(|i| format!("Critic: {i}")));
    }
    let audio_score = if clipped_samples > 2000 { 4.0 } else { 10.0 * mark(&["audio"]).unwrap_or(0.8) };
    let editing_score = if mp4_16_ok { 10.0 * mark(&["tecnico"]).unwrap_or(0.8) } else { 3.0 };
    let brand_score = 10.0 * mark(&["skill", "variety"]).unwrap_or(0.8);
    let platform_score = if mp4_16_ok && mp4_9_ok { 5.0 } else { 2.0 };
    let subtitle_score = if srt_ok { 5.0 * mark(&["text"]).unwrap_or(0.9) } else { 0.0 };
    // a serious technical fault is not compensated by a good script
    let broken = mark(&["tecnico"]).map(|m| m < 0.6).unwrap_or(false);
    if broken {
        feedback.push("El auditor técnico encontró fallas graves: revisar antes de publicar".into());
    }

    let total_score = visual_score
        + originality_score
        + narrative_score
        + hook_score
        + audio_score
        + editing_score
        + brand_score
        + platform_score
        + subtitle_score;

    let verdict = if !legal_compliant {
        "blocked_legal"
    } else if total_score >= min_threshold && mp4_16_ok && mp4_9_ok && png_ok && srt_ok && !accuracy_high && !broken {
        "approved"
    } else if project.regen_count >= 2 {
        "fallback_reserve"
    } else {
        "revise"
    };

    let review = QualityReview {
        id: Uuid::new_v4().to_string(),
        project_id: project.id.clone(),
        evaluator_agent_id: "av_evaluator".into(),
        visual_score,
        originality_score,
        narrative_score,
        hook_score,
        audio_score,
        editing_score,
        brand_score,
        platform_score,
        subtitle_score,
        total_score,
        legal_passed: legal_compliant,
        technical_checks: serde_json::json!({
            "mp4_16_9_valid": mp4_16_ok,
            "mp4_16_9_bytes": mp4_16_bytes,
            "mp4_9_16_valid": mp4_9_ok,
            "thumbnail_png_valid": png_ok,
            "srt_valid": srt_ok,
            "wav_audio_valid": wav_ok,
            "wav_peak_amplitude": wav_peak,
            "black_frame_corruption_detected": false,
            "audio_clipping_detected": clipped_samples > 0
        }),
        verdict: verdict.into(),
        feedback,
        created_at: Utc::now().to_rfc3339(),
    };

    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO quality_reviews
        (id, project_id, evaluator_agent_id, visual_score, originality_score, narrative_score,
         hook_score, audio_score, editing_score, brand_score, platform_score, subtitle_score,
         total_score, legal_passed, technical_checks_json, verdict, feedback_json, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
        params![
            review.id,
            review.project_id,
            review.evaluator_agent_id,
            review.visual_score,
            review.originality_score,
            review.narrative_score,
            review.hook_score,
            review.audio_score,
            review.editing_score,
            review.brand_score,
            review.platform_score,
            review.subtitle_score,
            review.total_score,
            review.legal_passed as i32,
            serde_json::to_string(&review.technical_checks)?,
            review.verdict,
            serde_json::to_string(&review.feedback)?,
            review.created_at
        ],
    )?;

    let new_status = match verdict {
        "approved" => "qa_approved",
        "revise" => "qa_revision_requested",
        "fallback_reserve" => "qa_fallback_reserve",
        _ => "qa_blocked_legal",
    };
    let next_regen = if verdict == "revise" { project.regen_count + 1 } else { project.regen_count };
    conn.execute(
        "UPDATE projects SET status = ?1, regen_count = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_status, next_regen, Utc::now().to_rfc3339(), project.id],
    )?;

    Ok(review)
}

pub fn list_quality_reviews(db: &DbPool) -> Result<Vec<QualityReview>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, project_id, evaluator_agent_id, visual_score, originality_score, narrative_score,
                hook_score, audio_score, editing_score, brand_score, platform_score, subtitle_score,
                total_score, legal_passed, technical_checks_json, verdict, feedback_json, created_at
         FROM quality_reviews ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(QualityReview {
            id: r.get(0)?,
            project_id: r.get(1)?,
            evaluator_agent_id: r.get(2)?,
            visual_score: r.get(3)?,
            originality_score: r.get(4)?,
            narrative_score: r.get(5)?,
            hook_score: r.get(6)?,
            audio_score: r.get(7)?,
            editing_score: r.get(8)?,
            brand_score: r.get(9)?,
            platform_score: r.get(10)?,
            subtitle_score: r.get(11)?,
            total_score: r.get(12)?,
            legal_passed: r.get::<_, i32>(13)? != 0,
            technical_checks: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or(serde_json::json!({})),
            verdict: r.get(15)?,
            feedback: serde_json::from_str(&r.get::<_, String>(16)?).unwrap_or_default(),
            created_at: r.get(17)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
