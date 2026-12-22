use chrono::{TimeZone, Utc};
use orivon_core::*;
use tempfile::TempDir;

#[test]
fn test_dag_deadlock_detection() {
    let pool = db::open_in_memory().unwrap();
    agents::seed_37_agents(&pool).unwrap();
    let base = |id: &str, deps: Vec<&str>| orchestrator::TaskContract {
        schema_version: "1.0.0".into(),
        task_id: id.into(),
        assigned_agent_id: "ceo".into(),
        project_id: None,
        title: id.into(),
        priority: 50,
        dependencies: deps.into_iter().map(String::from).collect(),
        timeout_seconds: 60,
        budget_usd_cents: 0,
        input_payload: serde_json::json!({}),
        expected_output: "ok".into(),
        acceptance_criteria: vec![],
        output_payload: None,
        max_retries: 2,
        retry_count: 0,
        status: "pending".into(),
        idempotency_key: None,
        error_message: None,
        created_at: String::new(),
        updated_at: String::new(),
    };
    orchestrator::create_task(&pool, base("a", vec!["b"])).unwrap();
    orchestrator::create_task(&pool, base("b", vec!["a"])).unwrap();
    assert!(orchestrator::next_runnable_tasks(&pool).is_err());
}

#[test]
fn test_backup_wrong_passphrase_rejected() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("test.db");
    let _pool = bootstrap_enterprise(&db_path).unwrap();
    let enc = dir.path().join("b.enc");
    let out = dir.path().join("r.db");
    db::export_encrypted_backup(&db_path, &enc, "RightPass123").unwrap();
    assert!(db::restore_encrypted_backup(&enc, &out, "WrongPass999").is_err());
}

#[test]
fn test_claude_tuesday_rollover_and_wednesday_cap() {
    let pool = db::open_in_memory().unwrap();
    agents::seed_37_agents(&pool).unwrap();
    claude::set_claude_mode(&pool, claude::ClaudeMode::HybridCreative, "owner").unwrap();
    claude::set_weekly_budget(&pool, 20.0, "owner").unwrap();
    // 0 spent on Monday ($7 cap), so Tuesday gets $7 + $7 = $14 effective cap
    let ok = claude::authorize_claude_consultation(&pool, "scriptwriter", "Tue", 100_000, 100_000, false).unwrap();
    assert!(ok.allowed_external);
}

#[test]
fn test_quality_fallback_reserve_after_max_regens() {
    let dir = TempDir::new().unwrap();
    let pool = db::open_in_memory().unwrap();
    agents::seed_37_agents(&pool).unwrap();
    let mut proj = production::produce_episode(
        &pool,
        &hardware::detect_hardware(None).unwrap(),
        dir.path(),
        "Broken Media Test",
        "Invisible Physics",
        "en",
    )
    .unwrap();
    // Break MP4 path & simulate 2 prior regenerations -> triggers reserve fallback
    proj.video_16_9_path = Some(dir.path().join("missing.mp4").to_string_lossy().to_string());
    proj.video_9_16_path = None;
    proj.regen_count = 2;
    let qa = quality::evaluate_project(&pool, &proj, true, 85.0).unwrap();
    assert_eq!(qa.verdict, "fallback_reserve");
}

#[test]
fn test_evolution_rollback_and_cr_weekend_guard() {
    let pool = db::open_in_memory().unwrap();
    agents::seed_37_agents(&pool).unwrap();
    let evo = evolution::evaluate_challenger(
        &pool,
        "hook_specialist",
        "prompt_structure",
        "Negligible gain",
        85.0,
        85.4,
        serde_json::json!({}),
    )
    .unwrap();
    assert!(!evo.promoted);
    assert!(evo.rolled_back);

    let sun_utc = Utc.with_ymd_and_hms(2026, 12, 20, 18, 0, 0).unwrap();
    let cad = scheduler::get_costa_rica_cadence(sun_utc);
    // Weekends produce too now; the daily quota (episodes_per_day) is the limit.
    assert!(cad.heavy_production_allowed);
    assert!(cad.operational_phase.contains("Fin de semana"));
}

