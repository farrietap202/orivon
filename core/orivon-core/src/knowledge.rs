//! Phase 3 — the company learns from every episode.
//!
//! Three layers, all in-context: no model weights are trained on Claude/Gemini output
//! (see `learning::record_learning`, which still blocks that).
//!
//! 1. **Example memory** (`script_examples`): every script with who wrote it, the critic's
//!    review, the QA verdict, the owner's rating and — once metrics exist — real performance.
//! 2. **Playbook** (`learnings`, tier `prompt_improvement`, category `playbook:*`): every few
//!    episodes the brain distills concrete rules from the best and worst examples and the
//!    critic's recurring issues. Old rules are deactivated, not deleted.
//! 3. **Injection**: `context_for` hands the active playbook plus the most similar strong
//!    examples to the strategy director, the scriptwriter and the critic — whichever provider
//!    answers (Claude, Gemini or local) works from the house's accumulated experience.
//!
//! On top of that, `build_local_model` bakes the playbook and a few exemplary scripts into a
//! custom Ollama model (`orivon-writer`), so the local AI writes "the house way" even offline.
use crate::brain::{self, BrainRequest, TaskKind};
use crate::db::DbPool;
use crate::learning::{self, LearningTier};
use crate::production::ProductionProject;
use crate::quality::QualityReview;
use crate::{security, vector_store};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

pub const LOCAL_MODEL_NAME: &str = "orivon-writer";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeConfig {
    /// Inject playbook + examples into agent prompts.
    pub inject_enabled: bool,
    /// Distill new rules after this many new examples (0 = manual only).
    pub distill_every: u32,
    pub max_rules: u32,
    pub examples_in_prompt: u32,
    /// Rebuild `orivon-writer` in Ollama after each distillation.
    pub auto_build_local_model: bool,
    /// Base model for `orivon-writer`.
    pub local_base_model: String,
    /// Two local models: Gemma 4 writes and learns, Qwen 3.5 looks at the videos.
    pub two_models: bool,
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        Self {
            inject_enabled: true,
            distill_every: 5,
            max_rules: 10,
            examples_in_prompt: 2,
            auto_build_local_model: true,
            local_base_model: crate::local_llm::PREFERRED_MODEL.into(),
            two_models: true,
        }
    }
}

pub fn get_config(db: &DbPool) -> KnowledgeConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT knowledge_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    let mut cfg: KnowledgeConfig = serde_json::from_str(&raw).unwrap_or_default();
    // Upgrade installs that still point at the old default base model.
    if cfg.local_base_model == crate::local_llm::FALLBACK_MODEL {
        cfg.local_base_model = crate::local_llm::PREFERRED_MODEL.into();
    }
    // the writer model takes over when it is installed and fits; switching it off goes back
    let (eyes, writer) = (crate::local_llm::PREFERRED_MODEL, crate::local_llm::WRITER_MODEL);
    if cfg.two_models && cfg.local_base_model == eyes && crate::local_llm::writer_ready() {
        cfg.local_base_model = writer.into();
    } else if cfg.local_base_model == writer && !(cfg.two_models && crate::local_llm::writer_ready()) {
        cfg.local_base_model = eyes.into();
    }
    if let Ok(mut hint) = BASE_MODEL_HINT.lock() {
        *hint = Some(cfg.local_base_model.clone());
    }
    cfg
}

