mod studio;

use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use orivon_core::{
    agents, analytics, autonomous_loop, brain, claude, db::DbPool, evolution, gemini_images, hardware,
    human_review, kling, knowledge, learning, media, models, nodes, oauth, orchestrator, production, publisher, quality, remote_tunnel,
    runtime_tools, scheduler, security, social, trends, updater, vault, vector_store,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};

#[derive(Clone)]
pub struct AppState {
    pub db: DbPool,
    pub workspace_dir: PathBuf,
    pub local_desktop_token: String,
}

#[derive(Serialize)]
pub struct ApiError {
    pub error: String,
}

fn err_resp(code: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<ApiError>) {
    (code, Json(ApiError { error: msg.into() }))
}

fn check_auth(state: &AppState, headers: &HeaderMap, requires_write: bool) -> Result<(), (StatusCode, Json<ApiError>)> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let token = auth.strip_prefix("Bearer ").unwrap_or("");
    if token.is_empty() {
        return Err(err_resp(StatusCode::UNAUTHORIZED, "Missing Bearer token"));
    }
    if token == state.local_desktop_token {
        return Ok(());
    }
    match security::validate_device_token(&state.db, token, requires_write) {
        Ok(true) => Ok(()),
        _ => Err(err_resp(StatusCode::FORBIDDEN, "Invalid, revoked, or read-only token")),
    }
}

async fn health() -> Json<serde_json::Value> {
    let lan_ip = security::detect_local_lan_ip();
    Json(serde_json::json!({
        "status": "ok",
        "platform": "Orivon",
        "media_brand": orivon_core::brand::name(),
        "version": updater::APP_VERSION,
        "lan_endpoint": format!("http://{lan_ip}:47821")
    }))
}

/// Lightweight LAN UDP discovery responder on port 47822 so Android CEO Remote finds this PC on Wi-Fi automatically.
pub fn spawn_lan_discovery_beacon() {
    tokio::spawn(async move {
        let Ok(sock) = tokio::net::UdpSocket::bind("0.0.0.0:47822").await else {
            return;
        };
        let mut buf = [0u8; 256];
        loop {
            if let Ok((len, peer)) = sock.recv_from(&mut buf).await {
                let msg = String::from_utf8_lossy(&buf[..len]);
                if msg.trim().starts_with("ORIVON_DISCOVER") {
                    let lan_ip = security::detect_local_lan_ip();
                    let reply = serde_json::json!({
                        "service": "orivon",
                        "brand": orivon_core::brand::name(),
                        "version": updater::APP_VERSION,
                        "endpoint": format!("http://{lan_ip}:47821"),
                        "update_repo": updater::DEFAULT_UPDATE_REPO
                    })
                    .to_string();
                    let _ = sock.send_to(reply.as_bytes(), peer).await;
                }
            }
        }
    });
}

async fn get_dashboard(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let agents_list = agents::list_agents(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let projects = production::list_projects(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let tasks = orchestrator::list_tasks(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let cadence = scheduler::get_costa_rica_cadence(Utc::now());
    let emergency_stop = security::is_emergency_stop(&st.db).unwrap_or(false);
    let gov = claude::get_governor_status(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let posts = scheduler::list_scheduled_posts(&st.db).unwrap_or_default();
    let brain_mode = {
        let b = orivon_core::brain::get_config(&st.db);
        let mut v = Vec::new();
        if b.claude_cli_enabled || b.claude_api_enabled {
            v.push("Claude");
        }
        if b.gemini_api_enabled || b.antigravity_cli_enabled {
            v.push("Gemini");
        }
        v.push("IA local");
        v.join(" + ")
    };

    Ok(Json(serde_json::json!({
        "platform_brand": "Orivon",
        "media_brand": orivon_core::brand::name(),
        "niche": trends::get_config(&st.db).charter.channel_promise,
        "emergency_stop": emergency_stop,
        "agents_total": agents_list.len(),
        "agents_active": agents_list.iter().filter(|a| a.enabled).count(),
        "projects_count": projects.len(),
        "tasks_count": tasks.len(),
        "scheduled_posts_count": posts.len(),
        "cadence": cadence,
        "claude_governor": gov,
        // who thinks right now: the local AI alone, or helped by the services the owner switched on
        "brain_mode": brain_mode
    })))
}

async fn list_agents_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<agents::AgentCard>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    agents::list_agents(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct ToggleAgentReq { enabled: bool }

async fn toggle_agent_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ToggleAgentReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    agents::set_agent_enabled(&st.db, &id, body.enabled).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({"ok": true})))
}

async fn detect_hardware_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<hardware::HardwareSnapshot>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    hardware::detect_hardware(Some(&st.db)).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_models_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(models::in_use(&st.workspace_dir).await))
}

#[derive(Deserialize)]
struct ProduceReq {
    title: String,
    pillar: Option<String>,
    language: Option<String>,
}

async fn produce_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ProduceReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if security::is_emergency_stop(&st.db).unwrap_or(false) {
        return Err(err_resp(StatusCode::CONFLICT, "Global Emergency Stop is active"));
    }
    let lang = body.language.as_deref().unwrap_or("es");
    let pillar = body.pillar.as_deref().unwrap_or("Física Invisible");
    let turn = take_turn(&body.title)?;
    let proj = production::run_full_production(&st.db, &st.workspace_dir, &body.title, pillar, lang, None)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let qa = orivon_core::pipeline::review_and_learn(&st.db, &st.workspace_dir, &proj, false)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .qa;
    turn.done(format!("Episodio listo: «{}» (QA {:.0}/100)", proj.title, qa.total_score));
    Ok(Json(serde_json::json!({"project": proj, "quality_review": qa})))
}

/// One production at a time; the bar at the top shows it and "Detener todo" can stop it.
fn take_turn(title: &str) -> Result<orivon_core::operation::Running, (StatusCode, Json<ApiError>)> {
    orivon_core::operation::Running::start(title).ok_or_else(|| err_resp(StatusCode::CONFLICT, "Ya está operando: espera a que termine o pulsa Detener"))
}

async fn list_projects_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<production::ProductionProject>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    production::list_projects(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_quality_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<quality::QualityReview>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    quality::list_quality_reviews(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn submit_human_review_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<human_review::HumanReviewInput>,
) -> Result<Json<human_review::HumanReviewRecord>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let r = human_review::submit_human_review(&st.db, body);
    learn_when_free(&st);
    r.map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_human_reviews_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<human_review::HumanReviewRecord>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    human_review::list_human_reviews(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn get_calendar_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let cadence = scheduler::get_costa_rica_cadence(Utc::now());
    let posts = scheduler::list_scheduled_posts(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let social_caps = social::list_social_capabilities(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "cadence": cadence,
        "scheduled_posts": posts,
        "social_capabilities": social_caps,
        "onboarding": social::generate_vektorlab_onboarding()
    })))
}

#[derive(Deserialize)]
struct SchedulePostReq { project_id: String, platform: String }

async fn schedule_post_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SchedulePostReq>,
) -> Result<Json<scheduler::ScheduledPost>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let projects = production::list_projects(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let proj = projects.into_iter().find(|p| p.id == body.project_id)
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Project not found"))?;
    let draft = social::export_publish_draft_bundle(&st.workspace_dir, &proj, &body.platform)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    scheduler::schedule_post(&st.db, &proj.id, &body.platform, Utc::now() + chrono::Duration::hours(24), "Scheduled_Release", Some(draft))
        .map(Json)
        .map_err(|e| err_resp(StatusCode::CONFLICT, e.to_string()))
}

async fn get_analytics_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let metrics = analytics::list_metrics(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let experiments = analytics::list_experiments(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "windows_supported": analytics::COMPARABLE_WINDOWS,
        "metrics": metrics,
        "experiments": experiments
    })))
}

async fn list_learnings_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<learning::LearningEntry>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    learning::list_learnings(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn get_claude_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<claude::TokenGovernorStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    claude::get_governor_status(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct SetClaudeReq { mode: String, weekly_budget_usd: Option<f64> }

async fn set_claude_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SetClaudeReq>,
) -> Result<Json<claude::TokenGovernorStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    claude::set_claude_mode(&st.db, claude::ClaudeMode::from_str(&body.mode), "owner")
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if let Some(b) = body.weekly_budget_usd {
        claude::set_weekly_budget(&st.db, b, "owner")
            .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    }
    claude::get_governor_status(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn list_approvals_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let conn = st.db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, kind, title, description, requested_by_agent, amount_usd, status, created_at FROM approvals ORDER BY created_at DESC",
    ).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let rows = stmt.query_map([], |r| {
        Ok(serde_json::json!({
            "id": r.get::<_, String>(0)?,
            "kind": r.get::<_, String>(1)?,
            "title": r.get::<_, String>(2)?,
            "description": r.get::<_, String>(3)?,
            "requested_by_agent": r.get::<_, String>(4)?,
            "amount_usd": r.get::<_, Option<f64>>(5)?,
            "status": r.get::<_, String>(6)?,
            "created_at": r.get::<_, String>(7)?
        }))
    }).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut out = Vec::new();
    for r in rows { out.push(r.map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?); }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ResolveApprovalReq { approved: bool, note: Option<String> }

async fn resolve_approval_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<ResolveApprovalReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let status = if body.approved { "approved" } else { "rejected" };
    {
        let conn = st.db.lock().unwrap();
        conn.execute(
            "UPDATE approvals SET status = ?1, resolution_note = ?2, resolved_at = ?3 WHERE id = ?4",
            rusqlite::params![status, body.note.as_deref().unwrap_or(""), Utc::now().to_rfc3339(), id],
        ).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }
    let _ = security::record_audit(&st.db, "owner", "resolve_approval", &id, true, status);
    Ok(Json(serde_json::json!({"ok": true, "status": status})))
}

async fn security_overview_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let emergency_stop = security::is_emergency_stop(&st.db).unwrap_or(false);
    let audit = security::list_audit_log(&st.db, 50).unwrap_or_default();
    let sessions = security::list_device_sessions(&st.db).unwrap_or_default();
    let compute_nodes = nodes::list_nodes(&st.db).unwrap_or_default();
    Ok(Json(serde_json::json!({
        "emergency_stop": emergency_stop,
        "audit_log": audit,
        "device_sessions": sessions,
        "compute_nodes": compute_nodes
    })))
}

#[derive(Deserialize)]
struct EmergencyReq { active: bool }

async fn emergency_stop_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<EmergencyReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let warnings = security::set_emergency_stop(&st.db, body.active, "owner")
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({"emergency_stop": body.active, "external_warnings": warnings})))
}

#[derive(Deserialize)]
struct IssueQrReq { device_name: String, read_only: bool }

