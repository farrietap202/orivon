use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::{Context, Result};
use rand::RngCore;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub type DbPool = Arc<Mutex<Connection>>;

const MIGRATION_001: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS company_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    platform_brand TEXT NOT NULL DEFAULT 'Orivon',
    media_brand TEXT NOT NULL DEFAULT 'Tuanimados',
    niche TEXT NOT NULL DEFAULT 'Visual Science & Hidden Phenomena',
    timezone TEXT NOT NULL DEFAULT 'America/Costa_Rica',
    emergency_stop INTEGER NOT NULL DEFAULT 0,
    claude_mode TEXT NOT NULL DEFAULT 'LocalOnly',
    power_mode TEXT NOT NULL DEFAULT 'Balanced',
    quality_threshold INTEGER NOT NULL DEFAULT 85,
    weekly_claude_budget_usd REAL NOT NULL DEFAULT 25.0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS agents (
    id TEXT PRIMARY KEY,
    code INTEGER NOT NULL UNIQUE,
    name TEXT NOT NULL,
    department TEXT NOT NULL,
    responsibility TEXT NOT NULL,
    assigned_model TEXT NOT NULL,
    allowed_tools_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'idle',
    enabled INTEGER NOT NULL DEFAULT 1,
    pending_tasks INTEGER NOT NULL DEFAULT 0,
    completed_tasks INTEGER NOT NULL DEFAULT 0,
    resource_usage_score REAL NOT NULL DEFAULT 0.0,
    performance_score REAL NOT NULL DEFAULT 0.90,
    evaluations_json TEXT NOT NULL DEFAULT '[]',
    decision_history_json TEXT NOT NULL DEFAULT '[]',
    dependencies_json TEXT NOT NULL DEFAULT '[]',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    assigned_agent_id TEXT NOT NULL,
    project_id TEXT,
    title TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 50,
    dependencies_json TEXT NOT NULL DEFAULT '[]',
    timeout_seconds INTEGER NOT NULL DEFAULT 300,
    budget_usd_cents INTEGER NOT NULL DEFAULT 0,
    input_payload_json TEXT NOT NULL DEFAULT '{}',
    expected_output TEXT NOT NULL,
    acceptance_criteria_json TEXT NOT NULL DEFAULT '[]',
    output_payload_json TEXT,
    max_retries INTEGER NOT NULL DEFAULT 3,
    retry_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    idempotency_key TEXT UNIQUE,
    error_message TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    FOREIGN KEY(assigned_agent_id) REFERENCES agents(id)
);

CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    topic TEXT NOT NULL,
    source_agent TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS hardware_snapshots (
    id TEXT PRIMARY KEY,
    os_name TEXT NOT NULL,
    arch TEXT NOT NULL,
    cpu_brand TEXT NOT NULL,
    physical_cores INTEGER NOT NULL,
    logical_threads INTEGER NOT NULL,
    total_ram_mb INTEGER NOT NULL,
    free_ram_mb INTEGER NOT NULL,
    gpu_name TEXT NOT NULL,
    vram_mb INTEGER NOT NULL,
    unified_memory INTEGER NOT NULL,
    backends_json TEXT NOT NULL,
    storage_free_gb REAL NOT NULL,
    temp_celsius REAL,
    on_battery INTEGER NOT NULL,
    benchmark_score REAL NOT NULL,
    profile TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS models (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    family TEXT NOT NULL,
    provider TEXT NOT NULL,
    capability TEXT NOT NULL,
    size_mb INTEGER NOT NULL,
    min_ram_mb INTEGER NOT NULL,
    min_vram_mb INTEGER NOT NULL,
    license TEXT NOT NULL,
    commercial_allowed INTEGER NOT NULL,
    sha256_expected TEXT NOT NULL,
    local_path TEXT,
    status TEXT NOT NULL DEFAULT 'available',
    benchmark_tps REAL NOT NULL DEFAULT 0.0,
    version TEXT NOT NULL DEFAULT '1.0.0',
    previous_version TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    niche TEXT NOT NULL,
    pillar TEXT NOT NULL,
    language TEXT NOT NULL DEFAULT 'en',
    script_json TEXT NOT NULL,
    storyboard_json TEXT NOT NULL,
    timeline_json TEXT NOT NULL,
    video_16_9_path TEXT,
    video_9_16_path TEXT,
    thumbnail_path TEXT,
    subtitle_path TEXT,
    viral_prediction_score REAL NOT NULL DEFAULT 0.0,
    status TEXT NOT NULL DEFAULT 'draft',
    regen_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS quality_reviews (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    evaluator_agent_id TEXT NOT NULL,
    visual_score REAL NOT NULL,
    originality_score REAL NOT NULL,
    narrative_score REAL NOT NULL,
    hook_score REAL NOT NULL,
    audio_score REAL NOT NULL,
    editing_score REAL NOT NULL,
    brand_score REAL NOT NULL,
    platform_score REAL NOT NULL,
    subtitle_score REAL NOT NULL,
    total_score REAL NOT NULL,
    legal_passed INTEGER NOT NULL,
    technical_checks_json TEXT NOT NULL,
    verdict TEXT NOT NULL,
    feedback_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS human_reviews (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    overall_score INTEGER NOT NULL,
    visual_score INTEGER NOT NULL,
    narrative_score INTEGER NOT NULL,
    audio_score INTEGER NOT NULL,
    voice_score INTEGER NOT NULL,
    pacing_score INTEGER NOT NULL,
    thumbnail_score INTEGER NOT NULL,
    originality_score INTEGER NOT NULL,
    comment TEXT NOT NULL,
    parsed_preferences_json TEXT NOT NULL,
    is_permanent INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS brand_memory (
    id TEXT PRIMARY KEY,
    entity_type TEXT NOT NULL,
    name TEXT NOT NULL,
    spec_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS social_accounts (
    platform TEXT PRIMARY KEY,
    handle TEXT NOT NULL,
    country TEXT NOT NULL DEFAULT 'CR',
    connected INTEGER NOT NULL DEFAULT 0,
    authorized INTEGER NOT NULL DEFAULT 0,
    can_publish INTEGER NOT NULL DEFAULT 0,
    can_schedule INTEGER NOT NULL DEFAULT 0,
    can_read_comments INTEGER NOT NULL DEFAULT 0,
    can_reply_comments INTEGER NOT NULL DEFAULT 0,
    can_read_analytics INTEGER NOT NULL DEFAULT 0,
    pending_permissions_json TEXT NOT NULL DEFAULT '[]',
    audit_status TEXT NOT NULL DEFAULT 'pending_owner_setup',
    rate_limit_note TEXT NOT NULL DEFAULT 'official_api_required',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scheduled_posts (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    platform TEXT NOT NULL,
    scheduled_at_utc TEXT NOT NULL,
    scheduled_at_cr TEXT NOT NULL,
    timezone_target TEXT NOT NULL DEFAULT 'America/Costa_Rica',
    day_role TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'draft_ready',
    external_post_id TEXT,
    draft_bundle_path TEXT,
    idempotency_key TEXT UNIQUE NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS metrics_windows (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    platform TEXT NOT NULL,
    window_label TEXT NOT NULL,
    views INTEGER,
    impressions INTEGER,
    ctr REAL,
    avg_retention REAL,
    watch_time_seconds INTEGER,
    likes INTEGER,
    comments INTEGER,
    shares INTEGER,
    saves INTEGER,
    follower_delta INTEGER,
    data_quality TEXT NOT NULL,
    collected_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS experiments (
    id TEXT PRIMARY KEY,
    hypothesis TEXT NOT NULL,
    variable TEXT NOT NULL,
    control_json TEXT NOT NULL,
    variant_json TEXT NOT NULL,
    explore_ratio REAL NOT NULL DEFAULT 0.2,
    status TEXT NOT NULL DEFAULT 'running',
    result_summary TEXT,
    confidence REAL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS learnings (
    id TEXT PRIMARY KEY,
    tier TEXT NOT NULL,
    category TEXT NOT NULL,
    title TEXT NOT NULL,
    rule_text TEXT NOT NULL,
    origin TEXT NOT NULL,
    evidence TEXT NOT NULL,
    confidence REAL NOT NULL,
    context TEXT NOT NULL,
    observed_outcome TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS token_ledger (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    agent_id TEXT NOT NULL,
    project_id TEXT,
    day_of_week TEXT NOT NULL,
    input_tokens INTEGER NOT NULL,
    output_tokens INTEGER NOT NULL,
    cost_usd REAL NOT NULL,
    is_estimated INTEGER NOT NULL DEFAULT 1,
    cache_hit INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS approvals (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    requested_by_agent TEXT NOT NULL,
    amount_usd REAL,
    status TEXT NOT NULL DEFAULT 'pending',
    resolution_note TEXT,
    created_at TEXT NOT NULL,
    resolved_at TEXT
);

CREATE TABLE IF NOT EXISTS audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    allowed INTEGER NOT NULL,
    detail TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS devices_sessions (
    token_hash TEXT PRIMARY KEY,
    device_name TEXT NOT NULL,
    role TEXT NOT NULL,
    read_only INTEGER NOT NULL DEFAULT 0,
    revoked INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    last_seen_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS compute_nodes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    os_arch TEXT NOT NULL,
    benchmark_score REAL NOT NULL,
    status TEXT NOT NULL DEFAULT 'paired',
    shared_secret_hash TEXT NOT NULL,
    last_heartbeat TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS evolution_candidates (
    id TEXT PRIMARY KEY,
    target_agent_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    hypothesis TEXT NOT NULL,
    champion_score REAL NOT NULL,
    challenger_score REAL NOT NULL,
    promoted INTEGER NOT NULL DEFAULT 0,
    rolled_back INTEGER NOT NULL DEFAULT 0,
    diff_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS vector_documents (
    id TEXT PRIMARY KEY,
    namespace TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    text TEXT NOT NULL,
    embedding_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS oauth_states (
    state TEXT PRIMARY KEY,
    platform TEXT NOT NULL,
    code_verifier TEXT NOT NULL,
    created_at TEXT NOT NULL
);
"#;

pub fn open_database(path: &Path) -> Result<DbPool> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path).context("failed to open SQLite database")?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    run_migrations(&conn)?;
    Ok(Arc::new(Mutex::new(conn)))
}

pub fn open_in_memory() -> Result<DbPool> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    run_migrations(&conn)?;
    Ok(Arc::new(Mutex::new(conn)))
}

fn run_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch(MIGRATION_001)?;
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
        [&now],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO company_state (id, updated_at) VALUES (1, ?1)",
        [&now],
    )?;
    // Safe additive migrations for self-updater, audio output, Gemini Brain & LAN PIN pairing
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN update_repo TEXT NOT NULL DEFAULT 'farrietap202/orivon-releases'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN update_token TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN autonomy_enabled INTEGER NOT NULL DEFAULT 1", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN remote_endpoint_url TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN gemini_image_enabled INTEGER NOT NULL DEFAULT 0", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN gemini_image_model TEXT NOT NULL DEFAULT 'gemini-2.5-flash-image'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN gemini_brain_enabled INTEGER NOT NULL DEFAULT 0", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN gemini_brain_model TEXT NOT NULL DEFAULT 'gemini-2.5-flash'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN pair_pin TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN pair_pin_expires_at TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE projects ADD COLUMN audio_path TEXT", []);
    // Phase 5: media quality (voice, stock clips, captions, music, thumbnails)
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN media_config_json TEXT NOT NULL DEFAULT '{}'", []);
    // Daily production quota for the autonomous loop
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN episodes_per_day INTEGER NOT NULL DEFAULT 2", []);
    // Visuals: local AI images + free photos
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN visuals_config_json TEXT NOT NULL DEFAULT '{}'", []);
    // Phase 6: real publishing queue
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN publish_config_json TEXT NOT NULL DEFAULT '{}'", []);
    for col in ["title TEXT NOT NULL DEFAULT ''", "caption TEXT NOT NULL DEFAULT ''", "privacy TEXT NOT NULL DEFAULT ''", "attempts INTEGER NOT NULL DEFAULT 0", "last_error TEXT NOT NULL DEFAULT ''", "next_attempt_at TEXT NOT NULL DEFAULT ''", "external_url TEXT NOT NULL DEFAULT ''", "published_at TEXT NOT NULL DEFAULT ''", "metrics_at TEXT NOT NULL DEFAULT ''"] {
        let _ = conn.execute(&format!("ALTER TABLE scheduled_posts ADD COLUMN {col}"), []);
    }
    // Old drafts were never approved by the owner: they must not go out on their own.
    let _ = conn.execute("UPDATE scheduled_posts SET status = 'awaiting_approval' WHERE status = 'draft_ready'", []);

    // Phase 4: trend radar + editorial charter
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN trends_config_json TEXT NOT NULL DEFAULT '{}'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN trends_last_refresh_at TEXT NOT NULL DEFAULT ''", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS trend_signals (
            id TEXT PRIMARY KEY,
            day TEXT NOT NULL,
            source TEXT NOT NULL,
            region TEXT NOT NULL,
            term TEXT NOT NULL,
            detail TEXT NOT NULL DEFAULT '',
            traffic INTEGER NOT NULL DEFAULT 0,
            url TEXT NOT NULL DEFAULT '',
            fetched_at TEXT NOT NULL,
            UNIQUE (day, source, region, term)
        );
        CREATE INDEX IF NOT EXISTS idx_trend_signals_fetched ON trend_signals (fetched_at);
        CREATE TABLE IF NOT EXISTS topic_proposals (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            pillar TEXT NOT NULL,
            angle TEXT NOT NULL DEFAULT '',
            hook TEXT NOT NULL DEFAULT '',
            why_now TEXT NOT NULL DEFAULT '',
            signals_json TEXT NOT NULL DEFAULT '[]',
            fit REAL NOT NULL DEFAULT 0,
            timeliness REAL NOT NULL DEFAULT 0,
            novelty REAL NOT NULL DEFAULT 0,
            balance_penalty REAL NOT NULL DEFAULT 0,
            score REAL NOT NULL DEFAULT 0,
            risk TEXT NOT NULL DEFAULT 'low',
            status TEXT NOT NULL DEFAULT 'pending',
            provider TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_topic_proposals_status ON topic_proposals (status, score);",
    )?;

    // Phase 3: knowledge (example memory, playbook, local custom model)
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN knowledge_config_json TEXT NOT NULL DEFAULT '{}'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN knowledge_last_distill_at TEXT NOT NULL DEFAULT ''", []);
    let _ = conn.execute("ALTER TABLE learnings ADD COLUMN active INTEGER NOT NULL DEFAULT 1", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS script_examples (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            pillar TEXT NOT NULL,
            language TEXT NOT NULL,
            narration_json TEXT NOT NULL,
            writer TEXT NOT NULL,
            critic_score REAL,
            hook_score REAL,
            accuracy_risk TEXT,
            critic_issues_json TEXT NOT NULL DEFAULT '[]',
            qa_total REAL NOT NULL DEFAULT 0,
            qa_verdict TEXT NOT NULL DEFAULT '',
            perf_score REAL,
            owner_rating INTEGER,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_script_examples_created ON script_examples (created_at);",
    )?;

    // Phase 2: AI brain router (Claude Code CLI / Gemini / local) + Kling video jobs
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN brain_config_json TEXT NOT NULL DEFAULT '{}'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN kling_config_json TEXT NOT NULL DEFAULT '{}'", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS brain_calls (
            id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL,
            agent_id TEXT NOT NULL,
            task TEXT NOT NULL,
            provider TEXT NOT NULL,
            model TEXT NOT NULL DEFAULT '',
            ok INTEGER NOT NULL,
            latency_ms INTEGER NOT NULL DEFAULT 0,
            prompt_chars INTEGER NOT NULL DEFAULT 0,
            output_chars INTEGER NOT NULL DEFAULT 0,
            cost_usd REAL,
            error TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_brain_calls_provider_day ON brain_calls (provider, created_at);
        CREATE TABLE IF NOT EXISTS kling_jobs (
            id TEXT PRIMARY KEY,
            created_at TEXT NOT NULL,
            project_id TEXT,
            scene_index INTEGER,
            task_id TEXT NOT NULL DEFAULT '',
            model TEXT NOT NULL,
            mode TEXT NOT NULL,
            duration_sec INTEGER NOT NULL,
            aspect_ratio TEXT NOT NULL,
            prompt TEXT NOT NULL,
            status TEXT NOT NULL,
            video_path TEXT,
            est_cost_usd REAL NOT NULL DEFAULT 0,
            error TEXT NOT NULL DEFAULT ''
        );",
    )?;

    // Automatic migration for existing installations:
    // 1) Replace retired/invalid Gemini models with verified live 2026 models
    let _ = conn.execute(
        "UPDATE company_state SET gemini_image_model = 'gemini-3.1-flash-lite-image' WHERE id = 1 AND gemini_image_model IN ('imagen-3.0-generate-002', 'imagen-4.0-generate-001', 'gemini-2.0-flash-exp-image-generation')",
        [],
    );
    let _ = conn.execute(
        "UPDATE company_state SET gemini_brain_model = 'gemini-3.1-flash-lite' WHERE id = 1 AND gemini_brain_model IN ('gemini-2.0-flash', 'gemini-2.5-flash', 'gemini-2.5-pro', 'gemini-3.8-flash')",
        [],
    );
    // 2) Switch unauthenticated private repo to zero-auth public releases channel
    let _ = conn.execute(
        "UPDATE company_state SET update_repo = 'farrietap202/orivon-releases' WHERE id = 1 AND update_repo = 'farrietap202/orivon' AND TRIM(update_token) = ''",
        [],
    );
    // 3) Rename legacy media brands (VektorLab, PrismaOculto) to Vórtica in existing DBs
    let _ = conn.execute(
        "UPDATE company_state SET media_brand = 'Vórtica', niche = 'Ciencia visual: lo que mueve el mundo sin que lo veas' WHERE id = 1 AND media_brand IN ('VektorLab', 'PrismaOculto')",
        [],
    );
    // Rules written by auditors of older versions that tied every episode to one background, one
    // mascot or a hurried voice. The owner's own rules are not touched.
    let _ = conn.execute(
        "UPDATE learnings SET active = 0 WHERE origin LIKE 'auditor:%' AND active = 1 AND (rule_text LIKE '%azul noche%' OR rule_text LIKE '%vorti%' OR rule_text LIKE '%voz más rápida%' OR rule_text LIKE '%fondo oscuro%')",
        [],
    );
    // Test mode + quality auditors (v0.3.7)
    let _ = conn.execute("ALTER TABLE projects ADD COLUMN demo INTEGER NOT NULL DEFAULT 0", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN testmode_niches_json TEXT NOT NULL DEFAULT '[]'", []);
    let _ = conn.execute("ALTER TABLE script_examples ADD COLUMN owner_stars INTEGER", []);
    let _ = conn.execute("ALTER TABLE script_examples ADD COLUMN owner_note TEXT NOT NULL DEFAULT ''", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS reference_videos (
            id TEXT PRIMARY KEY,
            file_name TEXT NOT NULL,
            path TEXT NOT NULL,
            duration REAL NOT NULL DEFAULT 0,
            metrics_json TEXT NOT NULL DEFAULT '{}',
            style_json TEXT NOT NULL DEFAULT '{}',
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS audits (
            id TEXT PRIMARY KEY,
            project_id TEXT NOT NULL,
            auditor TEXT NOT NULL,
            score REAL NOT NULL,
            findings_json TEXT NOT NULL DEFAULT '[]',
            fixes_json TEXT NOT NULL DEFAULT '[]',
            metrics_json TEXT NOT NULL DEFAULT '{}',
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_audits_project ON audits (project_id);",
    )?;
    // Skills (v0.3.8): packaged know-how the whole team follows, versioned by the test mode.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS skills (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            version TEXT NOT NULL DEFAULT '1.0',
            enabled INTEGER NOT NULL DEFAULT 1,
            is_primary INTEGER NOT NULL DEFAULT 0,
            builtin INTEGER NOT NULL DEFAULT 0,
            prompt TEXT NOT NULL DEFAULT '',
            skill_md TEXT NOT NULL DEFAULT '',
            templates TEXT NOT NULL DEFAULT '',
            targets_json TEXT NOT NULL DEFAULT '{}',
            files_json TEXT NOT NULL DEFAULT '[]',
            content_hash TEXT NOT NULL DEFAULT '',
            installed_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS skill_revisions (
            skill_id TEXT NOT NULL,
            rev INTEGER NOT NULL,
            status TEXT NOT NULL,
            rules_json TEXT NOT NULL DEFAULT '[]',
            targets_json TEXT NOT NULL DEFAULT '{}',
            rationale TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            decided_at TEXT,
            PRIMARY KEY (skill_id, rev)
        );
        CREATE TABLE IF NOT EXISTS skill_runs (
            project_id TEXT PRIMARY KEY,
            skill_id TEXT NOT NULL,
            rev INTEGER NOT NULL,
            demo INTEGER NOT NULL DEFAULT 0,
            compliance REAL,
            auditors REAL,
            qa REAL,
            stars INTEGER,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_skill_runs_rev ON skill_runs (skill_id, rev);",
    )?;
    // Measured learning and alternating skills (v0.4.0)
    let first_time = conn.execute("ALTER TABLE company_state ADD COLUMN tuning_json TEXT NOT NULL DEFAULT '{}'", []).is_ok();
    // rotate = one skill per episode, taking turns | fixed = always the main one
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN skill_mode TEXT NOT NULL DEFAULT 'rotate'", []);
    let _ = conn.execute("ALTER TABLE skills ADD COLUMN in_rotation INTEGER NOT NULL DEFAULT 1", []);
    let _ = conn.execute("ALTER TABLE script_examples ADD COLUMN note_learned INTEGER NOT NULL DEFAULT 0", []);
    let _ = conn.execute("ALTER TABLE learnings ADD COLUMN hits INTEGER NOT NULL DEFAULT 1", []);
    let _ = conn.execute("ALTER TABLE learnings ADD COLUMN baseline REAL", []);
    let _ = conn.execute("ALTER TABLE learnings ADD COLUMN applied_at TEXT NOT NULL DEFAULT ''", []);
    // '' (not measured yet) | funciona | no_ayudo
    let _ = conn.execute("ALTER TABLE learnings ADD COLUMN result TEXT NOT NULL DEFAULT ''", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tuning_changes (
            id TEXT PRIMARY KEY,
            knob TEXT NOT NULL,
            from_value REAL NOT NULL,
            to_value REAL NOT NULL,
            reason TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL,
            project_id TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            before_score REAL,
            after_score REAL,
            status TEXT NOT NULL
        );",
    )?;
    // ---- 0.5.0: weekly calendar, novels, viral radar and the channel's own name
    let v050 = conn.execute("ALTER TABLE company_state ADD COLUMN brand_json TEXT NOT NULL DEFAULT '{}'", []).is_ok();
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN calendar_config_json TEXT NOT NULL DEFAULT '{}'", []);
    let _ = conn.execute("ALTER TABLE company_state ADD COLUMN radar_channels_json TEXT NOT NULL DEFAULT '[]'", []);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS plan_weeks (
            id TEXT PRIMARY KEY,
            status TEXT NOT NULL,
            report_json TEXT NOT NULL DEFAULT '{}',
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS plan_slots (
            id TEXT PRIMARY KEY,
            week TEXT NOT NULL,
            day TEXT NOT NULL,
            pos INTEGER NOT NULL,
            track TEXT NOT NULL,
            time TEXT NOT NULL,
            kind TEXT NOT NULL,
            skill TEXT NOT NULL DEFAULT '',
            title TEXT NOT NULL DEFAULT '',
            idea TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            project_id TEXT NOT NULL DEFAULT '',
            novel_id TEXT NOT NULL DEFAULT '',
            chapter INTEGER NOT NULL DEFAULT 0,
            attempts INTEGER NOT NULL DEFAULT 0,
            note TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS plan_slots_day ON plan_slots (day, status);
        CREATE TABLE IF NOT EXISTS novels (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            genre TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            bible_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS novel_chapters (
            novel_id TEXT NOT NULL,
            n INTEGER NOT NULL,
            title TEXT NOT NULL,
            what TEXT NOT NULL,
            project_id TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            recap TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (novel_id, n)
        );
        CREATE TABLE IF NOT EXISTS viral_patterns (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            formula TEXT NOT NULL,
            why TEXT NOT NULL DEFAULT '',
            example TEXT NOT NULL DEFAULT '',
            times REAL NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );",
    )?;
    if v050 {
        // The company publishes on its own: what the auditors approve goes out at its time. The
        // owner can go back to approving one by one in Publicación.
        let raw: String = conn.query_row("SELECT publish_config_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_else(|_| "{}".into());
        let mut j: serde_json::Value = serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(o) = j.as_object_mut() {
            o.insert("approval_mode".into(), "auto".into());
            o.insert("youtube_format".into(), "long".into());
            o.insert("youtube_category_id".into(), "23".into());
            o.insert("default_hashtags".into(), serde_json::json!(["humor", "animacion"]));
            if let Some(p) = o.get_mut("platforms").and_then(|p| p.as_array_mut()) {
                for x in p.iter_mut().filter_map(|x| x.as_object_mut()) {
                    x.insert("enabled".into(), true.into());
                    x.insert("max_per_day".into(), 3.into());
                }
            }
        }
        let _ = conn.execute("UPDATE company_state SET publish_config_json = ?1 WHERE id = 1", [j.to_string()]);
        // The first editorial line (visible science) gives way to the new one, unless the owner
        // wrote his own; and the news of Costa Rica come first.
        let raw: String = conn.query_row("SELECT trends_config_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_else(|_| "{}".into());
        if let Ok(mut j) = serde_json::from_str::<serde_json::Value>(&raw) {
            if j["charter"]["channel_promise"].as_str().map(|p| p.starts_with("Revelamos la ciencia escondida")).unwrap_or(false) {
                j["charter"] = serde_json::to_value(crate::trends::EditorialCharter::default()).unwrap_or_default();
            }
            if let Some(r) = j["regions"].as_array_mut().filter(|r| !r.iter().any(|x| x == "CR")) {
                r.insert(0, "CR".into());
            }
            let _ = conn.execute("UPDATE company_state SET trends_config_json = ?1 WHERE id = 1", [j.to_string()]);
        }
        // A new name: handles that were never connected follow it.
        let _ = conn.execute("UPDATE company_state SET media_brand = ?1 WHERE id = 1", [crate::brand::DEFAULT_NAME]);
        let _ = conn.execute(
            "UPDATE social_accounts SET handle = CASE platform WHEN 'facebook' THEN ?1 ELSE '@' || ?2 END WHERE can_publish = 0 AND (lower(handle) LIKE '%vortica%' OR lower(handle) LIKE '%vórtica%')",
            [crate::brand::DEFAULT_NAME, crate::brand::DEFAULT_HANDLE],
        );
    }
    if first_time {
        // The auditors' old rules were accepted without a second opinion and repeated each other
        // ("crash zoom" four times): they start again under the new system. The owner's stay.
        let _ = conn.execute("UPDATE learnings SET active = 0 WHERE origin LIKE 'auditor:%'", []);
        // The quality score had four fixed marks; now they are measured, so the scale is stricter.
        let _ = conn.execute("UPDATE company_state SET quality_threshold = 80 WHERE id = 1 AND quality_threshold = 85", []);
    }
    Ok(())
}

/// Derives a 256-bit key from passphrase and exports an AES-256-GCM encrypted backup blob.
pub fn export_encrypted_backup(db_path: &Path, out_path: &Path, passphrase: &str) -> Result<usize> {
    let plain = std::fs::read(db_path).context("reading database for encrypted backup")?;
    let mut hasher = Sha256::new();
    hasher.update(passphrase.as_bytes());
    let key_bytes = hasher.finalize();

    let cipher = Aes256Gcm::new_from_slice(&key_bytes).expect("32-byte key");
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plain.as_ref())
        .map_err(|e| anyhow::anyhow!("encryption failure: {e:?}"))?;

    let mut payload = Vec::with_capacity(12 + ciphertext.len());
    payload.extend_from_slice(&nonce_bytes);
    payload.extend_from_slice(&ciphertext);
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, &payload)?;
    Ok(payload.len())
}

pub fn restore_encrypted_backup(backup_path: &Path, dest_path: &Path, passphrase: &str) -> Result<usize> {
    let blob = std::fs::read(backup_path).context("reading encrypted backup")?;
    anyhow::ensure!(blob.len() > 12, "invalid backup blob");
    let mut hasher = Sha256::new();
    hasher.update(passphrase.as_bytes());
    let key_bytes = hasher.finalize();
    let cipher = Aes256Gcm::new_from_slice(&key_bytes).expect("32-byte key");
    let nonce = Nonce::from_slice(&blob[..12]);
    let plain = cipher
        .decrypt(nonce, &blob[12..])
        .map_err(|e| anyhow::anyhow!("decryption failure: {e:?}"))?;
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dest_path, &plain)?;
    Ok(plain.len())
}
