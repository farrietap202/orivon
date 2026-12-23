use orivon_core::media;

#[test]
fn test_stock_query_and_pexels_file_pick() {
    assert_eq!(
        media::stock_query("Cinematic slow push-in on a glowing jellyfish in the deep ocean, dramatic lighting"),
        "push-in glowing jellyfish deep"
    );
    let video = serde_json::json!({"video_files": [
        {"width": 3840, "height": 2160, "link": "a", "file_type": "video/mp4"},
        {"width": 1080, "height": 1920, "link": "portrait1080", "file_type": "video/mp4"},
        {"width": 720, "height": 1280, "link": "portrait720", "file_type": "video/mp4"},
        {"width": 2160, "height": 4096, "link": "too_big", "file_type": "video/mp4"}
    ]});
    assert_eq!(media::pick_pexels_file(&video, true).as_deref(), Some("portrait1080"));
    assert_eq!(media::pick_pexels_file(&video, false).as_deref(), Some("a"));
}

#[test]
fn test_caption_chunks_and_karaoke_ass() {
    assert_eq!(
        media::caption_chunks("¿Por qué el cielo es azul? Por la luz."),
        vec!["¿Por qué el", "cielo es azul?", "Por la luz."]
    );
    let dir = tempfile::TempDir::new().unwrap();
    let p = dir.path().join("c.ass");
    media::write_karaoke_ass(&p, &[(0.3, 2.3, "Uno dos tres cuatro".into()), (2.6, 4.0, "Mide 300 metros!".into())], 1080, 1920).unwrap();
    let ass = std::fs::read_to_string(&p).unwrap();
    assert!(ass.contains("PlayResY: 1920"));
    let events: Vec<&str> = ass.lines().filter(|l| l.starts_with("Dialogue:")).collect();
    // one event per word: the chunk pops once and the active word is highlighted
    assert_eq!(events.len(), 7);
    assert!(events[0].starts_with("Dialogue: 0,0:00:00.30,"));
    assert!(events[0].contains("\\fscx78") && !events[1].contains("\\fscx78"));
    assert!(events[3].contains(",0:00:02.30,"), "last word of a scene ends with its spoken window: {}", events[3]);
    assert!(events[4].contains("{\\c&H0000E5FF&}MIDE{\\c&H00FFFFFF&} 300 METROS!"), "{}", events[4]);
    // Braces from text never break ASS override blocks.
    media::write_karaoke_ass(&p, &[(0.0, 1.0, "a {b} c".into())], 1920, 1080).unwrap();
    let ass = std::fs::read_to_string(&p).unwrap();
    assert!(ass.contains("(B)") && !ass.contains("{b}"));
}

#[test]
fn test_voices_are_pinned() {
    for v in media::VOICES {
        assert_eq!(v.onnx_sha256.len(), 64, "{}", v.id);
        assert_eq!(v.json_sha256.len(), 64, "{}", v.id);
    }
    assert!(media::voice("es_MX-claude-high").is_some());
    assert!(media::voice("nope").is_none());
}

#[test]
fn test_brand_watermark_is_added_to_captions() {
    let dir = tempfile::TempDir::new().unwrap();
    let p = dir.path().join("c.ass");
    media::write_karaoke_ass(&p, &[(0.0, 2.0, "Hola mundo".into())], 1080, 1920).unwrap();
    media::append_watermark(&p, &orivon_core::brand::name(), 1080, 1920).unwrap();
    let ass = std::fs::read_to_string(&p).unwrap();
    assert!(ass.contains("Style: Brand,"));
    assert!(ass.lines().any(|l| l.starts_with("Dialogue: 1,") && l.ends_with(&orivon_core::brand::name().to_uppercase())), "{ass}");
    // The style must sit inside the styles section, before [Events].
    assert!(ass.find("Style: Brand").unwrap() < ass.find("[Events]").unwrap());
}