async fn issue_android_qr_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<IssueQrReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let token = security::issue_device_session(&st.db, &body.device_name, "android_ceo", body.read_only)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let tunnel = remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir);
    let lan_ip = security::detect_local_lan_ip();
    let lan_endpoint = format!("http://{lan_ip}:47821");
    let remote_endpoint = tunnel.remote_endpoint_url.filter(|u| !u.trim().is_empty());
    let endpoint = remote_endpoint.clone().unwrap_or_else(|| lan_endpoint.clone());
    let qr_payload = serde_json::json!({
        "orivon_android_pair_v": 2,
        "endpoint": endpoint,
        "lan_endpoint": lan_endpoint,
        "remote_endpoint": remote_endpoint.clone().unwrap_or_default(),
        "token": token,
        "read_only": body.read_only,
        "update_repo": updater::DEFAULT_UPDATE_REPO
    });
    Ok(Json(serde_json::json!({
        "token": token,
        "endpoint": endpoint,
        "lan_endpoint": lan_endpoint,
        "remote_endpoint": remote_endpoint,
        "lan_ip": lan_ip,
        "qr_payload": qr_payload.to_string()
    })))
}

async fn create_pair_pin_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let (pin, expires_at) = security::issue_pairing_pin(&st.db)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let tunnel = remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir);
    let lan_ip = security::detect_local_lan_ip();
    let lan_endpoint = format!("http://{lan_ip}:47821");
    let remote_endpoint = tunnel.remote_endpoint_url.filter(|u| !u.trim().is_empty());
    let endpoint = remote_endpoint.clone().unwrap_or_else(|| lan_endpoint.clone());
    Ok(Json(serde_json::json!({
        "pin": pin,
        "expires_at": expires_at,
        "lan_ip": lan_ip,
        "lan_endpoint": lan_endpoint,
        "remote_endpoint": remote_endpoint,
        "tunnel_running": tunnel.tunnel_running,
        "endpoint": endpoint
    })))
}

#[derive(Deserialize)]
struct RedeemPinReq {
    pin: String,
    device_name: Option<String>,
}

async fn redeem_pair_pin_ep(
    State(st): State<Arc<AppState>>,
    Json(body): Json<RedeemPinReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    let dev = body.device_name.as_deref().unwrap_or("Android CEO Remote");
    let token = security::redeem_pairing_pin(&st.db, &body.pin, dev)
        .map_err(|e| err_resp(StatusCode::UNAUTHORIZED, e.to_string()))?;
    let lan_ip = security::detect_local_lan_ip();
    let lan_endpoint = format!("http://{lan_ip}:47821");
    let tunnel = remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir);
    let remote_endpoint = tunnel.remote_endpoint_url.filter(|u| !u.trim().is_empty());
    Ok(Json(serde_json::json!({
        "token": token,
        "endpoint": lan_endpoint,
        "lan_endpoint": lan_endpoint,
        "remote_endpoint": remote_endpoint.unwrap_or_default(),
        "read_only": false,
        "update_repo": updater::DEFAULT_UPDATE_REPO
    })))
}

async fn list_evolutions_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<Vec<evolution::EvolutionCandidate>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    evolution::list_evolutions(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn run_evolution_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if orivon_core::operation::is_running() {
        return Err(err_resp(StatusCode::CONFLICT, "El equipo está trabajando: se evalúa solo al terminar el video"));
    }
    if security::is_emergency_stop(&st.db).unwrap_or(false) {
        return Err(err_resp(StatusCode::CONFLICT, "La empresa está detenida: pulsa Reanudar y leerá tus comentarios"));
    }
    let notes = orivon_core::pipeline::learn(&st.db, &st.workspace_dir).await;
    Ok(Json(serde_json::json!({ "ok": true, "notes": notes })))
}

#[derive(Deserialize)]
struct UpdateCheckQuery {
    platform: Option<String>,
}

async fn check_updates_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<UpdateCheckQuery>,
) -> Result<Json<updater::UpdateCheckResult>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let plat = q.platform.as_deref().unwrap_or("auto");
    Ok(Json(updater::check_for_updates(&st.db, plat).await))
}

async fn get_update_config_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<updater::UpdateConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    updater::get_update_config(&st.db)
        .map(Json)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct SetUpdateConfigReq {
    repo: String,
    token: Option<String>,
}

async fn set_update_config_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SetUpdateConfigReq>,
) -> Result<Json<updater::UpdateConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    updater::set_update_config(&st.db, &body.repo, body.token.as_deref(), "owner")
        .map(Json)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct InstallUpdateReq {
    download_url: String,
    asset_name: String,
    launch: Option<bool>,
}

async fn install_update_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<InstallUpdateReq>,
) -> Result<Json<updater::UpdateDownloadResult>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    updater::download_and_install_update(
        &st.db,
        &st.workspace_dir,
        &body.download_url,
        &body.asset_name,
        body.launch.unwrap_or(true),
    )
    .await
    .map(Json)
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct MediaTokenQuery {
    token: Option<String>,
}

fn check_media_auth(state: &AppState, headers: &HeaderMap, q: &MediaTokenQuery) -> Result<(), (StatusCode, Json<ApiError>)> {
    if headers.contains_key("authorization") {
        return check_auth(state, headers, false);
    }
    if let Some(ref tok) = q.token {
        if tok == &state.local_desktop_token || matches!(security::validate_device_token(&state.db, tok, false), Ok(true)) {
            return Ok(());
        }
    }
    Err(err_resp(StatusCode::UNAUTHORIZED, "Missing Bearer or ?token= auth"))
}

/// "bytes=a-b", "bytes=a-" or "bytes=-n" as (first, last), both inside the file.
fn byte_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (from, to) = match (a.trim(), b.trim()) {
        ("", n) => (size.saturating_sub(n.parse::<u64>().ok().filter(|n| *n > 0)?), last),
        (a, "") => (a.parse().ok()?, last),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(last)),
    };
    (from <= to).then_some((from, to))
}

/// A file, or the piece the player asks for: without it nobody can jump to a minute of a long video.
fn serve_file(path: &str, content_type: &str, range: Option<&str>) -> std::io::Result<Response> {
    use std::io::{Read, Seek, SeekFrom};
    // pieces small enough for a phone; the player asks for the next one by itself
    const PIECE: u64 = 4 * 1024 * 1024;
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata()?.len();
    let head = Response::builder().header(header::CONTENT_TYPE, content_type).header(header::ACCEPT_RANGES, "bytes");
    let made = match range.map(|r| byte_range(r, size)) {
        // a list of pieces is not used by players: the whole file answers it
        Some(None) if range.is_some_and(|r| r.contains(',')) => head.body(Body::from(std::fs::read(path)?)),
        Some(None) => head.status(StatusCode::RANGE_NOT_SATISFIABLE).header(header::CONTENT_RANGE, format!("bytes */{size}")).body(Body::empty()),
        Some(Some((from, to))) => {
            let to = to.min(from + PIECE - 1);
            let mut piece = Vec::new();
            f.seek(SeekFrom::Start(from))?;
            f.take(to - from + 1).read_to_end(&mut piece)?;
            head.status(StatusCode::PARTIAL_CONTENT).header(header::CONTENT_RANGE, format!("bytes {from}-{to}/{size}")).body(Body::from(piece))
        }
        None => head.body(Body::from(std::fs::read(path)?)),
    };
    made.map_err(std::io::Error::other)
}

#[cfg(test)]
mod range_tests {
    use super::*;

    #[test]
    fn a_player_can_jump_inside_a_video() {
        assert_eq!(byte_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(byte_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(byte_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=100-", 100), None);
        assert_eq!(byte_range("bytes=0-", 0), None);
        let f = std::env::temp_dir().join(format!("orivon-range-{}.bin", std::process::id()));
        std::fs::write(&f, (0..100u8).collect::<Vec<_>>()).unwrap();
        let r = serve_file(f.to_str().unwrap(), "video/mp4", Some("bytes=10-19")).unwrap();
        assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(r.headers()[header::CONTENT_RANGE], "bytes 10-19/100");
        assert_eq!(serve_file(f.to_str().unwrap(), "video/mp4", Some("bytes=200-")).unwrap().status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(serve_file(f.to_str().unwrap(), "video/mp4", None).unwrap().status(), StatusCode::OK);
        let _ = std::fs::remove_file(f);
    }
}

async fn stream_project_media_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((id, kind)): AxumPath<(String, String)>,
    Query(q): Query<MediaTokenQuery>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    check_media_auth(&st, &headers, &q)?;
    let proj = production::list_projects(&st.db)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Project not found"))?;

    let (path_opt, content_type) = match kind.as_str() {
        "video_16_9" => (proj.video_16_9_path, "video/mp4"),
        "video_9_16" => (proj.video_9_16_path, "video/mp4"),
        // whatever its shape is
        "video" => (proj.video_9_16_path.or(proj.video_16_9_path), "video/mp4"),
        "thumbnail" => (proj.thumbnail_path, "image/png"),
        "audio" => (proj.audio_path, "audio/wav"),
        "subtitles" => (proj.subtitle_path, "text/plain; charset=utf-8"),
        _ => return Err(err_resp(StatusCode::BAD_REQUEST, "Unknown media kind")),
    };
    let path = path_opt.ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Media artifact not generated"))?;
    if content_type.starts_with("video/") || content_type.starts_with("audio/") {
        let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok()).map(String::from);
        return tokio::task::spawn_blocking(move || serve_file(&path, content_type, range.as_deref()))
            .await
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .map_err(|e| err_resp(StatusCode::NOT_FOUND, e.to_string()));
    }
    let bytes = std::fs::read(&path).map_err(|e| err_resp(StatusCode::NOT_FOUND, e.to_string()))?;
    let final_ct = if kind == "thumbnail" && (bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml")) {
        "image/svg+xml"
    } else if kind == "thumbnail" && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        content_type
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, final_ct)
        .header(header::ACCEPT_RANGES, "bytes")
        .body(Body::from(bytes))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct RerenderReq {
    scenes: Vec<production::SceneSpec>,
}

async fn rerender_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<RerenderReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let existing = production::list_projects(&st.db).map_err(bad)?.into_iter().find(|p| p.id == id).ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Episodio no encontrado"))?;
    let turn = take_turn(&format!("Rehaciendo: {}", existing.title))?;
    let proj = if existing.script.pointer("/skill/play").is_some() {
        orivon_core::play::rerender(&st.db, &st.workspace_dir, &existing, &body.scenes).await.map_err(bad)?
    } else if existing.script.pointer("/skill/sketch").is_some() {
        orivon_core::sketch::rerender(&st.db, &st.workspace_dir, &existing, &body.scenes).await.map_err(bad)?
    } else {
        let (db, ws, id2) = (st.db.clone(), st.workspace_dir.clone(), id.clone());
        tokio::task::spawn_blocking(move || production::rerender_project(&db, &ws, &id2, body.scenes)).await.map_err(bad)?.map_err(bad)?
    };
    let _ = orivon_core::auditors::audit_project(&st.db, &st.workspace_dir, &proj).await;
    let qa = quality::evaluate_project(&st.db, &proj, true, quality::threshold(&st.db))
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    turn.done(format!("Episodio rehecho: «{}» (QA {:.0}/100)", proj.title, qa.total_score));
    Ok(Json(serde_json::json!({"project": proj, "quality_review": qa})))
}

async fn tools_status_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<runtime_tools::RuntimeToolsStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(runtime_tools::detect_runtime_tools(&st.workspace_dir)))
}

