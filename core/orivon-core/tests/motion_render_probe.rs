//! Renders a real motion episode when ORIVON_TEST_FFMPEG points to an ffmpeg binary.
//! Skipped otherwise (CI has no ffmpeg).
use orivon_core::{db, production};

#[test]
fn motion_render_with_real_ffmpeg() {
    let Ok(ff) = std::env::var("ORIVON_TEST_FFMPEG") else { return };
    let dir = std::env::temp_dir().join(format!("orivon_motion_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::copy(&ff, dir.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" })).unwrap();
    let pool = db::open_database(&dir.join("t.db")).unwrap();
    let hw = orivon_core::hardware::detect_hardware(Some(&pool)).unwrap();
    let proj = production::produce_episode(&pool, &hw, &dir, "Por qué el cielo es azul", "Física Invisible", "es").unwrap();
    let v = proj.video_9_16_path.unwrap();
    let size = std::fs::metadata(&v).unwrap().len();
    println!("VIDEO {v} {size} bytes");
    assert!(size > 200_000, "motion render too small: {size}");
}
