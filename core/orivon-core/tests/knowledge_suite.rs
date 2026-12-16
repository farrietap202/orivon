use orivon_core::{agents, analytics, db, hardware, knowledge, production, quality};
use tempfile::TempDir;

fn episode_with_critic(pool: &db::DbPool, dir: &std::path::Path, title: &str, score: f64, risk: &str) -> production::ProductionProject {
    let mut proj = production::produce_episode(pool, &hardware::detect_hardware(None).unwrap(), dir, title, "Física Invisible", "es").unwrap();
    proj.script["critic"] = serde_json::json!({"score": score, "hook": score / 10.0, "clarity": 8, "retention": 7,
        "accuracy_risk": risk, "issues": ["gancho lento"], "fixes": ["abrir con pregunta"]});
    proj.script["writer"] = serde_json::json!("claude_cli:claude-code:sonnet");
    proj
}

#[test]
fn test_knowledge_memory_rating_rules_and_injection() {
    let dir = TempDir::new().unwrap();
    let pool = db::open_in_memory().unwrap();
    agents::seed_37_agents(&pool).unwrap();

    let strong = episode_with_critic(&pool, dir.path(), "Por qué el cielo es azul", 90.0, "low");
    let weak = episode_with_critic(&pool, dir.path(), "Por qué el mar es salado", 40.0, "high");
    for p in [&strong, &weak] {
        let qa = quality::evaluate_project(&pool, p, true, 85.0).unwrap();
        knowledge::learn_from_review(&pool, p, &qa).unwrap();
    }
    // High accuracy risk must never be approved.
    let qa_weak = quality::evaluate_project(&pool, &weak, true, 0.0).unwrap();
    assert_ne!(qa_weak.verdict, "approved");

    let ex = knowledge::list_examples(&pool, 10).unwrap();
    assert_eq!(ex.len(), 2);
    let s = ex.iter().find(|e| e.project_id == strong.id).unwrap();
    assert_eq!(s.critic_score, Some(90.0));
    assert!(s.writer.starts_with("claude_cli"));

    // Re-reviewing the same project updates instead of duplicating.
    let qa = quality::evaluate_project(&pool, &strong, true, 85.0).unwrap();
    knowledge::learn_from_review(&pool, &strong, &qa).unwrap();
    assert_eq!(knowledge::list_examples(&pool, 10).unwrap().len(), 2);

    // Only strong, low-risk examples are offered as references.
    let refs = knowledge::similar_strong_examples(&pool, "Por qué el cielo es rojo al atardecer", 2);
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].project_id, strong.id);

    // Owner rejection removes it from references.
    knowledge::rate_example(&pool, &strong.id, -1).unwrap();
    assert!(knowledge::similar_strong_examples(&pool, "cielo", 2).is_empty());
    knowledge::rate_example(&pool, &strong.id, 1).unwrap();

    // Owner rules are injected into every task; examples only into scripts.
    let rule = knowledge::add_owner_rule(&pool, "hook", "Abre siempre con una pregunta de menos de 10 palabras").unwrap();
    let ctx = knowledge::context_for(&pool, orivon_core::brain::TaskKind::Script, "cielo azul");
    assert!(ctx.contains("Abre siempre con una pregunta"));
    assert!(ctx.contains("Por qué el cielo es azul"));
    let ctx_critic = knowledge::context_for(&pool, orivon_core::brain::TaskKind::Critic, "cielo azul");
    assert!(ctx_critic.contains("Abre siempre") && !ctx_critic.contains("EPISODIOS PROPIOS"));
    knowledge::set_rule_active(&pool, &rule.id, false).unwrap();
    assert!(!knowledge::context_for(&pool, orivon_core::brain::TaskKind::Strategy, "x").contains("Abre siempre"));

    // Disabling injection empties the context.
    let mut cfg = knowledge::get_config(&pool);
    cfg.inject_enabled = false;
    knowledge::set_config(&pool, &cfg, "test").unwrap();
    let off = knowledge::context_for(&pool, orivon_core::brain::TaskKind::Script, "cielo");
    assert!(!off.contains("PLAYBOOK") && !off.contains("EPISODIOS PROPIOS"));
    assert!(off.contains("LÍNEA EDITORIAL"));

    // Real metrics turn into a performance score.
    analytics::record_metric_window(
        &pool,
        analytics::MetricWindowRecord {
            id: String::new(),
            project_id: strong.id.clone(),
            platform: "youtube".into(),
            window_label: "7d".into(),
            views: Some(5000),
            impressions: None,
            ctr: None,
            avg_retention: Some(0.62),
            watch_time_seconds: None,
            likes: None,
            comments: None,
            shares: None,
            saves: None,
            follower_delta: None,
            data_quality: "manual".into(),
            collected_at: String::new(),
        },
    )
    .unwrap();
    assert_eq!(knowledge::refresh_performance(&pool).unwrap(), 1);
    let perf = knowledge::list_examples(&pool, 10).unwrap().into_iter().find(|e| e.project_id == strong.id).unwrap().perf_score.unwrap();
    assert!((perf - (0.6 * 62.0 + 0.4 * 50.0)).abs() < 0.01, "{perf}");

    let sum = knowledge::summary(&pool).unwrap();
    assert_eq!(sum.examples_total, 2);
    assert_eq!(sum.writers, vec![("claude_cli".to_string(), 2)]);
}

#[tokio::test]
async fn test_distill_needs_three_episodes() {
    let dir = TempDir::new().unwrap();
    let pool = db::open_in_memory().unwrap();
    let rep = knowledge::distill(&pool, dir.path()).await;
    assert!(!rep.ok);
    assert_eq!(rep.rules_added, 0);
}

/// Opt-in: builds `orivon-writer` in a running local Ollama and asks it something.
#[tokio::test]
async fn test_house_model_in_real_ollama() {
    if std::env::var("ORIVON_TEST_OLLAMA").is_err() {
        return;
    }
    let dir = TempDir::new().unwrap();
    let pool = db::open_in_memory().unwrap();
    knowledge::add_owner_rule(&pool, "hook", "Abre siempre con una pregunta de menos de 10 palabras").unwrap();
    let model = knowledge::build_local_model(&pool).await.unwrap();
    assert_eq!(model, "orivon-writer");
    assert_eq!(orivon_core::brain::get_config(&pool).local_model, "orivon-writer");
    let res = orivon_core::brain::test_provider(&pool, dir.path(), "local", "Escribe solo el gancho de un video sobre volcanes.").await;
    println!("HOUSE MODEL ({} ms): {}", res.latency_ms, res.content);
    assert!(res.ok, "{:?}", res.skipped);
}