async fn install_ffmpeg_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let msg = runtime_tools::install_portable_ffmpeg(&st.workspace_dir)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let status = runtime_tools::detect_runtime_tools(&st.workspace_dir);
    Ok(Json(serde_json::json!({"message": msg, "tools": status})))
}

async fn autonomy_status_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let enabled = autonomous_loop::is_autonomy_enabled(&st.db);
    let cadence = scheduler::get_costa_rica_cadence(Utc::now());
    Ok(Json(serde_json::json!({
        "autonomy_enabled": enabled,
        "cadence": cadence,
        "episodes_per_day": autonomous_loop::episodes_per_day(&st.db),
        "produced_today": autonomous_loop::produced_today(&st.db),
        "upcoming_posts": autonomous_loop::upcoming_posts(&st.db),
    })))
}

#[derive(Deserialize)]
struct AutonomyConfigReq {
    episodes_per_day: u32,
}

async fn autonomy_config_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AutonomyConfigReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let n = autonomous_loop::set_episodes_per_day(&st.db, body.episodes_per_day, "owner")
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "episodes_per_day": n })))
}

#[derive(Deserialize)]
struct AutonomyToggleReq {
    enabled: bool,
}

async fn autonomy_toggle_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AutonomyToggleReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    autonomous_loop::set_autonomy_enabled(&st.db, body.enabled, "owner")
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({"autonomy_enabled": body.enabled})))
}

#[derive(Deserialize)]
struct AutonomyTickReq {
    force_production: Option<bool>,
}

async fn autonomy_tick_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AutonomyTickReq>,
) -> Result<Json<autonomous_loop::AutonomyTickReport>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    autonomous_loop::run_autonomous_tick(&st.db, &st.workspace_dir, body.force_production.unwrap_or(false))
        .await
        .map(Json)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct VectorSearchQuery {
    q: String,
    namespace: Option<String>,
}

async fn vector_search_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<VectorSearchQuery>,
) -> Result<Json<Vec<vector_store::VectorMatch>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    vector_store::search_similar(&st.db, query.namespace.as_deref(), &query.q, 8)
        .map(Json)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn vault_status_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(serde_json::json!({
        "anthropic_api_key_set": vault::has_secret(&st.workspace_dir, "anthropic_api_key"),
        "gemini_api_key_set": vault::has_secret(&st.workspace_dir, "gemini_api_key"),
        "github_update_token_set": vault::has_secret(&st.workspace_dir, "github_update_token")
    })))
}

#[derive(Deserialize)]
struct VaultSecretReq {
    key_name: String,
    value: String,
}

async fn vault_set_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<VaultSecretReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let backend = vault::store_secret(&st.workspace_dir, &body.key_name, &body.value)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    let _ = security::record_audit(&st.db, "owner", "vault_store_secret", &body.key_name, true, &backend);
    Ok(Json(serde_json::json!({"ok": true, "backend": backend})))
}

#[derive(Deserialize)]
struct ClaudeConsultReq {
    agent_id: Option<String>,
    prompt: String,
}

async fn claude_consult_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ClaudeConsultReq>,
) -> Result<Json<claude::LiveConsultResponse>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let res = claude::consult_claude_live(
        &st.db,
        &st.workspace_dir,
        body.agent_id.as_deref().unwrap_or("ceo"),
        "Mon",
        "You are an Orivon executive/creative advisor. Respond concisely.",
        &body.prompt,
        false,
    )
    .await;
    Ok(Json(res))
}

#[derive(Deserialize)]
struct OAuthConfigReq {
    client_id: String,
    client_secret: String,
}

async fn oauth_config_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(platform): AxumPath<String>,
    Json(body): Json<OAuthConfigReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    oauth::save_oauth_app_credentials(&st.db, &st.workspace_dir, &platform, &body.client_id, &body.client_secret)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({"ok": true, "platform": platform})))
}

async fn oauth_start_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(platform): AxumPath<String>,
) -> Result<Json<oauth::OAuthStartResponse>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let start = oauth::begin_oauth_pkce(&st.db, &st.workspace_dir, &platform).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    // The consent screen opens in the owner's real browser (the desktop webview cannot).
    let _ = publisher::open_in_browser(&start.auth_url);
    Ok(Json(start))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[derive(Deserialize)]
struct OAuthCallbackQuery {
    code: String,
    state: String,
}

async fn oauth_callback_ep(
    State(st): State<Arc<AppState>>,
    AxumPath(platform): AxumPath<String>,
    Query(q): Query<OAuthCallbackQuery>,
) -> Response {
    match oauth::complete_oauth_callback(&st.db, &st.workspace_dir, &platform, &q.code, &q.state).await {
        Ok(msg) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(format!("<html><body style='font-family:sans-serif;background:#0b0f17;color:#f8fafc;padding:40px'><h2>Orivon: cuenta conectada</h2><p>{}</p><p>Ya puedes cerrar esta pestaña y volver a Orivon.</p></body></html>", html_escape(&msg))))
            .unwrap(),
        Err(e) => Response::builder()
            .status(StatusCode::BAD_REQUEST)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(format!("<html><body style='font-family:sans-serif;background:#0b0f17;color:#f87171;padding:40px'><h2>Orivon: no se pudo conectar</h2><p>{}</p></body></html>", html_escape(&format!("{e:#}")))))
            .unwrap(),
    }
}

async fn oauth_disconnect_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(platform): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    oauth::disconnect_oauth_platform(&st.db, &st.workspace_dir, &platform)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({"ok": true, "platform": platform})))
}

// ---------------------------------------------------------------------------------------------
// Phase 6: publishing
// ---------------------------------------------------------------------------------------------

fn bad(e: impl std::fmt::Display) -> (StatusCode, Json<ApiError>) {
    err_resp(StatusCode::BAD_REQUEST, e.to_string())
}

async fn get_publish_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let cfg = publisher::get_config(&st.db);
    let queue = publisher::list_queue(&st.db, &cfg).map_err(bad)?;
    Ok(Json(serde_json::json!({
        "config": cfg,
        "accounts": publisher::accounts_overview(&st.workspace_dir),
        "queue": queue,
        "redirect_base": "http://127.0.0.1:47821/api/v1/oauth",
    })))
}

async fn set_publish_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<publisher::PublishConfig>,
) -> Result<Json<publisher::PublishConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    publisher::set_config(&st.db, &body, "owner").map(Json).map_err(bad)
}

#[derive(Deserialize)]
struct PublishPlanReq {
    project_id: String,
    #[serde(default)]
    now: bool,
}

async fn publish_plan_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<PublishPlanReq>,
) -> Result<Json<publisher::PlanReport>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    publisher::plan_project(&st.db, &st.workspace_dir, &body.project_id, body.now, "owner").await.map(Json).map_err(bad)
}

async fn publish_action_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((id, action)): AxumPath<(String, String)>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    match action.as_str() {
        "approve" => publisher::approve(&st.db, &id).map_err(bad)?,
        "cancel" => publisher::withdraw(&st.db, &st.workspace_dir, &id).await.map_err(bad)?,
        "retry" => publisher::retry(&st.db, &id).map_err(bad)?,
        "now" => {
            publisher::publish_now(&st.db, &id).map_err(bad)?;
            let out = publisher::publish_one(&st.db, &st.workspace_dir, &id).await.map_err(|e| bad(format!("{e:#}")))?;
            return Ok(Json(serde_json::json!({ "ok": true, "outcome": out })));
        }
        _ => return Err(bad("acción desconocida")),
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct PublishEditReq {
    title: String,
    caption: String,
}

async fn publish_edit_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<PublishEditReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    publisher::edit_text(&st.db, &id, &body.title, &body.caption).map_err(bad)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct MetaTokenReq {
    token: String,
}

async fn publish_meta_token_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<MetaTokenReq>,
) -> Result<Json<publisher::MetaConnection>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    publisher::connect_meta(&st.db, &st.workspace_dir, &body.token).await.map(Json).map_err(|e| bad(format!("{e:#}")))
}

async fn publish_run_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let rep = publisher::process_due(&st.db, &st.workspace_dir).await;
    let metrics = publisher::collect_metrics(&st.db, &st.workspace_dir).await.unwrap_or(0);
    Ok(Json(serde_json::json!({ "report": rep, "metrics_collected": metrics })))
}

#[derive(Deserialize)]
struct TriageReq {
    comment: String,
}

async fn social_triage_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<TriageReq>,
) -> Result<Json<social::CommentTriageResult>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(social::triage_comment(&body.comment)))
}

async fn tunnel_status_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<remote_tunnel::TunnelStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir)))
}

#[derive(Deserialize)]
struct TunnelConfigReq {
    remote_url: String,
    hostname: Option<String>,
}

async fn tunnel_config_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<TunnelConfigReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    remote_tunnel::set_remote_endpoint(&st.db, &body.remote_url, "owner")
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut cfg_path = None;
    if let Some(ref host) = body.hostname {
        if !host.trim().is_empty() {
            cfg_path = Some(
                remote_tunnel::generate_cloudflared_config(&st.workspace_dir, host)
                    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?,
            );
        }
    }
    let status = remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir);
    Ok(Json(serde_json::json!({"status": status, "config_path": cfg_path})))
}

async fn list_nodes_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<nodes::ComputeNode>>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    nodes::list_nodes(&st.db).map(Json).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct PairNodeReq {
    name: String,
    endpoint: String,
    os_arch: String,
    benchmark_score: Option<f64>,
}

async fn pair_node_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<PairNodeReq>,
) -> Result<Json<nodes::NodePairingBundle>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    nodes::pair_node(&st.db, &body.name, &body.endpoint, &body.os_arch, body.benchmark_score.unwrap_or(85.0))
        .map(Json)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

async fn dispatch_node_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<nodes::NodeDispatchResult>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    nodes::dispatch_or_failover(&st.db, &id, serde_json::json!({"task": "health_probe"}))
        .await
        .map(Json)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

async fn get_gemini_images_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<gemini_images::GeminiImageConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(gemini_images::get_config(&st.db, &st.workspace_dir)))
}