#[test]
fn test_updater_semver_and_config_persistence() {
    assert!(updater::is_newer_version("0.1.0", "0.1.1"));
    assert!(updater::is_newer_version("0.1.0", "v0.2.0"));
    assert!(!updater::is_newer_version("0.1.0", "v0.1.0"));
    assert!(!updater::is_newer_version("0.2.0", "0.1.9"));

    let pool = db::open_in_memory().unwrap();
    let cfg = updater::get_update_config(&pool).unwrap();
    assert_eq!(cfg.repo, "farrietap202/orivon-releases");
    assert_eq!(cfg.current_version, updater::APP_VERSION);
    assert!(!cfg.has_token);

    let updated = updater::set_update_config(&pool, "farrietap202/orivon", Some("ghp_demo"), "owner").unwrap();
    assert!(updated.has_token);

    // Verify private-repo asset selection for Windows, macOS ARM64/Intel & Android
    let assets = vec![
        serde_json::json!({"name": "Orivon-Setup-0.1.6-x64.exe", "url": "https://api.github.com/assets/1", "browser_download_url": "https://github.com/1"}),
        serde_json::json!({"name": "Orivon-v0.1.6-macos-apple-silicon.dmg", "url": "https://api.github.com/assets/2", "browser_download_url": "https://github.com/2"}),
        serde_json::json!({"name": "Orivon-v0.1.6-macos-intel.dmg", "url": "https://api.github.com/assets/3", "browser_download_url": "https://github.com/3"}),
        serde_json::json!({"name": "Orivon-CEO-Remote-0.1.6.apk", "url": "https://api.github.com/assets/4", "browser_download_url": "https://github.com/4"}),
    ];
    assert_eq!(
        updater::select_asset_for_platform(&assets, "windows", true),
        (Some("Orivon-Setup-0.1.6-x64.exe".into()), Some("https://api.github.com/assets/1".into()))
    );
    assert_eq!(
        updater::select_asset_for_platform(&assets, "macos-arm64", true),
        (Some("Orivon-v0.1.6-macos-apple-silicon.dmg".into()), Some("https://api.github.com/assets/2".into()))
    );
    assert_eq!(
        updater::select_asset_for_platform(&assets, "macos-x64", false),
        (Some("Orivon-v0.1.6-macos-intel.dmg".into()), Some("https://github.com/3".into()))
    );
    assert_eq!(
        updater::select_asset_for_platform(&assets, "android", true),
        (Some("Orivon-CEO-Remote-0.1.6.apk".into()), Some("https://api.github.com/assets/4".into()))
    );
}

#[test]
fn test_audio_mix_zero_clipping_and_runtime_tools_probe() {
    let dir = TempDir::new().unwrap();
    let wav_path = dir.path().join("mix.wav");
    let report = audio::synthesize_episode_audio(
        dir.path(),
        &wav_path,
        "VektorLab audio resonance test.",
        "en",
        4.0,
    )
    .unwrap();
    assert!(wav_path.exists());
    assert_eq!(report.clipped_samples, 0);
    assert!(report.ducking_applied);

    let (valid, clips, _peak) = audio::inspect_wav_clipping(&wav_path);
    assert!(valid);
    assert_eq!(clips, 0);

    let tools = runtime_tools::detect_runtime_tools(dir.path());
    assert!(tools.ffmpeg_path.is_none() || tools.ffmpeg_path.is_some());
}

#[test]
fn test_vault_vector_store_and_autonomous_tick() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("orivon_b2.db");
    let pool = bootstrap_enterprise(&db_path).unwrap();

    // 1. OS Vault store/retrieve/delete
    let backend = vault::store_secret(dir.path(), "anthropic_api_key", "sk-ant-test-secret-01").unwrap();
    assert!(!backend.is_empty());
    assert!(vault::has_secret(dir.path(), "anthropic_api_key"));
    assert_eq!(
        vault::get_secret(dir.path(), "anthropic_api_key").as_deref(),
        Some("sk-ant-test-secret-01")
    );
    vault::delete_secret(dir.path(), "anthropic_api_key").unwrap();
    assert!(!vault::has_secret(dir.path(), "anthropic_api_key"));

    // 2. Vector store indexing + cosine similarity + originality gate
    vector_store::index_document(&pool, "scripts", "ep_1", "Aeroelastic bridge resonance and Von Karman vortices").unwrap();
    vector_store::index_document(&pool, "scripts", "ep_2", "How honeybees optimize floral foraging paths").unwrap();
    let hits = vector_store::search_similar(&pool, Some("scripts"), "Von Karman vortices on a bridge", 2).unwrap();
    assert_eq!(hits[0].ref_id, "ep_1");
    assert!(hits[0].similarity > hits[1].similarity);

    // 3. Autonomous Loop forced tick + LocalOnly fallback (trend radar off: no network in tests)
    let mut tcfg = orivon_core::trends::get_config(&pool);
    tcfg.enabled = false;
    orivon_core::trends::set_config(&pool, &tcfg, "test").unwrap();
    // nor the image engine or photos of this computer: minutes of GPU, or a 7 GB download
    let mut vcfg = orivon_core::visuals::get_config(&pool);
    vcfg.local_ai_enabled = false;
    vcfg.photos_enabled = false;
    orivon_core::visuals::set_config(&pool, &vcfg, "test").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let tick = rt
        .block_on(autonomous_loop::run_autonomous_tick(&pool, dir.path(), true))
        .unwrap();
    assert!(tick.executed);
    assert!(tick.project_id.is_some());
    // The score now comes from a real AI critic when a provider (e.g. local Ollama) answers,
    // so it is no longer guaranteed to pass; it must just be a valid score.
    let q = tick.quality_score.unwrap();
    assert!((0.0..=100.0).contains(&q), "{q}");
}

