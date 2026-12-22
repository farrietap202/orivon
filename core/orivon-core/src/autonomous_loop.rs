use crate::db::DbPool;
use crate::orchestrator;
use crate::production;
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

/// Episodes the autonomous loop produces per day (Costa Rica day). Default 2.
pub fn episodes_per_day(db: &DbPool) -> u32 {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT episodes_per_day FROM company_state WHERE id = 1", [], |r| r.get::<_, i64>(0))
        .map(|v| v.clamp(0, 24) as u32)
        .unwrap_or(2)
}

pub fn set_episodes_per_day(db: &DbPool, n: u32, actor: &str) -> Result<u32> {
    let n = n.min(24);
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET episodes_per_day = ?1, updated_at = ?2 WHERE id = 1",
            rusqlite::params![n as i64, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_episodes_per_day", "daemon", true, &n.to_string())?;
    Ok(n)
}

/// Episodes created since local (Costa Rica) midnight.
pub fn produced_today(db: &DbPool) -> u32 {
    let cr = Utc::now().with_timezone(&Costa_Rica);
    let start = cr.date_naive().and_hms_opt(0, 0, 0).and_then(|n| n.and_local_timezone(Costa_Rica).earliest());
    let Some(start) = start else { return 0 };
    let since = start.with_timezone(&Utc).to_rfc3339();
    let conn = db.lock().unwrap();
    conn.query_row("SELECT COUNT(*) FROM projects WHERE created_at >= ?1 AND demo = 0", [since], |r| r.get::<_, i64>(0)).unwrap_or(0) as u32
}

/// Posts still waiting to go out (approval or schedule).
pub fn upcoming_posts(db: &DbPool) -> u32 {
    let conn = db.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM scheduled_posts WHERE status IN ('awaiting_approval', 'queued')",
        [],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0) as u32
}

/// Why automatic production would not start a new episode right now (None = it will).
/// Shown to the owner, so a waiting company never looks like a broken one.
pub fn waiting_reason(db: &DbPool) -> Option<String> {
    crate::calendar::waiting_reason(db)
}

