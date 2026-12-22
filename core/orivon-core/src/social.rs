use crate::db::DbPool;
use crate::production::ProductionProject;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialCapability {
    pub platform: String,
    pub handle: String,
    pub country: String,
    pub connected: bool,
    pub authorized: bool,
    pub can_publish: bool,
    pub can_schedule: bool,
    pub can_read_comments: bool,
    pub can_reply_comments: bool,
    pub can_read_analytics: bool,
    pub pending_permissions: Vec<String>,
    pub audit_status: String,
    pub rate_limit_note: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingChecklist {
    pub brand_name: String,
    pub country: String,
    pub candidate_handles: Vec<String>,
    pub bio_en: String,
    pub bio_es: String,
    pub human_required_steps: Vec<String>,
}

pub fn generate_vektorlab_onboarding() -> OnboardingChecklist {
    OnboardingChecklist {
        brand_name: crate::brand::name(),
        country: "CR (Costa Rica)".into(),
        candidate_handles: vec![
            format!("@{}", crate::brand::handle()),
            format!("@{}.tv", crate::brand::handle()),
            format!("@{}oficial", crate::brand::handle()),
        ],
        bio_en: "Life, but animated. Sketches, novels and curious things, made in Costa Rica.".into(),
        bio_es: "La vida, pero animada. Sketches, novelas y curiosidades hechas en Costa Rica 🇨🇷 Video nuevo todos los días.".into(),
        human_required_steps: vec![
            "Ingresar correo dedicado del proyecto y verificar código OTP".into(),
            "Completar CAPTCHA / verificación telefónica de la plataforma (Costa Rica +506)".into(),
            "Aceptar términos de servicio y divulgación de contenido asistido por IA".into(),
            "Autorizar permisos oficiales OAuth (YouTube Data/Analytics, Meta Pages/IG, TikTok Content Posting)".into(),
        ],
    }
}

pub fn seed_social_matrix(db: &DbPool) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let (at, page) = (format!("@{}", crate::brand::handle()), crate::brand::name());
    let rows = [
        ("youtube", at.as_str(), serde_json::json!(["youtube.upload", "yt-analytics.readonly", "youtube.force-ssl"]), "oauth_client_not_configured", "10,000 unidades de cuota/día"),
        ("tiktok", at.as_str(), serde_json::json!(["video.publish", "video.upload", "user.info.basic"]), "tiktok_audit_required", "Lectura/respuesta de comentarios restringida en API pública"),
        ("facebook", page.as_str(), serde_json::json!(["pages_manage_posts", "pages_read_engagement", "read_insights"]), "meta_app_review_required", "200 llamadas/hora por token"),
        ("instagram", at.as_str(), serde_json::json!(["instagram_content_publish", "instagram_manage_comments", "instagram_manage_insights"]), "meta_professional_account_required", "25 publicaciones API / 24h"),
    ];
    let conn = db.lock().unwrap();
    for (plat, handle, perms, audit, rate) in rows {
        conn.execute(
            "INSERT OR IGNORE INTO social_accounts
            (platform, handle, country, connected, authorized, can_publish, can_schedule,
             can_read_comments, can_reply_comments, can_read_analytics, pending_permissions_json,
             audit_status, rate_limit_note, updated_at)
             VALUES (?1,?2,'CR',0,0,0,0,0,0,0,?3,?4,?5,?6)",
            params![plat, handle, serde_json::to_string(&perms)?, audit, rate, &now],
        )?;
        // Old placeholder handles (VektorLab, Vórtica) move to the Vórtica ones while the
        // account is not connected; a connected account keeps its real handle.
        conn.execute(
            "UPDATE social_accounts SET handle = ?1, updated_at = ?2
             WHERE platform = ?3 AND connected = 0
               AND (lower(handle) LIKE '%vektorlab%' OR lower(handle) LIKE '%prisma%')",
            params![handle, &now, plat],
        )?;
    }
    Ok(())
}

pub fn list_social_capabilities(db: &DbPool) -> Result<Vec<SocialCapability>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT platform, handle, country, connected, authorized, can_publish, can_schedule,
                can_read_comments, can_reply_comments, can_read_analytics, pending_permissions_json,
                audit_status, rate_limit_note, updated_at
         FROM social_accounts ORDER BY platform",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(SocialCapability {
            platform: r.get(0)?,
            handle: r.get(1)?,
            country: r.get(2)?,
            connected: r.get::<_, i32>(3)? != 0,
            authorized: r.get::<_, i32>(4)? != 0,
            can_publish: r.get::<_, i32>(5)? != 0,
            can_schedule: r.get::<_, i32>(6)? != 0,
            can_read_comments: r.get::<_, i32>(7)? != 0,
            can_reply_comments: r.get::<_, i32>(8)? != 0,
            can_read_analytics: r.get::<_, i32>(9)? != 0,
            pending_permissions: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
            audit_status: r.get(11)?,
            rate_limit_note: r.get(12)?,
            updated_at: r.get(13)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentTriageResult {
    pub sanitized_comment: String,
    pub category: String,
    pub risk_level: String,
    pub escalate_to_owner: bool,
    pub suggested_reply: Option<String>,
}

/// Community Manager triage with strict prompt-injection isolation and risk escalation.
pub fn triage_comment(raw_comment: &str) -> CommentTriageResult {
    let clean = security::sanitize_untrusted_input(raw_comment);
    let lower = clean.to_lowercase();

    let high_risk = ["lawsuit", "copyright", "dmca", "threat", "kill", "dox", "demanda", "amenaza", "private info"]
        .iter()
        .any(|k| lower.contains(k));
    if high_risk {
        return CommentTriageResult {
            sanitized_comment: clean,
            category: "legal_or_safety_escalation".into(),
            risk_level: "high".into(),
            escalate_to_owner: true,
            suggested_reply: None,
        };
    }

    if lower.contains('?') || lower.contains("how") || lower.contains("cómo") || lower.contains("why") {
        return CommentTriageResult {
            sanitized_comment: clean,
            category: "faq_or_curiosity".into(),
            risk_level: "low".into(),
            escalate_to_owner: false,
            suggested_reply: Some("Great question! Tell us what you would like to see animated next.".into()),
        };
    }

    CommentTriageResult {
        sanitized_comment: clean,
        category: "general_feedback".into(),
        risk_level: "low".into(),
        escalate_to_owner: false,
        suggested_reply: Some("Thanks for watching!".into()),
    }
}

/// Exports a ready-to-publish draft bundle when a social platform awaits OAuth authorization or audit.
pub fn export_publish_draft_bundle(
    workspace_dir: &Path,
    project: &ProductionProject,
    platform: &str,
) -> Result<String> {
    let dir = workspace_dir.join("publish_drafts").join(&project.id);
    std::fs::create_dir_all(&dir)?;
    let manifest_path = dir.join(format!("{platform}_draft.json"));
    let video_src = if platform == "youtube" {
        &project.video_16_9_path
    } else {
        &project.video_9_16_path
    };
    let manifest = serde_json::json!({
        "platform": platform,
        "project_id": project.id,
        "title": project.title,
        "ai_disclosure_required": true,
        "video_file": video_src,
        "thumbnail_file": project.thumbnail_path,
        "subtitle_file": project.subtitle_path,
        "status": "awaiting_owner_oauth_or_manual_upload"
    });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    Ok(manifest_path.to_string_lossy().to_string())
}