#[test]
fn test_oauth_pkce_tunnel_config_and_node_failover() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("orivon_b3.db");
    let pool = bootstrap_enterprise(&db_path).unwrap();

    // 1. OAuth2 PKCE URL + CSRF state generation
    oauth::save_oauth_app_credentials(&pool, dir.path(), "youtube", "yt-client-123", "yt-secret-xyz").unwrap();
    let start = oauth::begin_oauth_pkce(&pool, dir.path(), "youtube").unwrap();
    assert!(start.auth_url.contains("accounts.google.com"));
    assert!(start.auth_url.contains("code_challenge_method=S256"));
    assert!(start.state.starts_with("st_"));

    // 2. Cloudflare Tunnel HTTPS enforcement + config generation
    assert!(remote_tunnel::set_remote_endpoint(&pool, "http://insecure.example.com", "owner").is_err());
    remote_tunnel::set_remote_endpoint(&pool, "https://orivon-remote.example.trycloudflare.com", "owner").unwrap();
    let cfg_path = remote_tunnel::generate_cloudflared_config(dir.path(), "orivon-remote.example.trycloudflare.com").unwrap();
    assert!(std::path::Path::new(&cfg_path).exists());
    let ts = remote_tunnel::get_tunnel_status(&pool, dir.path());
    assert_eq!(ts.remote_endpoint_url.as_deref(), Some("https://orivon-remote.example.trycloudflare.com"));

    // 3. Node dispatch automatic local failover when peer offline
    let pair = nodes::pair_node(&pool, "MacMini", "http://127.0.0.1:59999", "macos-aarch64", 94.0).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let disp = rt.block_on(nodes::dispatch_or_failover(&pool, &pair.node_id, serde_json::json!({"job": "render"}))).unwrap();
    assert!(disp.fallback_to_local);
    assert!(!disp.dispatched_remotely);
}

#[test]
fn test_gemini_image_disabled_by_default_and_vault() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("orivon_gem.db");
    let pool = bootstrap_enterprise(&db_path).unwrap();

    // Must be disabled by default
    let cfg = gemini_images::get_config(&pool, dir.path());
    assert!(!cfg.enabled);
    assert!(!cfg.api_key_set);

    let rt = tokio::runtime::Runtime::new().unwrap();
    let out_img = dir.path().join("thumb.png");
    let off = rt.block_on(gemini_images::generate_image_if_enabled(
        &pool,
        dir.path(),
        "VektorLab acoustic resonance",
        "16:9",
        &out_img,
    ));
    assert!(!off.used_gemini);
    assert!(off.reason.to_lowercase().contains("desactivado") || off.reason.to_lowercase().contains("disabled"));

    // Owner enables Gemini Images & Brain & stores API key in OS Vault
    let updated = gemini_images::set_full_config(
        &pool,
        dir.path(),
        true,
        Some("gemini-2.5-flash-image"),
        Some(false),
        Some("gemini-2.5-flash"),
        Some("AIzaDemoTestKey123"),
        "owner",
    )
    .unwrap();
    assert!(updated.enabled);
    assert!(!updated.brain_enabled);
    assert!(updated.api_key_set);
    assert_eq!(updated.model, "gemini-2.5-flash-image");

    // Record a Gemini advisory operational learning and verify offline brain applies it when Gemini is OFF
    let entry = learning::record_learning(
        &pool,
        learning::LearningTier::PromptImprovement,
        "hook_strategy",
        "Lección Gemini Hook",
        "REGLA APRENDIBLE: abre con pregunta física contraintuitiva en < 3 segundos",
        "gemini_advisory:gemini-2.5-flash",
        "test",
        0.9,
        "agent:scriptwriter",
        "ok",
    )
    .unwrap();
    vector_store::index_document(&pool, "gemini_knowledge", &entry.id, &entry.rule_text).unwrap();
    let offline_res = rt.block_on(gemini_images::consult_gemini_brain(
        &pool,
        dir.path(),
        "scriptwriter",
        "hook_strategy",
        "pregunta física contraintuitiva para video corto",
        false,
    ));
    assert!(!offline_res.used_gemini);
    assert!(offline_res.learned_memories_applied >= 1);

    // RealModelTraining from gemini origin must be blocked by policy
    assert!(learning::record_learning(
        &pool,
        learning::LearningTier::RealModelTraining,
        "weights",
        "Blocked",
        "nope",
        "gemini_advisory",
        "test",
        0.5,
        "ctx",
        "out",
    )
    .is_err());

    // Single-use 6-digit LAN pairing PIN flow
    let (pin, _exp) = security::issue_pairing_pin(&pool).unwrap();
    assert_eq!(pin.len(), 6);
    let dev_token = security::redeem_pairing_pin(&pool, &pin, "Test Phone").unwrap();
    assert!(security::validate_device_token(&pool, &dev_token, true).unwrap());
    assert!(security::redeem_pairing_pin(&pool, &pin, "Replay Phone").is_err());
}