#[derive(Deserialize)]
struct SetGeminiImageReq {
    enabled: bool,
    model: Option<String>,
    brain_enabled: Option<bool>,
    brain_model: Option<String>,
    api_key: Option<String>,
}

async fn set_gemini_images_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<SetGeminiImageReq>,
) -> Result<Json<gemini_images::GeminiImageConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    gemini_images::set_full_config(
        &st.db,
        &st.workspace_dir,
        body.enabled,
        body.model.as_deref(),
        body.brain_enabled,
        body.brain_model.as_deref(),
        body.api_key.as_deref(),
        "owner",
    )
    .map(Json)
    .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct TestGeminiImageReq {
    prompt: String,
    aspect_ratio: Option<String>,
}

async fn test_gemini_images_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<TestGeminiImageReq>,
) -> Result<Json<gemini_images::GeminiImageOutcome>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let out_path = st.workspace_dir.join("renders").join("gemini_test_preview.png");
    let res = gemini_images::generate_image_if_enabled(
        &st.db,
        &st.workspace_dir,
        &body.prompt,
        body.aspect_ratio.as_deref().unwrap_or("16:9"),
        &out_path,
    )
    .await;
    Ok(Json(res))
}

async fn preview_gemini_image_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<MediaTokenQuery>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    check_media_auth(&st, &headers, &q)?;
    let path = st.workspace_dir.join("renders").join("gemini_test_preview.png");
    let bytes = std::fs::read(&path).map_err(|_| err_resp(StatusCode::NOT_FOUND, "No Gemini preview image yet"))?;
    let mime = if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        "image/svg+xml"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") {
        "image/webp"
    } else {
        "image/png"
    };
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(bytes))
        .unwrap())
}

#[derive(Deserialize)]
struct GeminiConsultReq {
    agent_id: Option<String>,
    task_kind: Option<String>,
    prompt: String,
    save_learning: Option<bool>,
}

async fn start_tunnel_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<remote_tunnel::TunnelStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    remote_tunnel::start_quick_tunnel(&st.db, &st.workspace_dir)
        .await
        .map(Json)
        .map_err(|e| err_resp(StatusCode::BAD_GATEWAY, e.to_string()))
}

async fn stop_tunnel_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<remote_tunnel::TunnelStatus>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    remote_tunnel::stop_quick_tunnel(&st.db)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(remote_tunnel::get_tunnel_status(&st.db, &st.workspace_dir)))
}

async fn consult_gemini_brain_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<GeminiConsultReq>,
) -> Result<Json<gemini_images::GeminiBrainOutcome>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let res = gemini_images::consult_gemini_brain(
        &st.db,
        &st.workspace_dir,
        body.agent_id.as_deref().unwrap_or("creative_director"),
        body.task_kind.as_deref().unwrap_or("creative_strategy"),
        &body.prompt,
        body.save_learning.unwrap_or(true),
    )
    .await;
    Ok(Json(res))
}

// ---------------------------------------------------------------------------------------------
// Brain router (Claude Code CLI / Gemini / local) and Kling
// ---------------------------------------------------------------------------------------------

async fn get_brain_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let cfg = brain::get_config(&st.db);
    let status = brain::provider_status(&st.db, &st.workspace_dir).await;
    let (usage, recent) = brain::usage_summary(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let routes: serde_json::Map<String, serde_json::Value> = brain::TaskKind::all()
        .iter()
        .map(|t| (t.as_str().to_string(), serde_json::json!(cfg.route_for(*t))))
        .collect();
    Ok(Json(serde_json::json!({
        "config": cfg,
        "status": status,
        "usage": usage,
        "recent": recent,
        "effective_routes": routes,
    })))
}

async fn set_brain_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<brain::BrainConfig>,
) -> Result<Json<brain::BrainConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    brain::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct BrainTestReq {
    provider: String,
    prompt: Option<String>,
}

async fn test_brain_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<BrainTestReq>,
) -> Result<Json<brain::BrainResponse>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    Ok(Json(brain::test_provider(&st.db, &st.workspace_dir, &body.provider, body.prompt.as_deref().unwrap_or("")).await))
}

async fn get_kling_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let jobs = kling::list_jobs(&st.db, 20).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({
        "config": kling::get_config(&st.db),
        "credentials_set": kling::credentials_set(&st.workspace_dir),
        "spent_this_month_usd": kling::spent_this_month_usd(&st.db),
        "jobs": jobs,
    })))
}

async fn set_kling_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<kling::KlingConfig>,
) -> Result<Json<kling::KlingConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    kling::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

async fn test_kling_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    match kling::test_credentials(&st.workspace_dir).await {
        Ok(msg) => Ok(Json(serde_json::json!({"ok": true, "message": msg}))),
        Err(e) => Ok(Json(serde_json::json!({"ok": false, "message": e.to_string()}))),
    }
}

// ---------------------------------------------------------------------------------------------
// Knowledge (Phase 3): example memory, playbook, house model
// ---------------------------------------------------------------------------------------------

async fn get_knowledge_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let ie = |e: anyhow::Error| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    let _ = knowledge::refresh_performance(&st.db);
    let examples: Vec<serde_json::Value> = knowledge::list_examples(&st.db, 40)
        .map_err(ie)?
        .into_iter()
        .map(|e| {
            let strength = e.strength();
            let mut v = serde_json::to_value(&e).unwrap_or_default();
            v["strength"] = serde_json::json!(strength);
            v
        })
        .collect();
    Ok(Json(serde_json::json!({
        "config": knowledge::get_config(&st.db),
        "summary": knowledge::summary(&st.db).map_err(ie)?,
        "playbook": knowledge::playbook(&st.db, true).map_err(ie)?,
        "examples": examples,
        "house_model": knowledge::LOCAL_MODEL_NAME,
    })))
}

async fn set_knowledge_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<knowledge::KnowledgeConfig>,
) -> Result<Json<knowledge::KnowledgeConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    knowledge::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

async fn distill_knowledge_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<knowledge::DistillReport>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    Ok(Json(knowledge::distill(&st.db, &st.workspace_dir).await))
}

async fn build_house_model_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    match knowledge::build_local_model(&st.db).await {
        Ok(m) => Ok(Json(serde_json::json!({"ok": true, "model": m}))),
        Err(e) => Ok(Json(serde_json::json!({"ok": false, "message": e.to_string()}))),
    }
}

#[derive(Deserialize)]
struct RuleReq {
    id: Option<String>,
    active: Option<bool>,
    area: Option<String>,
    rule: Option<String>,
}

async fn knowledge_rule_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<RuleReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let br = |e: anyhow::Error| err_resp(StatusCode::BAD_REQUEST, e.to_string());
    if let (Some(id), Some(active)) = (body.id.as_deref(), body.active) {
        knowledge::set_rule_active(&st.db, id, active).map_err(br)?;
        return Ok(Json(serde_json::json!({"ok": true})));
    }
    let rule = knowledge::add_owner_rule(&st.db, body.area.as_deref().unwrap_or("general"), body.rule.as_deref().unwrap_or("")).map_err(br)?;
    Ok(Json(serde_json::json!({"ok": true, "rule": rule})))
}

#[derive(Deserialize)]
struct RateReq {
    project_id: String,
    rating: i64,
}

async fn rate_example_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<RateReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    knowledge::rate_example(&st.db, &body.project_id, body.rating).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({"ok": true})))
}

// ---------------------------------------------------------------------------------------------
// Trends (Phase 4): signals, editorial charter, topic proposals
// ---------------------------------------------------------------------------------------------

async fn get_trends_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let ie = |e: anyhow::Error| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    Ok(Json(serde_json::json!({
        "config": trends::get_config(&st.db),
        "proposals": trends::list_proposals(&st.db, true, 60).map_err(ie)?,
        "signals": trends::recent_signals(&st.db, 48, 80).map_err(ie)?,
        "last_refresh_at": trends::last_refresh_at(&st.db),
        "youtube_key_set": vault::has_secret(&st.workspace_dir, "youtube_api_key"),
    })))
}

async fn set_trends_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<trends::TrendsConfig>,
) -> Result<Json<trends::TrendsConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    trends::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

async fn refresh_trends_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<trends::RefreshReport>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    Ok(Json(trends::refresh(&st.db, &st.workspace_dir).await))
}

#[derive(Deserialize)]
struct ProposalReq {
    id: String,
    status: Option<String>,
}

async fn trend_proposal_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ProposalReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    trends::set_proposal_status(&st.db, &body.id, body.status.as_deref().unwrap_or("approved"))
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({"ok": true})))
}

/// Produces an episode from a proposal right away (owner override of the schedule).
async fn produce_trend_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ProposalReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if security::is_emergency_stop(&st.db).unwrap_or(false) {
        return Err(err_resp(StatusCode::CONFLICT, "Global Emergency Stop is active"));
    }
    let ie = |e: anyhow::Error| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    let p = trends::list_proposals(&st.db, true, 500)
        .map_err(ie)?
        .into_iter()
        .find(|p| p.id == body.id)
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Proposal not found"))?;
    let turn = take_turn(&p.title)?;
    trends::set_proposal_status(&st.db, &p.id, "used").map_err(ie)?;
    let notes = format!("Tendencia que lo hace oportuno: {}\nÁngulo propuesto: {}\nGancho propuesto: {}", p.why_now, p.angle, p.hook);
    let proj = production::run_full_production(&st.db, &st.workspace_dir, &p.title, &p.pillar, "es", Some(&notes))
        .await
        .map_err(ie)?;
    let _ = vector_store::index_document(&st.db, "scripts", &proj.id, &format!("{} — {}", proj.title, proj.script));
    let qa = orivon_core::pipeline::review_and_learn(&st.db, &st.workspace_dir, &proj, false).await.map_err(ie)?.qa;
    turn.done(format!("Episodio listo: «{}» (QA {:.0}/100)", proj.title, qa.total_score));
    Ok(Json(serde_json::json!({"project": proj, "quality_review": qa})))
}

// ---------------------------------------------------------------------------------------------
// Media quality (Phase 5): neural voice, stock clips, captions, music, thumbnails
// ---------------------------------------------------------------------------------------------

async fn get_media_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(serde_json::json!({
        "config": media::get_config(&st.db),
        "status": media::status(&st.workspace_dir),
    })))
}

async fn set_media_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<media::MediaConfig>,
) -> Result<Json<media::MediaConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    media::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct InstallVoiceReq {
    voice: String,
}

async fn install_voice_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<InstallVoiceReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    match media::install_piper(&st.workspace_dir, &body.voice).await {
        Ok(msg) => {
            let _ = security::record_audit(&st.db, "owner", "install_piper_voice", &body.voice, true, &msg);
            Ok(Json(serde_json::json!({"ok": true, "message": msg})))
        }
        Err(e) => Ok(Json(serde_json::json!({"ok": false, "message": e.to_string()}))),
    }
}

