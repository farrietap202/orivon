//! What the owner decides from the computer or the phone: the calendar of the week, novels, the
//! niche, the channels the radar watches, the channel's name, the characters' voices and the
//! library of everything the company has learned.

use super::*;
use orivon_core::{brand, calendar, novela, radar, testmode, trends, tuning, voiceclone};
use serde_json::{json, Value};

type Answer = Result<Json<Value>, (StatusCode, Json<ApiError>)>;

#[derive(Deserialize, Default)]
pub struct PlanQuery {
    from: Option<String>,
    days: Option<i64>,
}

async fn plan(State(st): State<Arc<AppState>>, headers: HeaderMap, axum::extract::Query(q): axum::extract::Query<PlanQuery>) -> Answer {
    check_auth(&st, &headers, false)?;
    let mut v = calendar::view(&st.db, q.from.as_deref(), q.days.unwrap_or(7));
    v["operation"] = json!(orivon_core::operation::snapshot());
    v["emergency"] = json!(security::is_emergency_stop(&st.db).unwrap_or(false));
    v["autonomy"] = json!(autonomous_loop::is_autonomy_enabled(&st.db));
    let connected: Vec<Value> = social::list_social_capabilities(&st.db).unwrap_or_default().iter().map(|s| json!({ "platform": s.platform, "connected": s.can_publish })).collect();
    v["networks"] = json!(connected);
    Ok(Json(v))
}

