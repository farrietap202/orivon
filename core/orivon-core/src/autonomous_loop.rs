use crate::db::DbPool;
use crate::orchestrator;
use crate::production;
use crate::quality;
use crate::scheduler;
use crate::security;
use crate::vector_store;
use anyhow::Result;
use chrono::{Datelike, Utc, Weekday};
use chrono_tz::America::Costa_Rica;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyTickReport {
    pub executed: bool,
    pub reason: String,
    pub costa_rica_phase: String,
    pub llm_provider_used: String,
    pub project_id: Option<String>,
    pub quality_score: Option<f64>,
    pub verdict: Option<String>,
    pub scheduled_platform: Option<String>,
    pub originality_max_sim: Option<f32>,
}

pub fn is_autonomy_enabled(db: &DbPool) -> bool {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT autonomy_enabled FROM company_state WHERE id = 1", [], |r| r.get::<_, i32>(0))
        .map(|v| v != 0)
        .unwrap_or(true)
}

pub fn set_autonomy_enabled(db: &DbPool, enabled: bool, actor: &str) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET autonomy_enabled = ?1, updated_at = ?2 WHERE id = 1",
            rusqlite::params![enabled as i32, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(
        db,
        actor,
        "set_autonomy",
        "daemon",
        true,
        if enabled { "Autonomy enabled" } else { "Autonomy paused" },
    )?;
    Ok(())
}