/// Synthesizes a short sample with the configured voice and returns it as a WAV.
async fn voice_sample_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<axum::response::Response, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let cfg = media::get_config(&st.db);
    let out = st.workspace_dir.join("voice_sample.wav");
    let texts = vec!["¿Sabías que el cielo no es azul por el agua del mar? Es la luz del Sol rebotando en el aire.".to_string()];
    let ws = st.workspace_dir.clone();
    let out2 = out.clone();
    let track = tokio::task::spawn_blocking(move || orivon_core::audio::synthesize_scene_voices(&ws, &out2, &texts, "es", &cfg, false, &[]))
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| err_resp(StatusCode::CONFLICT, "No hay voz disponible (instala Piper o una voz del sistema)"))?;
    let bytes = std::fs::read(&out).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let _ = std::fs::remove_file(&out);
    Ok(axum::response::Response::builder()
        .header("content-type", "audio/wav")
        .header("x-orivon-voice-engine", track.engine)
        .body(axum::body::Body::from(bytes))
        .unwrap())
}

// ---------------------------------------------------------------------------------------------
// Test mode, quality auditors, episodes and ratings, reference videos, approvals inbox
// ---------------------------------------------------------------------------------------------

async fn testmode_status_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(serde_json::json!({
        "testmode": orivon_core::testmode::status(&st.db),
        "turns": orivon_core::skills::mode(&st.db) == "rotate",
        "skill": orivon_core::skills::next_in_turn(&st.db).filter(|_| orivon_core::skills::mode(&st.db) == "rotate").and_then(|id| orivon_core::skills::get(&st.db, &id))
            .or_else(|| orivon_core::skills::list(&st.db).into_iter().find(|s| s.primary)).map(|s| serde_json::json!({
            "name": s.name, "version": s.version_label,
            "candidate": s.candidate.as_ref().map(|c| serde_json::json!({"rev": c.rev, "runs": c.runs, "rules": c.rules})),
        })),
        "operation": orivon_core::operation::snapshot(),
        "references": orivon_core::auditors::list_references(&st.db).map(|r| r.len()).unwrap_or(0),
    })))
}

async fn testmode_start_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::testmode::start(st.db.clone(), st.workspace_dir.clone()).map_err(|e| err_resp(StatusCode::CONFLICT, e.to_string()))?;
    let _ = security::record_audit(&st.db, "owner", "testmode_start", "testmode", true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn testmode_stop_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::testmode::stop();
    let _ = security::record_audit(&st.db, "owner", "testmode_stop", "testmode", true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize, Default)]
struct EpisodesQuery {
    /// "1" demos only, "0" real only, anything else all
    #[serde(default)]
    demo: String,
    #[serde(default)]
    limit: Option<usize>,
}

/// Every episode with its quality, auditors, owner rating and platform numbers (analytics + rating).
async fn episodes_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, Query(q): Query<EpisodesQuery>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let limit = q.limit.unwrap_or(60).min(300) as i64;
    let filter = match q.demo.as_str() {
        "1" => "WHERE p.demo = 1",
        "0" => "WHERE p.demo = 0",
        _ => "",
    };
    let rows: Vec<serde_json::Value> = {
        let conn = st.db.lock().unwrap();
        let sql = format!(
            "SELECT p.id, p.title, p.pillar, p.status, p.created_at, p.demo, (p.video_9_16_path IS NOT NULL OR p.video_16_9_path IS NOT NULL),
                    e.qa_total, e.critic_score, e.owner_stars, COALESCE(e.owner_note, ''), e.perf_score,
                    (SELECT AVG(score) FROM audits a WHERE a.project_id = p.id),
                    (SELECT COALESCE(SUM(m.views),0) FROM metrics_windows m WHERE m.project_id = p.id),
                    (SELECT COALESCE(SUM(m.likes),0) FROM metrics_windows m WHERE m.project_id = p.id),
                    (SELECT COUNT(*) FROM scheduled_posts sp WHERE sp.project_id = p.id AND sp.status = 'published'),
                    json_extract(p.script_json, '$.skill.name'), json_extract(p.script_json, '$.skill.version'),
                    json_extract(p.script_json, '$.skill.candidate'), json_extract(p.script_json, '$.skill.report.score')
             FROM projects p LEFT JOIN script_examples e ON e.project_id = p.id {filter}
             ORDER BY p.created_at DESC LIMIT ?1"
        );
        let mut stmt = conn.prepare(&sql).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let it = stmt
            .query_map([limit], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "niche": r.get::<_, String>(2)?,
                    "status": r.get::<_, String>(3)?,
                    "created_at": r.get::<_, String>(4)?,
                    "demo": r.get::<_, i64>(5)? == 1,
                    "has_video": r.get::<_, bool>(6)?,
                    "qa": r.get::<_, Option<f64>>(7)?,
                    "critic": r.get::<_, Option<f64>>(8)?,
                    "stars": r.get::<_, Option<i64>>(9)?,
                    "note": r.get::<_, String>(10)?,
                    "perf": r.get::<_, Option<f64>>(11)?,
                    "audit": r.get::<_, Option<f64>>(12)?,
                    "views": r.get::<_, Option<f64>>(13)?.unwrap_or(0.0),
                    "likes": r.get::<_, Option<f64>>(14)?.unwrap_or(0.0),
                    "published": r.get::<_, i64>(15)?,
                    "skill": r.get::<_, Option<String>>(16)?.map(|name| serde_json::json!({
                        "name": name,
                        "version": r.get::<_, Option<String>>(17).ok().flatten(),
                        "candidate": r.get::<_, Option<i64>>(18).ok().flatten().map(|c| c == 1).unwrap_or(false),
                        "script_score": r.get::<_, Option<f64>>(19).ok().flatten(),
                    })),
                }))
            })
            .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        it.flatten().collect()
    };
    let rows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|mut r| {
            let id = r["id"].as_str().unwrap_or("").to_string();
            r["audits"] = serde_json::to_value(orivon_core::auditors::audits_for(&st.db, &id)).unwrap_or_default();
            r
        })
        .collect();
    let n = rows.len().max(1) as f64;
    let avg = |k: &str| {
        let v: Vec<f64> = rows.iter().filter_map(|r| r[k].as_f64()).collect();
        if v.is_empty() { serde_json::Value::Null } else { serde_json::json!((v.iter().sum::<f64>() / v.len() as f64 * 10.0).round() / 10.0) }
    };
    let summary = serde_json::json!({
        "episodes": rows.len(),
        "demos": rows.iter().filter(|r| r["demo"].as_bool() == Some(true)).count(),
        "published": rows.iter().filter(|r| r["published"].as_i64().unwrap_or(0) > 0).count(),
        "rated": rows.iter().filter(|r| !r["stars"].is_null()).count(),
        "avg_qa": avg("qa"),
        "avg_audit": avg("audit"),
        "avg_stars": avg("stars"),
        "views": rows.iter().map(|r| r["views"].as_f64().unwrap_or(0.0)).sum::<f64>(),
        "likes": rows.iter().map(|r| r["likes"].as_f64().unwrap_or(0.0)).sum::<f64>(),
        "_n": n,
    });
    Ok(Json(serde_json::json!({ "summary": summary, "episodes": rows })))
}

#[derive(Deserialize)]
struct StarsReq {
    stars: i64,
    #[serde(default)]
    note: String,
}

async fn rate_episode_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(body): Json<StarsReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let note: String = body.note.chars().take(500).collect();
    knowledge::rate_stars(&st.db, &id, body.stars, &note).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    // the skill's evolution weighs the owner's stars too
    orivon_core::skills::set_run_stars(&st.db, &id, body.stars);
    let _ = security::record_audit(&st.db, "owner", "rate_episode", &id, true, &format!("{}★ {note}", body.stars));
    learn_when_free(&st);
    Ok(Json(serde_json::json!({ "ok": true, "learning": !note.trim().is_empty() })))
}

/// A comment of the owner is turned into changes right away, unless the team is working: then the
/// episode in progress keeps the graphics card and the comment is read when it ends.
fn learn_when_free(st: &Arc<AppState>) {
    if orivon_core::operation::is_running() || security::is_emergency_stop(&st.db).unwrap_or(false) {
        return;
    }
    let st = st.clone();
    tokio::spawn(async move {
        // the phone and the desktop send several ratings in a row while the owner types
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        if orivon_core::operation::is_running() {
            return;
        }
        for n in orivon_core::pipeline::learn(&st.db, &st.workspace_dir).await {
            let _ = orivon_core::orchestrator::publish_event(&st.db, "learning.applied", "learning_supervisor", serde_json::json!({ "title": n }));
        }
    });
}

/// What the company has learned as numbers and rules, and whether each change helped.
async fn learning_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let t = orivon_core::tuning::get(&st.db);
    let d = orivon_core::tuning::Tuning::default();
    let knobs: Vec<serde_json::Value> = orivon_core::tuning::KNOBS
        .iter()
        .map(|k| serde_json::json!({ "id": k.id, "label": k.label, "min": k.min, "max": k.max, "step": k.step, "value": t.get(k.id), "default": d.get(k.id) }))
        .collect();
    // marks of the auditors, episode by episode (oldest first), to see whether it improves
    let (series, pending): (Vec<serde_json::Value>, i64) = {
        let conn = st.db.lock().unwrap();
        let v = conn
            .prepare(
                "SELECT p.title, p.created_at, COALESCE(json_extract(p.script_json, '$.skill.id'), ''), AVG(a.score), (SELECT owner_stars FROM script_examples e WHERE e.project_id = p.id)
                 FROM projects p JOIN audits a ON a.project_id = p.id GROUP BY p.id ORDER BY p.created_at DESC LIMIT 40",
            )
            .and_then(|mut s| {
                s.query_map([], |r| {
                    Ok(serde_json::json!({ "title": r.get::<_, String>(0)?, "at": r.get::<_, String>(1)?, "skill": r.get::<_, String>(2)?, "score": (r.get::<_, f64>(3)? * 10.0).round() / 10.0, "stars": r.get::<_, Option<i64>>(4)? }))
                })
                .map(|it| it.flatten().collect::<Vec<_>>())
            })
            .unwrap_or_default();
        let p = conn.query_row("SELECT COUNT(*) FROM script_examples WHERE note_learned = 0 AND TRIM(owner_note) != ''", [], |r| r.get(0)).unwrap_or(0);
        (v.into_iter().rev().collect(), p)
    };
    let testing: Vec<_> = knowledge::playbook(&st.db, true).unwrap_or_default().into_iter().filter(|r| r.origin.starts_with("auditor:") && !r.active && r.result.is_empty() && !r.created_at.is_empty() && r.confidence == 0.5).take(12).collect();
    Ok(Json(serde_json::json!({
        "knobs": knobs,
        "changes": orivon_core::tuning::changes(&st.db, 40),
        "waiting_second_opinion": testing,
        "episodes": series,
        "pending_comments": pending,
        "quality_threshold": quality::threshold(&st.db),
        "models": { "writer": if orivon_core::local_llm::writer_ready() && knowledge::get_config(&st.db).two_models { orivon_core::local_llm::WRITER_MODEL } else { orivon_core::local_llm::PREFERRED_MODEL }, "eyes": orivon_core::local_llm::PREFERRED_MODEL, "writer_ready": orivon_core::local_llm::writer_ready() },
    })))
}

