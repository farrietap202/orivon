//! Opt-in live probe (needs Ollama): ORIVON_LIVE=1 cargo test --test visuals_live_probe -- --nocapture
use orivon_core::production::SceneSpec;

#[tokio::test]
async fn plan_scenes_with_local_brain() {
    if std::env::var("ORIVON_LIVE").is_err() {
        return;
    }
    let dir = tempfile::TempDir::new().unwrap();
    let db = orivon_core::bootstrap_enterprise(&dir.path().join("o.db")).unwrap();
    let mk = |i: usize, n: &str| SceneSpec {
        index: i,
        engine: "x".into(),
        duration_sec: 4.0,
        narration: n.into(),
        visual_prompt: "ice particles floating in dark space".into(),
        camera_motion: "slow_push_in".into(),
        bg_rgb: [0, 0, 0],
        clip_path: None,
        image_path: None,
        ..Default::default()
    };
    let scenes = vec![mk(1, "Los anillos de Saturno están hechos de hielo y roca."), mk(2, "Giran alrededor del planeta a gran velocidad.")];
    let resp = orivon_core::brain::think(
        &db,
        dir.path(),
        orivon_core::brain::BrainRequest {
            agent_id: "art_director".into(),
            task: orivon_core::brain::TaskKind::Light,
            system: "You are the art director of a short science video channel. For each numbered narration line, give (a) an English photo search query of 2-4 words naming a concrete, photographable subject, and (b) an English image prompt (one sentence). Answer ONLY JSON: {\"scenes\":[{\"n\":1,\"query\":\"...\",\"prompt\":\"...\"}]}".into(),
            prompt: "Video title: Por qué Saturno tiene anillos\n1. Los anillos de Saturno están hechos de hielo y roca.\n2. Giran alrededor del planeta a gran velocidad.\n".into(),
            want_json: true,
            schema: None,
        },
    )
    .await;
    println!("RAW ok={} provider={} model={} content={}", resp.ok, resp.provider, resp.model, resp.content);
    let (plans, _) = orivon_core::visuals::plan_scenes(&db, dir.path(), "Por qué Saturno tiene anillos", &scenes).await;
    for p in plans {
        println!("PLAN {} || {}", p.query, p.prompt);
    }
}
