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
        "media_brand": "PrismaOculto",
        "api_url": "http://127.0.0.1:47821"
    })
}

fn resolve_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ORIVON_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let trimmed = local_app_data.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("Orivon").join("data");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join(".orivon").join("data");
            }
        }
    }
    PathBuf::from("./orivon_data")
}

fn main() {
    let data_dir = resolve_data_dir();
    std::fs::create_dir_all(&data_dir).ok();
    let db_path = data_dir.join("orivon.db");
    let db = orivon_core::bootstrap_enterprise(&db_path).expect("bootstrap Orivon DB");

    let local_token = orivon_core::security::local_desktop_token(&data_dir);
    let state = Arc::new(AppState {
        db: db.clone(),
        workspace_dir: data_dir.clone(),
        local_desktop_token: local_token.clone(),
    });

    std::thread::spawn(move || {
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
        .invoke_handler(tauri::generate_handler![get_orivon_status, get_local_token])
        .run(tauri::generate_context!())
        .expect("error running Orivon Desktop");
}