#[derive(Deserialize)]
struct KnobReq {
    id: String,
    value: f64,
}

async fn learning_knob_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<KnobReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if b.id == "quality_threshold" {
        quality::set_threshold(&st.db, b.value as i64).map_err(bad)?;
    } else {
        orivon_core::tuning::set_value(&st.db, &b.id, b.value).ok_or_else(|| bad("ese ajuste no existe"))?;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn learning_undo_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::tuning::undo(&st.db, &id).map_err(bad)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SkillModeReq {
    mode: String,
}

async fn skill_mode_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<SkillModeReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::set_mode(&st.db, &b.mode).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "skill_mode", &b.mode, true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn skill_rotation_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>, Json(b): Json<SkillEnableReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::set_in_rotation(&st.db, &id, b.enabled).map_err(bad)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Switches the owner's cloned voice on or off.
async fn voiceclone_enable_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<SkillEnableReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if b.enabled && !orivon_core::voiceclone::ready(&st.workspace_dir) {
        return Err(err_resp(StatusCode::CONFLICT, "Tu voz todavía no está lista: falta la grabación o terminar de instalar el motor"));
    }
    let mut c = media::get_config(&st.db);
    c.tts_engine = if b.enabled { "clone" } else { "auto" }.into();
    media::set_config(&st.db, &c, "owner").map_err(bad)?;
    Ok(Json(serde_json::json!({ "ok": true, "enabled": b.enabled })))
}

async fn audit_episode_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let proj = production::list_projects(&st.db)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Episodio no encontrado"))?;
    let rep = orivon_core::auditors::audit_project(&st.db, &st.workspace_dir, &proj).await.map_err(|e| err_resp(StatusCode::CONFLICT, e.to_string()))?;
    Ok(Json(serde_json::to_value(rep).unwrap_or_default()))
}

async fn references_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let refs = orivon_core::auditors::list_references(&st.db).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let (brief, _) = orivon_core::auditors::reference_brief(&st.db);
    Ok(Json(serde_json::json!({ "references": refs, "brief": brief })))
}

#[derive(Deserialize)]
struct RefUploadQuery {
    #[serde(default)]
    name: String,
}

// ---------------------------------------------------------------------------------------------
// Skills
// ---------------------------------------------------------------------------------------------

async fn skills_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let active = orivon_core::skills::primary(&st.db).map(|a| serde_json::json!({"id": a.id, "name": a.name, "version": a.version_label, "rules": a.rules}));
    Ok(Json(serde_json::json!({
        "skills": orivon_core::skills::list(&st.db),
        "active": active,
        "eval_rounds": orivon_core::skills::EVAL_ROUNDS,
        "propose_every": orivon_core::skills::PROPOSE_EVERY,
        "mode": orivon_core::skills::mode(&st.db),
        "next": if orivon_core::skills::mode(&st.db) == "rotate" { orivon_core::skills::next_in_turn(&st.db) } else { None },
    })))
}

async fn skill_upload_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<RefUploadQuery>,
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let (db, ws, name) = (st.db.clone(), st.workspace_dir.clone(), q.name.clone());
    let info = tokio::task::spawn_blocking(move || orivon_core::skills::install_package(&db, &ws, &name, &body))
        .await
        .map_err(bad)?
        .map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "install_skill", &info.id, true, &q.name);
    Ok(Json(serde_json::to_value(info).unwrap_or_default()))
}

#[derive(Deserialize)]
struct SkillEnableReq {
    enabled: bool,
}

async fn skill_enable_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>, Json(b): Json<SkillEnableReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::set_enabled(&st.db, &id, b.enabled).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", if b.enabled { "enable_skill" } else { "disable_skill" }, &id, true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn skill_primary_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let id = if id == "none" { String::new() } else { id };
    orivon_core::skills::set_primary(&st.db, &id).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "primary_skill", &id, true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn skill_delete_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::delete(&st.db, &st.workspace_dir, &id).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "delete_skill", &id, true, "");
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SkillFileQuery {
    path: String,
}

async fn skill_file_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>, Query(q): Query<SkillFileQuery>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let text = orivon_core::skills::read_file(&st.workspace_dir, &id, &q.path).map_err(bad)?;
    Ok(Json(serde_json::json!({ "path": q.path, "text": text })))
}

async fn skill_revisions_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(serde_json::json!({ "revisions": orivon_core::skills::revisions(&st.db, &id) })))
}

async fn skill_promote_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath((id, rev)): AxumPath<(String, i64)>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::promote(&st.db, &id, rev).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "promote_skill_revision", &id, true, &format!("r{rev}"));
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn skill_retire_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath((id, rev)): AxumPath<(String, i64)>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::skills::retire(&st.db, &id, rev).map_err(bad)?;
    let _ = security::record_audit(&st.db, "owner", "retire_skill_revision", &id, true, &format!("r{rev}"));
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SkillCheckReq {
    text: String,
}

/// Checks any script text against the primary skill (the skill's validator, in Orivon).
async fn skill_check_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, Json(b): Json<SkillCheckReq>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let sk = orivon_core::skills::primary(&st.db).filter(|s| s.has_script_targets()).ok_or_else(|| bad("El validador de guiones necesita una skill de guion narrado como principal"))?;
    let parsed = orivon_core::skill_check::parse(&b.text);
    let report = orivon_core::skill_check::check(&parsed, &sk.targets);
    Ok(Json(serde_json::json!({ "skill": sk.name, "version": sk.version_label, "parsed": parsed, "report": report })))
}

/// Body: the raw video file.
async fn add_reference_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<RefUploadQuery>,
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if body.len() < 50_000 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "El archivo está vacío o no es un video"));
    }
    let rv = orivon_core::auditors::add_reference(&st.db, &st.workspace_dir, &q.name, &body).await.map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    let _ = security::record_audit(&st.db, "owner", "add_reference_video", &rv.id, true, &rv.file_name);
    Ok(Json(serde_json::to_value(rv).unwrap_or_default()))
}

async fn delete_reference_ep(State(st): State<Arc<AppState>>, headers: HeaderMap, AxumPath(id): AxumPath<String>) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::auditors::delete_reference(&st.db, &id).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn reference_video_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<MediaTokenQuery>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    check_media_auth(&st, &headers, &q)?;
    let p = orivon_core::auditors::reference_path(&st.db, &id).ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "No existe"))?;
    let bytes = std::fs::read(p).map_err(|_| err_resp(StatusCode::NOT_FOUND, "No existe"))?;
    Ok(Response::builder().header("content-type", "video/mp4").body(axum::body::Body::from(bytes)).unwrap())
}

/// Everything waiting for the owner in one place: authorisations, posts to approve, demos to rate.
async fn approvals_inbox_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let conn = st.db.lock().unwrap();
    let q = |sql: &str, f: &dyn Fn(&rusqlite::Row) -> rusqlite::Result<serde_json::Value>| -> Vec<serde_json::Value> {
        conn.prepare(sql).and_then(|mut s| s.query_map([], |r| f(r)).map(|it| it.flatten().collect())).unwrap_or_default()
    };
    let auths = q(
        "SELECT id, title, description, amount_usd, created_at FROM approvals WHERE status = 'pending' ORDER BY created_at DESC",
        &|r| Ok(serde_json::json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?, "amount_usd": r.get::<_, Option<f64>>(3)?, "created_at": r.get::<_, String>(4)? })),
    );
    let posts = q(
        "SELECT sp.id, sp.project_id, sp.platform, COALESCE(NULLIF(sp.title, ''), p.title), sp.scheduled_at_utc FROM scheduled_posts sp JOIN projects p ON p.id = sp.project_id
         WHERE sp.status = 'awaiting_approval' ORDER BY sp.scheduled_at_utc",
        &|r| Ok(serde_json::json!({ "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?, "platform": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?, "scheduled_for": r.get::<_, String>(4)? })),
    );
    let to_rate = q(
        "SELECT p.id, p.title, p.pillar, p.created_at FROM projects p JOIN script_examples e ON e.project_id = p.id
         WHERE e.owner_stars IS NULL AND (p.video_9_16_path IS NOT NULL OR p.video_16_9_path IS NOT NULL) ORDER BY p.created_at DESC LIMIT 20",
        &|r| Ok(serde_json::json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "niche": r.get::<_, String>(2)?, "created_at": r.get::<_, String>(3)? })),
    );
    Ok(Json(serde_json::json!({ "authorizations": auths, "posts": posts, "to_rate": to_rate })))
}

// ---------------------------------------------------------------------------------------------
// The owner's cloned voice
// ---------------------------------------------------------------------------------------------

async fn voiceclone_status_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let cfg = media::get_config(&st.db);
    let mut v = serde_json::to_value(orivon_core::voiceclone::status(&st.workspace_dir)).unwrap_or_default();
    v["tts_engine"] = serde_json::json!(cfg.tts_engine);
    Ok(Json(v))
}

async fn voiceclone_install_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if orivon_core::voiceclone::status(&st.workspace_dir).install_progress.is_some() {
        return Ok(Json(serde_json::json!({ "ok": true, "message": "La instalación ya está en curso" })));
    }
    let st2 = st.clone();
    tokio::spawn(async move {
        let r = orivon_core::voiceclone::install(&st2.workspace_dir).await;
        let (ok, msg) = match r {
            Ok(m) => (true, m),
            Err(e) => (false, e.to_string()),
        };
        let _ = security::record_audit(&st2.db, "owner", "install_voice_clone", "chatterbox", ok, &msg);
        if !ok {
            tracing::warn!("voice clone install failed: {msg}");
        }
    });
    Ok(Json(serde_json::json!({ "ok": true, "message": "Instalando la voz clonada en segundo plano" })))
}

#[derive(Deserialize)]
struct VoiceRefQuery {
    #[serde(default)]
    ext: String,
}