/// The old daily quota, for a team that works without the calendar.
fn quota_reason(db: &DbPool) -> Option<String> {
    let quota = episodes_per_day(db);
    let today = produced_today(db);
    let backlog = upcoming_posts(db);
    if quota == 0 {
        Some("Producción automática desactivada (0 episodios por día)".to_string())
    } else if today >= quota {
        Some(format!("Cuota diaria alcanzada ({today}/{quota} episodios hoy)"))
    } else if backlog >= quota.max(1) * 3 * 3 {
        Some(format!("Cola llena: {backlog} publicaciones esperan. Aprueba o cancela en Aprobaciones para que siga produciendo"))
    } else {
        None
    }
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

    // Daily quota instead of the old weekday window (which produced every 15 min on Mon/Tue and
    // nothing the rest of the week). Also stop when the publishing queue is already full.
    let skip = quota_reason(db);
    if !force_production {
        if let Some(reason) = skip {
            orchestrator::publish_event(
                db,
                "autonomy.passive_monitor",
                "coo",
                serde_json::json!({"phase": cadence.operational_phase, "reason": reason}),
            )?;
            return Ok(AutonomyTickReport {
            executed: false,
                reason,
                costa_rica_phase: cadence.operational_phase,
                llm_provider_used: "none".into(),
                project_id: None,
                quality_score: None,
                verdict: None,
                scheduled_platform: None,
                originality_max_sim: None,
            });
        }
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
    let told = crate::topics::recent_titles(db, 60);
    // a trend proposal whose idea was already told is skipped, not renamed to "Parte #N"
    let mut trend_pick = None;
    for _ in 0..5 {
        match crate::trends::take_next_topic(db).ok().flatten() {
            Some(p) if crate::topics::is_repeated(&p.title, &told) => continue,
            p => {
                trend_pick = p;
                break;
            }
        }
    }
    let charter = crate::trends::get_config(db).charter;
    let fresh = if trend_pick.is_none() {
        crate::operation::stage("Estrategia", "Buscando un tema que el canal no haya contado");
        crate::topics::fresh_title(db, workspace_dir, &charter.channel_promise, &charter.pillars, &[], "").await
    } else {
        None
    };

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
        None => match fresh {
            Some(t) => (t, charter.pillars.first().cloned().unwrap_or_else(|| pillar.to_string()), None),
            None => (topic_title.to_string(), pillar.to_string(), None),
        },
    };
    let (topic_title, pillar) = (topic_title.as_str(), pillar.as_str());

    // Strategy director proposes the angle; its answer now feeds the scriptwriter
    // (it used to be discarded and only the provider name was kept).
    crate::operation::set_title(topic_title);
    crate::operation::stage("Estrategia", "El director de estrategia define el ángulo y el gancho");
    crate::operation::checkpoint()?;
    let strategy = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "strategy_director".into(),
            task: crate::brain::TaskKind::Strategy,
            system: format!(
                "Eres el director de estrategia de un canal de video corto en español ({}). \
                 Propón en español: 1) el ángulo más sorprendente y verdadero del tema, 2) un gancho de máximo 14 palabras, \
                 3) la imagen visual más potente para los primeros 2 segundos. Sé breve y concreto.{}",
                charter.channel_promise,
                crate::knowledge::context_for(db, crate::brain::TaskKind::Strategy, topic_title)
            ),
            prompt: format!("Tema: {topic_title}\nPilar: {pillar}\n{}", trend_brief.as_deref().unwrap_or("")),
            want_json: false,
            schema: None,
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

    crate::operation::checkpoint()?;
    let done = crate::pipeline::review_and_learn(db, workspace_dir, &proj, false).await?;
    crate::operation::checkpoint()?;
    let qa = done.qa;
    let mut sched_plat = None;
    // Phase 6: approved episodes go to the real publishing queue (one post per enabled network,
    // at that network's next posting slot; the owner approves them unless approval_mode = auto).
    crate::operation::stage("Publicación", "Programando en las redes");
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
    let left = crate::audio::sweep_leftovers(&workspace_dir);
    if left > 0 {
        tracing::info!("{left} working files of an unfinished episode removed");
    }
    // The owner recorded a voice but the engine never finished installing: finish it.
    if crate::voiceclone::needs_repair(&workspace_dir) {
        let (db2, ws2) = (db.clone(), workspace_dir.clone());
        tokio::spawn(async move {
            let r = crate::voiceclone::install(&ws2).await;
            let msg = r.as_ref().map(|m| m.clone()).unwrap_or_else(|e| e.to_string());
            let _ = crate::security::record_audit(&db2, "orivon", "repair_voice_clone", "chatterbox", r.is_ok(), &msg);
        });
    }
    tokio::spawn(async move {
        // Local brain ready from the start (Ollama often does not launch by itself after a reboot).
        if crate::local_llm::ensure_ollama().await {
            let (db2, ws2) = (db.clone(), workspace_dir.clone());
            tokio::spawn(async move {
                // Better local model + rebuild the house model on top of it (once per new base).
                if crate::local_llm::ensure_preferred_model().await {
                    crate::local_llm::refresh_writer(crate::knowledge::get_config(&db2).two_models).await;
                    crate::knowledge::upgrade_house_model_if_needed(&db2, &ws2).await;
                }
            });
        }
        // the computer was just switched on: a minute for everything to settle, and to work
        tokio::time::sleep(Duration::from_secs(60)).await;
        let mut rest = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(rest.max(15))).await;
            rest = 60;
            // The test mode owns the team while it runs; one production at a time otherwise.
            if crate::testmode::is_active() {
                continue;
            }
            if !crate::operation::begin("Ciclo autónomo") {
                continue;
            }
            if crate::calendar::get_config(&db).enabled {
                if crate::security::is_emergency_stop(&db).unwrap_or(true) || !is_autonomy_enabled(&db) {
                    crate::operation::release_quietly();
                    continue;
                }
                match crate::calendar::step(&db, &workspace_dir).await {
                    // straight to the next one: the week is made in one go
                    Ok(Some(msg)) => {
                        crate::operation::finish(&msg);
                        rest = 20;
                    }
                    Ok(None) => crate::operation::release_quietly(),
                    Err(e) => {
                        tracing::warn!("calendario: {e:#}");
                        crate::operation::finish(&if crate::operation::cancel_requested() { "Detenido por el dueño".to_string() } else { format!("Se reintentará: {e:#}") });
                        rest = 240;
                    }
                }
                continue;
            }
            match run_autonomous_tick(&db, &workspace_dir, false).await {
                Ok(r) if r.executed => crate::operation::finish(&format!("Ciclo autónomo completado ({})", r.verdict.clone().unwrap_or_default())),
                Ok(_) => crate::operation::release_quietly(),
                Err(e) => crate::operation::finish(&format!("Ciclo autónomo con error: {e}")),
            }
            rest = 900;
        }
    });
}
