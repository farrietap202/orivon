use orivon_core::{db, trends};

const RSS: &str = r#"<rss><channel><title>Daily Search Trends</title>
<item><title>eclipse solar</title><ht:approx_traffic>50,000+</ht:approx_traffic>
<ht:news_item><ht:news_item_title>Eclipse &amp; sombras: qué ver</ht:news_item_title><ht:news_item_url>https://ex.com/a</ht:news_item_url></ht:news_item>
<ht:news_item><ht:news_item_title>Segunda nota</ht:news_item_title><ht:news_item_url>https://ex.com/b</ht:news_item_url></ht:news_item>
</item>
<item><title><![CDATA[final copa]]></title><ht:approx_traffic>100+</ht:approx_traffic></item>
</channel></rss>"#;

#[test]
fn test_parsers() {
    let s = trends::parse_google_trends_rss(RSS, "MX");
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].term, "eclipse solar");
    assert_eq!(s[0].traffic, 50000);
    assert_eq!(s[0].detail, "Eclipse & sombras: qué ver | Segunda nota");
    assert_eq!(s[0].url, "https://ex.com/a");
    assert_eq!(s[1].term, "final copa");

    let wiki = serde_json::json!({"items":[{"articles":[
        {"article":"Wikipedia:Portada","views":9},{"article":"Especial:Buscar","views":8},
        {"article":"Agujero_negro","views":7},{"article":"-","views":1}]}]});
    let w = trends::parse_wikipedia_top(&wiki, "es");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].term, "Agujero negro");
    assert_eq!(w[0].url, "https://es.wikipedia.org/wiki/Agujero_negro");
}

#[test]
fn test_scoring_and_topic_selection() {
    assert!((trends::compute_score(80.0, 60.0, 100.0, 0.0, "low") - 79.0).abs() < 1e-9);
    assert!(trends::compute_score(80.0, 60.0, 100.0, 0.0, "high") < 40.0);

    let pool = db::open_in_memory().unwrap();
    let mut cfg = trends::get_config(&pool);
    cfg.auto_approve_min_score = 60.0;
    trends::set_config(&pool, &cfg, "test").unwrap();
    // Signals Orivon really saw: only proposals citing them keep their timeliness.
    let conn_signals = trends::parse_google_trends_rss(RSS, "MX");
    trends::store_signals_for_test(&pool, &conn_signals);
    let raw = serde_json::json!([
        {"title":"Por qué el eclipse enfría el aire","pillar":"Espacio y Cosmos","angle":"sombra y radiación","hook":"¿Sentiste frío en el eclipse?","why_now":"eclipse","signals":["eclipse solar"],"fit":90,"timeliness":90,"risk":"low"},
        {"title":"Tema arriesgado","pillar":"Inventado","fit":100,"timeliness":100,"risk":"high"},
        {"title":"Tema flojo","pillar":"Óptica y Luz","fit":20,"timeliness":20,"risk":"low"}
    ]);
    let added = trends::score_and_store(&pool, &raw, "test", &cfg).unwrap();
    assert_eq!(added.len(), 3);
    assert_eq!(added[0].timeliness, 90.0, "grounded in a real signal");
    assert_eq!(added[2].timeliness, 20.0);
    let ungrounded = trends::score_and_store(&pool, &serde_json::json!([{"title":"Inventado","signals":["nada real"],"fit":90,"timeliness":95}]), "t", &cfg).unwrap();
    assert_eq!(ungrounded[0].timeliness, 30.0, "timeliness capped without a real signal");
    trends::set_proposal_status(&pool, &ungrounded[0].id, "rejected").unwrap();
    // Unknown pillar is mapped onto the charter.
    assert!(cfg.charter.pillars.contains(&added[1].pillar));
    // Same titles are not proposed twice while open.
    assert_eq!(trends::score_and_store(&pool, &raw, "test", &cfg).unwrap().len(), 0);

    // Auto-approval: best non-high-risk proposal above the threshold.
    let first = trends::take_next_topic(&pool).unwrap().unwrap();
    assert_eq!(first.title, "Por qué el eclipse enfría el aire");
    // Nothing else qualifies (high risk / low score).
    assert!(trends::take_next_topic(&pool).unwrap().is_none());

    // Owner approval wins even below the threshold.
    let weak = trends::list_proposals(&pool, false, 10).unwrap().into_iter().find(|p| p.title == "Tema flojo").unwrap();
    trends::set_proposal_status(&pool, &weak.id, "approved").unwrap();
    assert_eq!(trends::take_next_topic(&pool).unwrap().unwrap().title, "Tema flojo");

    // Manual-only mode never auto-picks.
    cfg.auto_approve_min_score = 0.0;
    trends::set_config(&pool, &cfg, "test").unwrap();
    trends::score_and_store(&pool, &serde_json::json!([{"title":"Otro gran tema","fit":99,"timeliness":99}]), "t", &cfg).unwrap();
    assert!(trends::take_next_topic(&pool).unwrap().is_none());

    // The charter reaches the agents' context.
    assert!(trends::charter_text(&pool).contains("Humor de la vida diaria"));
}

/// Opt-in: real Google Trends + Wikipedia, proposals by whatever brain provider answers (local Ollama here).
#[tokio::test]
async fn test_real_trend_refresh() {
    if std::env::var("ORIVON_TEST_NET").is_err() {
        return;
    }
    let dir = tempfile::TempDir::new().unwrap();
    let pool = db::open_in_memory().unwrap();
    let mut cfg = trends::get_config(&pool);
    cfg.regions = vec!["MX".into()];
    cfg.use_gemini_research = false;
    trends::set_config(&pool, &cfg, "test").unwrap();
    let rep = trends::refresh(&pool, dir.path()).await;
    println!("REPORT {}", serde_json::to_string_pretty(&rep).unwrap());
    for p in trends::list_proposals(&pool, true, 20).unwrap() {
        println!("  [{:.0}] {} ({}) — {} | {}", p.score, p.title, p.pillar, p.hook, p.why_now);
    }
    assert!(rep.signals_by_source.iter().any(|(_, n)| *n > 0), "{:?}", rep.source_errors);
}