/// Body: the raw recording (webm/ogg/wav/mp3/m4a). Saved as the reference clip.
async fn voiceclone_reference_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<VoiceRefQuery>,
    body: axum::body::Bytes,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if body.len() < 2_000 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "La grabación está vacía"));
    }
    let ws = st.workspace_dir.clone();
    let secs = tokio::task::spawn_blocking(move || orivon_core::voiceclone::save_reference(&ws, &body, &q.ext))
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    let _ = security::record_audit(&st.db, "owner", "voice_reference", "owner_ref.wav", true, &format!("{secs:.1} s"));
    Ok(Json(serde_json::json!({ "ok": true, "seconds": secs })))
}

async fn voiceclone_reference_get_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<axum::response::Response, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let bytes = std::fs::read(orivon_core::voiceclone::reference_path(&st.workspace_dir)).map_err(|_| err_resp(StatusCode::NOT_FOUND, "Aún no grabaste tu voz"))?;
    Ok(axum::response::Response::builder().header("content-type", "audio/wav").body(axum::body::Body::from(bytes)).unwrap())
}

async fn voiceclone_reference_delete_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let _ = std::fs::remove_file(orivon_core::voiceclone::reference_path(&st.workspace_dir));
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------------------------------------------------------------------------------------------
// Scene images: local AI + free photos
// ---------------------------------------------------------------------------------------------

async fn get_visuals_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let ws = st.workspace_dir.clone();
    let status = tokio::task::spawn_blocking(move || orivon_core::visuals::status(&ws))
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "config": orivon_core::visuals::get_config(&st.db), "status": status })))
}

async fn set_visuals_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<orivon_core::visuals::VisualsConfig>,
) -> Result<Json<orivon_core::visuals::VisualsConfig>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::visuals::set_config(&st.db, &body, "owner").map(Json).map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))
}

static VISUALS_INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts the (multi-GB) install in the background; progress is reported by GET /api/v1/visuals.
async fn install_visuals_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if VISUALS_INSTALLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(Json(serde_json::json!({ "ok": true, "message": "La instalación ya está en curso" })));
    }
    let (db, ws) = (st.db.clone(), st.workspace_dir.clone());
    tokio::spawn(async move {
        let res = orivon_core::visuals::install_local_ai(&ws).await;
        let (ok, msg) = match res {
            Ok(m) => (true, m),
            Err(e) => (false, format!("{e:#}")),
        };
        let _ = security::record_audit(&db, "owner", "install_local_image_ai", "visuals", ok, &msg);
        VISUALS_INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
    Ok(Json(serde_json::json!({ "ok": true, "message": "Descarga iniciada" })))
}

#[derive(Deserialize)]
struct VisualSampleReq {
    source: String,
    text: String,
}

async fn visual_sample_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<VisualSampleReq>,
) -> Result<axum::response::Response, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let (path, label) = orivon_core::visuals::sample_image(&st.db, &st.workspace_dir, &body.source, &body.text)
        .await
        .map_err(|e| err_resp(StatusCode::CONFLICT, format!("{e:#}")))?;
    let bytes = std::fs::read(&path).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    // Header values must be visible ASCII: percent-encode the label for the client to decode.
    let enc: String = label.bytes().map(|b| if b.is_ascii_alphanumeric() || b" -_.,()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    Ok(axum::response::Response::builder()
        .header("content-type", "image/png")
        .header("x-orivon-source", enc)
        .body(axum::body::Body::from(bytes))
        .unwrap())
}

// ---------------------------------------------------------------------------------------------
// Data folder (location and moving it)
// ---------------------------------------------------------------------------------------------

async fn get_storage_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<orivon_core::storage::StorageInfo>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let ws = st.workspace_dir.clone();
    tokio::task::spawn_blocking(move || orivon_core::storage::info(&ws))
        .await
        .map(Json)
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[derive(Deserialize)]
struct StorageMoveReq {
    path: String,
}

async fn storage_move_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<StorageMoveReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let ws = st.workspace_dir.clone();
    let msg = tokio::task::spawn_blocking(move || orivon_core::storage::request_move(&ws, &body.path))
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    let _ = security::record_audit(&st.db, "owner", "storage_move_requested", "storage", true, &msg);
    Ok(Json(serde_json::json!({ "ok": true, "message": msg })))
}

async fn storage_cancel_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::storage::cancel_move().map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------------------------------------------------------------------------------------------
// Isometric office: one snapshot with everything the office view needs (desktop and Android)
// ---------------------------------------------------------------------------------------------

static GPU_NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

async fn office_snapshot_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    let db = st.db.clone();
    let snapshot = tokio::task::spawn_blocking(move || {
        let agents = orivon_core::agents::list_agents(&db).unwrap_or_default();
        let events = orchestrator::list_events(&db, 30).unwrap_or_default();
        let (_, brain_recent) = orivon_core::brain::usage_summary(&db).unwrap_or_default();
        let rules = knowledge::playbook(&db, false).unwrap_or_default();
        let examples = knowledge::list_examples(&db, 24).unwrap_or_default();
        let projects: Vec<serde_json::Value> = production::list_projects(&db)
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|p| serde_json::json!({ "id": p.id, "title": p.title, "status": p.status, "created_at": p.created_at }))
            .collect();
        let gpu = GPU_NAME
            .get_or_init(|| orivon_core::hardware::detect_hardware(None).map(|h| h.gpu_name).unwrap_or_default())
            .clone();
        let pub_cfg = publisher::get_config(&db);
        let queue = publisher::list_queue(&db, &pub_cfg).unwrap_or_default();
        let count = |st: &str| queue.iter().filter(|q| q.status == st).count();
        serde_json::json!({
            "agents": agents.iter().map(|a| serde_json::json!({
                "id": a.id, "code": a.code, "name": a.name, "department": a.department,
                "responsibility": a.responsibility, "enabled": a.enabled, "status": a.status,
            })).collect::<Vec<_>>(),
            "events": events.iter().map(|e| serde_json::json!({
                "topic": e.topic, "agent": e.source_agent, "at": e.created_at,
                "summary": e.payload.get("title").or(e.payload.get("reason")).or(e.payload.get("verdict")).cloned().unwrap_or_default(),
            })).collect::<Vec<_>>(),
            "brain": brain_recent.iter().take(20).map(|c| serde_json::json!({
                "agent": c.agent_id, "task": c.task, "provider": c.provider, "ok": c.ok, "at": c.created_at,
            })).collect::<Vec<_>>(),
            "knowledge": {
                "rules": rules.iter().take(30).map(|r| serde_json::json!({ "id": r.id, "area": r.area, "text": r.rule })).collect::<Vec<_>>(),
                "examples": examples.iter().map(|e| serde_json::json!({ "id": e.id, "title": e.title, "pillar": e.pillar, "score": e.critic_score })).collect::<Vec<_>>(),
            },
            "library": studio::library_of(&db),
            "projects": projects,
            "publishing": { "awaiting": count("awaiting_approval"), "queued": count("queued"), "published": count("published") },
            "emergency": security::is_emergency_stop(&db).unwrap_or(false),
            "gpu": gpu,
            "brand": orivon_core::brand::name(),
            "operation": orivon_core::operation::snapshot(),
        })
    })
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(snapshot))
}

async fn claude_login_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let msg = orivon_core::brain::open_claude_login(&st.db).map_err(|e| err_resp(StatusCode::CONFLICT, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true, "message": msg })))
}

async fn niche_suggest_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<orivon_core::trends::NicheReport>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::trends::suggest_niche(&st.db, &st.workspace_dir).await.map(Json).map_err(|e| err_resp(StatusCode::CONFLICT, format!("{e:#}")))
}

async fn niche_apply_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<orivon_core::trends::NicheOption>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    let cfg = orivon_core::trends::apply_niche(&st.db, &body, "owner").map_err(|e| err_resp(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true, "charter": cfg.charter })))
}

// ---------------------------------------------------------------------------------------------
// Live operation: "Operar ahora" runs in the background; the UI polls the stage; "Detener todo".
// ---------------------------------------------------------------------------------------------

async fn operation_status_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, false)?;
    Ok(Json(serde_json::json!({
        "operation": orivon_core::operation::snapshot(),
        "emergency_stop": security::is_emergency_stop(&st.db).unwrap_or(false),
        "autonomy_enabled": autonomous_loop::is_autonomy_enabled(&st.db),
        "waiting_reason": autonomous_loop::waiting_reason(&st.db).unwrap_or_default(),
    })))
}

#[derive(Deserialize, Default)]
struct OperationRunReq {
    /// Optional topic: produce exactly this episode instead of letting the company choose.
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    pillar: Option<String>,
}

async fn operation_run_ep(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Option<Json<OperationRunReq>>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    if security::is_emergency_stop(&st.db).unwrap_or(false) {
        return Err(err_resp(StatusCode::CONFLICT, "La parada está activa: pulsa Reanudar primero"));
    }
    let body = body.map(|b| b.0).unwrap_or_default();
    let title = body.title.clone().filter(|t| !t.trim().is_empty());
    if !orivon_core::operation::begin(title.as_deref().unwrap_or("Ciclo autónomo")) {
        return Err(err_resp(StatusCode::CONFLICT, "Ya está operando: espera a que termine o pulsa Detener"));
    }
    let (db, ws) = (st.db.clone(), st.workspace_dir.clone());
    tokio::spawn(async move {
        let result: Result<String, String> = match title {
            Some(t) => {
                let pillar = body.pillar.unwrap_or_else(|| "General".into());
                match production::run_full_production(&db, &ws, &t, &pillar, "es", None).await {
                    Ok(proj) => {
                        let qa = orivon_core::pipeline::review_and_learn(&db, &ws, &proj, false).await.map(|r| r.qa);
                        Ok(format!("Episodio listo: «{}» (QA {})", proj.title, qa.map(|q| format!("{:.0}/100", q.total_score)).unwrap_or_else(|_| "—".into())))
                    }
                    Err(e) => Err(format!("{e:#}")),
                }
            }
            None if orivon_core::calendar::get_config(&db).enabled => match orivon_core::calendar::step(&db, &ws).await {
                Ok(Some(m)) => Ok(m),
                Ok(None) => Ok(orivon_core::calendar::waiting_reason(&db).unwrap_or_else(|| "El calendario está al día".into())),
                Err(e) => Err(format!("{e:#}")),
            },
            None => match autonomous_loop::run_autonomous_tick(&db, &ws, true).await {
                Ok(r) if r.executed => Ok(format!("Ciclo completo: QA {:.0}/100 {}", r.quality_score.unwrap_or(0.0), r.verdict.unwrap_or_default())),
                Ok(r) => Ok(r.reason),
                Err(e) => Err(format!("{e:#}")),
            },
        };
        let msg = match result {
            Ok(m) => m,
            Err(e) if orivon_core::operation::cancel_requested() => format!("Detenido por el dueño ({e})"),
            Err(e) => format!("Error: {e}"),
        };
        orivon_core::operation::finish(&msg);
    });
    Ok(Json(serde_json::json!({ "ok": true, "started": true })))
}

