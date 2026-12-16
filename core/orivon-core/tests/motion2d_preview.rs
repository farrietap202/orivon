//! Opt-in visual check: ORIVON_DUMP_DIR=<dir> cargo test --test motion2d_preview -- --nocapture
use orivon_core::motion2d::{render_frame, CardScene};

#[test]
fn dump_preview_frames() {
    let Ok(dir) = std::env::var("ORIVON_DUMP_DIR") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let scenes = vec![
        CardScene { layout: "title".into(), headline: "La IA que ya programa sola".into(), highlight: "sola".into(), subtitle: "Claude Code + skills".into(), badge: "IA".into(), ..Default::default() },
        CardScene { layout: "list".into(), headline: "Top 4 plugins".into(), items: vec!["Playwright".into(), "Context7".into(), "Supabase".into(), "Figma".into()], ..Default::default() },
        CardScene { layout: "compare".into(), left: "Modelo actual: lento".into(), right: "Otro modelo: 3x más rápido".into(), headline: "Cambia de modelo".into(), highlight: "modelo".into(), ..Default::default() },
        CardScene { layout: "counter".into(), number: 1000.0, unit: "líneas de código".into(), headline: "Donde bastaban 100".into(), highlight: "100".into(), ..Default::default() },
        CardScene { layout: "flow".into(), left: "Robert C. Martin (Uncle Bob)".into(), right: "ub-mode: disciplina para tu IA".into(), badge: "UB".into(), highlight: "disciplina".into(), ..Default::default() },
        CardScene { layout: "stamp".into(), headline: "Tirar código a lo loco".into(), subtitle: "500 líneas sin tests".into(), verdict: "bad".into(), ..Default::default() },
        CardScene { layout: "character".into(), say: "¿Qué quieres construir hoy?".into(), mood: "surprised".into(), ..Default::default() },
        CardScene { layout: "stat".into(), number: 3.0, unit: "% de batería".into(), headline: "Y aún así dice que está bien".into(), mood: "worried".into(), ..Default::default() },
    ];
    for (i, s) in scenes.into_iter().enumerate() {
        let s = s.normalized("x");
        render_frame(&s, 3.5, 4.0, 11 + i as u64).unwrap().save_png(format!("{dir}/scene_{i}.png")).unwrap();
    }
}