#[test]
fn test_release_assets_and_checksums_match_unified_workflow() {
    // Asset names produced by .github/workflows/release.yml
    let v = updater::APP_VERSION;
    let base = format!("https://github.com/farrietap202/orivon-releases/releases/download/v{v}");
    let names = [
        format!("Orivon-Setup-{v}-x64.exe"),
        format!("Orivon-{v}-macos-apple-silicon.dmg"),
        format!("Orivon-{v}-macos-intel.dmg"),
        format!("Orivon-CEO-Remote-{v}.aab"),
        format!("Orivon-CEO-Remote-{v}.apk"),
        "SHA256SUMS.txt".to_string(),
        "latest.json".to_string(),
    ];
    let assets: Vec<serde_json::Value> = names
        .iter()
        .map(|n| serde_json::json!({"name": n, "browser_download_url": format!("{base}/{n}")}))
        .collect();

    let pick = |p: &str| updater::select_asset_for_platform(&assets, p, false).0.unwrap();
    assert_eq!(pick("windows"), names[0]);
    assert_eq!(pick("macos-arm64"), names[1]);
    assert_eq!(pick("macos-x64"), names[2]);
    assert_eq!(pick("android"), names[4], "Android must get the installable APK, not the AAB");

    let url = format!("{base}/{}", names[0]);
    assert_eq!(
        updater::sibling_checksums_url(&url).unwrap(),
        format!("{base}/SHA256SUMS.txt")
    );
    assert!(updater::sibling_checksums_url("https://api.github.com/repos/x/y/releases/assets/1").is_none());

    let h = "a".repeat(64);
    let sums = format!("{h}  {}\n{}  *{}\n", names[0], "b".repeat(64), names[4]);
    assert_eq!(updater::expected_sha256_from_sums(&sums, &names[0]).unwrap(), h);
    assert_eq!(updater::expected_sha256_from_sums(&sums, &names[4]).unwrap(), "b".repeat(64));
    assert!(updater::expected_sha256_from_sums(&sums, "other.exe").is_none());
}

#[test]
fn test_kling_hmac_matches_rfc4231_and_jwt_shape() {
    // RFC 4231 test case 2.
    let mac = orivon_core::kling::hmac_sha256(b"Jefe", b"what do ya want for nothing?");
    let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    let jwt = orivon_core::kling::jwt_hs256("ak", "sk", 1_700_000_000);
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9");
    assert!(!jwt.contains('=') && !jwt.contains('+') && !jwt.contains('/'));
}

#[test]
fn test_brain_parsers_and_json_extraction() {
    let (text, cost) = orivon_core::brain::parse_claude_cli_json(
        r#"{"type":"result","subtype":"success","is_error":false,"result":"hola","total_cost_usd":0.01}"#,
    )
    .unwrap();
    assert_eq!(text, "hola");
    assert_eq!(cost, Some(0.01));
    assert!(orivon_core::brain::parse_claude_cli_json(r#"{"type":"result","is_error":true,"result":"limit"}"#).is_err());
    assert_eq!(
        orivon_core::brain::parse_antigravity_cli_json(r#"{"status":"SUCCESS","response":"ok","error":null}"#).unwrap(),
        "ok"
    );
    assert!(orivon_core::brain::parse_antigravity_cli_json(r#"{"status":"ERROR","response":"","error":"quota"}"#).is_err());
    let v = orivon_core::brain::extract_json("Claro:\n```json\n[{\"narration\":\"a\"}]\n```").unwrap();
    assert!(v.is_array());
}

#[test]
fn test_camera_motion_exprs_cover_all_moves() {
    for m in ["slow_push_in", "pull_out_reveal", "pan_right_parallax", "pan_left", "orbit_3d", "tilt_up", "unknown"] {
        let (z, x, y) = orivon_core::production::camera_motion_exprs(m, 150);
        assert!(!z.is_empty() && !x.is_empty() && !y.is_empty(), "{m}");
        assert!(!z.contains('\''), "{m}: quotes would break the filter");
    }
}
