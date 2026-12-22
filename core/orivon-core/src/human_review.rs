use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanReviewInput {
    pub project_id: String,
    pub overall_score: i32,
    pub visual_score: i32,
    pub narrative_score: i32,
    pub audio_score: i32,
    pub voice_score: i32,
    pub pacing_score: i32,
    pub thumbnail_score: i32,
    pub originality_score: i32,
    pub comment: String,
    pub is_permanent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanReviewRecord {
    pub id: String,
    pub project_id: String,
    pub overall_score: i32,
    pub visual_score: i32,
    pub narrative_score: i32,
    pub audio_score: i32,
    pub voice_score: i32,
    pub pacing_score: i32,
    pub thumbnail_score: i32,
    pub originality_score: i32,
    pub comment: String,
    pub parsed_preferences: Vec<String>,
    pub is_permanent: bool,
    pub created_at: String,
}

pub fn parse_natural_preferences(comment: &str) -> Vec<String> {
    let lower = comment.to_lowercase();
    let mut prefs = Vec::new();
    if lower.contains("animacion") || lower.contains("animation") {
        prefs.push("increase_programmatic_or_3d_animation_ratio".into());
    }
    if lower.contains("voz") || lower.contains("voice") || lower.contains("artificial") {
        prefs.push("adjust_voice_expressiveness_and_pause_cadence".into());
    }
    if lower.contains("lento") || lower.contains("slow") || lower.contains("hook") {
        prefs.push("tighten_opening_3s_hook_pacing".into());
    }
    if lower.contains("menos texto") || lower.contains("less text") {
        prefs.push("reduce_onscreen_text_density".into());
    }
    if lower.contains("personaje") || lower.contains("character") {
        prefs.push("increase_vektor_nova_screen_presence".into());
    }
    if prefs.is_empty() && !comment.trim().is_empty() {
        prefs.push("owner_qualitative_observation_recorded".into());
    }
    prefs
}

pub fn submit_human_review(db: &DbPool, input: HumanReviewInput) -> Result<HumanReviewRecord> {
    let clean_comment = security::sanitize_untrusted_input(&input.comment);
    let parsed = parse_natural_preferences(&clean_comment);
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO human_reviews
        (id, project_id, overall_score, visual_score, narrative_score, audio_score,
         voice_score, pacing_score, thumbnail_score, originality_score, comment,
         parsed_preferences_json, is_permanent, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
        params![
            id,
            input.project_id,
            input.overall_score,
            input.visual_score,
            input.narrative_score,
            input.audio_score,
            input.voice_score,
            input.pacing_score,
            input.thumbnail_score,
            input.originality_score,
            clean_comment,
            serde_json::to_string(&parsed)?,
            input.is_permanent as i32,
            &now
        ],
    )?;

    // The comment also reaches the learning system, which turns it into real changes.
    if !clean_comment.trim().is_empty() {
        conn.execute(
            "UPDATE script_examples SET owner_note = ?2, note_learned = 0 WHERE project_id = ?1 AND TRIM(owner_note) <> TRIM(?2)",
            params![input.project_id, clean_comment],
        )?;
    }

    if input.is_permanent {
        for pref in &parsed {
            let lid = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO learnings
                (id, tier, category, title, rule_text, origin, evidence, confidence, context, observed_outcome, created_at)
                 VALUES (?1,'memory_preference','owner_preference',?2,?3,'owner_human_review',?4,0.95,?5,'permanent_owner_directive',?6)",
                params![lid, pref, clean_comment, format!("project:{}", input.project_id), "owner_evaluation", &now],
            )?;
        }
    }

    Ok(HumanReviewRecord {
        id,
        project_id: input.project_id,
        overall_score: input.overall_score,
        visual_score: input.visual_score,
        narrative_score: input.narrative_score,
        audio_score: input.audio_score,
        voice_score: input.voice_score,
        pacing_score: input.pacing_score,
        thumbnail_score: input.thumbnail_score,
        originality_score: input.originality_score,
        comment: clean_comment,
        parsed_preferences: parsed,
        is_permanent: input.is_permanent,
        created_at: now,
    })
}

pub fn list_human_reviews(db: &DbPool) -> Result<Vec<HumanReviewRecord>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, project_id, overall_score, visual_score, narrative_score, audio_score,
                voice_score, pacing_score, thumbnail_score, originality_score, comment,
                parsed_preferences_json, is_permanent, created_at
         FROM human_reviews ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(HumanReviewRecord {
            id: r.get(0)?,
            project_id: r.get(1)?,
            overall_score: r.get(2)?,
            visual_score: r.get(3)?,
            narrative_score: r.get(4)?,
            audio_score: r.get(5)?,
            voice_score: r.get(6)?,
            pacing_score: r.get(7)?,
            thumbnail_score: r.get(8)?,
            originality_score: r.get(9)?,
            comment: r.get(10)?,
            parsed_preferences: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
            is_permanent: r.get::<_, i32>(12)? != 0,
            created_at: r.get(13)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
