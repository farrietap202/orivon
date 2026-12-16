use orivon_core::autonomous_loop as al;

#[tokio::test]
async fn daily_quota_gates_the_autonomous_loop() {
    let dir = tempfile::TempDir::new().unwrap();
    let db = orivon_core::bootstrap_enterprise(&dir.path().join("o.db")).unwrap();
    assert_eq!(al::episodes_per_day(&db), 2, "default quota");
    assert_eq!(al::produced_today(&db), 0);

    // Quota 0: the daemon never starts production by itself, on any weekday.
    al::set_episodes_per_day(&db, 0, "test").unwrap();
    let rep = al::run_autonomous_tick(&db, dir.path(), false).await.unwrap();
    assert!(!rep.executed);
    assert!(rep.reason.contains("0 episodios"), "{}", rep.reason);

    // Quota 1 with one episode already made today: quota reached.
    al::set_episodes_per_day(&db, 1, "test").unwrap();
    {
        let conn = db.lock().unwrap();
        let cols: Vec<String> = conn
            .prepare("PRAGMA table_info(projects)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        assert!(cols.contains(&"created_at".to_string()));
    }
    let now = chrono::Utc::now().to_rfc3339();
    db.lock()
        .unwrap()
        .execute(
            "INSERT INTO projects (id, title, niche, pillar, language, script_json, storyboard_json, timeline_json, viral_prediction_score, status, regen_count, created_at, updated_at)
             VALUES ('p1','t','n','p','es','{}','[]','{}',0,'x',0,?1,?1)",
            [&now],
        )
        .unwrap();
    assert_eq!(al::produced_today(&db), 1);
    let rep = al::run_autonomous_tick(&db, dir.path(), false).await.unwrap();
    assert!(!rep.executed);
    assert!(rep.reason.contains("Cuota diaria alcanzada (1/1"), "{}", rep.reason);
    assert_eq!(al::set_episodes_per_day(&db, 99, "test").unwrap(), 24, "clamped");
}
