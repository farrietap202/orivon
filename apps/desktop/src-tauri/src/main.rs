#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use orivon_api::{build_router, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;

#[tauri::command]
fn get_orivon_status() -> serde_json::Value {
    serde_json::json!({
        "platform": "Orivon",
        "media_brand": "VektorLab",
        "api_url": "http://127.0.0.1:47821"
    })
}

fn main() {
    let data_dir = std::env::var("ORIVON_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./orivon_data"));
    let db_path = data_dir.join("orivon.db");
    let db = orivon_core::bootstrap_enterprise(&db_path).expect("bootstrap Orivon DB");

    let state = Arc::new(AppState {
        db: db.clone(),
        workspace_dir: data_dir.clone(),
        local_desktop_token: "orivon-local-dev-token".into(),
    });

    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            orivon_core::autonomous_loop::spawn_autonomous_daemon(db, data_dir);
            let listener = TcpListener::bind("127.0.0.1:47821")
                .await
                .expect("bind 127.0.0.1:47821");
            axum::serve(listener, build_router(state)).await.ok();
        });
    });

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_orivon_status])
        .run(tauri::generate_context!())
        .expect("error running Orivon Desktop");
}