/// Partial settings: only what was sent changes.
async fn plan_config(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(body): Json<Value>) -> Answer {
    check_auth(&st, &headers, true)?;
    let mut now = serde_json::to_value(calendar::get_config(&st.db)).map_err(bad)?;
    if let (Some(a), Some(b)) = (now.as_object_mut(), body.as_object()) {
        for (k, v) in b {
            if a.contains_key(k) && k != "niche" {
                a.insert(k.clone(), v.clone());
            }
        }
    }
    let cfg: calendar::CalendarConfig = serde_json::from_value(now).map_err(bad)?;
    let c = calendar::set_config(&st.db, &cfg, "owner").map_err(bad)?;
    Ok(Json(json!({ "ok": true, "config": c })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SlotReq {
    reason: String,
    title: String,
    idea: String,
}

async fn slot_action(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath((id, action)): AxumPath<(String, String)>, body: Option<Json<SlotReq>>) -> Answer {
    check_auth(&st, &headers, true)?;
    let b = body.map(|b| b.0).unwrap_or_default();
    let slot = match action.as_str() {
        "remove" => calendar::remove(&st.db, &st.workspace_dir, &id, &b.reason, "owner").await.map_err(bad)?,
        "edit" => calendar::edit(&st.db, &id, &b.title, &b.idea).map_err(bad)?,
        _ => return Err(bad("acción desconocida")),
    };
    Ok(Json(json!({ "ok": true, "slot": slot })))
}

async fn novels(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    let c = calendar::get_config(&st.db);
    Ok(Json(json!({ "enabled": c.novels, "per_day": c.novel_per_day, "minutes": c.novel_minutes, "idea": c.novel_idea, "novels": novela::list(&st.db) })))
}

async fn novel_cancel(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Answer {
    check_auth(&st, &headers, true)?;
    let removed = calendar::drop_novel(&st.db, &st.workspace_dir, &id).await.map_err(bad)?;
    Ok(Json(json!({ "ok": true, "removed": removed })))
}

async fn niches(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    Ok(Json(json!({ "selected": calendar::get_config(&st.db).niche, "explored": testmode::status(&st.db).niches })))
}

#[derive(Deserialize)]
struct NicheReq {
    /// Empty = any niche.
    #[serde(default)]
    name: String,
    #[serde(default)]
    option: Option<trends::NicheOption>,
}

async fn niche_select(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<NicheReq>) -> Answer {
    check_auth(&st, &headers, true)?;
    let option = b.option.or_else(|| testmode::status(&st.db).niches.into_iter().find(|n| n.name == b.name).map(|n| n.option));
    let c = calendar::set_niche(&st.db, &b.name, option, "owner").map_err(bad)?;
    Ok(Json(json!({ "ok": true, "config": c })))
}

async fn niche_explore(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, true)?;
    let turn = take_turn("Explorando nichos virales")?;
    testmode::refresh_niches(&st.db, &st.workspace_dir).await;
    let n = testmode::status(&st.db).niches;
    turn.done(format!("{} nichos explorados", n.len()));
    Ok(Json(json!({ "ok": true, "explored": n })))
}

async fn radar_get(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    Ok(Json(json!({ "channels": radar::channels(&st.db), "patterns": radar::patterns(&st.db, 40), "last_scan": radar::last_scan(&st.db) })))
}

#[derive(Deserialize)]
struct ChannelReq {
    text: String,
    #[serde(default)]
    kind: String,
}

async fn radar_add(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<ChannelReq>) -> Answer {
    check_auth(&st, &headers, true)?;
    Ok(Json(json!({ "ok": true, "channel": radar::add_channel(&st.db, &b.text, &b.kind).await.map_err(bad)? })))
}

async fn radar_remove(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Answer {
    check_auth(&st, &headers, true)?;
    radar::remove_channel(&st.db, &id).map_err(bad)?;
    Ok(Json(json!({ "ok": true })))
}

async fn radar_scan(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, true)?;
    let turn = take_turn("Buscando videos virales")?;
    match radar::scan(&st.db, &st.workspace_dir).await {
        Ok(v) => {
            turn.done(format!("Radar viral: {} fórmulas nuevas", v.len()));
            Ok(Json(json!({ "ok": true, "learned": v })))
        }
        Err(e) => {
            turn.done(format!("Radar viral: {e:#}"));
            Err(err_resp(StatusCode::CONFLICT, format!("{e:#}")))
        }
    }
}

async fn brand_get(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    Ok(Json(json!({ "name": brand::name(), "handle": brand::handle(), "tagline": brand::TAGLINE_ES })))
}

#[derive(Deserialize)]
struct BrandReq {
    name: String,
    #[serde(default)]
    handle: String,
}

async fn brand_set(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<BrandReq>) -> Answer {
    check_auth(&st, &headers, true)?;
    let (name, handle) = brand::set(&st.db, &b.name, &b.handle).map_err(bad)?;
    Ok(Json(json!({ "ok": true, "name": name, "handle": handle })))
}

async fn voices(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    let ws = &st.workspace_dir;
    Ok(Json(json!({
        "ready": voiceclone::ready(ws),
        "voices": voiceclone::CHARACTERS.iter().map(|(id, name)| json!({ "id": id, "name": name, "sample": voiceclone::sample_path(ws, id).exists() })).collect::<Vec<_>>(),
    })))
}

/// A short line with the owner's voice turned into that character (made once and kept).
async fn voice_play(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<axum::response::Response, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let path = voiceclone::sample_path(&st.workspace_dir, &id);
    if !path.exists() {
        let turn = take_turn("Preparando las voces de los personajes")?;
        let ws = st.workspace_dir.clone();
        let r = tokio::task::spawn_blocking(move || voiceclone::make_samples(&ws)).await.map_err(bad)?;
        turn.done(match &r {
            Ok(_) => "Voces de los personajes listas".to_string(),
            Err(e) => format!("Voces: {e:#}"),
        });
        r.map_err(|e| err_resp(StatusCode::CONFLICT, format!("{e:#}")))?;
    }
    let bytes = tokio::fs::read(&path).await.map_err(|_| err_resp(StatusCode::NOT_FOUND, "Esa voz no existe"))?;
    Ok(axum::response::Response::builder().header("content-type", "audio/wav").body(axum::body::Body::from(bytes)).unwrap())
}

/// Everything the company knows, as points of a map: what it is, where it came from and how it did.
async fn library(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Answer {
    check_auth(&st, &headers, false)?;
    Ok(Json(library_of(&st.db)))
}

pub fn library_of(db: &orivon_core::db::DbPool) -> Value {
    let mut nodes: Vec<Value> = Vec::new();
    let mut add = |id: String, group: &str, title: String, text: String, meta: String, at: String, weight: f64, more: Value| {
        nodes.push(json!({ "id": id, "group": group, "title": title, "text": text, "meta": meta, "at": at, "weight": weight.clamp(0.1, 1.0), "more": more }));
    };
    for r in knowledge::playbook(db, false).unwrap_or_default().into_iter().take(60) {
        let area = r.area.clone();
        let from = if r.origin.starts_with("owner") { "Lo pediste tú" } else if r.origin.contains("audit") { "Lo pidieron los auditores" } else { "Lo aprendió el equipo" };
        let tail = if r.outcome.is_empty() { r.result.clone() } else { r.outcome.clone() };
        add(r.id, "reglas", format!("Regla de {}", area_name(&area)), r.rule, format!("{from}{}", if r.hits > 1 { format!(" · {} episodios", r.hits) } else { String::new() }), r.created_at, r.confidence, json!({ "porque": r.evidence, "resultado": tail }));
    }
    for e in knowledge::list_examples(db, 60).unwrap_or_default() {
        let stars = e.owner_stars.map(|s| format!(" · {s}★ tuyas")).unwrap_or_default();
        let w = e.strength() / 100.0;
        add(e.project_id.clone(), "episodios", e.title.clone(), e.narration.iter().take(3).cloned().collect::<Vec<_>>().join(" "), format!("Calidad {:.0}/100{stars}", e.qa_total), e.created_at.clone(), w, json!({ "nota": e.owner_note, "critica": e.critic_issues.into_iter().take(3).collect::<Vec<_>>(), "tema": e.pillar }));
    }
    for (i, p) in radar::patterns(db, 40).into_iter().enumerate() {
        add(format!("viral_{i}"), "virales", format!("Fórmula viral de {}", match p.kind.as_str() { "humor" => "humor", "novela" => "novela", _ => "curiosidades" }), p.formula, format!("{:.1} veces más vistas de lo normal", p.times), p.created_at, (p.times / 8.0).min(1.0), json!({ "porque": p.why, "visto_en": p.example }));
    }
    for c in tuning::changes(db, 30).into_iter().filter(|c| matches!(c.status.as_str(), "active" | "kept" | "reverted")) {
        let state = match c.status.as_str() { "kept" => "Funcionó y se quedó", "reverted" => "No mejoró y se deshizo", _ => "En prueba" };
        add(c.id, "ajustes", c.label.clone(), format!("Pasó de {:.2} a {:.2}", c.from, c.to), state.into(), c.created_at, 0.5, json!({ "porque": c.reason, "antes": c.before_score, "despues": c.after_score }));
    }
    for w in calendar::view(db, None, 1)["weeks"].as_array().cloned().unwrap_or_default().into_iter().filter(|w| w["status"] == "analizada") {
        add(format!("semana_{}", w["id"].as_str().unwrap_or("")), "semanas", format!("Semana del {}", calendar::spanish_day(w["id"].as_str().unwrap_or(""))), w["report"]["resumen"].as_str().unwrap_or("").into(), format!("{} videos", w["report"]["videos"]), w["report"]["fecha"].as_str().unwrap_or("").into(), 0.9, json!({ "cambios": w["report"]["cambios"], "aciertos": w["report"]["aciertos"] }));
    }
    for s in orivon_core::skills::list(db).into_iter().filter(|s| s.enabled) {
        let rules = s.champion.as_ref().map(|c| c.rules.clone()).unwrap_or_default();
        add(format!("skill_{}", s.id), "skills", s.name.clone(), s.description.chars().take(260).collect(), format!("Versión {} · {} episodios", s.version_label, s.episodes), s.updated_at, 1.0, json!({ "reglas": rules }));
    }
    json!({ "nodes": nodes, "groups": [
        { "id": "skills", "name": "Biblias de estilo", "color": "#a78bfa" }, { "id": "reglas", "name": "Reglas aprendidas", "color": "#38bdf8" },
        { "id": "episodios", "name": "Episodios", "color": "#fbbf24" }, { "id": "virales", "name": "Fórmulas virales", "color": "#fb7185" },
        { "id": "ajustes", "name": "Ajustes probados", "color": "#34d399" }, { "id": "semanas", "name": "Análisis de la semana", "color": "#f472b6" } ] })
}

fn area_name(a: &str) -> String {
    match a.trim_start_matches("playbook:") {
        "visual" | "images" => "imagen",
        "audio" => "sonido y voz",
        "text" => "subtítulos y texto",
        "hook" => "gancho",
        "script" | "guion" => "guion",
        "language" => "lenguaje",
        "structure" => "estructura",
        "pacing" | "rhythm" => "ritmo",
        "topic" | "topics" => "temas",
        "tone" => "tono",
        "cta" | "ending" => "final",
        "humor" | "comedy" => "humor",
        "general" | "" => "la casa",
        o => o,
    }
    .to_string()
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/v1/plan", get(plan))
        .route("/api/v1/plan/config", post(plan_config))
        .route("/api/v1/plan/slot/:id/:action", post(slot_action))
        .route("/api/v1/novels", get(novels))
        .route("/api/v1/novels/:id/cancel", post(novel_cancel))
        .route("/api/v1/niches", get(niches).post(niche_select))
        .route("/api/v1/niches/explore", post(niche_explore))
        .route("/api/v1/radar", get(radar_get))
        .route("/api/v1/radar/scan", post(radar_scan))
        .route("/api/v1/radar/channel", post(radar_add))
        .route("/api/v1/radar/channel/:id", axum::routing::delete(radar_remove))
        .route("/api/v1/brand", get(brand_get).post(brand_set))
        .route("/api/v1/voices", get(voices))
        .route("/api/v1/voices/:id", get(voice_play))
        .route("/api/v1/library", get(library))
}
