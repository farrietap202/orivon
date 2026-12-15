use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LearningTier {
    MemoryRetrieval,
    ProcedureOptimization,
    PromptImprovement,
    StatisticalOptimization,
    ParameterTuning,
    RealModelTraining,
}

impl LearningTier {
    pub fn as_str(&self) -> &'static str {
        match self {
            LearningTier::MemoryRetrieval => "memory_retrieval",
            LearningTier::ProcedureOptimization => "procedure_optimization",
            LearningTier::PromptImprovement => "prompt_improvement",
            LearningTier::StatisticalOptimization => "statistical_optimization",
            LearningTier::ParameterTuning => "parameter_tuning",
            LearningTier::RealModelTraining => "real_model_training",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningEntry {
    pub id: String,
    pub tier: String,
    pub category: String,
    pub title: String,
    pub rule_text: String,
    pub origin: String,
    pub evidence: String,
    pub confidence: f64,
    pub context: String,
    pub observed_outcome: String,
    pub created_at: String,
}

pub fn record_learning(
    db: &DbPool,
    tier: LearningTier,
    category: &str,
    title: &str,
    rule_text: &str,
    origin: &str,
    evidence: &str,
    confidence: f64,
    context: &str,
    observed_outcome: &str,
) -> Result<LearningEntry> {
    // Strictly block training local weights from Claude or Gemini outputs without explicit rights
    let low_origin = origin.to_lowercase();
    if tier == LearningTier::RealModelTraining && (low_origin.contains("claude") || low_origin.contains("gemini")) {
        anyhow::bail!("Policy violation: third-party LLM outputs cannot be used for real_model_training / distillation");
    }

    let entry = LearningEntry {
        id: Uuid::new_v4().to_string(),
        tier: tier.as_str().into(),
        category: category.into(),
        title: title.into(),
        rule_text: rule_text.into(),
        origin: origin.into(),
        evidence: evidence.into(),
        confidence: confidence.clamp(0.0, 1.0),
        context: context.into(),
        observed_outcome: observed_outcome.into(),
        created_at: Utc::now().to_rfc3339(),
    };
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO learnings
        (id, tier, category, title, rule_text, origin, evidence, confidence, context, observed_outcome, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            entry.id,
            entry.tier,
            entry.category,
            entry.title,
            entry.rule_text,
            entry.origin,
            entry.evidence,
            entry.confidence,
            entry.context,
            entry.observed_outcome,
            entry.created_at,
        ],
    )?;
    Ok(entry)
}

pub fn list_learnings(db: &DbPool) -> Result<Vec<LearningEntry>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, tier, category, title, rule_text, origin, evidence, confidence, context, observed_outcome, created_at
         FROM learnings ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(LearningEntry {
            id: r.get(0)?,
            tier: r.get(1)?,
            category: r.get(2)?,
            title: r.get(3)?,
            rule_text: r.get(4)?,
            origin: r.get(5)?,
            evidence: r.get(6)?,
            confidence: r.get(7)?,
            context: r.get(8)?,
            observed_outcome: r.get(9)?,
            created_at: r.get(10)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