/// Base model used when the house model is unavailable (no DB handle in the local provider).
pub fn get_config_base_model() -> String {
    BASE_MODEL_HINT.lock().map(|s| s.clone()).unwrap_or_default().unwrap_or_else(|| KnowledgeConfig::default().local_base_model)
}
static BASE_MODEL_HINT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn set_config(db: &DbPool, cfg: &KnowledgeConfig, actor: &str) -> Result<KnowledgeConfig> {
    let mut c = cfg.clone();
    c.distill_every = c.distill_every.min(100);
    c.max_rules = c.max_rules.clamp(3, 25);
    c.examples_in_prompt = c.examples_in_prompt.min(4);
    if c.local_base_model.trim().is_empty() {
        c.local_base_model = KnowledgeConfig::default().local_base_model;
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET knowledge_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_knowledge_config", "knowledge", true, &serde_json::to_string(&c)?)?;
    Ok(c)
}

// ---------------------------------------------------------------------------------------------
// Example memory
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptExample {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub pillar: String,
    pub language: String,
    pub narration: Vec<String>,
    pub writer: String,
    pub critic_score: Option<f64>,
    pub hook_score: Option<f64>,
    pub accuracy_risk: Option<String>,
    pub critic_issues: Vec<String>,
    pub qa_total: f64,
    pub qa_verdict: String,
    /// 0–100 from real platform metrics, when collected.
    pub perf_score: Option<f64>,
    /// 1 = owner liked it, -1 = owner rejected it.
    pub owner_rating: Option<i64>,
    pub created_at: String,
    /// 1–5 stars from the owner (desktop or phone), the strongest learning signal.
    #[serde(default)]
    pub owner_stars: Option<i64>,
    #[serde(default)]
    pub owner_note: String,
}

impl ScriptExample {
    /// Single ranking signal: owner rating > real performance > critic > QA.
    pub fn strength(&self) -> f64 {
        let mut s = self.critic_score.unwrap_or(self.qa_total.min(100.0) * 0.8);
        if let Some(p) = self.perf_score {
            s = 0.4 * s + 0.6 * p;
        }
        if let Some(st) = self.owner_stars {
            // 5★ → +25, 4★ → +12, 3★ → 0, 2★ → −25, 1★ → −50
            return s + match st { 5 => 25.0, 4 => 12.0, 3 => 0.0, 2 => -25.0, _ => -50.0 };
        }
        match self.owner_rating {
            Some(r) if r > 0 => s + 25.0,
            Some(r) if r < 0 => s - 50.0,
            _ => s,
        }
    }
    fn script_text(&self) -> String {
        self.narration.join("\n")
    }
    /// Only well written episodes are shown to the writer, unless the owner loved them.
    fn teaches_well(&self) -> bool {
        self.owner_stars.map(|s| s >= 4).unwrap_or(false) || crate::skill_check::is_clean_prose(&self.narration.join(" "))
    }
}

fn critic_of(proj: &ProductionProject) -> Option<&serde_json::Value> {
    proj.script.get("critic").filter(|c| c.is_object())
}

/// Stores the episode as an example. Called after every QA review (API and autonomous loop).
/// Returns the number of examples added since the last distillation.
pub fn learn_from_review(db: &DbPool, proj: &ProductionProject, qa: &QualityReview) -> Result<u32> {
    let critic = critic_of(proj);
    let num = |k: &str| critic.and_then(|c| c.get(k)).and_then(|v| v.as_f64());
    let issues: Vec<String> = critic
        .and_then(|c| c.get("issues"))
        .and_then(|i| i.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).take(6).collect())
        .unwrap_or_default();
    let narration: Vec<String> = proj.storyboard.iter().map(|s| s.narration.clone()).collect();
    let writer = proj.script.get("writer").and_then(|w| w.as_str()).unwrap_or("template").to_string();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO script_examples
             (id, project_id, title, pillar, language, narration_json, writer, critic_score, hook_score, accuracy_risk,
              critic_issues_json, qa_total, qa_verdict, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(project_id) DO UPDATE SET narration_json = excluded.narration_json, writer = excluded.writer,
               critic_score = excluded.critic_score, hook_score = excluded.hook_score, accuracy_risk = excluded.accuracy_risk,
               critic_issues_json = excluded.critic_issues_json, qa_total = excluded.qa_total, qa_verdict = excluded.qa_verdict",
            params![
                uuid::Uuid::new_v4().to_string(),
                proj.id,
                proj.title,
                proj.pillar,
                proj.language,
                serde_json::to_string(&narration)?,
                writer,
                num("score"),
                num("hook"),
                critic.and_then(|c| c.get("accuracy_risk")).and_then(|r| r.as_str()),
                serde_json::to_string(&issues)?,
                qa.total_score,
                qa.verdict,
                Utc::now().to_rfc3339(),
            ],
        )?;
    }
    let _ = vector_store::index_document(db, "examples", &proj.id, &format!("{} — {}", proj.title, narration.join(" ")));
    Ok(examples_since_last_distill(db))
}

fn row_to_example(r: &rusqlite::Row) -> rusqlite::Result<ScriptExample> {
    let narr: String = r.get(5)?;
    let issues: String = r.get(10)?;
    Ok(ScriptExample {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        pillar: r.get(3)?,
        language: r.get(4)?,
        narration: serde_json::from_str(&narr).unwrap_or_default(),
        writer: r.get(6)?,
        critic_score: r.get(7)?,
        hook_score: r.get(8)?,
        accuracy_risk: r.get(9)?,
        critic_issues: serde_json::from_str(&issues).unwrap_or_default(),
        qa_total: r.get(11)?,
        qa_verdict: r.get(12)?,
        perf_score: r.get(13)?,
        owner_rating: r.get(14)?,
        created_at: r.get(15)?,
        owner_stars: r.get(16)?,
        owner_note: r.get::<_, Option<String>>(17)?.unwrap_or_default(),
    })
}

const EXAMPLE_COLS: &str = "id, project_id, title, pillar, language, narration_json, writer, critic_score, hook_score, accuracy_risk,
     critic_issues_json, qa_total, qa_verdict, perf_score, owner_rating, created_at, owner_stars, owner_note";

pub fn list_examples(db: &DbPool, limit: usize) -> Result<Vec<ScriptExample>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(&format!("SELECT {EXAMPLE_COLS} FROM script_examples ORDER BY created_at DESC LIMIT ?1"))?;
    let rows = stmt.query_map([limit as i64], row_to_example)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn rate_example(db: &DbPool, project_id: &str, rating: i64) -> Result<()> {
    let r = rating.clamp(-1, 1);
    let conn = db.lock().unwrap();
    let n = conn.execute(
        "UPDATE script_examples SET owner_rating = ?2 WHERE project_id = ?1",
        params![project_id, if r == 0 { None } else { Some(r) }],
    )?;
    anyhow::ensure!(n > 0, "No example for that project");
    Ok(())
}

