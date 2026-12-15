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
        .unwrap_or_else(|_| "orivon-local-dev-token".to_string());

    let state = Arc::new(AppState {
        db: db.clone(),
        workspace_dir: workspace_dir.clone(),
        local_desktop_token,
    });
    orivon_core::autonomous_loop::spawn_autonomous_daemon(db, workspace_dir);
    let app = build_router(state);
    let addr = "127.0.0.1:47821";
    tracing::info!("Orivon API listening on http://{addr}");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