/// "Detener todo": cancel the running operation and pause everything (emergency stop).
async fn operation_stop_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::testmode::stop();
    orivon_core::operation::request_cancel();
    security::set_emergency_stop(&st.db, true, "owner").map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true, "stopped": true })))
}

/// "Reanudar": lift the stop and let the company work again.
async fn operation_resume_ep(State(st): State<Arc<AppState>>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiError>)> {
    check_auth(&st, &headers, true)?;
    orivon_core::operation::clear_cancel();
    security::set_emergency_stop(&st.db, false, "owner").map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    // comments written while it was stopped are read now
    learn_when_free(&st);
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub fn build_router(state: Arc<AppState>) -> Router {
    // The owner's style bible ships with the app and is installed (or refreshed) on every start.
    if let Err(e) = orivon_core::skills::ensure_builtin(&state.db, &state.workspace_dir) {
        tracing::warn!("no se pudo instalar la skill incluida: {e}");
    }
    // Only the desktop webview (and the Vite dev server) may call the API from a browser context.
    // Android and paired nodes use native HTTP clients, which CORS does not affect.
    let cors = CorsLayer::new()
        .allow_origin(tower_http::cors::AllowOrigin::list([
            header::HeaderValue::from_static("http://tauri.localhost"),
            header::HeaderValue::from_static("https://tauri.localhost"),
            header::HeaderValue::from_static("tauri://localhost"),
            header::HeaderValue::from_static("http://localhost:1420"),
        ]))
        .allow_methods(Any)
        .allow_headers(Any);
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/dashboard", get(get_dashboard))
        .route("/api/v1/agents", get(list_agents_ep))
        .route("/api/v1/agents/:id/toggle", post(toggle_agent_ep))
        .route("/api/v1/hardware", get(detect_hardware_ep))
        .route("/api/v1/models", get(list_models_ep))
        .route("/api/v1/projects", get(list_projects_ep))
        .route("/api/v1/projects/produce", post(produce_ep))
        .route("/api/v1/projects/:id/media/:kind", get(stream_project_media_ep))
        .route("/api/v1/projects/:id/rerender", post(rerender_ep))
        .route("/api/v1/tools/status", get(tools_status_ep))
        .route("/api/v1/tools/install-ffmpeg", post(install_ffmpeg_ep))
        .route("/api/v1/quality", get(list_quality_ep))
        .route("/api/v1/reviews/human", get(list_human_reviews_ep).post(submit_human_review_ep))
        .route("/api/v1/calendar", get(get_calendar_ep))
        .route("/api/v1/calendar/schedule", post(schedule_post_ep))
        .route("/api/v1/analytics", get(get_analytics_ep))
        .route("/api/v1/learnings", get(list_learnings_ep))
        .route("/api/v1/claude", get(get_claude_ep).post(set_claude_ep))
        .route("/api/v1/approvals", get(list_approvals_ep))
        .route("/api/v1/approvals/:id/resolve", post(resolve_approval_ep))
        .route("/api/v1/security", get(security_overview_ep))
        .route("/api/v1/security/emergency-stop", post(emergency_stop_ep))
        .route("/api/v1/security/pair-android", post(issue_android_qr_ep))
        .route("/api/v1/security/pair-pin/create", post(create_pair_pin_ep))
        .route("/api/v1/security/pair-pin/redeem", post(redeem_pair_pin_ep))
        .route("/api/v1/evolution", get(list_evolutions_ep).post(run_evolution_ep))
        .route("/api/v1/updates/check", get(check_updates_ep))
        .route("/api/v1/updates/config", get(get_update_config_ep).post(set_update_config_ep))
        .route("/api/v1/updates/install", post(install_update_ep))
        .route("/api/v1/autonomy/status", get(autonomy_status_ep))
        .route("/api/v1/autonomy/toggle", post(autonomy_toggle_ep))
        .route("/api/v1/autonomy/config", post(autonomy_config_ep))
        .route("/api/v1/autonomy/tick", post(autonomy_tick_ep))
        .route("/api/v1/vectors/search", get(vector_search_ep))
        .route("/api/v1/vault/status", get(vault_status_ep))
        .route("/api/v1/vault/secret", post(vault_set_ep))
        .route("/api/v1/claude/consult", post(claude_consult_ep))
        .route("/api/v1/oauth/:platform/config", post(oauth_config_ep))
        .route("/api/v1/oauth/:platform/start", post(oauth_start_ep))
        .route("/api/v1/oauth/:platform/callback", get(oauth_callback_ep))
        .route("/api/v1/oauth/:platform/disconnect", post(oauth_disconnect_ep))
        .route("/api/v1/social/triage", post(social_triage_ep))
        .route("/api/v1/publish", get(get_publish_ep).post(set_publish_ep))
        .route("/api/v1/publish/plan", post(publish_plan_ep))
        .route("/api/v1/publish/run", post(publish_run_ep))
        .route("/api/v1/publish/meta-token", post(publish_meta_token_ep))
        .route("/api/v1/publish/:id/edit", post(publish_edit_ep))
        .route("/api/v1/publish/:id/:action", post(publish_action_ep))
        .route("/api/v1/tunnel/status", get(tunnel_status_ep))
        .route("/api/v1/tunnel/config", post(tunnel_config_ep))
        .route("/api/v1/tunnel/start", post(start_tunnel_ep))
        .route("/api/v1/tunnel/stop", post(stop_tunnel_ep))
        .route("/api/v1/nodes", get(list_nodes_ep))
        .route("/api/v1/nodes/pair", post(pair_node_ep))
        .route("/api/v1/nodes/:id/dispatch", post(dispatch_node_ep))
        .route("/api/v1/gemini/images", get(get_gemini_images_ep).post(set_gemini_images_ep))
        .route("/api/v1/gemini/images/test", post(test_gemini_images_ep))
        .route("/api/v1/gemini/images/preview", get(preview_gemini_image_ep))
        .route("/api/v1/gemini/consult", post(consult_gemini_brain_ep))
        .route("/api/v1/brain", get(get_brain_ep).post(set_brain_ep))
        .route("/api/v1/brain/test", post(test_brain_ep))
        .route("/api/v1/brain/claude-login", post(claude_login_ep))
        .route("/api/v1/kling", get(get_kling_ep).post(set_kling_ep))
        .route("/api/v1/kling/test", post(test_kling_ep))
        .route("/api/v1/knowledge", get(get_knowledge_ep).post(set_knowledge_ep))
        .route("/api/v1/knowledge/distill", post(distill_knowledge_ep))
        .route("/api/v1/knowledge/house-model", post(build_house_model_ep))
        .route("/api/v1/knowledge/rule", post(knowledge_rule_ep))
        .route("/api/v1/knowledge/rate", post(rate_example_ep))
        .route("/api/v1/trends", get(get_trends_ep).post(set_trends_ep))
        .route("/api/v1/trends/refresh", post(refresh_trends_ep))
        .route("/api/v1/trends/proposal", post(trend_proposal_ep))
        .route("/api/v1/trends/produce", post(produce_trend_ep))
        .route("/api/v1/media", get(get_media_ep).post(set_media_ep))
        .route("/api/v1/office", get(office_snapshot_ep))
        .route("/api/v1/operation", get(operation_status_ep))
        .route("/api/v1/operation/run", post(operation_run_ep))
        .route("/api/v1/operation/stop", post(operation_stop_ep))
        .route("/api/v1/operation/resume", post(operation_resume_ep))
        .route("/api/v1/trends/niche/suggest", post(niche_suggest_ep))
        .route("/api/v1/trends/niche/apply", post(niche_apply_ep))
        .route("/api/v1/storage", get(get_storage_ep))
        .route("/api/v1/storage/move", post(storage_move_ep))
        .route("/api/v1/storage/cancel", post(storage_cancel_ep))
        .route("/api/v1/visuals", get(get_visuals_ep).post(set_visuals_ep))
        .route("/api/v1/visuals/install", post(install_visuals_ep))
        .route("/api/v1/visuals/sample", post(visual_sample_ep))
        .route("/api/v1/media/install-voice", post(install_voice_ep))
        .route("/api/v1/media/voice-sample", get(voice_sample_ep))
        .route("/api/v1/testmode", get(testmode_status_ep))
        .route("/api/v1/testmode/start", post(testmode_start_ep))
        .route("/api/v1/testmode/stop", post(testmode_stop_ep))
        .route("/api/v1/episodes", get(episodes_ep))
        .route("/api/v1/episodes/:id/rate", post(rate_episode_ep))
        .route("/api/v1/episodes/:id/audit", post(audit_episode_ep))
        .route("/api/v1/approvals/inbox", get(approvals_inbox_ep))
        .route(
            "/api/v1/references",
            get(references_ep).post(add_reference_ep).layer(axum::extract::DefaultBodyLimit::max(400 * 1024 * 1024)),
        )
        .route("/api/v1/references/:id", axum::routing::delete(delete_reference_ep))
        .route("/api/v1/references/:id/video", get(reference_video_ep))
        .route(
            "/api/v1/skills",
            get(skills_ep).post(skill_upload_ep).layer(axum::extract::DefaultBodyLimit::max(30 * 1024 * 1024)),
        )
        .route("/api/v1/skills/check", post(skill_check_ep))
        .route("/api/v1/skills/:id", axum::routing::delete(skill_delete_ep))
        .route("/api/v1/skills/:id/enable", post(skill_enable_ep))
        .route("/api/v1/skills/:id/primary", post(skill_primary_ep))
        .route("/api/v1/skills/:id/file", get(skill_file_ep))
        .route("/api/v1/skills/:id/revisions", get(skill_revisions_ep))
        .route("/api/v1/skills/:id/revisions/:rev/promote", post(skill_promote_ep))
        .route("/api/v1/skills/:id/revisions/:rev/retire", post(skill_retire_ep))
        .route("/api/v1/voiceclone", get(voiceclone_status_ep))
        .route("/api/v1/voiceclone/install", post(voiceclone_install_ep))
        .route("/api/v1/voiceclone/enable", post(voiceclone_enable_ep))
        .route("/api/v1/learning", get(learning_ep))
        .route("/api/v1/learning/knob", post(learning_knob_ep))
        .route("/api/v1/learning/undo/:id", post(learning_undo_ep))
        .route("/api/v1/skills/mode", post(skill_mode_ep))
        .route("/api/v1/skills/:id/rotation", post(skill_rotation_ep))
        .route(
            "/api/v1/voiceclone/reference",
            get(voiceclone_reference_get_ep)
                .post(voiceclone_reference_ep)
                .delete(voiceclone_reference_delete_ep)
                .layer(axum::extract::DefaultBodyLimit::max(40 * 1024 * 1024)),
        )
        .merge(studio::routes())
        .layer(cors)
        .with_state(state)
}
