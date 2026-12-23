pub mod agents;
pub mod analytics;
pub mod art_direction;
pub mod audio;
pub mod brand;
pub mod autonomous_loop;
pub mod brain;
pub mod calendar;
pub mod canvas;
pub mod claude;
pub mod comedy;
pub(crate) mod critic;
pub mod db;
pub mod evolution;
pub mod gemini_images;
pub mod hardware;
pub mod kling;
pub mod knowledge;
pub mod trends;
pub mod tuning;
pub mod toon;
pub mod sketch;
pub mod pipeline;
pub mod media;
pub mod motion2d;
pub mod human_review;
pub mod learning;
pub mod local_llm;
pub mod longform;
pub mod models;
pub mod nodes;
pub mod novela;
pub mod oauth;
pub mod operation;
pub mod voiceclone;
pub mod auditors;
pub mod testmode;
pub mod skills;
pub mod skill_check;
pub mod orchestrator;
pub mod play;
pub mod production;
pub mod publisher;
pub mod quality;
pub mod radar;
pub mod remote_tunnel;
pub mod runtime_tools;
pub mod scheduler;
pub mod score;
pub mod security;
pub mod social;
pub mod sources;
pub mod speech;
pub mod storage;
pub mod topics;
pub mod updater;
pub mod vault;
pub mod vector_store;
pub mod visuals;

use anyhow::Result;
use db::DbPool;
use std::path::Path;

/// Initializes SQLite WAL database and seeds all default enterprise catalogs
/// (37 agents, model catalog, VektorLab brand memory, social capability matrix).
pub fn bootstrap_enterprise(db_path: &Path) -> Result<DbPool> {
    let pool = db::open_database(db_path)?;
    brand::load(&pool);
    agents::seed_37_agents(&pool)?;
    models::seed_default_models(&pool)?;
    knowledge::retire_unusable(&pool);
    production::seed_vektorlab_brand_memory(&pool)?;
    social::seed_social_matrix(&pool)?;
    let _ = orchestrator::recover_interrupted_tasks(&pool)?;
    Ok(pool)
}
