//! What happens after an episode is rendered, the same for every way of producing one (the daily
//! cycle, "Operar ahora", a chosen topic or trend, the test mode): the auditors measure it, the quality
//! score uses their marks, and the company learns from it. Until v0.4.0 only the test mode audited,
//! so the real episodes taught nothing.

use crate::db::DbPool;
use crate::production::ProductionProject;
use crate::quality::QualityReview;
use anyhow::Result;
use std::path::Path;

pub struct Reviewed {
    pub qa: QualityReview,
    pub audit: Result<crate::auditors::AuditReport>,
    /// What was learned or decided, in plain words for the owner.
    pub notes: Vec<String>,
}

pub async fn review_and_learn(db: &DbPool, ws: &Path, proj: &ProductionProject, demo: bool) -> Result<Reviewed> {
    if demo {
        crate::production::set_demo(db, &proj.id, true)?;
    }
    crate::operation::stage("Calidad", "Los auditores revisan el video");
    let audit = crate::auditors::audit_project(db, ws, proj).await;
    let qa = crate::quality::evaluate_project(db, proj, true, crate::quality::threshold(db))?;
    let _ = crate::knowledge::learn_from_review(db, proj, &qa);
    let mut notes = Vec::new();
    if crate::operation::cancel_requested() {
        crate::skills::end_turn();
        return Ok(Reviewed { qa, audit, notes });
    }
    crate::operation::stage("Aprendizaje", "Qué funcionó, qué no y qué cambia en el próximo");
    let skill = proj.script.get("skill").cloned().unwrap_or_default();
    if let (Some(id), Some(rev)) = (skill["id"].as_str(), skill["rev"].as_i64()) {
        let (own, others) = match &audit {
            Ok(a) => {
                let rest: Vec<f64> = a.results.iter().filter(|r| r.auditor != "skill").map(|r| r.score).collect();
                (a.results.iter().find(|r| r.auditor == "skill").map(|r| r.score), (!rest.is_empty()).then(|| rest.iter().sum::<f64>() / rest.len() as f64))
            }
            Err(_) => (None, None),
        };
        let _ = crate::skills::record_run(db, &proj.id, id, rev, demo, own, others, Some(qa.total_score));
        if demo {
            notes.extend(crate::skills::evolve(db, ws).await);
        }
    }
    notes.extend(learn(db, ws).await);
    if let Some(d) = crate::knowledge::maybe_distill(db, ws).await.filter(|d| d.ok) {
        notes.push(format!("Playbook reescrito con {} reglas", d.rules_added));
    }
    crate::skills::end_turn();
    for n in &notes {
        let _ = crate::orchestrator::publish_event(db, "learning.applied", "learning_supervisor", serde_json::json!({ "title": n }));
    }
    Ok(Reviewed { qa, audit, notes })
}

/// The owner's comments that were not read yet, and the verdict on what is being tried.
pub async fn learn(db: &DbPool, ws: &Path) -> Vec<String> {
    let mut out = crate::tuning::learn_pending(db, ws).await;
    out.extend(crate::tuning::evaluate(db));
    out.extend(crate::knowledge::evaluate_rules(db));
    out
}
