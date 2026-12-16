#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use orivon_api::{build_router, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;

struct LocalToken(String);

/// Gives the UI the per-installation API token (never hard-coded in the frontend bundle).
#[tauri::command]
fn get_local_token(state: tauri::State<'_, LocalToken>) -> String {
    state.0.clone()
}

#[tauri::command]
fn get_orivon_status() -> serde_json::Value {
    serde_json::json!({
        "platform": "Orivon",
        "media_brand": "Vórtica",
        "api_url": "http://127.0.0.1:47821"
    })
}

/// Progress of a data-folder move running at startup (the window shows it while it lasts).
#[tauri::command]
fn get_storage_progress() -> Option<String> {
    orivon_core::storage::move_progress()
}

/// Restarts the app so a pending data-folder move runs.
#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    app.restart();
}

fn main() {
    // The folder in use now; if the owner asked to move it, the move runs in the API thread
    // below (before the database opens) while the window already shows its progress.
    let current_dir = orivon_core::storage::current_data_dir();
    std::fs::create_dir_all(&current_dir).ok();
    // The token file travels with the data, so it is the same before and after a move.
    let local_token = orivon_core::security::local_desktop_token(&current_dir);
    let token_for_api = local_token.clone();

    std::thread::spawn(move || {
        let data_dir: PathBuf = orivon_core::storage::apply_pending_move();
        std::fs::create_dir_all(&data_dir).ok();
        let db = orivon_core::bootstrap_enterprise(&data_dir.join("orivon.db")).expect("bootstrap Orivon DB");
        let state = Arc::new(AppState {
            db: db.clone(),
            workspace_dir: data_dir.clone(),
            local_desktop_token: token_for_api,
        });
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            orivon_core::publisher::spawn_publisher_daemon(db.clone(), data_dir.clone());
            orivon_core::autonomous_loop::spawn_autonomous_daemon(db.clone(), data_dir.clone());
            orivon_core::remote_tunnel::spawn_auto_tunnel_if_installed(db, data_dir);
            orivon_api::spawn_lan_discovery_beacon();
            let listener = match TcpListener::bind("0.0.0.0:47821").await {
                Ok(l) => Ok(l),
                Err(_) => TcpListener::bind("127.0.0.1:47821").await,
            };
            match listener {
                Ok(l) => {
                    axum::serve(l, build_router(state)).await.ok();
                }
                Err(err) => {
                    eprintln!("Orivon API bind skipped on port 47821: {err}");
                }
            }
        });
    });

    tauri::Builder::default()
        .manage(LocalToken(local_token))
        .invoke_handler(tauri::generate_handler![get_orivon_status, get_local_token, get_storage_progress, restart_app])
        .run(tauri::generate_context!())
        .expect("error running Orivon Desktop");
}