/// Runs one full autonomous multi-agent enterprise cycle:
/// Strategy/LLM (Local Ollama/llama.cpp or Hybrid Claude) -> Vector Originality Gate -> Production -> Quality -> Scheduling.
pub async fn run_autonomous_tick(
    db: &DbPool,
    workspace_dir: &std::path::Path,
    force_production: bool,
) -> Result<AutonomyTickReport> {
    let cadence = scheduler::get_costa_rica_cadence(Utc::now());
    if security::is_emergency_stop(db).unwrap_or(false) {
        return Ok(AutonomyTickReport {
            executed: false,
            reason: "Blocked: Global Emergency Stop is active".into(),
            costa_rica_phase: cadence.operational_phase,
            llm_provider_used: "none".into(),
            project_id: None,
            quality_score: None,
            verdict: None,
            scheduled_platform: None,
            originality_max_sim: None,
        });
    }

    if !force_production && !is_autonomy_enabled(db) {
        return Ok(AutonomyTickReport {
            executed: false,
            reason: "Autonomy daemon is paused by owner".into(),
            costa_rica_phase: cadence.operational_phase,
            llm_provider_used: "none".into(),
            project_id: None,
            quality_score: None,
            verdict: None,
            scheduled_platform: None,
            originality_max_sim: None,
        });
    }

    if !force_production && !cadence.heavy_production_allowed {
        orchestrator::publish_event(
            db,
            "autonomy.passive_monitor",
            "coo",
            serde_json::json!({"phase": cadence.operational_phase}),
        )?;
        return Ok(AutonomyTickReport {
            executed: false,
            reason: format!("Passive window ({}) — no heavy production started without owner override", cadence.operational_phase),
            costa_rica_phase: cadence.operational_phase,
            llm_provider_used: "none".into(),
            project_id: None,
            quality_score: None,
            verdict: None,
            scheduled_platform: None,
            originality_max_sim: None,
        });
    }

    let cr_wd = Utc::now().with_timezone(&Costa_Rica).weekday();
    let day_label = match cr_wd {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        _ => "Thu..Sun",
    };

    let topics = [
        ("¿Por qué el tiempo corre más lento al nivel del mar?", "Física Invisible"),
        ("¿Cómo calculan las abejas el camino más corto entre flores?", "Patrones Ocultos"),
        ("¿Por qué el hielo resbala incluso muy por debajo de cero?", "Micro-Simulaciones"),
        ("¿Cómo roban energía las olas gigantes en océanos en calma?", "Física Invisible"),
        ("¿Por qué los rayos de rascacielos viajan de abajo hacia arriba?", "Física Invisible"),
        ("El secreto de la bioluminiscencia en las fosas más oscuras del mar", "Naturaleza Oculta"),
        ("Superfluidos: el líquido cuántico que trepa paredes solo", "Física Cuántica"),
        ("¿Cómo usan las aves campos magnéticos para cruzar el planeta?", "Patrones Ocultos"),
        ("Cristales de tiempo: la materia que late sin gastar energía", "Física Cuántica"),
        ("¿Por qué un puente puede vibrar hasta colapsar solo con el viento?", "Física Invisible"),
        ("Sonoluminiscencia: cómo una burbuja convierte sonido en luz", "Micro-Simulaciones"),
        ("Espejismos ópticos: cómo el aire caliente dobla la realidad", "Óptica y Luz"),
    ];
    // Phase 4: trend radar. Refresh signals when due, then prefer the best on-brand trend
    // proposal; the evergreen list above is only the fallback.
    if let Some(rep) = crate::trends::maybe_refresh(db, workspace_dir).await {
        tracing::info!("trend refresh: {}", rep.message);
    }
    let trend_pick = crate::trends::take_next_topic(db).ok().flatten();

    let existing = production::list_projects(db)?;
    let existing_lower: std::collections::HashSet<String> = existing
        .iter()
        .map(|p| p.title.to_lowercase())
        .collect();
    let (topic_title, pillar) = topics
        .iter()
        .find(|(t, _)| !existing_lower.contains(&t.to_lowercase()))
        .copied()
        .unwrap_or_else(|| topics[existing.len() % topics.len()]);
    let (topic_title, pillar, trend_brief): (String, String, Option<String>) = match &trend_pick {
        Some(p) => (
            p.title.clone(),
            p.pillar.clone(),
            Some(format!("Tendencia que lo hace oportuno: {}\nÁngulo propuesto: {}\nGancho propuesto: {}", p.why_now, p.angle, p.hook)),
        ),
        None => (topic_title.to_string(), pillar.to_string(), None),
    };
    let (topic_title, pillar) = (topic_title.as_str(), pillar.as_str());

    // Strategy director proposes the angle; its answer now feeds the scriptwriter
    // (it used to be discarded and only the provider name was kept).
    let strategy = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "strategy_director".into(),
            task: crate::brain::TaskKind::Strategy,
            system: format!(
                "Eres el director de estrategia de un canal de divulgación científica en video corto. \
                 Propón en español: 1) el ángulo más sorprendente y verdadero del tema, 2) un gancho de máximo 14 palabras, \
                 3) la imagen visual más potente para los primeros 2 segundos. Sé breve y concreto.{}",
                crate::knowledge::context_for(db, crate::brain::TaskKind::Strategy, topic_title)
            ),
            prompt: format!("Tema: {topic_title}\nPilar: {pillar}\n{}", trend_brief.as_deref().unwrap_or("")),
            want_json: false,
        },
    )
    .await;
    let llm_provider_used = if strategy.ok { format!("{}:{}", strategy.provider, strategy.model) } else { "none".to_string() };
    let _ = day_label;

    let orig = vector_store::check_originality(db, topic_title, 0.92)?;
    let final_title = if orig.original && !existing_lower.contains(&topic_title.to_lowercase()) {
        topic_title.to_string()
    } else {
        format!("{topic_title} (Parte #{})", existing.len() + 1)
    };

    let combined_notes = match (&trend_brief, strategy.ok) {
        (Some(t), true) => Some(format!("{t}\n\n{}", strategy.content)),
        (Some(t), false) => Some(t.clone()),
        (None, true) => Some(strategy.content.clone()),
        (None, false) => None,
    };
    let notes = combined_notes.as_deref();
    let proj = production::run_full_production(db, workspace_dir, &final_title, pillar, "es", notes).await?;
    let _ = vector_store::index_document(db, "scripts", &proj.id, &format!("{final_title} — {}", proj.script));

    let qa = quality::evaluate_project(db, &proj, true, 85.0)?;
    // Phase 3: remember this episode and, every few episodes, rewrite the playbook.
    if crate::knowledge::learn_from_review(db, &proj, &qa).is_ok() {
        if let Some(rep) = crate::knowledge::maybe_distill(db, workspace_dir).await {
            tracing::info!("playbook distillation: {} ({} rules)", rep.message, rep.rules_added);
        }
    }
    let mut sched_plat = None;
    // Phase 6: approved episodes go to the real publishing queue (one post per enabled network,
    // at that network's next posting slot; the owner approves them unless approval_mode = auto).
    if qa.verdict == "approved" && crate::publisher::get_config(db).auto_schedule {
        match crate::publisher::plan_project(db, workspace_dir, &proj.id, false, "ceo").await {
            Ok(rep) if !rep.created.is_empty() => sched_plat = Some(rep.created.join("; ")),
            Ok(rep) => tracing::info!("publish plan skipped: {:?}", rep.skipped),
            Err(e) => tracing::warn!("publish plan failed: {e:#}"),
        }
    }
    let _ = day_label;

    orchestrator::publish_event(
        db,
        "autonomy.cycle_completed",
        "ceo",
        serde_json::json!({
            "project_id": proj.id,
            "provider": llm_provider_used,
            "qa_score": qa.total_score,
            "verdict": qa.verdict
        }),
    )?;

    Ok(AutonomyTickReport {
        executed: true,
        reason: "Autonomous production cycle completed".into(),
        costa_rica_phase: cadence.operational_phase,
        llm_provider_used,
        project_id: Some(proj.id),
        quality_score: Some(qa.total_score),
        verdict: Some(qa.verdict),
        scheduled_platform: sched_plat,
        originality_max_sim: Some(orig.max_similarity),
    })
}

pub fn spawn_autonomous_daemon(db: DbPool, workspace_dir: PathBuf) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(900));
        // Skip immediate startup tick so booting stays instantaneous
        interval.tick().await;
        loop {
            interval.tick().await;
            let _ = run_autonomous_tick(&db, &workspace_dir, false).await;
        }
    });
}
