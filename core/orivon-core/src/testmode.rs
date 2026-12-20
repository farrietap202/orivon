//! "Modo prueba": the whole team works in a loop only to learn — nothing is published.
//!
//! Each round: pick a niche (explore the AI's proposals first, then exploit the one that scores
//! best), have the strategist propose a viral title, produce the full episode, mark it as a demo
//! (publishing refuses demos), review it (QA + critic), run the four quality auditors against the
//! owner's reference videos, store everything as learning, and start again. Works any day; stops
//! with `stop()` or "Detener todo". Owner star ratings on demo episodes feed the same memory.

use crate::db::DbPool;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// True while a demo round is producing: the agents then use the skill's candidate revision.
static IN_ROUND: AtomicBool = AtomicBool::new(false);

pub fn in_round() -> bool {
    IN_ROUND.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NicheStat {
    pub name: String,
    pub promise: String,
    pub sample_titles: Vec<String>,
    pub ai_score: f64,
    pub episodes: u32,
    /// Average of (auditors overall, QA, owner stars) for this niche's demo episodes.
    pub avg_score: f64,
    /// The full proposal, so the owner can adopt the winner as the channel niche.
    #[serde(default)]
    pub option: crate::trends::NicheOption,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TestModeState {
    pub active: bool,
    pub round: u32,
    pub niche: String,
    pub started_at: String,
    pub last_message: String,
    pub niches: Vec<NicheStat>,
}

static STATE: Mutex<Option<TestModeState>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut TestModeState) -> R) -> R {
    let mut g = STATE.lock().unwrap();
    f(g.get_or_insert_with(TestModeState::default))
}

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// The explored niches survive restarts (stored in company_state.testmode_niches_json).
fn load_niches(db: &DbPool) {
    if with(|s| !s.niches.is_empty()) {
        return;
    }
    let raw: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT testmode_niches_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_default()
    };
    if let Ok(n) = serde_json::from_str::<Vec<NicheStat>>(&raw) {
        with(|s| s.niches = n);
    }
}

fn save_niches(db: &DbPool) {
    let raw = with(|s| serde_json::to_string(&s.niches).unwrap_or_default());
    let conn = db.lock().unwrap();
    let _ = conn.execute("UPDATE company_state SET testmode_niches_json = ?1 WHERE id = 1", [raw]);
}

pub fn status(db: &DbPool) -> TestModeState {
    load_niches(db);
    let mut s = with(|s| s.clone());
    s.active = is_active();
    // niche scores always reflect the latest audits and owner ratings
    for n in s.niches.iter_mut() {
        let (eps, avg) = niche_score(db, &n.name);
        n.episodes = eps;
        n.avg_score = avg;
    }
    s
}

fn note(msg: impl Into<String>) {
    let m: String = msg.into();
    tracing::info!("modo prueba: {m}");
    with(|s| s.last_message = m);
}

