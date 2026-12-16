use orivon_api::{build_router, AppState};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let workspace_dir = std::env::var("ORIVON_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./orivon_data"));
    let db_path = workspace_dir.join("orivon.db");
    let db = orivon_core::bootstrap_enterprise(&db_path)?;

    let local_desktop_token = std::env::var("ORIVON_LOCAL_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| orivon_core::security::local_desktop_token(&workspace_dir));

    let state = Arc::new(AppState {
        db: db.clone(),
        workspace_dir: workspace_dir.clone(),
        local_desktop_token,
    });
    orivon_core::publisher::spawn_publisher_daemon(db.clone(), workspace_dir.clone());
    orivon_core::autonomous_loop::spawn_autonomous_daemon(db, workspace_dir);
    orivon_api::spawn_lan_discovery_beacon();
    let app = build_router(state);
    let port = std::env::var("ORIVON_PORT").unwrap_or_else(|_| "47821".to_string());
    let bind_all = format!("0.0.0.0:{port}");
    let bind_local = format!("127.0.0.1:{port}");
    let listener = match TcpListener::bind(&bind_all).await {
        Ok(l) => {
            tracing::info!("Orivon API listening on http://{bind_all} (LAN + localhost)");
            l
        }
        Err(_) => {
            tracing::info!("Orivon API listening on http://{bind_local}");
            TcpListener::bind(&bind_local).await?
        }
    };
    axum::serve(listener, app).await?;
    Ok(())
}
