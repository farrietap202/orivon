//! Renders a real episode when ORIVON_TEST_FFMPEG points to an ffmpeg binary.
//! Skipped otherwise (CI has no ffmpeg). Keeps the output when ORIVON_TEST_KEEP is set.
use orivon_core::{db, production};

#[test]
fn motion_render_with_real_ffmpeg() {
    let Ok(ff) = std::env::var("ORIVON_TEST_FFMPEG") else { return };
    let dir = std::env::temp_dir().join(format!("orivon_motion_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("music")).unwrap();
    let exe = dir.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    std::fs::copy(&ff, &exe).unwrap();
    // A synthetic "music" track so the ducking path runs.
    let ok = std::process::Command::new(&exe)
        .args(["-y", "-f", "lavfi", "-i", "sine=frequency=220:duration=6", "-f", "lavfi", "-i", "sine=frequency=330:duration=6",
               "-filter_complex", "amix=inputs=2", dir.join("music").join("bed.wav").to_str().unwrap()])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().unwrap().success();
    assert!(ok);
    let pool = db::open_database(&dir.join("t.db")).unwrap();
    let hw = orivon_core::hardware::detect_hardware(Some(&pool)).unwrap();
    let proj = production::produce_episode(&pool, &hw, &dir, "Por qué el cielo es azul", "Física Invisible", "es").unwrap();
    let v = proj.video_9_16_path.clone().unwrap();
    let size = std::fs::metadata(&v).unwrap().len();
    let report = proj.timeline.get("audio_mix_report").cloned().unwrap_or_default();
    println!("VIDEO {v} {size} bytes");
    println!("AUDIO {report}");
    println!("THUMB {}", proj.thumbnail_path.clone().unwrap());
    println!("DURATIONS {:?}", proj.storyboard.iter().map(|s| (s.duration_sec * 100.0).round() / 100.0).collect::<Vec<_>>());
    assert!(size > 200_000, "render too small: {size}");
    let render_dir = std::path::Path::new(&v).parent().unwrap().to_path_buf();
    assert!(render_dir.join("captions_9x16.ass").exists());
    if std::env::var("ORIVON_TEST_KEEP").is_err() {
        drop(pool);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