/// (episodes, score 0–100) of the demo episodes made for a niche.
pub fn niche_score(db: &DbPool, niche: &str) -> (u32, f64) {
    let conn = db.lock().unwrap();
    let rows: Vec<(f64, f64, Option<i64>)> = conn
        .prepare(
            "SELECT COALESCE((SELECT AVG(score) FROM audits a WHERE a.project_id = p.id), 0),
                    COALESCE(e.qa_total, 0), e.owner_stars
             FROM projects p LEFT JOIN script_examples e ON e.project_id = p.id
             WHERE p.demo = 1 AND p.pillar = ?1",
        )
        .and_then(|mut st| st.query_map([niche], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    if rows.is_empty() {
        return (0, 0.0);
    }
    let total: f64 = rows
        .iter()
        .map(|(audit, qa, stars)| match stars {
            // the owner's opinion weighs the most
            Some(st) => 0.5 * (*st as f64 * 20.0) + 0.3 * audit + 0.2 * qa.min(100.0),
            None => 0.6 * audit + 0.4 * qa.min(100.0),
        })
        .sum();
    (rows.len() as u32, (total / rows.len() as f64 * 10.0).round() / 10.0)
}

pub fn start(db: DbPool, ws: PathBuf) -> anyhow::Result<()> {
    anyhow::ensure!(!crate::security::is_emergency_stop(&db).unwrap_or(false), "La parada está activa: pulsa Reanudar primero");
    anyhow::ensure!(!ACTIVE.swap(true, Ordering::SeqCst), "El Modo prueba ya está en marcha");
    with(|s| {
        s.round = 0;
        s.started_at = Utc::now().to_rfc3339();
        s.last_message = "Iniciando el Modo prueba".into();
    });
    tokio::spawn(async move {
        run_loop(&db, &ws).await;
        ACTIVE.store(false, Ordering::SeqCst);
        note("Modo prueba detenido");
    });
    Ok(())
}

pub fn stop() {
    if ACTIVE.swap(false, Ordering::SeqCst) {
        // cancel the episode in progress only if it belongs to the test mode
        if crate::operation::snapshot().title.starts_with("Modo prueba") {
            crate::operation::request_cancel();
        }
        note("Deteniendo el Modo prueba…");
    }
}

async fn sleep_while_active(secs: u64) {
    for _ in 0..secs {
        if !is_active() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn run_loop(db: &DbPool, ws: &Path) {
    crate::local_llm::ensure_ollama().await;
    let fixed = crate::auditors::redescribe_missing(db, ws).await;
    if fixed > 0 {
        note(format!("Analicé el estilo de {fixed} videos de referencia"));
    }
    while is_active() {
        if crate::security::is_emergency_stop(db).unwrap_or(false) {
            ACTIVE.store(false, Ordering::SeqCst);
            break;
        }
        // one production at a time: wait for a manual run to finish
        let round = with(|s| s.round + 1);
        if !crate::operation::begin(&format!("Modo prueba · ronda {round}")) {
            note("Esperando a que termine la operación en curso");
            sleep_while_active(20).await;
            continue;
        }
        with(|s| s.round = round);
        IN_ROUND.store(true, Ordering::SeqCst);
        let res = one_round(db, ws, round).await;
        IN_ROUND.store(false, Ordering::SeqCst);
        let msg = match res {
            Ok(m) => m,
            Err(e) if crate::operation::cancel_requested() => format!("Ronda {round} detenida ({e})"),
            Err(e) => format!("Ronda {round} con error: {e:#}"),
        };
        crate::operation::finish(&msg);
        note(msg);
        sleep_while_active(15).await;
    }
}

async fn refresh_niches(db: &DbPool, ws: &Path) {
    load_niches(db);
    crate::operation::stage("Nicho", "Buscando nichos con potencial viral");
    match crate::trends::suggest_niche(db, ws).await {
        Ok(rep) if !rep.options.is_empty() => with(|s| {
            for o in rep.options {
                if !s.niches.iter().any(|n| n.name.eq_ignore_ascii_case(&o.name)) {
                    s.niches.push(NicheStat { name: o.name.clone(), promise: o.promise.clone(), sample_titles: o.sample_titles.clone(), ai_score: o.score, option: o, ..Default::default() });
                }
            }
            // keep the list short: drop the weakest explored niches beyond 6
            if s.niches.len() > 6 {
                s.niches.sort_by(|a, b| b.ai_score.partial_cmp(&a.ai_score).unwrap_or(std::cmp::Ordering::Equal));
                s.niches.truncate(6);
            }
        }),
        Ok(_) => note("La IA no propuso nichos esta vez"),
        Err(e) => note(format!("No se pudieron proponer nichos: {e}")),
    }
    save_niches(db);
}

/// Explore every niche once, then mostly exploit the best one (1 in 4 rounds explores).
fn choose_niche(db: &DbPool, round: u32) -> Option<NicheStat> {
    let niches = status(db).niches;
    if niches.is_empty() {
        return None;
    }
    if let Some(unexplored) = niches.iter().find(|n| n.episodes == 0) {
        return Some(unexplored.clone());
    }
    let mut ranked = niches.clone();
    ranked.sort_by(|a, b| b.avg_score.partial_cmp(&a.avg_score).unwrap_or(std::cmp::Ordering::Equal));
    if round % 4 == 0 && ranked.len() > 1 {
        return Some(ranked[1 + (round as usize / 4) % (ranked.len() - 1)].clone());
    }
    Some(ranked[0].clone())
}

fn recent_titles(db: &DbPool, n: usize) -> Vec<String> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT title FROM projects ORDER BY created_at DESC LIMIT ?1")
        .and_then(|mut st| st.query_map([n as i64], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
        .unwrap_or_default()
}

async fn propose_title(db: &DbPool, ws: &Path, niche: &NicheStat, round: u32) -> String {
    let recent = recent_titles(db, 12);
    let (refs, _) = crate::auditors::reference_brief(db);
    let r = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "strategy_director".into(),
            task: crate::brain::TaskKind::Strategy,
            system: "Eres el director de estrategia de un canal de reels virales en español. Propones UN título de episodio corto (25-60 s) \
                     con gancho fuerte, concreto y verdadero, en el nicho indicado. Responde SOLO JSON: {\"title\":\"...\",\"angle\":\"...\"}"
                .into(),
            prompt: format!(
                "Nicho: {} — {}\nEjemplos del nicho: {}\nNo repitas estos títulos recientes: {}\n{}",
                niche.name,
                niche.promise,
                niche.sample_titles.join(" | "),
                recent.join(" | "),
                refs
            ),
            want_json: true,
        },
    )
    .await;
    let parsed = r.ok.then(|| crate::brain::extract_objects(&r.content).into_iter().next()).flatten();
    parsed
        .and_then(|v| v.get("title").and_then(|t| t.as_str()).map(|t| t.trim().to_string()))
        .filter(|t| t.len() > 8 && !recent.iter().any(|r| r.eq_ignore_ascii_case(t)))
        .or_else(|| niche.sample_titles.get(round as usize % niche.sample_titles.len().max(1)).cloned())
        .unwrap_or_else(|| format!("Lo que nadie te contó sobre {}", niche.name))
}

async fn one_round(db: &DbPool, ws: &Path, round: u32) -> anyhow::Result<String> {
    if round == 1 || round % 5 == 0 || with(|s| s.niches.is_empty()) {
        refresh_niches(db, ws).await;
    }
    crate::operation::checkpoint()?;
    let niche = choose_niche(db, round).unwrap_or_else(|| {
        let charter = crate::trends::get_config(db);
        let c = charter.charter;
        NicheStat { name: c.pillars.first().cloned().unwrap_or_else(|| "General".into()), promise: c.channel_promise, ..Default::default() }
    });
    with(|s| s.niche = niche.name.clone());
    crate::operation::stage("Estrategia", &format!("Nicho «{}»: buscando un título viral", niche.name));
    let title = propose_title(db, ws, &niche, round).await;
    crate::operation::set_title(&format!("Modo prueba · {title}"));
    crate::operation::checkpoint()?;
    let (refs, _) = crate::auditors::reference_brief(db);
    let notes = format!(
        "EPISODIO DE PRUEBA (solo para aprender, no se publica). Nicho de este episodio: {} — {}. \
         Si difiere del nicho del canal, manda el de este episodio. Imita la calidad y el estilo de los videos de referencia sin copiarlos.\n{refs}",
        niche.name, niche.promise
    );
    let proj = crate::production::run_full_production(db, ws, &title, &niche.name, "es", Some(&notes)).await?;
    crate::production::set_demo(db, &proj.id, true)?;
    crate::operation::stage("Calidad", "Revisión de calidad y crítico");
    let qa = crate::quality::evaluate_project(db, &proj, true, 85.0)?;
    let _ = crate::knowledge::learn_from_review(db, &proj, &qa);
    crate::operation::checkpoint()?;
    let audit = crate::auditors::audit_project(db, ws, &proj).await;
    crate::operation::stage("Aprendizaje", "Actualizando el playbook, la skill y el modelo de la casa");
    // The skill keeps its own record: compliance (skill auditor), the other auditors and QA.
    let skill = proj.script.get("skill").cloned().unwrap_or_default();
    let mut skill_note = String::new();
    if let (Some(sid), Some(rev)) = (skill.get("id").and_then(|v| v.as_str()), skill.get("rev").and_then(|v| v.as_i64())) {
        let (compliance, others) = match &audit {
            Ok(a) => {
                let comp = a.results.iter().find(|r| r.auditor == "skill").map(|r| r.score);
                let rest: Vec<f64> = a.results.iter().filter(|r| r.auditor != "skill").map(|r| r.score).collect();
                (comp, (!rest.is_empty()).then(|| rest.iter().sum::<f64>() / rest.len() as f64))
            }
            Err(_) => (None, None),
        };
        let _ = crate::skills::record_run(db, &proj.id, sid, rev, true, compliance, others, Some(qa.total_score));
        if let Some(n) = crate::skills::evolve(db, ws).await {
            skill_note = format!(" · {n}");
        }
    }
    let _ = crate::knowledge::maybe_distill(db, ws).await;
    Ok(match audit {
        Ok(a) => format!("Ronda {round}: «{}» · auditores {:.0}/100 · QA {:.0}/100{skill_note}", proj.title, a.overall, qa.total_score),
        Err(e) => format!("Ronda {round}: «{}» · QA {:.0}/100 (auditoría falló: {e}){skill_note}", proj.title, qa.total_score),
    })
}
