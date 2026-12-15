use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvolutionCandidate {
    pub id: String,
    pub target_agent_id: String,
    pub kind: String,
    pub hypothesis: String,
    pub champion_score: f64,
    pub challenger_score: f64,
    pub promoted: bool,
    pub rolled_back: bool,
    pub diff: serde_json::Value,
    pub created_at: String,
}

const IMMUTABLE_DOMAINS: &[&str] = &[
    "security",
    "credentials",
    "permissions",
    "budget",
    "rbac",
    "emergency_stop",
];

/// Champion/Challenger Evolution Engine:
/// - Rejects any attempt to alter security, credentials, permissions, or budgets.
/// - Promotes Challenger only when challenger_score > champion_score + 2.0 (measurable improvement).
pub fn evaluate_challenger(
    db: &DbPool,
    target_agent_id: &str,
    kind: &str,
    hypothesis: &str,
    champion_score: f64,
    challenger_score: f64,
    diff: serde_json::Value,
) -> Result<EvolutionCandidate> {
    let lower_kind = kind.to_lowercase();
    if IMMUTABLE_DOMAINS.iter().any(|d| lower_kind.contains(d)) {
        security::record_audit(
            db,
            "evolution_engine",
            "propose_evolution",
            kind,
            false,
            "Blocked attempt to evolve immutable security/budget domain",
        )?;
        anyhow::bail!("Evolution blocked: '{kind}' is an immutable security/budget domain");
    }

    let promoted = challenger_score >= champion_score + 2.0;
    let rolled_back = !promoted;
    let cand = EvolutionCandidate {
        id: Uuid::new_v4().to_string(),
        target_agent_id: target_agent_id.into(),
        kind: kind.into(),
        hypothesis: hypothesis.into(),
        champion_score,
        challenger_score,
        promoted,
        rolled_back,
        diff,
        created_at: Utc::now().to_rfc3339(),
    };

    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO evolution_candidates
        (id, target_agent_id, kind, hypothesis, champion_score, challenger_score, promoted, rolled_back, diff_json, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            cand.id,
            cand.target_agent_id,
            cand.kind,
            cand.hypothesis,
            cand.champion_score,
            cand.challenger_score,
            cand.promoted as i32,
            cand.rolled_back as i32,
            serde_json::to_string(&cand.diff)?,
            cand.created_at
        ],
    )?;

    if promoted {
        let new_perf = (challenger_score / 100.0).clamp(0.1, 1.0);
        conn.execute(
            "UPDATE agents SET performance_score = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_perf, Utc::now().to_rfc3339(), target_agent_id],
        )?;
    }

    Ok(cand)
}

pub fn rollback_evolution(db: &DbPool, candidate_id: &str) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE evolution_candidates SET promoted = 0, rolled_back = 1 WHERE id = ?1",
            [candidate_id],
        )?;
    }
    security::record_audit(db, "owner", "rollback_evolution", candidate_id, true, "Candidate rolled back")?;
    Ok(())
}

pub fn list_evolutions(db: &DbPool) -> Result<Vec<EvolutionCandidate>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, target_agent_id, kind, hypothesis, champion_score, challenger_score, promoted, rolled_back, diff_json, created_at
         FROM evolution_candidates ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(EvolutionCandidate {
            id: r.get(0)?,
            target_agent_id: r.get(1)?,
            kind: r.get(2)?,
            hypothesis: r.get(3)?,
            champion_score: r.get(4)?,
            challenger_score: r.get(5)?,
            promoted: r.get::<_, i32>(6)? != 0,
            rolled_back: r.get::<_, i32>(7)? != 0,
            diff: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or(serde_json::json!({})),
            created_at: r.get(9)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