/// Owner rating from 1 to 5 stars plus an optional comment. The comment reaches every agent
/// through the context ("COMENTARIOS DEL DUEÑO") until newer ones replace it.
pub fn rate_stars(db: &DbPool, project_id: &str, stars: i64, note: &str) -> Result<()> {
    let st = stars.clamp(1, 5);
    let legacy = if st >= 4 { Some(1) } else if st <= 2 { Some(-1) } else { None };
    let conn = db.lock().unwrap();
    let n = conn.execute(
        "UPDATE script_examples SET note_learned = CASE WHEN TRIM(owner_note) = TRIM(?3) THEN note_learned ELSE 0 END, owner_stars = ?2, owner_note = ?3, owner_rating = ?4 WHERE project_id = ?1",
        params![project_id, st, note.trim(), legacy],
    )?;
    anyhow::ensure!(n > 0, "Ese episodio todavía no tiene revisión de calidad");
    Ok(())
}

/// The owner's recent comments as a bullet list (for the skill editor).
pub fn owner_notes_text(db: &DbPool, n: usize) -> String {
    let notes = recent_owner_notes(db, n);
    if notes.is_empty() {
        return "(sin comentarios todavía)".into();
    }
    notes.into_iter().map(|(t, s, note)| format!("- «{t}» ({s}★): {note}\n")).collect()
}

fn recent_owner_notes(db: &DbPool, n: usize) -> Vec<(String, i64, String)> {
    let conn = db.lock().unwrap();
    let Ok(mut stmt) = conn.prepare(
        "SELECT title, COALESCE(owner_stars, 0), owner_note FROM script_examples
         WHERE TRIM(COALESCE(owner_note, '')) != '' ORDER BY created_at DESC LIMIT ?1",
    ) else {
        return vec![];
    };
    stmt.query_map([n as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
}

/// Turns collected platform metrics into a 0–100 performance score per example:
/// retention (60%) and views relative to the channel's median (40%).
pub fn refresh_performance(db: &DbPool) -> Result<usize> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT project_id, MAX(COALESCE(views,0)), AVG(avg_retention) FROM metrics_windows GROUP BY project_id",
    )?;
    let rows: Vec<(String, i64, Option<f64>)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Ok(0);
    }
    let mut views: Vec<i64> = rows.iter().map(|r| r.1).filter(|v| *v > 0).collect();
    views.sort_unstable();
    let median = views.get(views.len() / 2).copied().unwrap_or(0).max(1) as f64;
    let mut n = 0;
    for (pid, v, ret) in rows {
        let view_part = (100.0 * v as f64 / (2.0 * median)).min(100.0);
        let score = match ret {
            // Accept 0–1 or 0–100 retention values.
            Some(r) => 0.6 * if r <= 1.0 { r * 100.0 } else { r.min(100.0) } + 0.4 * view_part,
            None => view_part,
        };
        n += conn.execute("UPDATE script_examples SET perf_score = ?2 WHERE project_id = ?1", params![pid, score])?;
    }
    Ok(n)
}

fn examples_since_last_distill(db: &DbPool) -> u32 {
    let conn = db.lock().unwrap();
    let last: String = conn
        .query_row("SELECT knowledge_last_distill_at FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_default();
    conn.query_row("SELECT COUNT(*) FROM script_examples WHERE created_at > ?1", [last], |r| r.get::<_, u32>(0))
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// Playbook
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybookRule {
    pub id: String,
    pub area: String,
    pub rule: String,
    pub evidence: String,
    pub confidence: f64,
    pub origin: String,
    pub active: bool,
    pub created_at: String,
    /// Episodes that asked for it, and what happened after applying it.
    #[serde(default)]
    pub hits: i64,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub outcome: String,
}

pub fn playbook(db: &DbPool, include_inactive: bool) -> Result<Vec<PlaybookRule>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, category, rule_text, evidence, confidence, origin, active, created_at, hits, result, observed_outcome FROM learnings
         WHERE category LIKE 'playbook:%' AND (?1 OR active = 1)
         ORDER BY active DESC, confidence DESC, created_at DESC LIMIT 200",
    )?;
    let rows = stmt
        .query_map([include_inactive], |r| {
            let cat: String = r.get(1)?;
            Ok(PlaybookRule {
                id: r.get(0)?,
                area: cat.trim_start_matches("playbook:").to_string(),
                rule: r.get(2)?,
                evidence: r.get(3)?,
                confidence: r.get(4)?,
                origin: r.get(5)?,
                active: r.get::<_, i64>(6)? == 1,
                created_at: r.get(7)?,
                hits: r.get(8)?,
                result: r.get(9)?,
                outcome: r.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn set_rule_active(db: &DbPool, id: &str, active: bool) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute(
        "UPDATE learnings SET active = ?2 WHERE id = ?1 AND category LIKE 'playbook:%'",
        params![id, active as i64],
    )?;
    anyhow::ensure!(n > 0, "Rule not found");
    Ok(())
}

/// Rules of older versions that the writer no longer receives stop being shown as active.
pub fn retire_unusable(db: &DbPool) {
    let conn = db.lock().unwrap();
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT id, rule_text FROM learnings WHERE active = 1 AND category LIKE 'playbook:%' AND origin NOT LIKE 'owner%'")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    for (id, rule) in rows.iter().filter(|(_, r)| !usable_rule(r)) {
        let _ = conn.execute("UPDATE learnings SET active = 0 WHERE id = ?1", [id]);
        tracing::info!("regla retirada: {rule}");
    }
}

/// A rule the team can follow: not a colour, mascot or signature (each episode has its own), not an
/// effect the renderer already applies by itself, not a number the skill already measures.
pub fn usable_rule(r: &str) -> bool {
    let l = r.to_lowercase();
    let n = l.split_whitespace().count();
    let banned = [
        "azul noche", "paleta", "fondo ", "#0", "#1", "#e", "#f", "@usuario", "firma", "crash zoom", "crash zooms", "blanco roto", "gradiente", "vorti", "mascota", "píldora", "pildora", "tercio superior",
        "6 escenas", "seis escenas", "contador", "✓", "ppm", "p.m.", "lufs", "p/s", "segundo 5", "segundo 4", "karaoke", "%", "flat design", "pixel art", "estilo artístico", "estilo visual", "técnica de dibujo", "motor de voz", "según referencia",
    ];
    (4..=45).contains(&n) && !banned.iter().any(|b| l.contains(b))
}

fn stems(s: &str) -> std::collections::HashSet<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(|w| w.chars().take(6).collect()).collect()
}

/// Two rules that say the same with other words.
pub fn same_rule(a: &str, b: &str) -> bool {
    let (x, y) = (stems(a), stems(b));
    let min = x.len().min(y.len());
    min > 0 && x.intersection(&y).count() * 10 >= min * 6
}

/// A rule learned from a comment of the owner. False when it was already known.
pub fn add_learned_owner_rule(db: &DbPool, area: &str, rule: &str, title: &str, note: &str) -> bool {
    if playbook(db, false).unwrap_or_default().iter().any(|r| same_rule(&r.rule, rule)) {
        return false;
    }
    learning::record_learning(
        db,
        LearningTier::PromptImprovement,
        &format!("playbook:{area}"),
        "Aprendido de tu comentario",
        rule.trim(),
        "owner:comentario",
        &format!("«{title}»: {note}"),
        1.0,
        "playbook",
        "",
    )
    .is_ok()
}

/// A fix proposed by an auditor. It becomes a rule when a second episode asks for the same thing;
/// one that was tried and did not help is not accepted again. Returns true when it becomes active.
pub fn propose_rule(db: &DbPool, auditor: &str, rule: &str, score: f64, title: &str) -> bool {
    if !usable_rule(rule) {
        return false;
    }
    let origin = format!("auditor:{auditor}");
    let known: Vec<(String, String, i64, i64, String, String)> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT id, rule_text, active, hits, result, evidence FROM learnings WHERE origin = ?1 ORDER BY created_at DESC LIMIT 60")
            .and_then(|mut st| st.query_map([&origin], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    };
    let now = Utc::now().to_rfc3339();
    if let Some((id, _, active, hits, result, evidence)) = known.iter().find(|k| same_rule(&k.1, rule)) {
        if *active == 1 || result == "no_ayudo" || evidence.contains(title) {
            return false;
        }
        let conn = db.lock().unwrap();
        // at most two active rules per auditor: the oldest makes room
        let _ = conn.execute(
            "UPDATE learnings SET active = 0 WHERE id IN (SELECT id FROM learnings WHERE origin = ?1 AND active = 1 ORDER BY applied_at DESC LIMIT -1 OFFSET 1)",
            [&origin],
        );
        let baseline: Option<f64> = conn
            .query_row("SELECT AVG(score) FROM (SELECT score FROM audits WHERE auditor = ?1 ORDER BY created_at DESC LIMIT 3)", [auditor], |r| r.get(0))
            .unwrap_or(None);
        let _ = conn.execute(
            "UPDATE learnings SET active = 1, hits = ?2, baseline = ?3, applied_at = ?4, confidence = 0.75, evidence = ?5 WHERE id = ?1",
            params![id, hits + 1, baseline, now, format!("{evidence}; «{title}» ({score:.0}/100)")],
        );
        return true;
    }
    if let Ok(e) = learning::record_learning(db, LearningTier::PromptImprovement, &format!("playbook:{auditor}"), "Regla del auditor", rule, &origin, &format!("«{title}» ({score:.0}/100)"), 0.5, "playbook", "") {
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE learnings SET active = 0 WHERE id = ?1", [e.id]);
    }
    false
}

/// Four audited episodes after a rule started: keep it if its auditor scores at least the same,
/// retire it otherwise. This is what makes the playbook improve instead of only changing.
pub fn evaluate_rules(db: &DbPool) -> Vec<String> {
    let rows: Vec<(String, String, String, Option<f64>, String)> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT id, rule_text, origin, baseline, applied_at FROM learnings WHERE origin LIKE 'auditor:%' AND active = 1 AND result = '' AND applied_at <> ''")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for (id, rule, origin, baseline, applied) in rows {
        let auditor = origin.trim_start_matches("auditor:").to_string();
        let conn = db.lock().unwrap();
        let (n, after): (i64, Option<f64>) = conn
            .query_row(
                "SELECT COUNT(*), AVG(score) FROM (SELECT score FROM audits WHERE auditor = ?1 AND created_at > ?2 ORDER BY created_at LIMIT 4)",
                params![auditor, applied],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or((0, None));
        let (4.., Some(after)) = (n, after) else { continue };
        let good = baseline.map(|b| after >= b - 1.0).unwrap_or(true);
        let _ = conn.execute(
            "UPDATE learnings SET result = ?2, active = ?3, confidence = ?4, observed_outcome = ?5 WHERE id = ?1",
            params![
                id,
                if good { "funciona" } else { "no_ayudo" },
                good as i64,
                if good { 0.9 } else { 0.2 },
                format!("{} → {after:.0} en 4 episodios", baseline.map(|b| format!("{b:.0}")).unwrap_or("—".into()))
            ],
        );
        out.push(format!("Regla {}: «{}»", if good { "comprobada" } else { "descartada, no ayudó" }, rule.chars().take(90).collect::<String>()));
    }
    out
}

/// Adds a rule written by the owner (highest confidence, never auto-deactivated).
pub fn add_owner_rule(db: &DbPool, area: &str, rule: &str) -> Result<PlaybookRule> {
    anyhow::ensure!(!rule.trim().is_empty(), "Empty rule");
    let area = if area.trim().is_empty() { "general" } else { area.trim() };
    let e = learning::record_learning(
        db,
        LearningTier::PromptImprovement,
        &format!("playbook:{area}"),
        "Regla del dueño",
        rule.trim(),
        "owner",
        "Escrita por el dueño",
        1.0,
        "playbook",
        "",
    )?;
    Ok(PlaybookRule {
        id: e.id,
        area: area.into(),
        rule: e.rule_text,
        evidence: e.evidence,
        confidence: 1.0,
        origin: "owner".into(),
        active: true,
        created_at: e.created_at,
        hits: 1,
        result: String::new(),
        outcome: String::new(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistillReport {
    pub ok: bool,
    pub provider: String,
    pub rules_added: usize,
    pub rules_retired: usize,
    pub examples_used: usize,
    pub local_model: Option<String>,
    pub message: String,
}

/// Asks the brain to rewrite the playbook from the evidence collected so far.
pub async fn distill(db: &DbPool, workspace_dir: &Path) -> DistillReport {
    let cfg = get_config(db);
    let _ = refresh_performance(db);
    let mut examples = list_examples(db, 60).unwrap_or_default();
    let fail = |msg: &str| DistillReport {
        ok: false,
        provider: String::new(),
        rules_added: 0,
        rules_retired: 0,
        examples_used: 0,
        local_model: None,
        message: msg.into(),
    };
    if examples.len() < 3 {
        return fail("Se necesitan al menos 3 episodios para destilar lecciones");
    }
    examples.sort_by(|a, b| b.strength().partial_cmp(&a.strength()).unwrap_or(std::cmp::Ordering::Equal));
    let best: Vec<&ScriptExample> = examples.iter().take(4).collect();
    let worst: Vec<&ScriptExample> = examples.iter().rev().take(3).filter(|w| !best.iter().any(|b| b.id == w.id)).collect();
    let mut issue_counts: std::collections::BTreeMap<String, u32> = Default::default();
    for e in &examples {
        for i in &e.critic_issues {
            *issue_counts.entry(i.to_lowercase()).or_default() += 1;
        }
    }
    let mut issues: Vec<(String, u32)> = issue_counts.into_iter().collect();
    issues.sort_by(|a, b| b.1.cmp(&a.1));
    let current = playbook(db, false).unwrap_or_default();

    let fmt = |e: &&ScriptExample| {
        format!(
            "- \"{}\" (crítico {:?}, rendimiento {:?}, dueño {:?})\n{}",
            e.title,
            e.critic_score,
            e.perf_score.map(|p| p.round()),
            e.owner_rating,
            e.narration.iter().map(|n| format!("    · {n}")).collect::<Vec<_>>().join("\n")
        )
    };
    let prompt = format!(
        "REGLAS ACTUALES:\n{}\n\nMEJORES EPISODIOS:\n{}\n\nPEORES EPISODIOS:\n{}\n\nPROBLEMAS QUE MÁS REPITE EL CRÍTICO:\n{}\n\n\
         Escribe el playbook actualizado: máximo {} reglas concretas y accionables (qué hacer, no generalidades), \
         basadas en la evidencia. Prohibido hablar de colores, paletas, fondos, mascota, firma, contadores, zooms, número de escenas o cifras de tiempo: eso ya lo controla la app. \
         Habla de temas, ganchos, claridad, ejemplos, humor, veracidad y lenguaje. Conserva las reglas actuales que sigan siendo válidas. \
         Devuelve SOLO JSON: {{\"rules\":[{{\"area\":\"hook|structure|language|visual|accuracy|pacing|topic\",\"rule\":\"...\",\"evidence\":\"...\",\"confidence\":0.0-1.0}}]}}",
        if current.is_empty() { "(ninguna)".into() } else { current.iter().map(|r| format!("- [{}] {}", r.area, r.rule)).collect::<Vec<_>>().join("\n") },
        best.iter().map(fmt).collect::<Vec<_>>().join("\n"),
        if worst.is_empty() { "(ninguno)".into() } else { worst.iter().map(fmt).collect::<Vec<_>>().join("\n") },
        issues.iter().take(10).map(|(i, n)| format!("- ({n}x) {i}")).collect::<Vec<_>>().join("\n"),
        cfg.max_rules
    );
    let res = brain::think(
        db,
        workspace_dir,
        BrainRequest {
            agent_id: "learning_supervisor".into(),
            task: TaskKind::Strategy,
            system: "Eres el supervisor de aprendizaje de un estudio de videos cortos virales. \
                     Conviertes resultados en reglas editoriales precisas. No inventes evidencia."
                .into(),
            prompt,
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !res.ok {
        return fail(&format!("El cerebro no respondió: {}", res.skipped.join(" | ")));
    }
    let rules: Vec<serde_json::Value> = brain::extract_json(&res.content)
        .and_then(|v| v.get("rules").and_then(|r| r.as_array()).cloned().or_else(|| v.as_array().cloned()))
        .unwrap_or_default();
    let rules: Vec<(String, String, String, f64)> = rules
        .iter()
        .filter_map(|r| {
            let rule = r.get("rule")?.as_str()?.trim().to_string();
            usable_rule(&rule).then(|| {
                (
                    r.get("area").and_then(|a| a.as_str()).unwrap_or("general").to_lowercase(),
                    rule,
                    r.get("evidence").and_then(|a| a.as_str()).unwrap_or("").to_string(),
                    r.get("confidence").and_then(|c| c.as_f64()).unwrap_or(0.6),
                )
            })
        })
        .take(cfg.max_rules as usize)
        .collect();
    if rules.is_empty() {
        return fail("La respuesta no traía reglas válidas");
    }

    // Retire previous machine rules (owner rules stay), then add the new set.
    let retired = {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE learnings SET active = 0 WHERE category LIKE 'playbook:%' AND active = 1 AND origin NOT LIKE 'owner%' AND origin NOT LIKE 'auditor:%'",
            [],
        )
        .unwrap_or(0)
    };
    let origin = format!("{}:{}", res.provider, res.model);
    let mut added = 0;
    for (area, rule, evidence, conf) in &rules {
        if learning::record_learning(
            db,
            LearningTier::PromptImprovement,
            &format!("playbook:{area}"),
            "Regla destilada",
            rule,
            &origin,
            evidence,
            *conf,
            "playbook",
            &format!("{} ejemplos", examples.len()),
        )
        .is_ok()
        {
            added += 1;
        }
    }
    {
        let conn = db.lock().unwrap();
        let _ = conn.execute(
            "UPDATE company_state SET knowledge_last_distill_at = ?1 WHERE id = 1",
            [Utc::now().to_rfc3339()],
        );
    }
    let _ = security::record_audit(db, "learning_supervisor", "distill_playbook", "knowledge", true, &format!("{added} rules via {origin}"));

    let local_model = if cfg.auto_build_local_model {
        build_local_model(db).await.ok()
    } else {
        None
    };
    DistillReport {
        ok: true,
        provider: origin,
        rules_added: added,
        rules_retired: retired,
        examples_used: examples.len(),
        local_model,
        message: "Playbook actualizado".into(),
    }
}

/// Runs a distillation when enough new examples accumulated. Called after each episode.
pub async fn maybe_distill(db: &DbPool, workspace_dir: &Path) -> Option<DistillReport> {
    let cfg = get_config(db);
    if cfg.distill_every == 0 || examples_since_last_distill(db) < cfg.distill_every {
        return None;
    }
    Some(distill(db, workspace_dir).await)
}

// ---------------------------------------------------------------------------------------------
// Injection
// ---------------------------------------------------------------------------------------------

fn playbook_text(rules: &[PlaybookRule]) -> String {
    rules.iter().filter(|r| r.origin.starts_with("owner") || usable_rule(&r.rule)).map(|r| format!("- [{}] {}", r.area, r.rule)).collect::<Vec<_>>().join("\n")
}

/// Episodes made as a comedy sketch: they teach other sketches, not the narrated reels, and vice versa.
fn sketch_ids(db: &DbPool) -> std::collections::HashSet<String> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT id FROM projects WHERE json_extract(script_json, '$.skill.id') = ?1")
        .and_then(|mut st| st.query_map([crate::skills::SKETCH_ID], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
        .unwrap_or_default()
}

/// Strong past scripts most similar to the topic (never the weak or rejected ones).
pub fn similar_strong_examples(db: &DbPool, topic: &str, n: usize) -> Vec<ScriptExample> {
    if n == 0 {
        return vec![];
    }
    let sketch = crate::skills::primary(db).map(|s| s.is_sketch()).unwrap_or(false);
    let sketches = sketch_ids(db);
    let mut all = list_examples(db, 300).unwrap_or_default();
    all.retain(|e| sketches.contains(&e.project_id) == sketch);
    let strong: Vec<&ScriptExample> = all
        .iter()
        .filter(|e| e.strength() >= 75.0 && e.owner_rating != Some(-1) && e.accuracy_risk.as_deref() != Some("high") && e.teaches_well())
        .collect();
    if strong.is_empty() {
        return vec![];
    }
    let mut ranked: Vec<(f64, &ScriptExample)> = vector_store::search_similar(db, Some("examples"), topic, 30)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| strong.iter().find(|e| e.project_id == m.ref_id).map(|e| (m.similarity as f64 * 50.0 + e.strength() * 0.5, *e)))
        .collect();
    if ranked.is_empty() {
        ranked = strong.iter().map(|e| (e.strength(), *e)).collect();
    }
    ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen = std::collections::HashSet::new();
    ranked.into_iter().filter(|(_, e)| seen.insert(e.project_id.clone())).take(n).map(|(_, e)| e.clone()).collect()
}

/// Text block appended to agent prompts. Empty when there is nothing learned yet.
/// What the owner asked for and what the auditors proved, short, for the writers' rooms.
pub fn owner_rules(db: &DbPool) -> String {
    let rules: Vec<String> = playbook(db, false)
        .unwrap_or_default()
        .iter()
        .filter(|r| (r.origin.starts_with("owner") || usable_rule(&r.rule)) && !["visual", "images", "text"].contains(&r.area.as_str()))
        .take(6)
        .map(|r| format!("- {}", r.rule))
        .collect();
    let notes: Vec<String> = recent_owner_notes(db, 5).into_iter().map(|(t, s, n)| format!("- «{t}» ({s}★): {n}")).collect();
    let mut out = String::new();
    if !rules.is_empty() {
        out.push_str(&format!("\nAPRENDIDO POR LA CASA:\n{}\n", rules.join("\n")));
    }
    if !notes.is_empty() {
        out.push_str(&format!("\nLO QUE HA DICHO EL DUEÑO (manda sobre lo demás):\n{}\n", notes.join("\n")));
    }
    out
}

pub fn context_for(db: &DbPool, task: TaskKind, topic: &str) -> String {
    let cfg = get_config(db);
    // The editorial charter defines the channel: always present.
    let mut out = format!("\n\n{}", crate::trends::charter_text(db));
    // The primary skill (owner's style bible) applies even with learning injection off.
    out.push_str(&crate::skills::context_for(db, task));
    if !cfg.inject_enabled {
        return out;
    }
    let rules = playbook(db, false).unwrap_or_default();
    if !rules.is_empty() {
        out.push_str("\n\nPLAYBOOK DE LA CASA (aprendido de episodios anteriores; síguelo):\n");
        out.push_str(&playbook_text(&rules));
    }
    let notes = recent_owner_notes(db, 5);
    if !notes.is_empty() {
        out.push_str("\n\nCOMENTARIOS DEL DUEÑO SOBRE VIDEOS RECIENTES (tienen prioridad):\n");
        for (title, stars, note) in notes {
            out.push_str(&format!("- «{title}» ({stars}★): {note}\n"));
        }
    }
    if matches!(task, TaskKind::Script) {
        let ex = similar_strong_examples(db, topic, cfg.examples_in_prompt as usize);
        if !ex.is_empty() {
            out.push_str("\n\nEPISODIOS PROPIOS QUE FUNCIONARON (inspírate en el ritmo y el tono, no copies frases):\n");
            for e in ex {
                out.push_str(&format!("\"{}\":\n{}\n", e.title, e.script_text()));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Local custom model
// ---------------------------------------------------------------------------------------------

pub fn local_model_system_prompt(rules: &[PlaybookRule]) -> String {
    format!(
        "Eres el guionista de la casa de un canal de videos cortos verticales (25-60 s). \
         Escribes en español neutro, claro, cercano y atrapante; cada escena aporta algo nuevo; sin exageraciones falsas. \
         Frases completas y naturales, como quien se lo cuenta a un amigo; sin muletillas («hoy mismo», «ahora mismo») y sin cifras inventadas.\n\
         Reglas aprendidas por la empresa:\n{}",
        if rules.is_empty() { "- (todavía ninguna)".into() } else { playbook_text(rules) }
    )
}

/// Creates/updates `orivon-writer` in the local Ollama with the playbook as system prompt and
/// the strongest scripts as example turns. No weights change; it is rebuilt on every distillation.
pub async fn build_local_model(db: &DbPool) -> Result<String> {
    let cfg = get_config(db);
    let rules = playbook(db, false)?;
    let system = local_model_system_prompt(&rules);
    let mut examples = list_examples(db, 200)?;
    let sketches = sketch_ids(db);
    examples.retain(|e| !sketches.contains(&e.project_id) && e.owner_rating != Some(-1) && e.accuracy_risk.as_deref() != Some("high") && e.teaches_well());
    examples.sort_by(|a, b| b.strength().partial_cmp(&a.strength()).unwrap_or(std::cmp::Ordering::Equal));
    let mut messages = Vec::new();
    for e in examples.iter().filter(|e| e.strength() >= 75.0).take(3) {
        messages.push(serde_json::json!({"role": "user", "content": format!("Escribe el guion del episodio: \"{}\" (pilar: {})", e.title, e.pillar)}));
        messages.push(serde_json::json!({"role": "assistant", "content": e.script_text()}));
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(600)).build()?;
    let body = serde_json::json!({
        "model": LOCAL_MODEL_NAME,
        "from": cfg.local_base_model,
        "system": system,
        "messages": messages,
        "stream": false
    });
    let resp = client.post("http://127.0.0.1:11434/api/create").json(&body).send().await?;
    if !resp.status().is_success() {
        // Older Ollama builds only accept a Modelfile.
        let esc = |s: &str| s.replace("\"\"\"", "\" \" \"");
        let mut mf = format!("FROM {}\nSYSTEM \"\"\"{}\"\"\"\n", cfg.local_base_model, esc(&system));
        for m in &messages {
            mf.push_str(&format!(
                "MESSAGE {} \"\"\"{}\"\"\"\n",
                m["role"].as_str().unwrap_or("user"),
                esc(m["content"].as_str().unwrap_or(""))
            ));
        }
        let legacy = client
            .post("http://127.0.0.1:11434/api/create")
            .json(&serde_json::json!({"name": LOCAL_MODEL_NAME, "modelfile": mf, "stream": false}))
            .send()
            .await?;
        let status = legacy.status();
        anyhow::ensure!(status.is_success(), "Ollama create failed: HTTP {} {}", status, legacy.text().await.unwrap_or_default());
    }
    let _ = security::record_audit(
        db,
        "learning_supervisor",
        "build_local_model",
        LOCAL_MODEL_NAME,
        true,
        &format!("{} rules, {} examples, base {}", rules.len(), messages.len() / 2, cfg.local_base_model),
    );
    if let Ok(mut hint) = BASE_MODEL_HINT.lock() {
        *hint = Some(cfg.local_base_model.clone());
    }
    // Point the brain's local provider at the house model (owner opted in via auto_build_local_model
    // or by pressing the build button).
    let mut bcfg = brain::get_config(db);
    if bcfg.local_model != LOCAL_MODEL_NAME {
        bcfg.local_model = LOCAL_MODEL_NAME.into();
        let _ = brain::set_config(db, &bcfg, "learning_supervisor");
    }
    Ok(LOCAL_MODEL_NAME.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeSummary {
    pub examples_total: u32,
    pub examples_since_distill: u32,
    pub avg_critic_recent: Option<f64>,
    pub avg_critic_previous: Option<f64>,
    pub active_rules: u32,
    pub last_distill_at: String,
    pub writers: Vec<(String, u32)>,
}

pub fn summary(db: &DbPool) -> Result<KnowledgeSummary> {
    let examples_since = examples_since_last_distill(db);
    let conn = db.lock().unwrap();
    let total: u32 = conn.query_row("SELECT COUNT(*) FROM script_examples", [], |r| r.get(0))?;
    let avg = |offset: i64| -> Option<f64> {
        conn.query_row(
            "SELECT AVG(critic_score) FROM (SELECT critic_score FROM script_examples WHERE critic_score IS NOT NULL
             ORDER BY created_at DESC LIMIT 10 OFFSET ?1)",
            [offset],
            |r| r.get(0),
        )
        .ok()
        .flatten()
    };
    let active: u32 = conn.query_row(
        "SELECT COUNT(*) FROM learnings WHERE category LIKE 'playbook:%' AND active = 1",
        [],
        |r| r.get(0),
    )?;
    let last: String = conn
        .query_row("SELECT knowledge_last_distill_at FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_default();
    let mut stmt = conn.prepare(
        "SELECT CASE WHEN instr(writer, ':') > 0 THEN substr(writer, 1, instr(writer, ':') - 1) ELSE writer END AS w, COUNT(*)
         FROM script_examples GROUP BY w ORDER BY 2 DESC",
    )?;
    let writers = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(KnowledgeSummary {
        examples_total: total,
        examples_since_distill: examples_since,
        avg_critic_recent: avg(0),
        avg_critic_previous: avg(10),
        active_rules: active,
        last_distill_at: last,
        writers,
    })
}

/// Rebuilds `orivon-writer` when it was created from an older base model (e.g. qwen2.5:7b),
/// so the learned playbook and examples move to the better local model automatically.
pub async fn upgrade_house_model_if_needed(db: &DbPool, _ws: &std::path::Path) {
    let cfg = get_config(db);
    if !cfg.auto_build_local_model {
        return;
    }
    let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(10)).build() else { return };
    let show = c
        .post("http://127.0.0.1:11434/api/show")
        .json(&serde_json::json!({ "model": LOCAL_MODEL_NAME }))
        .send()
        .await;
    let (current_base, current_system) = match show {
        Ok(r) if r.status().is_success() => {
            let j: serde_json::Value = r.json().await.unwrap_or_default();
            let mf = j["modelfile"].as_str().unwrap_or("").to_lowercase();
            let parent = j["details"]["parent_model"].as_str().unwrap_or("").to_lowercase();
            (format!("{parent} {mf}"), j["system"].as_str().unwrap_or("").trim().to_string())
        }
        _ => return, // no house model yet: it is built after the first distillation
    };
    // Rebuild when the base changed or when the model does not carry THIS company's playbook
    // (the Ollama model is shared, e.g. after a test instance rebuilt it).
    let expected_system = playbook(db, false).map(|r| local_model_system_prompt(&r)).unwrap_or_default();
    let same_base = current_base.contains(&cfg.local_base_model.to_lowercase());
    let same_playbook = expected_system.trim() == current_system;
    if same_base && same_playbook {
        return;
    }
    match build_local_model(db).await {
        Ok(msg) => tracing::info!("house model rebuilt on {}: {msg}", cfg.local_base_model),
        Err(e) => tracing::warn!("house model rebuild failed: {e:#}"),
    }
}
