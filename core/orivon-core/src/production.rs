use crate::audio;
use crate::db::DbPool;
use crate::hardware::{HardwareProfile, HardwareSnapshot};
use crate::runtime_tools;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SceneSpec {
    pub index: usize,
    pub engine: String,
    pub duration_sec: f64,
    pub narration: String,
    pub visual_prompt: String,
    pub camera_motion: String,
    pub bg_rgb: [u8; 3],
    /// Generated video clip (Kling) used instead of the animated still for this scene.
    #[serde(default)]
    pub clip_path: Option<String>,
    /// Real still (local AI or free photo) used instead of the procedural keyframe.
    #[serde(default)]
    pub image_path: Option<String>,
    /// Skill block this sentence belongs to ("GANCHO", "ÍTEM 2"…); empty without a skill.
    #[serde(default)]
    pub block: String,
    #[serde(default)]
    pub block_index: usize,
    /// hook | item_intro | problem | solution | benefit | giro | cta | remate | other
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub item_no: usize,
    #[serde(default)]
    pub items_total: usize,
    /// What the skill script asks to show (VISUAL) and to write (TEXTO EN PANTALLA).
    #[serde(default)]
    pub visual_note: String,
    #[serde(default)]
    pub on_screen: String,
    /// What was drawn on the scene and with which pictures, so it can be drawn again with other text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductionProject {
    pub id: String,
    pub title: String,
    pub niche: String,
    pub pillar: String,
    pub language: String,
    pub script: serde_json::Value,
    pub storyboard: Vec<SceneSpec>,
    pub timeline: serde_json::Value,
    pub video_16_9_path: Option<String>,
    pub video_9_16_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub subtitle_path: Option<String>,
    pub audio_path: Option<String>,
    pub viral_prediction_score: f64,
    pub status: String,
    pub regen_count: i32,
    pub created_at: String,
    pub updated_at: String,
}

pub fn seed_vektorlab_brand_memory(db: &DbPool) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    let chars = [
        (
            "char_vektor",
            "character",
            "Vektor",
            serde_json::json!({
                "appearance": "Geometric cobalt-cyan holographic navigator drone with 3 orbital rings",
                "proportions": "1:1 spherical core, crisp vector edges",
                "palette": ["#090D16", "#22D3EE", "#F8FAFC"],
                "personality": "Curious, precise, calm scientific guide",
                "voice": "kokoro:am_adam (EN) / kokoro:em_alex (ES)",
                "role": "Lead visual explainer"
            }),
        ),
        (
            "char_nova",
            "character",
            "Nova",
            serde_json::json!({
                "appearance": "Violet prism geometric assistant projecting live telemetry waveforms",
                "proportions": "Octahedral crystalline frame",
                "palette": ["#A855F7", "#22D3EE", "#0F172A"],
                "personality": "Playful skeptic asking counterintuitive audience questions",
                "voice": "kokoro:af_heart (EN) / kokoro:ef_dora (ES)",
                "role": "Co-host & hook catalyst"
            }),
        ),
    ];
    for (id, etype, name, spec) in chars {
        conn.execute(
            "INSERT OR IGNORE INTO brand_memory (id, entity_type, name, spec_json, updated_at)
             VALUES (?1,?2,?3,?4,?5)",
            params![id, etype, name, serde_json::to_string(&spec)?, &now],
        )?;
    }
    Ok(())
}

pub fn select_production_engine(hw: &HardwareSnapshot) -> &'static str {
    match hw.profile {
        HardwareProfile::Light => "EngineB_Programmatic_Motion",
        HardwareProfile::Balanced => "EngineD_Hybrid_Composition",
        HardwareProfile::Advanced | HardwareProfile::Workstation => "EngineA_Neural_Plus_Hybrid",
    }
}

pub fn estimate_viral_potential(hook_len_words: usize, scene_count: usize, duration_sec: f64) -> f64 {
    let mut score = 62.0;
    if (6..=18).contains(&hook_len_words) {
        score += 12.0;
    }
    if scene_count >= 4 {
        score += 10.0;
    }
    if (25.0..=90.0).contains(&duration_sec) {
        score += 9.0;
    }
    (score as f64).min(95.0)
}

fn title_seed(text: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Renders distinct vector/wave keyframe PNG graphics uniquely styled per project seed & scene.
pub fn write_scene_keyframe_png_seeded(
    path: &Path,
    width: u32,
    height: u32,
    top_rgb: [u8; 3],
    bot_rgb: [u8; 3],
    scene_idx: usize,
    total_scenes: usize,
    seed: u64,
) -> Result<()> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = (c >> 1) ^ (if c & 1 != 0 { 0xedb8_8320 } else { 0 });
            }
        }
        !c
    }
    fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(data);
        let mut crc_in = Vec::with_capacity(4 + data.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
        out
    }

    let row_bytes = (width * 4 + 1) as usize;
    let mut raw = vec![0u8; row_bytes * height as usize];
    let cx = width as f32 * (0.44 + ((seed % 13) as f32) * 0.01);
    let cy = height as f32 * 0.42;
    let min_dim = width.min(height) as f32;
    let outer_r = min_dim * (0.22 + (scene_idx as f32 * 0.018));
    let inner_r = outer_r - min_dim * 0.016;
    let phase = scene_idx as f32 * 1.35 + ((seed % 31) as f32) * 0.2;
    let pattern = (seed as usize + scene_idx) % 4;
    let accents: [[u8; 3]; 4] = [
        [34, 211, 238],  // cyan
        [245, 158, 11],  // amber
        [16, 185, 129],  // emerald
        [236, 72, 153],  // magenta
    ];
    let acc1 = accents[(seed as usize) % 4];
    let acc2 = accents[(seed as usize + 2) % 4];

    for y in 0..height {
        let t = y as f32 / height.max(1) as f32;
        let base_r = (top_rgb[0] as f32 * (1.0 - t) + bot_rgb[0] as f32 * t) as u8;
        let base_g = (top_rgb[1] as f32 * (1.0 - t) + bot_rgb[1] as f32 * t) as u8;
        let base_b = (top_rgb[2] as f32 * (1.0 - t) + bot_rgb[2] as f32 * t) as u8;

        let row = &mut raw[y as usize * row_bytes..(y as usize + 1) * row_bytes];
        row[0] = 0;

        for x in 0..width as usize {
            let p = 1 + x * 4;
            let xf = x as f32;
            let yf = y as f32;
            let dx = xf - cx;
            let dy = yf - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle = dy.atan2(dx);

            let mut r = base_r;
            let mut g = base_g;
            let mut b = base_b;

            if x % 56 == 0 || y % 56 == 0 {
                r = r.saturating_add(9);
                g = g.saturating_add(14);
                b = b.saturating_add(22);
            }

            // Distinct visual centerpiece per episode/scene pattern
            match pattern {
                0 => {
                    if dist <= outer_r && dist >= inner_r {
                        r = acc1[0]; g = acc1[1]; b = acc1[2];
                    } else if dist <= min_dim * 0.13 && dist >= min_dim * 0.118 {
                        r = acc2[0]; g = acc2[1]; b = acc2[2];
                    }
                }
                1 => {
                    // Geometric prism diamond
                    let manh = dx.abs() + dy.abs();
                    if (manh - outer_r).abs() < 4.0 {
                        r = acc1[0]; g = acc1[1]; b = acc1[2];
                    } else if (manh - outer_r * 0.55).abs() < 3.0 {
                        r = acc2[0]; g = acc2[1]; b = acc2[2];
                    }
                }
                2 => {
                    // Vortex spiral arms
                    let spiral = ((dist * 0.085 - angle * 2.0 + phase).sin()).abs();
                    if dist < outer_r * 1.15 && dist > 12.0 && spiral > 0.94 {
                        r = acc1[0]; g = acc1[1]; b = acc1[2];
                    }
                }
                _ => {
                    // Concentric quantum interference rings
                    let ring = (dist * 0.14 - phase).sin();
                    if dist < outer_r * 1.2 && ring > 0.88 {
                        r = acc2[0]; g = acc2[1]; b = acc2[2];
                    }
                }
            }

            // Live physics sine wave across lower-middle third
            let freq = 0.015 + ((seed % 5) as f32) * 0.003;
            let wave_y = height as f32 * 0.72 + (xf * freq + phase).sin() * (min_dim * 0.05);
            if (yf - wave_y).abs() < 2.2 {
                r = acc1[0]; g = acc1[1]; b = acc1[2];
            }

            // Bottom progress indicator bar
            let prog_w = (width as f32 * (scene_idx as f32 / total_scenes.max(1) as f32)) as usize;
            if y >= height - 10 && y <= height - 4 && x <= prog_w {
                r = acc1[0]; g = acc1[1]; b = acc1[2];
            }

            row[p] = r;
            row[p + 1] = g;
            row[p + 2] = b;
            row[p + 3] = 255;
        }
    }

    let mut zlib_stream = vec![0x78u8, 0x01];
    for (idx, ch) in raw.chunks(65535).enumerate() {
        let is_last = if (idx + 1) * 65535 >= raw.len() { 1u8 } else { 0u8 };
        zlib_stream.push(is_last);
        let len = ch.len() as u16;
        zlib_stream.extend_from_slice(&len.to_le_bytes());
        zlib_stream.extend_from_slice(&(!len).to_le_bytes());
        zlib_stream.extend_from_slice(ch);
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in &raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    zlib_stream.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend_from_slice(&chunk(b"IHDR", &ihdr));
    png.extend_from_slice(&chunk(b"IDAT", &zlib_stream));
    png.extend_from_slice(&chunk(b"IEND", &[]));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, png)?;
    Ok(())
}

pub fn write_scene_keyframe_png(
    path: &Path,
    width: u32,
    height: u32,
    top_rgb: [u8; 3],
    bot_rgb: [u8; 3],
    scene_idx: usize,
    total_scenes: usize,
) -> Result<()> {
    write_scene_keyframe_png_seeded(path, width, height, top_rgb, bot_rgb, scene_idx, total_scenes, 42)
}

pub fn write_real_png(path: &Path, width: u32, height: u32, top_rgb: [u8; 3], bot_rgb: [u8; 3]) -> Result<()> {
    write_scene_keyframe_png(path, width, height, top_rgb, bot_rgb, 1, 1)
}

fn pick_gpu_h264_encoder(hw_encoders: &[String]) -> Option<(&'static str, &'static [&'static str])> {
    if hw_encoders.iter().any(|e| e == "NVENC_H264") {
        Some(("h264_nvenc", &["-preset", "p4", "-b:v", "4M"]))
    } else if hw_encoders.iter().any(|e| e == "AMF_H264") {
        Some(("h264_amf", &["-quality", "balanced", "-b:v", "4M"]))
    } else if hw_encoders.iter().any(|e| e == "QSV_H264") {
        Some(("h264_qsv", &["-preset", "veryfast", "-b:v", "4M"]))
    } else if hw_encoders.iter().any(|e| e == "VideoToolbox") {
        Some(("h264_videotoolbox", &["-b:v", "4M"]))
    } else {
        None
    }
}

fn assemble_mp4_with_ffmpeg(
    ffmpeg_bin: &Path,
    frame_paths: &[PathBuf],
    durations: &[f64],
    audio_wav: &Path,
    srt_path: &Path,
    out_mp4: &Path,
    width: u32,
    height: u32,
    hw_encoders: &[String],
) -> Result<bool> {
    let concat_txt = out_mp4.with_extension("concat.txt");
    let mut list_body = String::new();
    for (i, fp) in frame_paths.iter().enumerate() {
        let d = durations.get(i).copied().unwrap_or(4.0).max(1.0);
        let escaped = fp.to_string_lossy().replace('\\', "/").replace('\'', "\\'");
        list_body.push_str(&format!("file '{escaped}'\nduration {d:.2}\n"));
    }
    if let Some(last) = frame_paths.last() {
        let escaped = last.to_string_lossy().replace('\\', "/").replace('\'', "\\'");
        list_body.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&concat_txt, list_body)?;

    let base_vf = format!("scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=yuv420p");
    // Burn crisp readable subtitles when SRT exists (escape drive colon for FFmpeg subtitles filter)
    let srt_escaped = srt_path
        .to_string_lossy()
        .replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'");
    let vf_with_subs = format!(
        "{base_vf},subtitles='{srt_escaped}':force_style='FontSize=18,PrimaryColour=&H00FFFFFF,OutlineColour=&H00090D16,BorderStyle=1,Outline=2,Alignment=2,MarginV=30'"
    );

    let run_encode = |vcodec: &str, vopts: &[&str], vf_str: &str| -> bool {
        let mut cmd = crate::hardware::quiet_cmd(ffmpeg_bin);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .args(["-y", "-f", "concat", "-safe", "0"])
            .arg("-i")
            .arg(&concat_txt)
            .arg("-i")
            .arg(audio_wav)
            .args(["-vf", vf_str, "-af", LOUDNORM, "-c:v", vcodec])
            .args(vopts)
            .args(["-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart"])
            .arg(out_mp4);
        cmd.status().map(|s| s.success()).unwrap_or(false) && out_mp4.exists()
    };

    let mut ok = false;
    if let Some((gpu_codec, gpu_opts)) = pick_gpu_h264_encoder(hw_encoders) {
        if srt_path.exists() {
            ok = run_encode(gpu_codec, gpu_opts, &vf_with_subs);
        }
        if !ok {
            ok = run_encode(gpu_codec, gpu_opts, &base_vf);
        }
    }
    if !ok && srt_path.exists() {
        ok = run_encode("libx264", &["-preset", "veryfast"], &vf_with_subs);
    }
    if !ok {
        ok = run_encode("libx264", &["-preset", "veryfast"], &base_vf);
    }

    let _ = std::fs::remove_file(&concat_txt);
    Ok(ok)
}

const MOTION_FPS: u32 = 30;

/// FFmpeg zoompan expressions (zoom, x, y) for a scene's camera move over `frames` frames.
/// The source is pre-scaled 2x so the virtual camera has room to move without visible blur.
pub fn camera_motion_exprs(motion: &str, frames: u32) -> (String, String, String) {
    let d = frames.max(1);
    let center_x = "iw/2-(iw/zoom/2)".to_string();
    let center_y = "ih/2-(ih/zoom/2)".to_string();
    match motion {
        "pull_out_reveal" => (format!("1.14-0.14*on/{d}"), center_x, center_y),
        "pan_right_parallax" => ("1.12".into(), format!("(iw-iw/zoom)*on/{d}"), center_y),
        "pan_left" => ("1.12".into(), format!("(iw-iw/zoom)*(1-on/{d})"), center_y),
        "orbit_3d" => (
            format!("1.08+0.04*sin(PI*on/{d})"),
            format!("iw/2-(iw/zoom/2)+iw*0.03*sin(2*PI*on/{d})"),
            format!("ih/2-(ih/zoom/2)+ih*0.02*cos(2*PI*on/{d})"),
        ),
        "tilt_up" => ("1.12".into(), center_x, format!("(ih-ih/zoom)*(1-on/{d})")),
        // slow_push_in and anything unknown
        _ => (format!("1+0.14*on/{d}"), center_x, center_y),
    }
}

fn run_ffmpeg_quiet(ffmpeg_bin: &Path, args: &[String]) -> bool {
    let mut cmd = crate::hardware::quiet_cmd(ffmpeg_bin);
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).args(args);
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn encoder_args(hw_encoders: &[String], gpu: bool) -> Vec<String> {
    if gpu {
        if let Some((codec, opts)) = pick_gpu_h264_encoder(hw_encoders) {
            let mut v = vec!["-c:v".to_string(), codec.to_string()];
            v.extend(opts.iter().map(|s| s.replace("4M", "8M")));
            return v;
        }
    }
    ["-c:v", "libx264", "-preset", "veryfast", "-crf", "19"].iter().map(|s| s.to_string()).collect()
}

/// Renders one silent scene segment of exactly `dur` seconds at `width`x`height`, 30 fps:
/// a generated clip (letterboxed over a blurred copy of itself, last frame held if short),
/// or the keyframe with a virtual camera move.
fn render_segment(
    ffmpeg_bin: &Path,
    frame: &Path,
    scene: &SceneSpec,
    dur: f64,
    out: &Path,
    width: u32,
    height: u32,
    hw_encoders: &[String],
) -> bool {
    let frames = (dur * MOTION_FPS as f64).round().max(1.0) as u32;
    let clip = scene.clip_path.as_ref().map(PathBuf::from).filter(|p| p.exists());
    let (input_args, vf): (Vec<String>, String) = match clip {
        Some(clip) => (
            vec!["-i".into(), clip.to_string_lossy().to_string()],
            format!(
                "[0:v]split[a][b];\
                 [a]scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},boxblur=24:2[bg];\
                 [b]scale={width}:{height}:force_original_aspect_ratio=decrease[fg];\
                 [bg][fg]overlay=(W-w)/2:(H-h)/2,fps={MOTION_FPS},tpad=stop_mode=clone:stop_duration={dur:.2},format=yuv420p"
            ),
        ),
        None => {
            let (z, x, y) = camera_motion_exprs(&scene.camera_motion, frames);
            (
                vec!["-loop".into(), "1".into(), "-i".into(), frame.to_string_lossy().to_string()],
                format!(
                    "scale={sw}:{sh}:flags=lanczos,zoompan=z='{z}':x='{x}':y='{y}':d={frames}:s={width}x{height}:fps={MOTION_FPS},format=yuv420p",
                    sw = width * 2,
                    sh = height * 2
                ),
            )
        }
    };
    let try_encode = |gpu: bool| -> bool {
        let mut args: Vec<String> = vec!["-y".into()];
        args.extend(input_args.iter().cloned());
        args.extend(["-filter_complex".into(), vf.clone(), "-t".into(), format!("{dur:.3}"), "-an".into()]);
        args.extend(encoder_args(hw_encoders, gpu));
        args.extend(["-r".into(), MOTION_FPS.to_string(), "-pix_fmt".into(), "yuv420p".into()]);
        args.push(out.to_string_lossy().to_string());
        run_ffmpeg_quiet(ffmpeg_bin, &args) && out.exists()
    };
    try_encode(true) || try_encode(false)
}

/// Extras for the motion assembly (Phase 5).
pub struct MotionOptions<'a> {
    /// Karaoke ASS captions; when None the scene-level SRT is burned with a fixed style.
    pub captions_ass: Option<&'a Path>,
    /// Background music track and its volume (0–1), ducked under the voice.
    pub music: Option<(&'a Path, f64)>,
    /// (thumbnail ASS, output PNG): a frame of the joined video with the hook text.
    pub thumbnail: Option<(&'a Path, &'a Path)>,
}

/// 1080p assembly with motion: one segment per scene, concatenated, then voice (+ ducked music)
/// and burned captions in a final pass. Returns false on any failure so the caller can fall back.
#[allow(clippy::too_many_arguments)]
fn assemble_motion_mp4(
    ffmpeg_bin: &Path,
    seg_dir: &Path,
    tag: &str,
    frames: &[PathBuf],
    scenes: &[SceneSpec],
    audio_wav: &Path,
    srt_path: &Path,
    out_mp4: &Path,
    width: u32,
    height: u32,
    hw_encoders: &[String],
    opts: &MotionOptions,
) -> bool {
    if std::fs::create_dir_all(seg_dir).is_err() || frames.len() != scenes.len() || scenes.is_empty() {
        return false;
    }
    let mut list_body = String::new();
    for (i, (frame, scene)) in frames.iter().zip(scenes).enumerate() {
        let seg = seg_dir.join(format!("{tag}_{:02}.mp4", i + 1));
        if !render_segment(ffmpeg_bin, frame, scene, scene.duration_sec.max(0.2), &seg, width, height, hw_encoders) {
            return false;
        }
        let escaped = seg.to_string_lossy().replace('\\', "/").replace('\'', "\\'");
        list_body.push_str(&format!("file '{escaped}'\n"));
    }
    let list = seg_dir.join(format!("{tag}_segments.txt"));
    let joined = seg_dir.join(format!("{tag}_joined.mp4"));
    if std::fs::write(&list, list_body).is_err() {
        return false;
    }
    let concat_ok = run_ffmpeg_quiet(
        ffmpeg_bin,
        &[
            "-y".into(), "-f".into(), "concat".into(), "-safe".into(), "0".into(),
            "-i".into(), list.to_string_lossy().to_string(),
            "-c".into(), "copy".into(), joined.to_string_lossy().to_string(),
        ],
    );
    if !concat_ok {
        return false;
    }

    // Thumbnail: a clean frame (before captions) with the hook in large type.
    if let Some((ass, png)) = opts.thumbnail {
        let at = scenes.first().map(|s| (s.duration_sec * 0.6).min(1.5)).unwrap_or(0.8);
        let _ = run_ffmpeg_quiet(
            ffmpeg_bin,
            &[
                "-y".into(), "-ss".into(), format!("{at:.2}"), "-i".into(), joined.to_string_lossy().to_string(),
                "-frames:v".into(), "1".into(),
                "-vf".into(), format!("scale=1280:720:force_original_aspect_ratio=increase,crop=1280:720,eq=contrast=1.08:saturation=1.15,subtitles='{}':fontsdir='{}'", crate::media::ffmpeg_filter_path(ass), crate::media::ffmpeg_filter_path(&ass.with_file_name("fonts"))),
                png.to_string_lossy().to_string(),
            ],
        );
    }

    let subs = match opts.captions_ass {
        Some(ass) => {
            // Poppins (bundled) is copied next to the captions so libass can use it.
            let fonts = ass.parent().map(|p| p.join("fonts")).filter(|p| p.exists());
            match fonts {
                Some(fd) => format!("subtitles='{}':fontsdir='{}'", crate::media::ffmpeg_filter_path(ass), crate::media::ffmpeg_filter_path(&fd)),
                None => format!("subtitles='{}'", crate::media::ffmpeg_filter_path(ass)),
            }
        }
        None => {
            let font_size = if height > width { 11 } else { 18 };
            let margin_v = if height > width { 70 } else { 30 };
            format!(
                "subtitles='{}':force_style='FontName=Arial,FontSize={font_size},Bold=1,PrimaryColour=&H00FFFFFF,OutlineColour=&H00090D16,BorderStyle=1,Outline=2,Shadow=0,Alignment=2,MarginV={margin_v}'",
                crate::media::ffmpeg_filter_path(srt_path)
            )
        }
    };
    let final_pass = |vf: Option<&str>, gpu: bool, with_music: bool| -> bool {
        let mut args: Vec<String> = vec![
            "-y".into(), "-i".into(), joined.to_string_lossy().to_string(),
            "-i".into(), audio_wav.to_string_lossy().to_string(),
        ];
        let music = opts.music.filter(|_| with_music);
        if let Some((track, _)) = music {
            args.extend(["-stream_loop".into(), "-1".into(), "-i".into(), track.to_string_lossy().to_string()]);
        }
        let video_chain = vf.map(|v| format!("[0:v]{v}[v]")).unwrap_or_else(|| "[0:v]null[v]".into());
        let audio_chain = match music {
            // Music sits under the voice and ducks further while someone speaks.
            Some((_, vol)) => format!(
                "[1:a]{VOICE_CHAIN},aresample=48000,asplit[v1][v2];[2:a]aresample=48000,volume={vol:.2}[m];\
                 [m][v2]sidechaincompress=threshold=0.02:ratio=9:attack=15:release=350[md];\
                 [v1][md]amix=inputs=2:duration=first:normalize=0,afade=t=out:st={fade:.2}:d=1.2,{LOUDNORM}[a]",
                fade = (scenes.iter().map(|s| s.duration_sec).sum::<f64>() - 1.2).max(0.0)
            ),
            None => format!("[1:a]{VOICE_CHAIN},{LOUDNORM}[a]"),
        };
        args.extend(["-filter_complex".into(), format!("{video_chain};{audio_chain}"), "-map".into(), "[v]".into(), "-map".into(), "[a]".into()]);
        args.extend(encoder_args(hw_encoders, gpu));
        args.extend(
            ["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart"]
                .iter()
                .map(|s| s.to_string()),
        );
        args.push(out_mp4.to_string_lossy().to_string());
        run_ffmpeg_quiet(ffmpeg_bin, &args) && out_mp4.exists()
    };
    let with_subs = opts.captions_ass.map(|p| p.exists()).unwrap_or(false) || srt_path.exists();
    let has_music = opts.music.is_some();
    // Best effort, degrading one feature at a time: GPU -> CPU, music -> none, captions -> none.
    let ok = (with_subs && (final_pass(Some(&subs), true, has_music) || final_pass(Some(&subs), false, has_music)))
        || (has_music && with_subs && final_pass(Some(&subs), false, false))
        || final_pass(None, true, has_music)
        || final_pass(None, false, false);
    if ok {
        correct_loudness(ffmpeg_bin, out_mp4);
    }
    ok
}

/// Second loudness pass: single-pass loudnorm lands 1–2 dB low on short clips, so measure the
/// result and fix the gain (audio only, the video stream is copied).
fn correct_loudness(ffmpeg_bin: &Path, mp4: &Path) {
    let Some(lufs) = crate::auditors::integrated_lufs(ffmpeg_bin, mp4) else { return };
    let gain = -14.0 - lufs;
    if gain.abs() < 0.6 || !(-12.0..=12.0).contains(&gain) {
        return;
    }
    let tmp = mp4.with_extension("loud.mp4");
    let args: Vec<String> = [
        "-y", "-i", &mp4.to_string_lossy(), "-c:v", "copy",
        "-af", &format!("volume={gain:.2}dB,alimiter=limit=0.89:level=false"),
        "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", &tmp.to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if run_ffmpeg_quiet(ffmpeg_bin, &args) && tmp.exists() {
        let _ = std::fs::rename(&tmp, mp4);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Writes a spec-compliant playable Baseline H.264 MP4 fallback (pure Rust ISO BMFF + I_PCM).
pub fn write_playable_mp4(path: &Path, width: u32, height: u32, fps: u32, seconds: u32, accent: [u8; 3]) -> Result<String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let w = ((width.max(64) + 15) / 16) * 16;
    let h = ((height.max(64) + 15) / 16) * 16;
    let mb_w = w / 16;
    let mb_h = h / 16;

    struct Bits { buf: Vec<u8>, cur: u8, len: u8 }
    impl Bits {
        fn new() -> Self { Self { buf: Vec::new(), cur: 0, len: 0 } }
        fn put_bit(&mut self, b: u8) {
            self.cur = (self.cur << 1) | (b & 1);
            self.len += 1;
            if self.len == 8 { self.buf.push(self.cur); self.cur = 0; self.len = 0; }
        }
        fn put_bits(&mut self, val: u32, n: u8) {
            for i in (0..n).rev() { self.put_bit(((val >> i) & 1) as u8); }
        }
        fn put_ue(&mut self, v: u32) {
            let code = v + 1;
            let bits = 32 - code.leading_zeros() as u8;
            for _ in 0..(bits - 1) { self.put_bit(0); }
            self.put_bits(code, bits);
        }
        fn put_se(&mut self, v: i32) {
            let mapped = if v <= 0 { (-2 * v) as u32 } else { (2 * v - 1) as u32 };
            self.put_ue(mapped);
        }
        fn byte_align_zero(&mut self) { while self.len != 0 { self.put_bit(0); } }
        fn rbsp_trailing(&mut self) { self.put_bit(1); while self.len != 0 { self.put_bit(0); } }
    }

    let mut sps_b = Bits::new();
    sps_b.put_bits(0x67, 8);
    sps_b.put_bits(66, 8);
    sps_b.put_bits(0xC0, 8);
    sps_b.put_bits(31, 8);
    sps_b.put_ue(0); sps_b.put_ue(0); sps_b.put_ue(0); sps_b.put_ue(0); sps_b.put_ue(1);
    sps_b.put_bit(0);
    sps_b.put_ue(mb_w - 1);
    sps_b.put_ue(mb_h - 1);
    sps_b.put_bit(1); sps_b.put_bit(0); sps_b.put_bit(0); sps_b.put_bit(0);
    sps_b.rbsp_trailing();
    let sps = sps_b.buf;

    let mut pps_b = Bits::new();
    pps_b.put_bits(0x68, 8);
    pps_b.put_ue(0); pps_b.put_ue(0);
    pps_b.put_bit(0); pps_b.put_bit(0);
    pps_b.put_ue(0); pps_b.put_ue(0); pps_b.put_ue(0);
    pps_b.put_bit(0); pps_b.put_bits(0, 2);
    pps_b.put_se(0); pps_b.put_se(0); pps_b.put_se(0);
    pps_b.put_bit(0); pps_b.put_bit(0); pps_b.put_bit(0);
    pps_b.rbsp_trailing();
    let pps = pps_b.buf;

    let make_idr_nal = |frame_idx: u32| -> Vec<u8> {
        let y_val = ((accent[0] as u16 * 30 + accent[1] as u16 * 59 + accent[2] as u16 * 11) / 100).clamp(16, 235) as u8;
        let mut sl = Bits::new();
        sl.put_bits(0x65, 8);
        sl.put_ue(0); sl.put_ue(7); sl.put_ue(0);
        sl.put_bits(0, 4);
        sl.put_ue(frame_idx);
        sl.put_bits(0, 4);
        sl.put_bit(0); sl.put_bit(0);
        sl.put_se(0);
        for mb in 0..(mb_w * mb_h) {
            sl.put_ue(25);
            sl.byte_align_zero();
            let pulse = ((mb + frame_idx) % 7 == 0) as u8 * 28;
            let luma = y_val.saturating_add(pulse).min(235);
            sl.buf.extend(std::iter::repeat(luma).take(256));
            sl.buf.extend(std::iter::repeat(148u8).take(64));
            sl.buf.extend(std::iter::repeat(112u8).take(64));
        }
        sl.rbsp_trailing();
        sl.buf
    };

    let frame_count = (fps * seconds).max(1).min(30);
    let mut sample_sizes = Vec::with_capacity(frame_count as usize);
    let mut mdat_payload = Vec::new();
    for f in 0..frame_count {
        let nal = make_idr_nal(f);
        sample_sizes.push((4 + nal.len()) as u32);
        mdat_payload.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        mdat_payload.extend_from_slice(&nal);
    }

    fn box_wrap(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + payload.len());
        v.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        v.extend_from_slice(kind);
        v.extend_from_slice(payload);
        v
    }
    fn full_box(kind: &[u8; 4], version: u8, flags: u32, payload: &[u8]) -> Vec<u8> {
        let mut p = Vec::with_capacity(4 + payload.len());
        p.push(version);
        p.push(((flags >> 16) & 0xff) as u8);
        p.push(((flags >> 8) & 0xff) as u8);
        p.push((flags & 0xff) as u8);
        p.extend_from_slice(payload);
        box_wrap(kind, &p)
    }

    let mut ftyp_p = Vec::new();
    ftyp_p.extend_from_slice(b"isom");
    ftyp_p.extend_from_slice(&512u32.to_be_bytes());
    ftyp_p.extend_from_slice(b"isomiso2avc1mp41");
    let ftyp = box_wrap(b"ftyp", &ftyp_p);

    let timescale = 1000u32;
    let frame_dur = (timescale / fps.max(1)).max(1);
    let total_dur = frame_dur * frame_count;

    let mut mvhd_p = Vec::new();
    mvhd_p.extend_from_slice(&[0u8; 8]);
    mvhd_p.extend_from_slice(&timescale.to_be_bytes());
    mvhd_p.extend_from_slice(&total_dur.to_be_bytes());
    mvhd_p.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    mvhd_p.extend_from_slice(&0x0100u16.to_be_bytes());
    mvhd_p.extend_from_slice(&[0u8; 10]);
    for val in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] { mvhd_p.extend_from_slice(&val.to_be_bytes()); }
    mvhd_p.extend_from_slice(&[0u8; 24]);
    mvhd_p.extend_from_slice(&2u32.to_be_bytes());
    let mvhd = full_box(b"mvhd", 0, 0, &mvhd_p);

    let mut tkhd_p = Vec::new();
    tkhd_p.extend_from_slice(&[0u8; 8]);
    tkhd_p.extend_from_slice(&1u32.to_be_bytes());
    tkhd_p.extend_from_slice(&0u32.to_be_bytes());
    tkhd_p.extend_from_slice(&total_dur.to_be_bytes());
    tkhd_p.extend_from_slice(&[0u8; 16]);
    for val in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] { tkhd_p.extend_from_slice(&val.to_be_bytes()); }
    tkhd_p.extend_from_slice(&(w << 16).to_be_bytes());
    tkhd_p.extend_from_slice(&(h << 16).to_be_bytes());
    let tkhd = full_box(b"tkhd", 0, 3, &tkhd_p);

    let mut mdhd_p = Vec::new();
    mdhd_p.extend_from_slice(&[0u8; 8]);
    mdhd_p.extend_from_slice(&timescale.to_be_bytes());
    mdhd_p.extend_from_slice(&total_dur.to_be_bytes());
    mdhd_p.extend_from_slice(&0x55C4u16.to_be_bytes());
    mdhd_p.extend_from_slice(&0u16.to_be_bytes());
    let mdhd = full_box(b"mdhd", 0, 0, &mdhd_p);

    let mut hdlr_p = Vec::new();
    hdlr_p.extend_from_slice(&0u32.to_be_bytes());
    hdlr_p.extend_from_slice(b"vide");
    hdlr_p.extend_from_slice(&[0u8; 12]);
    hdlr_p.extend_from_slice(b"Orivon VideoHandler\0");
    let hdlr = full_box(b"hdlr", 0, 0, &hdlr_p);

    let vmhd = full_box(b"vmhd", 0, 1, &[0u8; 8]);
    let url_box = full_box(b"url ", 0, 1, &[]);
    let mut dref_p = Vec::new();
    dref_p.extend_from_slice(&1u32.to_be_bytes());
    dref_p.extend_from_slice(&url_box);
    let dref = full_box(b"dref", 0, 0, &dref_p);
    let dinf = box_wrap(b"dinf", &dref);

    let mut avcc_p = Vec::new();
    avcc_p.extend_from_slice(&[1, sps[1], sps[2], sps[3], 0xFF, 0xE1]);
    avcc_p.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    avcc_p.extend_from_slice(&sps);
    avcc_p.push(1);
    avcc_p.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    avcc_p.extend_from_slice(&pps);
    let avcc = box_wrap(b"avcC", &avcc_p);

    let mut avc1_p = Vec::new();
    avc1_p.extend_from_slice(&[0u8; 6]);
    avc1_p.extend_from_slice(&1u16.to_be_bytes());
    avc1_p.extend_from_slice(&[0u8; 16]);
    avc1_p.extend_from_slice(&(w as u16).to_be_bytes());
    avc1_p.extend_from_slice(&(h as u16).to_be_bytes());
    avc1_p.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1_p.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1_p.extend_from_slice(&0u32.to_be_bytes());
    avc1_p.extend_from_slice(&1u16.to_be_bytes());
    avc1_p.extend_from_slice(&[0u8; 32]);
    avc1_p.extend_from_slice(&0x0018u16.to_be_bytes());
    avc1_p.extend_from_slice(&(-1i16).to_be_bytes());
    avc1_p.extend_from_slice(&avcc);
    let avc1 = box_wrap(b"avc1", &avc1_p);

    let mut stsd_p = Vec::new();
    stsd_p.extend_from_slice(&1u32.to_be_bytes());
    stsd_p.extend_from_slice(&avc1);
    let stsd = full_box(b"stsd", 0, 0, &stsd_p);

    let mut stts_p = Vec::new();
    stts_p.extend_from_slice(&1u32.to_be_bytes());
    stts_p.extend_from_slice(&frame_count.to_be_bytes());
    stts_p.extend_from_slice(&frame_dur.to_be_bytes());
    let stts = full_box(b"stts", 0, 0, &stts_p);

    let mut stsc_p = Vec::new();
    stsc_p.extend_from_slice(&1u32.to_be_bytes());
    stsc_p.extend_from_slice(&1u32.to_be_bytes());
    stsc_p.extend_from_slice(&frame_count.to_be_bytes());
    stsc_p.extend_from_slice(&1u32.to_be_bytes());
    let stsc = full_box(b"stsc", 0, 0, &stsc_p);

    let mut stsz_p = Vec::new();
    stsz_p.extend_from_slice(&0u32.to_be_bytes());
    stsz_p.extend_from_slice(&frame_count.to_be_bytes());
    for sz in &sample_sizes { stsz_p.extend_from_slice(&sz.to_be_bytes()); }
    let stsz = full_box(b"stsz", 0, 0, &stsz_p);

    let build_moov = |mdat_data_offset: u32| -> Vec<u8> {
        let mut stco_p = Vec::new();
        stco_p.extend_from_slice(&1u32.to_be_bytes());
        stco_p.extend_from_slice(&mdat_data_offset.to_be_bytes());
        let stco = full_box(b"stco", 0, 0, &stco_p);
        let mut stbl_p = Vec::new();
        stbl_p.extend_from_slice(&stsd); stbl_p.extend_from_slice(&stts); stbl_p.extend_from_slice(&stsc);
        stbl_p.extend_from_slice(&stsz); stbl_p.extend_from_slice(&stco);
        let stbl = box_wrap(b"stbl", &stbl_p);
        let mut minf_p = Vec::new();
        minf_p.extend_from_slice(&vmhd); minf_p.extend_from_slice(&dinf); minf_p.extend_from_slice(&stbl);
        let minf = box_wrap(b"minf", &minf_p);
        let mut mdia_p = Vec::new();
        mdia_p.extend_from_slice(&mdhd); mdia_p.extend_from_slice(&hdlr); mdia_p.extend_from_slice(&minf);
        let mdia = box_wrap(b"mdia", &mdia_p);
        let mut trak_p = Vec::new();
        trak_p.extend_from_slice(&tkhd); trak_p.extend_from_slice(&mdia);
        let trak = box_wrap(b"trak", &trak_p);
        let mut moov_p = Vec::new();
        moov_p.extend_from_slice(&mvhd); moov_p.extend_from_slice(&trak);
        box_wrap(b"moov", &moov_p)
    };

    let moov_len = build_moov(0).len() as u32;
    let mdat_data_offset = ftyp.len() as u32 + moov_len + 8;
    let moov = build_moov(mdat_data_offset);
    let mdat = box_wrap(b"mdat", &mdat_payload);

    let mut mp4 = Vec::with_capacity(ftyp.len() + moov.len() + mdat.len());
    mp4.extend_from_slice(&ftyp);
    mp4.extend_from_slice(&moov);
    mp4.extend_from_slice(&mdat);
    std::fs::write(path, mp4)?;
    Ok("pure_rust_h264_ipcm_mp4".into())
}

pub fn write_srt(path: &Path, scenes: &[SceneSpec]) -> Result<()> {
    let mut srt = String::new();
    let mut cursor = 0.0f64;
    let fmt = |sec: f64| -> String {
        let total_ms = (sec * 1000.0).round() as u64;
        let ms = total_ms % 1000;
        let s = (total_ms / 1000) % 60;
        let m = (total_ms / 60_000) % 60;
        let h = total_ms / 3_600_000;
        format!("{h:02}:{m:02}:{s:02},{ms:03}")
    };
    for (i, sc) in scenes.iter().enumerate() {
        let start = cursor;
        let end = cursor + sc.duration_sec;
        cursor = end;
        srt.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, fmt(start), fmt(end), sc.narration));
    }
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    std::fs::write(path, srt)?;
    Ok(())
}

/// The narration of an episode, made before the pictures so every scene lasts exactly what it must.
#[derive(Debug, Clone)]
pub struct VoiceTake {
    pub report: audio::AudioMixReport,
    pub windows: Vec<(f64, f64)>,
    pub durations: Vec<f64>,
    pub envelope: Vec<f32>,
}

/// Records the voice of every scene into the episode's folder and returns its real timing.
pub fn record_voice(workspace_dir: &Path, project_id: &str, title: &str, scenes: &[SceneSpec], language: &str, media_cfg: &crate::media::MediaConfig) -> Result<VoiceTake> {
    let out_dir = workspace_dir.join("renders").join(project_id);
    std::fs::create_dir_all(&out_dir)?;
    let audio_wav = out_dir.join("narration_mix.wav");
    let texts: Vec<String> = scenes.iter().map(|s| s.narration.clone()).collect();
    // The owner's music replaces the synthetic pad (FFmpeg ducks it later).
    let music = media_cfg.music_enabled && crate::media::pick_music(workspace_dir, title_seed(title)).is_some();
    let pad = media_cfg.music_enabled && (!music || runtime_tools::resolve_ffmpeg(workspace_dir).is_none());
    // With a skill: continuous voice (the bible allows no pause over 0.5 s) — short breaths inside a
    // block, a slightly longer one between blocks.
    let k = crate::tuning::current().pauses;
    let gaps: Vec<f64> = if scenes.iter().any(|s| !s.block.is_empty()) {
        scenes.windows(2).map(|w| (if w[0].block_index == w[1].block_index { 0.14 } else { 0.30 } * k).min(0.49)).collect()
    } else {
        Vec::new()
    };
    if let Some(t) = audio::synthesize_scene_voices(workspace_dir, &audio_wav, &texts, language, media_cfg, pad, &gaps) {
        let mut take = VoiceTake { report: t.report, windows: t.windows, durations: t.scene_durations, envelope: t.envelope };
        // a one-minute reel that came out long is told a little faster, never so much that it shows
        if !gaps.is_empty() && !crate::canvas::is_wide() {
            fit_length(workspace_dir, &audio_wav, &mut take, 66.0, 63.0);
        }
        return Ok(take);
    }
    crate::operation::checkpoint()?;
    if media_cfg.tts_engine == "clone" {
        anyhow::bail!("Tu voz no pudo grabar ({}). No se usa otra voz: se intentará de nuevo", crate::voiceclone::last_error().unwrap_or_default());
    }
    let combined_narration: String = texts.join(". ");
    let total_dur: f32 = scenes.iter().map(|s| s.duration_sec as f32).sum::<f32>().max(4.0);
    let report = audio::synthesize_episode_audio(workspace_dir, &audio_wav, &combined_narration, language, total_dur)?;
    let scale = if report.duration_sec > total_dur { report.duration_sec as f64 / total_dur.max(1.0) as f64 } else { 1.0 };
    let (mut t, mut windows, mut durations) = (0.0, Vec::new(), Vec::new());
    for sc in scenes {
        let d = (sc.duration_sec * scale).max(2.5);
        windows.push((t, t + d));
        durations.push(d);
        t += d;
    }
    Ok(VoiceTake { report, windows, durations, envelope: Vec::new() })
}

/// Facebook takes reels of up to 90 seconds: a sketch that came out longer is told a little faster.
pub(crate) fn fit_sketch(workspace_dir: &Path, wav: &Path, take: &mut VoiceTake) {
    if !crate::canvas::is_wide() {
        fit_length(workspace_dir, wav, take, 88.0, 86.0);
    }
}

fn fit_length(workspace_dir: &Path, wav: &Path, take: &mut VoiceTake, most: f64, aim: f64) {
    let total: f64 = take.durations.iter().sum();
    if total <= most {
        return;
    }
    let k = (total / aim).min(1.12);
    let Some(ff) = runtime_tools::resolve_ffmpeg(workspace_dir) else { return };
    let tmp = wav.with_extension("fit.wav");
    let args: Vec<String> = ["-y", "-i", &wav.to_string_lossy(), "-af", &format!("atempo={k:.4}"), "-c:a", "pcm_s16le", &tmp.to_string_lossy()].iter().map(|s| s.to_string()).collect();
    if !run_ffmpeg_quiet(&ff, &args) || std::fs::rename(&tmp, wav).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return;
    }
    for w in take.windows.iter_mut() {
        *w = (w.0 / k, w.1 / k);
    }
    for d in take.durations.iter_mut() {
        *d /= k;
    }
    let n = (take.envelope.len() as f64 / k) as usize;
    take.envelope = (0..n).map(|i| take.envelope[((i as f64 * k) as usize).min(take.envelope.len() - 1)]).collect();
    take.report.duration_sec = (take.report.duration_sec as f64 / k) as f32;
}

#[allow(clippy::too_many_arguments)]
fn render_project_media(
    workspace_dir: &Path,
    project_id: &str,
    title: &str,
    scenes: &[SceneSpec],
    language: &str,
    hw_encoders: &[String],
    media_cfg: &crate::media::MediaConfig,
    grade: bool,
    voice: Option<VoiceTake>,
) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf, audio::AudioMixReport, Vec<SceneSpec>, Vec<(f64, f64)>)> {
    let out_dir: PathBuf = workspace_dir.join("renders").join(project_id);
    std::fs::create_dir_all(&out_dir)?;
    let seed = title_seed(title);
    let audio_wav = out_dir.join("narration_mix.wav");

    // Real music (owner's folder) replaces the synthetic pad and is ducked by FFmpeg.
    let music = if !media_cfg.music_enabled { None } else { media_cfg.music_file.clone().filter(|f| f.exists()).or_else(|| crate::media::pick_music(workspace_dir, seed)) };
    let ffmpeg_bin = runtime_tools::resolve_ffmpeg(workspace_dir);

    // Voice: scene by scene (exact cuts). Already recorded in a full production.
    let take = match voice {
        Some(v) if audio_wav.exists() && v.durations.len() == scenes.len() => v,
        _ => record_voice(workspace_dir, project_id, title, scenes, language, media_cfg)?,
    };
    let mut synced_scenes = scenes.to_vec();
    for (sc, d) in synced_scenes.iter_mut().zip(&take.durations) {
        sc.duration_sec = *d;
    }
    let (audio_report, windows) = (take.report, take.windows);

    let bot_palettes: [[u8; 3]; 4] = [[28, 25, 74], [45, 20, 48], [12, 46, 52], [48, 32, 16]];
    let bot_rgb = bot_palettes[(seed as usize) % 4];

    // an episode is made in one shape: squeezing the vertical one into a wide screen left blurred
    // sides and subtitles wider than the picture
    let wide = crate::canvas::is_wide();
    let (vw, vh) = crate::canvas::dims();
    let tag = if wide { "16x9" } else { "9x16" };
    let mut frames = Vec::new();
    let mut durations = Vec::new();
    for (i, sc) in synced_scenes.iter().enumerate() {
        let file = out_dir.join(format!("scene_{}_{tag}.png", i + 1));
        if sc.clip_path.as_ref().map(|p| Path::new(p).exists()).unwrap_or(false) {
            // its animated clip is used: the still would never be seen
            frames.push(file);
            durations.push(sc.duration_sec);
            continue;
        }
        // A real still (local AI or free photo) replaces the procedural keyframe when available.
        let still = sc.image_path.as_ref().map(PathBuf::from).filter(|p| p.exists());
        let composed = match (&still, &ffmpeg_bin) {
            (Some(src), Some(ff)) => crate::visuals::compose_frame(ff, src, &file, vw, vh, grade).is_ok(),
            _ => false,
        };
        if !composed {
            write_scene_keyframe_png_seeded(&file, vw / 2, vh / 2, sc.bg_rgb, bot_rgb, i + 1, scenes.len(), seed)?;
        }
        frames.push(file);
        durations.push(sc.duration_sec);
    }

    let mp4 = out_dir.join(if wide { "master_16x9.mp4" } else { "short_9x16.mp4" });
    let thumb_png = out_dir.join("thumbnail.png");
    let srt_file = out_dir.join("captions.srt");
    // The SRT (scene level) is kept for platform uploads; the burned-in captions use ASS.
    write_srt(&srt_file, &synced_scenes)?;
    let caption_windows: Vec<(f64, f64, String)> =
        // the card of a chapter already shows its name in big letters
        windows.iter().zip(&synced_scenes).filter(|(_, sc)| sc.role != "capitulo").map(|((s, e), sc)| (*s, *e, sc.narration.clone())).collect();
    let ass = out_dir.join(format!("captions_{tag}.ass"));
    let karaoke = media_cfg.karaoke_captions && crate::media::write_karaoke_ass_at(&ass, &caption_windows, vw, vh, media_cfg.caption_top).is_ok();
    let _ = crate::media::install_fonts(&out_dir.join("fonts"));
    if karaoke && media_cfg.brand_watermark {
        let sig = crate::motion2d::theme().signature;
        // style bible: "@usuario" signature in the bottom 10 % of the frame
        let _ = if sig.is_empty() { crate::media::append_watermark(&ass, &crate::brand::name(), vw, vh) } else { crate::media::append_signature(&ass, &sig, vw, vh) };
    }
    let thumb_ass = out_dir.join("thumbnail.ass");
    let thumb_text = media_cfg.thumbnail_text && crate::media::write_thumbnail_ass(&thumb_ass, title, 1280, 720).is_ok();

    let mut used_ffmpeg = false;
    let mut thumb_done = false;
    if let Some(ffmpeg_bin) = &ffmpeg_bin {
        let music_arg = music.as_deref().map(|m| (m, media_cfg.music_volume));
        let seg_dir = out_dir.join("segments");
        let opts = MotionOptions {
            captions_ass: karaoke.then_some(ass.as_path()),
            music: music_arg,
            thumbnail: thumb_text.then_some((thumb_ass.as_path(), thumb_png.as_path())),
        };
        let ok = assemble_motion_mp4(ffmpeg_bin, &seg_dir, tag, &frames, &synced_scenes, &audio_wav, &srt_file, &mp4, vw, vh, hw_encoders, &opts);
        thumb_done = thumb_text && thumb_png.exists();
        let _ = std::fs::remove_dir_all(&seg_dir);
        used_ffmpeg = ok || (frames.iter().all(|f| f.exists()) && assemble_mp4_with_ffmpeg(ffmpeg_bin, &frames, &durations, &audio_wav, &srt_file, &mp4, vw * 2 / 3, vh * 2 / 3, hw_encoders)?);
    }

    if !used_ffmpeg {
        let _ = write_playable_mp4(&mp4, if wide { 320 } else { 176 }, if wide { 176 } else { 320 }, 12, 2, scenes[0].bg_rgb)?;
    }
    if !thumb_done {
        write_scene_keyframe_png_seeded(&thumb_png, 1280, 720, scenes[0].bg_rgb, bot_rgb, 1, scenes.len(), seed)?;
    }

    Ok((mp4, thumb_png, srt_file, audio_wav, audio_report, synced_scenes, windows))
}

fn palette_for_seed(seed: u64) -> [[u8; 3]; 4] {
    match seed % 4 {
        0 => [[12, 24, 48], [16, 42, 68], [28, 24, 66], [10, 44, 52]],
        1 => [[36, 16, 42], [54, 22, 48], [26, 20, 58], [18, 36, 56]],
        2 => [[10, 34, 38], [14, 48, 44], [22, 32, 54], [12, 26, 44]],
        _ => [[42, 24, 14], [56, 30, 18], [30, 22, 48], [18, 34, 46]],
    }
}

fn build_unique_fallback_scenes(title: &str, engine: &str, language: &str) -> Vec<SceneSpec> {
    let low = title.to_lowercase();
    let pal = palette_for_seed(title_seed(title));
    let es = language.starts_with("es");

    let lines: [(String, &str, f64); 4] = if low.contains("ola") || low.contains("rogue") || low.contains("wave") {
        [
            (if es { "¿Cómo puede nacer una pared de agua de treinta metros en medio de un océano en calma?".into() } else { "How can a thirty-meter wall of water appear out of a calm ocean?".into() }, "slow_push_in", 5.0),
            (if es { "Se llaman olas vagabundas y ocurren por interferencia constructiva: varias ondas suman sus crestas en un mismo instante.".into() } else { "Rogue waves form through constructive interference when separate swells stack their crests together.".into() }, "pan_right_parallax", 7.0),
            (if es { "Además, la inestabilidad de modulación permite que una ola robe energía de sus vecinas en segundos.".into() } else { "Nonlinear modulational instability lets one wave steal energy directly from neighboring swells.".into() }, "orbit_3d", 7.0),
            (if es { "Hoy satélites y modelos cuánticos de ondas ayudan a los barcos a predecir estas trampas invisibles del mar.".into() } else { "Satellites and nonlinear wave models now help ships anticipate these sudden ocean walls.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("tiempo") || low.contains("time") || low.contains("mar") || low.contains("sea level") {
        [
            (if es { "¿Sabías que tu cabeza envejece un poco más rápido que tus pies en este preciso instante?".into() } else { "Did you know your head ages slightly faster than your feet right now?".into() }, "slow_push_in", 5.0),
            (if es { "Einstein demostró que la gravedad dobla el tiempo: cuanto más cerca estás del centro de la Tierra, más lento corre el reloj.".into() } else { "Einstein showed gravity warps time: the closer you are to Earth's mass, the slower clocks tick.".into() }, "pan_right_parallax", 7.0),
            (if es { "Los relojes atómicos ópticos detectan esa diferencia con solo elevar un experimento treinta centímetros.".into() } else { "Optical atomic clocks measure that shift across just thirty centimeters of height.".into() }, "orbit_3d", 7.0),
            (if es { "Sin corregir esa dilatación temporal cada día, el GPS de tu celular fallaría por más de diez kilómetros.".into() } else { "Without correcting this gravitational shift daily, GPS on your phone would drift over ten kilometers.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("abeja") || low.contains("bee") {
        [
            (if es { "Una abeja con un cerebro del tamaño de una semilla resuelve un problema matemático que frena a supercomputadoras.".into() } else { "A honeybee solves a routing puzzle that challenges supercomputers.".into() }, "slow_push_in", 5.0),
            (if es { "Cada mañana visita cientos de flores buscando la ruta más corta para no agotar su energía en vuelo.".into() } else { "Every morning it links hundreds of flowers into near-optimal closed loops.".into() }, "pan_right_parallax", 7.0),
            (if es { "En vez de calcular todas las rutas, prueba combinaciones y descarta tramos largos por memoria espacial.".into() } else { "Instead of brute-forcing permutations, it prunes long legs through rapid trial and spatial memory.".into() }, "orbit_3d", 7.0),
            (if es { "Su estrategia inspiró algoritmos modernos de logística y drones autónomos en todo el mundo.".into() } else { "Its heuristic now inspires modern routing and autonomous drone algorithms.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("hielo") || low.contains("ice") {
        [
            (if es { "¿Por qué el hielo te hace resbalar incluso cuando la temperatura está muy por debajo de cero grados?".into() } else { "Why does ice stay dangerously slippery even far below freezing?".into() }, "slow_push_in", 5.0),
            (if es { "Durante años se creyó que solo era presión, pero incluso un objeto liviano desliza sin derretir el bloque.".into() } else { "For decades pressure melting got the credit, yet even featherweight objects glide effortlessly.".into() }, "pan_right_parallax", 7.0),
            (if es { "En la superficie del hielo las moléculas vibran más libres y forman una capa cuasilíquida microscópica.".into() } else { "At the top molecular layer, looser bonds form a microscopic quasi-liquid film.".into() }, "orbit_3d", 7.0),
            (if es { "Esa película de apenas unos nanómetros actúa como un lubricante invisible bajo cada paso.".into() } else { "That nanometer-thin film acts like an invisible lubricant under every step.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("rayo") || low.contains("lightning") {
        [
            (if es { "Muchos rayos gigantes sobre los rascacielos no caen del cielo: nacen desde la tierra hacia las nubes.".into() } else { "Many massive lightning bolts over skyscrapers do not fall down—they shoot upward.".into() }, "slow_push_in", 5.0),
            (if es { "Las puntas metálicas altas concentran el campo eléctrico de la tormenta hasta ionizar el aire a su alrededor.".into() } else { "Tall conductive tips intensify the storm's electric field until surrounding air ionizes.".into() }, "pan_right_parallax", 7.0),
            (if es { "En milisegundos se dispara un canal luminoso ascendente que se ramifica buscando la carga opuesta en la nube.".into() } else { "Within milliseconds an upward leader branches skyward toward opposite cloud charge.".into() }, "orbit_3d", 7.0),
            (if es { "Las cámaras de alta velocidad revelaron que las ciudades cambian la geometría eléctrica de las tormentas.".into() } else { "High-speed cameras revealed how modern skylines reshape storm electricity.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("biolumin") || low.contains("abisal") || low.contains("luz") {
        [
            (if es { "En las fosas más oscuras del océano, más del setenta por ciento de los animales fabrica su propia luz fría.".into() } else { "In the darkest ocean trenches, over seventy percent of creatures make their own cold light.".into() }, "slow_push_in", 5.0),
            (if es { "La reacción química entre luciferina y oxígeno libera fotones casi sin desperdiciar calor.".into() } else { "Luciferin reacting with oxygen emits pure photons with almost zero wasted heat.".into() }, "pan_right_parallax", 7.0),
            (if es { "Usan destellos azules para camuflar su silueta, confundir depredadores y comunicarse en la penumbra.".into() } else { "They flash blue signals to mask silhouettes, distract predators, and communicate.".into() }, "orbit_3d", 7.0),
            (if es { "Esta química natural ya permite crear biosensores médicos capaces de iluminar células enfermas.".into() } else { "This natural chemistry now powers medical biosensors that highlight diseased cells.".into() }, "pull_out_reveal", 6.0),
        ]
    } else if low.contains("superfluido") || low.contains("helio") {
        [
            (if es { "Existe un líquido tan extraño que puede trepar por las paredes de un vaso y escapar por sí solo.".into() } else { "There is a liquid so bizarre it climbs the walls of its container and escapes.".into() }, "slow_push_in", 5.0),
            (if es { "Al enfriar helio líquido cerca del cero absoluto, su viscosidad desaparece por completo.".into() } else { "When liquid helium cools near absolute zero, its viscosity drops to exactly zero.".into() }, "pan_right_parallax", 7.0),
            (if es { "Todos sus átomos actúan como una sola onda cuántica coherente que fluye sin fricción alguna.".into() } else { "All atoms lock into a single coherent quantum wave flowing with zero friction.".into() }, "orbit_3d", 7.0),
            (if es { "Estudiar superfluidos ayuda a comprender el interior extremo de las estrellas de neutrones.".into() } else { "Studying superfluids reveals physics hidden inside neutron stars.".into() }, "pull_out_reveal", 6.0),
        ]
    } else {
        // Dynamic unique script synthesized specifically around ANY custom title provided by owner/agent
        [
            (if es { format!("Hoy descubrimos el secreto detrás de: {title}.") } else { format!("Today we uncover the hidden story behind: {title}.") }, "slow_push_in", 5.0),
            (if es { format!("Aunque a simple vista parece cotidiano, {title} obedece a fuerzas invisibles que transforman energía en patrones exactos.") } else { format!("Though it looks ordinary, {title} is driven by invisible forces shaping precise patterns.") }, "pan_right_parallax", 7.0),
            (if es { format!("Cuando observamos {title} en cámara lenta y escala microscópica, aparece un mecanismo sorprendente que casi nadie nota.") } else { format!("Inspecting {title} at microscopic scale reveals a counterintuitive mechanism.") }, "orbit_3d", 7.0),
            (if es { format!("Comprender {title} no solo despierta curiosidad: impulsa nuevas tecnologías que usamos cada día.") } else { format!("Understanding {title} inspires real-world engineering every day.") }, "pull_out_reveal", 6.0),
        ]
    };

    lines
        .into_iter()
        .enumerate()
        .map(|(i, (narration, motion, dur))| SceneSpec {
            index: i + 1,
            engine: engine.to_string(),
            duration_sec: dur,
            narration,
            visual_prompt: format!("Visual scene {} for {}", i + 1, title),
            camera_motion: motion.into(),
            bg_rgb: pal[i % 4],
            clip_path: None,
            image_path: None,
            ..Default::default()
        })
        .collect()
}

/// Result of the AI writers' room: scenes plus the critic's review and who wrote them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptDraft {
    pub scenes: Vec<SceneSpec>,
    /// Critic JSON: {"score":0-100,"hook":0-10,"clarity":0-10,"accuracy_risk":"low|medium|high","issues":[...],"fixes":[...]}
    pub critic: Option<serde_json::Value>,
    pub writer: String,
    pub critic_provider: Option<String>,
    pub rewrites: u32,
    /// Skill used to write it: {id, name, version, rev, candidate, format, report, text}.
    #[serde(default)]
    pub skill: Option<serde_json::Value>,
}

fn parse_scenes(raw: &serde_json::Value, title: &str, engine: &str) -> Option<Vec<SceneSpec>> {
    // JSON-mode models always answer with an object: accept {"scenes":[...]}, any other key holding
    // the scene list ({"escenas":[...]}, {"guion":[...]}), or numbered objects ({"1":{...},"2":{...}}).
    let has_narr = |v: &serde_json::Value| v.get("narration").or_else(|| v.get("narracion")).is_some();
    let arr: Vec<serde_json::Value> = if let Some(a) = raw.as_array() {
        a.clone()
    } else if let Some(a) = raw.get("scenes").and_then(|s| s.as_array()) {
        a.clone()
    } else if let Some(obj) = raw.as_object() {
        obj.values()
            .find_map(|v| v.as_array().filter(|a| a.iter().any(has_narr)).cloned())
            .unwrap_or_else(|| obj.values().filter(|v| has_narr(v)).cloned().collect())
    } else {
        return None;
    };
    let pal = palette_for_seed(title_seed(title));
    let mut out = Vec::new();
    for (i, item) in arr.into_iter().take(6).enumerate() {
        let narr = item.get("narration").or_else(|| item.get("narracion")).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if narr.is_empty() {
            continue;
        }
        out.push(SceneSpec {
            index: out.len() + 1,
            engine: engine.to_string(),
            duration_sec: item.get("duration_sec").and_then(|v| v.as_f64()).unwrap_or(6.0).clamp(3.0, 12.0),
            narration: narr,
            visual_prompt: item
                .get("visual_prompt")
                .and_then(|v| v.as_str())
                .unwrap_or("cinematic scientific visualization")
                .to_string(),
            camera_motion: item.get("camera_motion").and_then(|v| v.as_str()).unwrap_or("slow_push_in").to_string(),
            bg_rgb: pal[i % 4],
            clip_path: None,
            image_path: None,
            ..Default::default()
        });
    }
    (out.len() >= 3).then_some(out)
}

fn script_brief(title: &str, pillar: &str, language: &str, strategy_notes: Option<&str>, feedback: Option<&serde_json::Value>) -> (String, String) {
    let lang_name = if language.starts_with("es") { "español neutro, claro y atrapante" } else { "clear, engaging English" };
    let system = format!(
        "Eres el guionista principal de un canal de videos verticales cortos (Shorts/Reels/TikTok, 25-60 s) del nicho indicado. \
         Escribes en {lang_name}. Reglas: el gancho de la escena 1 es una pregunta o afirmación sorprendente de máximo 14 palabras; \
         cada escena aporta un dato nuevo; nada de relleno ni exageraciones falsas; cierra con un remate memorable. \
         Nunca repitas el título dentro de la narración: desarrolla la idea con datos, ejemplos o una mini historia. \
         Devuelve SOLO un JSON con la forma {{\"scenes\": [...]}}: una lista de 4 a 6 objetos con estas claves: \
         narration (texto hablado de la escena), \
         visual_prompt (en INGLÉS, descripción cinematográfica concreta para un generador de video: sujeto, acción, cámara, luz; sin texto en pantalla), \
         camera_motion (uno de: slow_push_in, pull_out_reveal, pan_right_parallax, pan_left, orbit_3d, tilt_up), \
         duration_sec (3 a 10)."
    );
    let mut prompt = format!("Tema del episodio: \"{title}\"\nPilar editorial: {pillar}\n");
    if let Some(notes) = strategy_notes.filter(|n| !n.trim().is_empty()) {
        prompt.push_str(&format!("\nNotas del director de estrategia (úsalas si mejoran el guion):\n{}\n", notes.trim()));
    }
    if let Some(fb) = feedback {
        prompt.push_str(&format!(
            "\nUn crítico revisó tu versión anterior. Reescribe corrigiendo TODO esto:\n{}\n",
            serde_json::to_string_pretty(fb).unwrap_or_default()
        ));
    }
    (system, prompt)
}

async fn critique(db: &DbPool, workspace_dir: &Path, title: &str, scenes: &[SceneSpec]) -> Option<(serde_json::Value, String)> {
    let script: Vec<serde_json::Value> = scenes
        .iter()
        .map(|s| serde_json::json!({"narration": s.narration, "visual_prompt": s.visual_prompt, "duration_sec": s.duration_sec}))
        .collect();
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "av_evaluator".into(),
            task: crate::brain::TaskKind::Critic,
            system: format!(
                "Eres un editor exigente de videos verticales cortos y virales. Evalúas con honestidad, sin inflar notas. \
                 Devuelve SOLO un JSON: {{\"score\": 0-100, \"hook\": 0-10, \"clarity\": 0-10, \"retention\": 0-10, \
                 \"accuracy_risk\": \"low|medium|high\", \"issues\": [\"...\"], \"fixes\": [\"...\"]}}. \
                 accuracy_risk es high si hay afirmaciones dudosas o sin respaldo. \
                 Si existe un playbook de la casa, penaliza los incumplimientos.{}",
                crate::knowledge::context_for(db, crate::brain::TaskKind::Critic, title)
            ),
            prompt: format!("Título: {title}\nGuion:\n{}", serde_json::to_string_pretty(&script).unwrap_or_default()),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !res.ok {
        return None;
    }
    let v = crate::brain::extract_json(&res.content)?;
    v.get("score").and_then(|s| s.as_f64())?;
    Some((v, format!("{}:{}", res.provider, res.model)))
}

/// Writers' room: the brain router drafts the script (Claude via the owner's Claude Code CLI
/// when enabled, then Gemini, then local Ollama), a critic scores it, and one rewrite happens
/// if the score is below 75 or the accuracy risk is high.
pub async fn draft_scenes_with_ai(
    db: &DbPool,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    engine: &str,
    language: &str,
    strategy_notes: Option<&str>,
) -> Option<ScriptDraft> {
    // The primary skill (owner's style bible) writes in its own format and is checked with its targets.
    if let Some(sk) = crate::skills::primary(db).filter(|s| s.has_script_targets()) {
        if let Some(d) = draft_with_skill(db, workspace_dir, &sk, title, pillar, engine, strategy_notes).await {
            return Some(d);
        }
        tracing::warn!("la skill {} no produjo un guion válido; uso el formato genérico", sk.id);
    }
    let write = |feedback: Option<serde_json::Value>| {
        let (mut system, prompt) = script_brief(title, pillar, language, strategy_notes, feedback.as_ref());
        system.push_str(&crate::knowledge::context_for(db, crate::brain::TaskKind::Script, title));
        async move {
            let res = crate::brain::think(
                db,
                workspace_dir,
                crate::brain::BrainRequest {
                    agent_id: "scriptwriter".into(),
                    task: crate::brain::TaskKind::Script,
                    system,
                    prompt,
                    want_json: true,
                    schema: None,
                },
            )
            .await;
            if !res.ok {
                return None;
            }
            let scenes = parse_scenes(&crate::brain::extract_json(&res.content)?, title, engine)?;
            Some((scenes, format!("{}:{}", res.provider, res.model)))
        }
    };

    let (mut scenes, mut writer) = write(None).await?;
    let mut critic = critique(db, workspace_dir, title, &scenes).await;
    let mut rewrites = 0;
    let needs_rewrite = |c: &Option<(serde_json::Value, String)>| {
        c.as_ref()
            .map(|(v, _)| {
                v.get("score").and_then(|s| s.as_f64()).unwrap_or(100.0) < 75.0
                    || v.get("accuracy_risk").and_then(|r| r.as_str()) == Some("high")
            })
            .unwrap_or(false)
    };
    if needs_rewrite(&critic) {
        if let Some((better, w)) = write(critic.as_ref().map(|(v, _)| v.clone())).await {
            scenes = better;
            writer = w;
            rewrites = 1;
            critic = critique(db, workspace_dir, title, &scenes).await.or(critic);
        }
    }
    Some(ScriptDraft {
        scenes,
        critic_provider: critic.as_ref().map(|(_, p)| p.clone()),
        critic: critic.map(|(v, _)| v),
        writer,
        rewrites,
        skill: None,
    })
}

fn critic_wants_rewrite(c: &Option<(serde_json::Value, String)>) -> bool {
    c.as_ref()
        .map(|(v, _)| v.get("score").and_then(|s| s.as_f64()).unwrap_or(100.0) < 75.0 || v.get("accuracy_risk").and_then(|r| r.as_str()) == Some("high"))
        .unwrap_or(false)
}

/// Critic for a script written in the skill's format: sees the text and the validator's report.
async fn critique_skill(db: &DbPool, workspace_dir: &Path, title: &str, text: &str, rep: &crate::skill_check::Report) -> Option<(serde_json::Value, String)> {
    let fuera: Vec<String> = rep.checks.iter().filter(|c| c.verdict == "fuera").map(|c| format!("{} = {}", c.metric, c.value.map(|v| v.to_string()).unwrap_or("—".into()))).collect();
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "av_evaluator".into(),
            task: crate::brain::TaskKind::Critic,
            system: format!(
                "Eres un editor exigente de reels verticales. Evalúas si el guion cumple la SKILL PRINCIPAL y si va a retener a la gente, sin inflar notas. \
                 Devuelve SOLO un JSON: {{\"score\": 0-100, \"hook\": 0-10, \"clarity\": 0-10, \"retention\": 0-10, \
                 \"accuracy_risk\": \"low|medium|high\", \"issues\": [\"...\"], \"fixes\": [\"...\"]}}. accuracy_risk es high si hay cifras o \
                 afirmaciones dudosas o sin respaldo.{}",
                crate::knowledge::context_for(db, crate::brain::TaskKind::Critic, title)
            ),
            prompt: format!(
                "Título: {title}\nValidador de la skill: {:.0}/100, {} palabras{}\nGuion:\n{text}",
                rep.score,
                rep.words,
                if fuera.is_empty() { String::new() } else { format!(", fuera de rango: {}", fuera.join("; ")) }
            ),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !res.ok {
        return None;
    }
    let v = crate::brain::extract_json(&res.content)?;
    v.get("score").and_then(|s| s.as_f64())?;
    Some((v, format!("{}:{}", res.provider, res.model)))
}

/// Writers' room with a skill: the writer answers in the skill's script format, the skill's
/// validator measures it and sends its corrections back (up to 3 versions, like the skill's own
/// generar_local.py), then the critic reviews it and one more rewrite happens if needed.
async fn draft_with_skill(
    db: &DbPool,
    workspace_dir: &Path,
    sk: &crate::skills::ActiveSkill,
    title: &str,
    pillar: &str,
    engine: &str,
    strategy_notes: Option<&str>,
) -> Option<ScriptDraft> {
    use crate::skill_check::{check, parse, tighten, ParsedScript, Report};
    let mut system = String::from(
        "Eres el guionista principal de la casa. Escribes reels verticales en español siguiendo la SKILL PRINCIPAL al pie de la letra: \
         su plantilla de tiempos, sus reglas y su FORMATO DEL GUION (texto plano con bloques [m:ss–m:ss], líneas VOZ:, VISUAL: y TEXTO EN PANTALLA:; \
         sin JSON, sin negritas, sin emojis). VISUAL describe qué se dibuja en ese momento; TEXTO EN PANTALLA es el titular corto de la tarjeta.",
    );
    system.push_str(&crate::knowledge::context_for(db, crate::brain::TaskKind::Script, title));
    let formulas = crate::skills::formulas(sk);
    if !formulas.is_empty() {
        system.push_str("\n\nFÓRMULAS DE LA SKILL:\n");
        system.push_str(&formulas);
    }
    let mut base = format!(
        "Escribe el guion del reel «{title}» (pilar del canal: {pillar}). Duración: 60 s. FORMATO OBLIGATORIO de este episodio: {format}. \
         Termina con la línea CHEQUEO.\n\
         PRESUPUESTO DE PALABRAS (lo más importante: se lee a 3 palabras por segundo): cada VOZ lleva como máximo 3 palabras por cada segundo de su bloque \
         (gancho de 4 s = 12 palabras, ítem de 11 s = 33 palabras, CTA de 4 s = 12 palabras). Total de VOZ: {wmin}–{wmax} palabras. \
         Frases cortas de 6 a 12 palabras; nada de frases largas encadenadas con comas.\n",
        format = pick_format(db, title, &sk.prompt),
        wmin = word_range(&sk.targets).0,
        wmax = word_range(&sk.targets).1,
    );
    let promised = crate::skill_check::promised_items(title);
    if let Some(n) = promised {
        base.push_str(&format!(
            "\nEl título promete {n}: escribe EXACTAMENTE {n} bloques ÍTEM (ÍTEM 1 … ÍTEM {n}), de unas {} palabras cada uno, y el gancho dice {n}.\n",
            (word_range(&sk.targets).1 - 45) / n
        ));
    }
    if let Some(n) = strategy_notes.filter(|n| !n.trim().is_empty()) {
        base.push_str(&format!("\nNotas del director de estrategia (úsalas si mejoran el guion):\n{}\n", n.trim()));
    }
    let call = |prompt: String| {
        let system = system.clone();
        async move {
            let res = crate::brain::think(
                db,
                workspace_dir,
                crate::brain::BrainRequest { agent_id: "scriptwriter".into(), task: crate::brain::TaskKind::Script, system, prompt, want_json: false, schema: None },
            )
            .await;
            res.ok.then(|| (res.content.clone(), format!("{}:{}", res.provider, res.model)))
        }
    };
    let keeps_promise = |p: &ParsedScript| promised.map(|n| crate::skill_check::count_items(p) == n).unwrap_or(true);
    let rank = |p: &ParsedScript, r: &Report| (p.blocks.len() < 3, !keeps_promise(p), r.out_of_range(), -(r.score * 10.0) as i64);
    let mut best: Option<(String, ParsedScript, Report, String)> = None;
    let mut prompt = base.clone();
    for round in 1..=3 {
        if crate::operation::cancel_requested() {
            return None;
        }
        let Some((raw, writer)) = call(prompt.clone()).await else { break };
        // short sentences and each VOZ fitted to its block, whatever the model wrote
        let text = tighten(&crate::skill_check::plan_times(&raw, &sk.targets));
        let parsed = parse(&text);
        let rep = check(&parsed, &sk.targets);
        crate::operation::stage("Guion", &format!("Guionista: versión {round} · {} métricas fuera de la skill", rep.out_of_range()));
        let done = parsed.blocks.len() >= 3 && rep.out_of_range() == 0 && keeps_promise(&parsed);
        let mut fixes = rep.fixes.clone();
        if let (Some(n), false) = (promised, keeps_promise(&parsed)) {
            fixes.insert(0, format!("El título promete {n} y escribiste {}: devuelve exactamente {n} bloques ÍTEM, cada uno con una idea distinta.", crate::skill_check::count_items(&parsed)));
        }
        if best.as_ref().map(|(_, bp, br, _)| rank(&parsed, &rep) < rank(bp, br)).unwrap_or(true) {
            best = Some((text.clone(), parsed, rep.clone(), writer));
        }
        if done {
            break;
        }
        prompt = format!(
            "{base}\nTU VERSIÓN ANTERIOR:\n{text}\n\nCORRECCIONES DEL VALIDADOR DE LA SKILL (aplícalas todas y devuelve el guion completo):\n{}",
            fixes.join("\n")
        );
    }
    let (mut text, mut parsed, mut rep, mut writer) = best.filter(|(_, p, _, _)| p.blocks.len() >= 3)?;
    // Local models tend to overwrite: one focused trim pass with an explicit budget per block.
    let (_, wmax) = word_range(&sk.targets);
    let total_words: usize = parsed.blocks.iter().map(|b| b.words()).sum();
    if total_words > wmax && !crate::operation::cancel_requested() {
        crate::operation::stage("Guion", &format!("Recortando el guion: {total_words} palabras, la skill pide {wmax} como máximo"));
        if let Some((t2, w2)) = call(trim_prompt(&text, &parsed)).await {
            let t2 = tighten(&crate::skill_check::plan_times(&t2, &sk.targets));
            let p2 = parse(&t2);
            let r2 = check(&p2, &sk.targets);
            let w2n: usize = p2.blocks.iter().map(|b| b.words()).sum();
            if p2.blocks.len() >= parsed.blocks.len().saturating_sub(1) && p2.blocks.len() >= 3 && w2n < total_words && r2.out_of_range() <= rep.out_of_range() {
                text = t2;
                parsed = p2;
                rep = r2;
                writer = w2;
            }
        }
    }
    // The title promises N things: N items reach the editor, who writes the missing ones.
    let fitted = |p: &ParsedScript| {
        let mut p = p.clone();
        if let Some(n) = promised {
            crate::skill_check::fit_items(&mut p, n, &sk.targets);
        }
        p
    };
    // Last language pass: complete, natural sentences (small models leave broken ones).
    if let Some(mut p2) = polish_spanish(db, workspace_dir, title, &fitted(&parsed)).await {
        crate::skill_check::drop_empty_items(&mut p2);
        let r2 = check(&p2, &sk.targets);
        if r2.out_of_range() <= rep.out_of_range() + 1 || (keeps_promise(&p2) && !keeps_promise(&parsed)) {
            text = crate::skill_check::to_text(&p2);
            parsed = p2;
            rep = r2;
        }
    }
    let mut critic = critique_skill(db, workspace_dir, title, &text, &rep).await;
    let mut rewrites = 0;
    if critic_wants_rewrite(&critic) && !crate::operation::cancel_requested() {
        let mut fixes: Vec<String> = critic
            .as_ref()
            .and_then(|(v, _)| v.get("fixes").and_then(|f| f.as_array()).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|f| f.as_str().map(String::from))
            .collect();
        fixes.extend(rep.fixes.iter().cloned());
        let p = format!("{base}\nTU VERSIÓN ANTERIOR:\n{text}\n\nCORRECCIONES DEL CRÍTICO Y DEL VALIDADOR (aplícalas todas y devuelve el guion completo):\n{}", fixes.join("\n"));
        if let Some((t2, w2)) = call(p).await {
            let t2 = tighten(&crate::skill_check::plan_times(&t2, &sk.targets));
            let p2 = parse(&t2);
            let mut p2 = polish_spanish(db, workspace_dir, title, &fitted(&p2)).await.unwrap_or(p2);
            crate::skill_check::drop_empty_items(&mut p2);
            let r2 = check(&p2, &sk.targets);
            if p2.blocks.len() >= 3 && r2.out_of_range() <= rep.out_of_range() + 1 && (keeps_promise(&p2) || !keeps_promise(&parsed)) {
                text = crate::skill_check::to_text(&p2);
                parsed = p2;
                rep = r2;
                writer = w2;
                rewrites = 1;
                critic = critique_skill(db, workspace_dir, title, &text, &rep).await.or(critic);
            }
        }
    }
    for b in &mut parsed.blocks {
        b.voz = crate::skill_check::remove_tics(&crate::skill_check::fix_articles(&b.voz));
    }
    let whole: String = parsed.blocks.iter().map(|b| b.voz.as_str()).collect::<Vec<_>>().join(" ") + " " + &text;
    for b in &mut parsed.blocks {
        b.voz = crate::skill_check::tidy_words(&b.voz, &whole);
    }
    crate::skill_check::align_items(title, &mut parsed);
    // the call to comment needs a word to write
    if let Some(b) = parsed.blocks.iter_mut().find(|b| crate::skill_check::kind_of(&b.name) == "cta") {
        if cta_word(&b.voz).is_none() {
            b.voz = "Comenta GUÍA si quieres la segunda parte de esta lista.".into();
        }
        b.voz = crate::skill_check::honest_call(&b.voz);
    }
    text = crate::skill_check::to_text(&parsed);
    let scenes = scenes_from_script(&parsed, title, engine);
    if scenes.len() < 3 {
        return None;
    }
    Some(ScriptDraft {
        scenes,
        critic_provider: critic.as_ref().map(|(_, p)| p.clone()),
        critic: critic.map(|(v, _)| v),
        writer,
        rewrites,
        skill: Some(serde_json::json!({
            "id": sk.id, "name": sk.name, "version": sk.version_label, "rev": sk.rev, "candidate": sk.candidate,
            "format": parsed.format, "report": rep, "text": text, "parsed": parsed
        })),
    })
}

/// Tells the draft again in short spoken sentences: the number of sentences of every block is fixed
/// by a JSON schema, because a small model obeys structure but cannot count words. None when the
/// answer does not have the asked shape.
async fn tell_in_sentences(db: &DbPool, workspace_dir: &Path, title: &str, script: &crate::skill_check::ParsedScript) -> Option<crate::skill_check::ParsedScript> {
    use crate::skill_check::{count_items, join_sentences, kind_of, prose_problems, sentence_plan};
    if count_items(script) < 2 || crate::operation::cancel_requested() {
        return None;
    }
    crate::operation::stage("Guion", "Editor jefe: frases cortas, con lógica y ejemplos");
    // TikTok only pays from the first minute on and Facebook takes up to 90 s: about 65–80 s spoken
    let plan = sentence_plan(script, if unhurried() { 13 } else { 15 });
    let key = |i: usize| format!("b{:02}", i + 1);
    let mut props = serde_json::Map::new();
    let mut lines = Vec::new();
    for (i, b) in script.blocks.iter().enumerate() {
        let k = plan[i];
        let min = if kind_of(&b.name) == "gancho" { 55 } else { 20 };
        props.insert(key(i), serde_json::json!({ "type": "array", "minItems": k, "maxItems": k, "items": { "type": "string", "minLength": min, "maxLength": 110 } }));
        let draft = if b.voz.trim().is_empty() { "(sin borrador: escribe una cosa NUEVA y verdadera que cumpla el título, distinta de las demás)" } else { b.voz.as_str() };
        lines.push(format!("{} · {} · {k} frase(s) · borrador: {draft}", key(i), b.name));
    }
    let required: Vec<String> = (0..script.blocks.len()).map(key).collect();
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "scriptwriter".into(),
            task: crate::brain::TaskKind::Light,
            system: "Eres guionista de reels en español latino neutro. Te doy el BORRADOR de un guion con frases largas y torpes. Usa solo sus ideas y escríbelo de nuevo \
                     para decirlo en voz alta, como se lo contarías a un amigo.\nREGLAS\n\
                     - Cada elemento es UNA oración corta y completa, de 7 a 12 palabras, con punto final. Nunca copies una frase larga: pártela o dila más simple.\n\
                     - Todo debe ser verdad y tener lógica: el consejo resuelve justo el problema que acabas de contar. No inventes cifras ni datos.\n\
                     - Háblale de tú al espectador («tú», «tu», «te»).\n\
                     - GANCHO: de 11 a 14 palabras, con el número de cosas que promete el título si lo hay.\n\
                     - ÍTEM: 1.ª frase, el número y la cosa. 2.ª, un ejemplo cotidiano que se pueda ver. 3.ª, la consecuencia o qué hacer. Si lleva 4 o 5 frases: por qué pasa y un detalle que casi nadie sabe, siempre algo nuevo.\n\
                     - GIRO: la 1.ª frase crea intriga («Pero espera, que viene lo más brutal.») y las siguientes REVELAN algo concreto y verdadero.\n\
                     - CTA: conserva la palabra en mayúsculas. REMATE: una frase corta que cierre la idea del gancho.\n\
                     EJEMPLO de ítem: [\"Error uno: dejas el celular cargando toda la noche.\", \"Llega al cien por ciento y sigue enchufado horas.\", \"Desconéctalo al ochenta y la batería dura más.\"]"
                .into(),
            prompt: format!("Título: {title}\n{}\n\nDevuelve SOLO JSON {{\"b01\":[\"...\"],\"b02\":[\"...\",\"...\"],…}} con la cantidad exacta de frases de cada bloque.", lines.join("\n")),
            want_json: true,
            schema: Some(serde_json::json!({ "type": "object", "properties": props, "required": required })),
        },
    )
    .await;
    if !res.ok {
        return None;
    }
    let j = crate::brain::extract_json(&res.content)?;
    let mut out = script.clone();
    let mut changed = 0;
    let mut said: Vec<String> = Vec::new();
    for (i, b) in out.blocks.iter_mut().enumerate() {
        let parts: Vec<String> = j[key(i)].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        let Some(mut v) = join_sentences(&parts).filter(|_| parts.len() == plan[i]) else { continue };
        if parts.iter().any(|p| said.iter().any(|s| crate::skill_check::same_sentence(p, s))) {
            continue;
        }
        said.extend(parts);
        if kind_of(&b.name) == "cta" {
            // the comment word must survive: it is the one drawn on the button
            let word = cta_word(&b.voz);
            if !v.to_lowercase().contains("comenta") || word.as_ref().map(|w| !v.contains(w.as_str())).unwrap_or(false) {
                continue;
            }
            v = v.replacen("COMENTA ", "Comenta ", 1);
        }
        if prose_problems(&v).len() <= prose_problems(&b.voz).len() {
            changed += (b.voz != v) as usize;
            b.voz = v;
        }
    }
    (changed * 2 > script.blocks.len()).then_some(out)
}

/// Fact check with the reason first (that is what makes a small model notice "a fridge at 15 °C"):
/// false or doubtful sentences are replaced by a true one.
async fn check_facts(db: &DbPool, workspace_dir: &Path, title: &str, script: &mut crate::skill_check::ParsedScript) {
    use crate::skill_check::{kind_of, prose_problems, same_sentence, sentences, words};
    if crate::operation::cancel_requested() {
        return;
    }
    crate::operation::stage("Guion", "Verificador de datos: revisa cada afirmación");
    let list: Vec<(usize, String)> = script
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| matches!(kind_of(&b.name), "item" | "giro" | "promesa" | "otro"))
        .flat_map(|(i, b)| sentences(&b.voz).into_iter().map(move |s| (i, s)))
        .take(18)
        .collect();
    if list.is_empty() {
        return;
    }
    let key = |i: usize| format!("f{:02}", i + 1);
    let one = serde_json::json!({ "type": "object", "required": ["a_motivo", "b_correcta", "c_corregida"], "properties": {
        "a_motivo": { "type": "string", "maxLength": 140 }, "b_correcta": { "type": "boolean" }, "c_corregida": { "type": "string", "maxLength": 110 } } });
    let props: serde_json::Map<String, serde_json::Value> = (0..list.len()).map(|i| (key(i), one.clone())).collect();
    let required: Vec<String> = (0..list.len()).map(key).collect();
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "fact_checker".into(),
            task: crate::brain::TaskKind::Light,
            system: "Eres verificador de datos de un canal en español. Para cada frase decide si lo que afirma es CORRECTO según el conocimiento general. \
                     Primero escribe en \"a_motivo\" lo que sabes del tema (máximo 15 palabras) y después \"b_correcta\": true o false. \
                     Si es falsa, dudosa o trae una cifra inventada, escribe en \"c_corregida\" una frase verdadera de 7 a 12 palabras que ocupe su lugar y conserve su mismo inicio y número si los tiene. No desmientas la frase («no existe», «no causa»): di directamente lo que sí es verdad; \
                     si es correcta, repite la frase. Las bromas, preguntas, ejemplos y opiniones cuentan como correctas. \
                     Responde SOLO JSON: {\"f01\":{\"a_motivo\":\"...\",\"b_correcta\":true,\"c_corregida\":\"...\"},…}"
                .into(),
            prompt: format!("{}\nTema: {title}\n{}", crate::sources::text(3_600), list.iter().enumerate().map(|(i, (_, s))| format!("{}: {s}", key(i))).collect::<Vec<_>>().join("\n")),
            want_json: true,
            schema: Some(serde_json::json!({ "type": "object", "properties": props, "required": required })),
        },
    )
    .await;
    let Some(j) = res.ok.then(|| crate::brain::extract_json(&res.content)).flatten() else { return };
    for (n, (i, old)) in list.iter().enumerate() {
        let a = &j[key(n)];
        let new = crate::skill_check::strip_directions(a["c_corregida"].as_str().unwrap_or("").trim());
        let len = words(&new).len();
        let voz = &script.blocks[*i].voz;
        // a correction that is cut short, repeats another sentence or reads worse is not used
        let usable = a["b_correcta"] == false && (5..=17).contains(&len) && new.ends_with(['.', '!', '?']) && new != *old
            && !sentences(voz).iter().any(|s| s != old && same_sentence(s, &new))
            && prose_problems(&new).len() <= prose_problems(old).len();
        if let Some(v) = usable.then(|| crate::skill_check::replace_claim(voz, old, &new)).flatten() {
            script.blocks[*i].voz = v;
        }
    }
}

/// The sentences drift to 15+ words and the reel to 75 s: the longest ones are said again in ten
/// words until the script fits ~75 s.
async fn shorten_sentences(db: &DbPool, workspace_dir: &Path, script: &mut crate::skill_check::ParsedScript) {
    use crate::skill_check::{kind_of, prose_problems, sentences, words};
    #[allow(non_snake_case)]
    let FITS: usize = if unhurried() { 176 } else { 196 };
    let mut total: usize = script.blocks.iter().map(|b| b.words()).sum();
    let mut long: Vec<(usize, String, usize)> = script
        .blocks
        .iter()
        .enumerate()
        .flat_map(|(i, b)| sentences(&b.voz).into_iter().map(move |s| { let n = words(&s).len(); (i, s, n) }))
        .filter(|(_, _, n)| *n > 12)
        .collect();
    if total <= FITS || long.is_empty() || crate::operation::cancel_requested() {
        return;
    }
    crate::operation::stage("Guion", &format!("Acortando frases: {total} palabras, caben unas {FITS}"));
    long.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
    long.truncate(14);
    let key = |i: usize| format!("f{:02}", i + 1);
    const MAX_CHARS: usize = 96;
    let props: serde_json::Map<String, serde_json::Value> = (0..long.len()).map(|i| (key(i), serde_json::json!({ "type": "string", "minLength": 20, "maxLength": MAX_CHARS }))).collect();
    let required: Vec<String> = (0..long.len()).map(key).collect();
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "scriptwriter".into(),
            task: crate::brain::TaskKind::Light,
            system: "Acortas frases de un reel que se lee en voz alta, en español latino neutro. Reescribe cada frase con un MÁXIMO de 10 palabras: quita adjetivos, adverbios \
                     y explicaciones que sobran («por completo», «inmediata», «todo el día», «constantes»). Debe seguir siendo una oración completa y natural, con la misma idea \
                     y su inicio («Error uno: …», «Comenta PALABRA …»). Responde SOLO JSON {\"f01\":\"...\",\"f02\":\"...\"}.\n\
                     EJEMPLO: «El primer día sientes niebla mental antes de que la energía se estabilice por completo.» → «El primer día sientes la mente nublada y poca energía.»"
                .into(),
            prompt: long.iter().enumerate().map(|(i, (_, s, _))| format!("{}: {s}", key(i))).collect::<Vec<_>>().join("\n"),
            want_json: true,
            schema: Some(serde_json::json!({ "type": "object", "properties": props, "required": required })),
        },
    )
    .await;
    let Some(j) = res.ok.then(|| crate::brain::extract_json(&res.content)).flatten() else { return };
    for (n, (i, old, len)) in long.iter().enumerate() {
        if total <= FITS {
            break;
        }
        let new = crate::skill_check::strip_directions(j[key(n)].as_str().unwrap_or("").trim());
        let now = words(&new).len();
        let block = &mut script.blocks[*i];
        let least = if kind_of(&block.name) == "gancho" { 12 } else { 6 };
        // at the character limit the sentence may be cut in half
        let whole = new.ends_with(['.', '!', '?']) && new.chars().count() + 3 < MAX_CHARS;
        let word_kept = kind_of(&block.name) != "cta" || cta_word(old).map(|w| new.contains(w.as_str())).unwrap_or(true);
        if whole && word_kept && now >= least && now < *len && prose_problems(&new).len() <= prose_problems(old).len() && block.voz.contains(old.as_str()) {
            block.voz = block.voz.replacen(old.as_str(), &new, 1);
            total = total + now - len;
        }
    }
}

/// "Comenta BANCO y te mando…" → BANCO
pub(crate) fn cta_word(voz: &str) -> Option<String> {
    voz.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .find(|w| w.chars().count() >= 3 && w != "COMENTA" && w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()))
}

/// Style editor: rewrites each VOZ as complete, natural spoken Spanish. None when the brain does
/// not answer; a block keeps its text if the correction is empty, much longer/shorter or worse.
async fn polish_spanish(db: &DbPool, workspace_dir: &Path, title: &str, script: &crate::skill_check::ParsedScript) -> Option<crate::skill_check::ParsedScript> {
    use crate::skill_check::{prose_problems, strip_directions, words};
    if let Some(mut told) = tell_in_sentences(db, workspace_dir, title, script).await {
        check_facts(db, workspace_dir, title, &mut told).await;
        shorten_sentences(db, workspace_dir, &mut told).await;
        return Some(told);
    }
    if crate::operation::cancel_requested() {
        return None;
    }
    crate::operation::stage("Guion", "Corrector de estilo: frases completas y naturales");
    let blocks: Vec<serde_json::Value> = script.blocks.iter().enumerate().map(|(i, b)| serde_json::json!({ "n": i + 1, "bloque": b.name, "voz": b.voz })).collect();
    let all: String = script.blocks.iter().map(|b| b.voz.as_str()).collect::<Vec<_>>().join(" ");
    let problems = prose_problems(&all);
    let res = crate::brain::think(
        db,
        workspace_dir,
        crate::brain::BrainRequest {
            agent_id: "scriptwriter".into(),
            task: crate::brain::TaskKind::Light,
            system: "Eres el editor jefe de guiones que se leen en voz alta, en español latino neutro. Primero revisas la LÓGICA de cada bloque como un espectador exigente: \
                     ¿es verdad?, ¿el consejo resuelve de verdad el problema que se acaba de contar? Si no, cámbialo por uno que sí. No inventes cifras. Después reescribes la voz de cada bloque para que suene como una persona \
                     contándoselo a un amigo: frases COMPLETAS de 6 a 14 palabras, con sujeto y verbo claros, que se entiendan a la primera. Quita relleno, frases cortadas, \
                     palabras rebuscadas, afirmaciones que no se entienden e instrucciones de edición. Si algo no tiene sentido, cámbialo por la idea correcta y concreta. \
                     Conserva la idea, el orden, los números («Error uno») y la palabra del CTA. Cantidad de palabras parecida. \
                     Responde SOLO JSON: {\"bloques\":[{\"n\":1,\"voz\":\"...\"}]}"
                .into(),
            prompt: format!(
                "Título: {title}\nProblemas detectados: {}\nBloques:\n{}",
                if problems.is_empty() { "ninguno grave".into() } else { problems.join(". ") },
                serde_json::Value::from(blocks)
            ),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !res.ok {
        return None;
    }
    let j = crate::brain::extract_json(&res.content)?;
    let mut out = script.clone();
    let mut changed = 0;
    for it in j["bloques"].as_array()? {
        let (Some(n), Some(v)) = (it["n"].as_u64(), it["voz"].as_str()) else { continue };
        let Some(b) = out.blocks.get_mut((n as usize).wrapping_sub(1)) else { continue };
        let v = strip_directions(v);
        let (a, z) = (words(&b.voz).len() as f64, words(&v).len() as f64);
        if z >= 3.0 && z >= a * 0.55 && z <= (a * 1.4).max(a + 6.0) && prose_problems(&v).len() <= prose_problems(&b.voz).len() {
            changed += (b.voz != v) as usize;
            b.voz = v;
        }
    }
    (changed > 0).then_some(out)
}

/// The four templates of the style bible, with how to use each one.
const FORMATS: [(&str, &str); 4] = [
    ("Lista de herramientas", "«N cosas/errores/manías»: gancho con número, 3-4 ítems de ~10 s, giro, CTA y remate"),
    ("Tutorial-truco", "pregunta «¿Sabías que…?», UN truco explicado en 3 pasos numerados que se ven en pantalla, re-gancho y CTA"),
    ("Herramienta nueva", "historia: «¿Qué pasaría si…?», quién o qué lo cambió, el problema, cómo funciona en 3 momentos, re-gancho «lo más brutal» y CTA"),
    ("Humor observacional", "«N cosas que hacen los X»: 3 situaciones cotidianas exageradas con escena cómica cada una, dato sorpresa, conclusión en 3 palabras y CTA"),
];

/// Which template this episode uses: one the title clearly asks for, otherwise the least used in
/// the latest episodes, so the channel does not become an endless list of tools.
fn pick_format(db: &DbPool, title: &str, skill_prompt: &str) -> String {
    let low_prompt = skill_prompt.to_lowercase();
    let available: Vec<&(&str, &str)> = FORMATS.iter().filter(|(n, _)| low_prompt.contains(&n.split([' ', '-']).next().unwrap_or(n).to_lowercase())).collect();
    // "3 mentiras…" is told as a list or as comedy, never as one single trick
    let counted: Vec<&(&str, &str)> = available.iter().filter(|(n, _)| n.starts_with("Lista") || n.starts_with("Humor")).copied().collect();
    let available = if crate::skill_check::promised_items(title).is_some() && !counted.is_empty() { counted } else { available };
    if available.is_empty() {
        return "el de la skill que mejor sirva al tema".into();
    }
    let recent: Vec<String> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT COALESCE(json_extract(script_json, '$.skill.format'), '') FROM projects ORDER BY created_at DESC LIMIT 8")
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    };
    let low = title.to_lowercase();
    let asked = if low.starts_with(|c: char| c.is_ascii_digit()) || low.starts_with("los ") || low.starts_with("las ") {
        "Lista de herramientas"
    } else if low.contains("cómo ") || low.contains("truco") || low.contains("sabías") {
        "Tutorial-truco"
    } else if low.contains("qué pasaría") || low.contains("historia") {
        "Herramienta nueva"
    } else {
        ""
    };
    let uses = |n: &str| recent.iter().enumerate().filter(|(_, f)| f.to_lowercase().contains(&n.to_lowercase())).map(|(i, _)| 9 - i).sum::<usize>();
    let last = recent.first().cloned().unwrap_or_default().to_lowercase();
    let (n, how) = available
        .iter()
        .filter(|(n, _)| available.len() == 1 || !last.contains(&n.to_lowercase()))
        .min_by_key(|(n, _)| uses(n).saturating_sub(if *n == asked { 8 } else { 0 }))
        .copied()
        .unwrap_or(available[0]);
    format!("{n} ({how})")
}

/// The owner's cloned voice speaks at a natural pace (~140 words per minute), slower than the local
/// one: its scripts have fewer words for the same 65–80 seconds.
static UNHURRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn unhurried() -> bool {
    UNHURRIED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Total-word range the skill accepts for the voice of a 60 s reel.
fn word_range(targets: &serde_json::Value) -> (usize, usize) {
    let g = |k: &str| targets.pointer(&format!("/guion/palabras_por_60s/{k}")).and_then(|v| v.as_f64());
    let (min, max) = (g("min").unwrap_or(170.0), g("max").unwrap_or(202.0));
    if unhurried() {
        return (155, 172);
    }
    // The narrators of the reference reels speak at ~207 words/min; a synthetic voice is only clear
    // up to ~160: with these words the episode lasts a little more than a minute.
    (min.round() as usize + 5, (min + 20.0).min(max).round() as usize)
}

/// Asks the writer to shorten every VOZ to its time budget (3 words per second of its block).
fn trim_prompt(text: &str, parsed: &crate::skill_check::ParsedScript) -> String {
    let mut lines = Vec::new();
    for b in &parsed.blocks {
        let budget = b.dur().map(|d| (d * crate::skill_check::PPS).round() as usize).unwrap_or(30);
        let n = b.words();
        let mark = if n > budget { format!("RECORTAR {} palabras", n - budget) } else { "ok".to_string() };
        lines.push(format!("- {}: tiene {n} palabras, máximo {budget} → {mark}", b.name));
    }
    format!(
        "Este guion es demasiado largo para 60 segundos. Recorta cada VOZ hasta su presupuesto sin perder la idea ni el tono. \
         Mantén los mismos bloques, tiempos, VISUAL y TEXTO EN PANTALLA. Frases de 6 a 12 palabras. Devuelve el guion completo en el mismo formato.\n\n\
         PRESUPUESTO POR BLOQUE:\n{}\n\nGUION:\n{text}",
        lines.join("\n")
    )
}

/// The sentence names a problem or a mistake (gets the red X); a tip or a tool does not.
fn sounds_negative(s: &str) -> bool {
    let l = format!(" {} ", s.to_lowercase());
    [
        " no ", " nunca ", " error", " problema", " falla", " fallo", " pierdes", " pierde", " malgast", " olvid", " inventa", " alucina", " peor",
        " roto", " lento", " caro", " riesgo", " sin verificar", " te cuesta", " evita", " deja de", " ignor", " copia", " plagio", " sesgo", " confund",
    ]
    .iter()
    .any(|k| l.contains(k))
}

/// Words that announce an item ("Manía uno.", "El número dos…", "La tercera:").
fn announces_item(s: &str) -> bool {
    let l = s.to_lowercase();
    let w = crate::skill_check::words(s).len();
    w <= 5
        || ["manía", "error", "número", "atajo", "paso", "truco", "herramienta", "la primera", "la segunda", "la tercera", "el siguiente", "el primero", "el segundo", "el tercero", "plugin"]
            .iter()
            .any(|k| l.starts_with(k))
            && w <= 8
}

/// One scene per sentence (a visual beat every ~3 s, plus the pops inside each card), tagged with
/// its block and its role so the art director and the renderer follow the skill (counter on lists,
/// red X on the problem, green ✓ on the solution, CTA box, crash zoom on the punchline).
pub fn scenes_from_script(p: &crate::skill_check::ParsedScript, title: &str, engine: &str) -> Vec<SceneSpec> {
    use crate::skill_check::{sentences, words};
    let pal = palette_for_seed(title_seed(title));
    let humor = p.format.to_lowercase().contains("humor");
    let items_total = p.blocks.iter().filter(|b| b.kind == "item").count();
    let mut item_no = 0;
    let mut out: Vec<SceneSpec> = Vec::new();
    for (bi, b) in p.blocks.iter().enumerate() {
        let mut sents = sentences(&b.voz);
        // a placeholder that survived every rewrite is not read aloud
        sents.retain(|s| !s.contains('[') && !s.to_uppercase().contains("DATO:"));
        // a lone 1-word fragment rides with the next sentence (too short to be a beat of its own)
        let mut merged: Vec<String> = Vec::new();
        for s in sents.drain(..) {
            match merged.last_mut() {
                Some(last) if words(last).len() <= 1 => {
                    last.push(' ');
                    last.push_str(&s);
                }
                _ => merged.push(s),
            }
        }
        if merged.is_empty() {
            continue;
        }
        if b.kind == "item" {
            item_no += 1;
        }
        let has_intro = b.kind == "item" && announces_item(&merged[0]);
        let body = merged.len() - has_intro as usize;
        for (si, s) in merged.iter().enumerate() {
            let role = match b.kind.as_str() {
                "gancho" => "hook",
                "giro" => "giro",
                "cta" => "cta",
                "remate" => "remate",
                "item" if si == 0 && has_intro => "item_intro",
                "item" if humor => "other",
                "item" => {
                    let r = si - has_intro as usize;
                    if body == 1 {
                        "solution"
                    } else if r == 0 && sounds_negative(s) {
                        // red X only when the sentence really names a problem (not on a tip)
                        "problem"
                    } else if r + 1 == body {
                        "benefit"
                    } else {
                        "solution"
                    }
                }
                _ => "other",
            };
            let n = words(s).len();
            out.push(SceneSpec {
                index: out.len() + 1,
                engine: engine.to_string(),
                duration_sec: (n as f64 / crate::skill_check::PPS).max(1.2),
                narration: s.clone(),
                visual_prompt: if b.visual.is_empty() { s.clone() } else { b.visual.clone() },
                camera_motion: "static".into(),
                bg_rgb: pal[bi % 4],
                block: b.name.clone(),
                block_index: bi,
                role: role.into(),
                item_no: if b.kind == "item" { item_no } else { 0 },
                items_total,
                visual_note: b.visual.clone(),
                on_screen: b.texto.clone(),
                ..Default::default()
            });
        }
    }
    out
}

/// Generates Kling clips for the first `clips_per_video` scenes when Kling is enabled.
/// Failures (budget, credentials, timeouts) are logged and the scene keeps its animated still.
pub async fn generate_scene_clips(db: &DbPool, workspace_dir: &Path, title: &str, scenes: &mut [SceneSpec], look: &crate::art_direction::Look) -> Vec<String> {
    let cfg = crate::kling::get_config(db);
    let mut notes = Vec::new();
    let batch = Uuid::new_v4().simple().to_string()[..10].to_string();
    // In the drawn style Kling animates the episode's own first drawing, once it exists (see visuals).
    let drawn = crate::visuals::get_config(db).style == "motion2d";
    let kling_on = cfg.enabled && crate::kling::credentials_set(workspace_dir) && !drawn;
    for scene in scenes.iter_mut().take(if kling_on { cfg.clips_per_video as usize } else { 0 }) {
        let out = workspace_dir.join("clips").join(&batch).join(format!("scene_{}.mp4", scene.index));
        // same drawing style, hero and colours as the rest of the episode
        let prompt = if crate::visuals::get_config(db).style == "motion2d" {
            let idea = if scene.visual_prompt.contains("HERO") { scene.visual_prompt.clone() } else { format!("HERO, {}", scene.visual_prompt) };
            format!("{} The scene is animated with lively character motion and a smooth camera. Topic: {title}", crate::art_direction::illustration_prompt(look, &idea, scene.index as usize, false))
        } else {
            format!(
                "{}. Photorealistic, cinematic lighting, smooth camera motion, no text, no captions, no logos. Topic: {title}",
                scene.visual_prompt.trim_end_matches('.')
            )
        };
        match crate::kling::generate_clip(db, workspace_dir, None, Some(scene.index), &prompt, &out).await {
            Ok(p) => {
                scene.clip_path = Some(p.to_string_lossy().to_string());
                notes.push(format!("kling: scene {} ok", scene.index));
            }
            Err(e) => {
                notes.push(format!("kling: scene {} skipped ({e})", scene.index));
                break; // budget/credential errors would repeat for every scene
            }
        }
    }

    // Phase 5: real stock footage (Pexels) for the scenes Kling did not cover.
    let mcfg = crate::media::get_config(db);
    // The motion-2D (reel) style draws its own scenes; stock footage would break the look.
    if mcfg.stock_clips_enabled && crate::visuals::get_config(db).style != "motion2d" && crate::vault::has_secret(workspace_dir, "pexels_api_key") {
        let mut used_ids = Vec::new();
        let mut fetched = 0;
        for scene in scenes.iter_mut().filter(|s| s.clip_path.is_none()) {
            if fetched >= mcfg.stock_max_per_video {
                break;
            }
            let mut query = crate::media::stock_query(&scene.visual_prompt);
            if query.is_empty() {
                query = crate::media::stock_query(title);
            }
            let out = workspace_dir.join("clips").join(&batch).join(format!("stock_{}.mp4", scene.index));
            match crate::media::fetch_stock_clip(workspace_dir, &query, true, &mut used_ids, &out).await {
                Ok(credit) => {
                    scene.clip_path = Some(out.to_string_lossy().to_string());
                    notes.push(format!("stock: scene {} \"{query}\" — {credit}", scene.index));
                    fetched += 1;
                }
                Err(e) => notes.push(format!("stock: scene {} skipped ({e})", scene.index)),
            }
        }
    }
    notes
}

/// Same, in the shape and with the skill the calendar decided.
#[allow(clippy::too_many_arguments)]
pub async fn produce_for(db: &DbPool, ws: &Path, title: &str, pillar: &str, notes: Option<&str>, wide: bool, skill: &str) -> Result<ProductionProject> {
    let _shape = crate::canvas::Wide::start(wide);
    crate::skills::choose_next(skill);
    run_full_production(db, ws, title, pillar, "es", notes).await
}

/// Full production for one episode: writers' room -> Kling clips -> render (off the async
/// runtime) -> optional Gemini thumbnail. Used by the API and the autonomous loop.
pub async fn run_full_production(
    db: &DbPool,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    language: &str,
    strategy_notes: Option<&str>,
) -> Result<ProductionProject> {
    // Skills take turns: this one leads the whole episode (script, drawings, captions, auditors).
    if crate::knowledge::get_config(db).two_models {
        crate::local_llm::refresh_writer(false).await;
    }
    let turn = crate::skills::begin_turn(db);
    crate::sources::clear();
    crate::tuning::load(db);
    UNHURRIED.store(crate::media::get_config(db).tts_engine == "clone", std::sync::atomic::Ordering::Relaxed);
    if let Some(sk) = turn.as_ref().filter(|s| s.is_sketch()) {
        return crate::comedy::produce(db, workspace_dir, sk, title, pillar, strategy_notes).await;
    }
    if crate::canvas::is_wide() {
        let sk = turn.ok_or_else(|| anyhow::anyhow!("Activa una skill para hacer videos largos"))?;
        return crate::longform::produce(db, workspace_dir, &sk, title, pillar, strategy_notes).await;
    }
    let hw = crate::hardware::detect_hardware(Some(db))?;
    let engine = select_production_engine(&hw);
    crate::operation::checkpoint()?;
    // Pictures come from the local engine; if it lives in another Orivon folder, use it from there.
    crate::operation::stage("Dirección de arte", "Buscando el generador de imágenes");
    if crate::visuals::get_config(db).local_ai_enabled {
        crate::visuals::ensure_image_engine(workspace_dir).await;
    }
    // Every episode gets its own look: drawing style, protagonist, world, palette, type, captions.
    crate::operation::stage("Dirección de arte", "El director creativo inventa un mundo nuevo para este video");
    let has_images = crate::visuals::can_illustrate(db, workspace_dir);
    let mut look = crate::art_direction::design(db, workspace_dir, title, &format!("@{}", crate::brand::handle()), has_images).await;
    crate::motion2d::set_theme(Some(look.theme.clone()));
    crate::operation::checkpoint()?;
    if language == "es" {
        crate::sources::read_about(db, workspace_dir, title).await;
        crate::operation::checkpoint()?;
    }
    crate::operation::stage("Guion", "Guionista y crítico escribiendo");
    let notes = format!("{}\n{}", strategy_notes.unwrap_or(""), crate::sources::text(2_400));
    let draft = draft_scenes_with_ai(db, workspace_dir, title, pillar, engine, language, Some(&notes)).await;
    crate::operation::checkpoint()?;
    let mut scenes = draft
        .as_ref()
        .map(|d| d.scenes.clone())
        .unwrap_or_else(|| build_unique_fallback_scenes(title, engine, language));
    // The voice goes first: the drawings are then animated for exactly as long as each line lasts.
    let project_id = new_project_id();
    let media_cfg = media_for_episode(db);
    crate::operation::stage("Voz", if media_cfg.tts_engine == "clone" { "Narrando con tu voz" } else { "Narrando el guion" });
    let voice = {
        let (ws2, id2, t2, sc2, l2, mc2) = (workspace_dir.to_path_buf(), project_id.clone(), title.to_string(), scenes.clone(), language.to_string(), media_cfg.clone());
        crate::visuals::unload_ollama().await;
        tokio::task::spawn_blocking(move || record_voice(&ws2, &id2, &t2, &sc2, &l2, &mc2)).await??
    };
    for (sc, d) in scenes.iter_mut().zip(&voice.durations) {
        sc.duration_sec = *d;
    }
    crate::operation::checkpoint()?;
    crate::operation::stage("Escenas", "Director de arte y animación de escenas");
    let mut clip_notes = generate_scene_clips(db, workspace_dir, title, &mut scenes, &look).await;
    clip_notes.extend(crate::sources::titles().into_iter().map(|t| format!("source: {t}")));
    clip_notes.extend(crate::visuals::fetch_scene_images(db, workspace_dir, title, &mut scenes, &look).await);
    if media_cfg.tts_engine == "clone" && !voice.report.tts_engine.starts_with("clone") {
        clip_notes.push(format!("voz: tu voz no se pudo usar ({}); se narró con la voz local", crate::voiceclone::last_error().unwrap_or_default()));
    }
    crate::operation::checkpoint()?;
    crate::operation::stage("Voz y montaje", "Subtítulos, música y render final");

    let (db2, ws2, title2, pillar2, lang2) =
        (db.clone(), workspace_dir.to_path_buf(), title.to_string(), pillar.to_string(), language.to_string());
    let draft2 = draft.clone();
    // as it was really rendered (the layout changes when no picture could be made)
    look.theme = crate::motion2d::theme();
    look.composition = look.theme.composition.clone();
    let look_json = serde_json::to_value(&look)?;
    let proj = tokio::task::spawn_blocking(move || {
        produce_episode_recorded(&db2, &hw, &ws2, &title2, &pillar2, &lang2, Some(scenes), draft2.as_ref(), &clip_notes, Some(&look_json), &project_id, Some(voice), &media_cfg)
    })
    .await??;

    // The rendered thumbnail already carries the hook text; Gemini only replaces it when text is off.
    if let Some(ref thumb) = proj.thumbnail_path.as_ref().filter(|_| !crate::media::get_config(db).thumbnail_text) {
        let _ = crate::gemini_images::generate_image_if_enabled(
            db,
            workspace_dir,
            &format!("Cinematic 16:9 scientific visual thumbnail, no text: {title}"),
            "16:9",
            Path::new(thumb),
        )
        .await;
    }
    Ok(proj)
}

pub fn produce_episode(
    db: &DbPool,
    hw: &HardwareSnapshot,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    language: &str,
) -> Result<ProductionProject> {
    produce_episode_with_scenes(db, hw, workspace_dir, title, pillar, language, None, None, &[], None)
}

pub fn produce_episode_with_scenes(
    db: &DbPool,
    hw: &HardwareSnapshot,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    language: &str,
    custom_scenes: Option<Vec<SceneSpec>>,
    draft: Option<&ScriptDraft>,
    clip_notes: &[String],
    look: Option<&serde_json::Value>,
) -> Result<ProductionProject> {
    let media_cfg = media_for_episode(db);
    produce_episode_recorded(db, hw, workspace_dir, title, pillar, language, custom_scenes, draft, clip_notes, look, &new_project_id(), None, &media_cfg)
}

pub fn new_project_id() -> String {
    format!("proj_{}", &Uuid::new_v4().simple().to_string()[..10])
}

/// The media settings of the owner with what the company has learned (music level).
pub fn media_for_episode(db: &DbPool) -> crate::media::MediaConfig {
    let mut c = crate::media::get_config(db);
    let t = crate::tuning::get(db);
    if (t.music - crate::tuning::Tuning::default().music).abs() > 0.001 {
        c.music_volume = t.music;
    }
    c
}

/// Same, with the voice already recorded (see `record_voice`).
#[allow(clippy::too_many_arguments)]
pub fn produce_episode_recorded(
    db: &DbPool,
    hw: &HardwareSnapshot,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    language: &str,
    custom_scenes: Option<Vec<SceneSpec>>,
    draft: Option<&ScriptDraft>,
    clip_notes: &[String],
    look: Option<&serde_json::Value>,
    project_id: &str,
    voice: Option<VoiceTake>,
    media_cfg: &crate::media::MediaConfig,
) -> Result<ProductionProject> {
    seed_vektorlab_brand_memory(db)?;
    let project_id = project_id.to_string();
    let engine = select_production_engine(hw).to_string();

    let scenes = match custom_scenes {
        Some(sc) if !sc.is_empty() => sc,
        _ => build_unique_fallback_scenes(title, &engine, language),
    };

    let total_dur: f64 = scenes.iter().map(|s| s.duration_sec).sum();
    let hook_words = scenes[0].narration.split_whitespace().count();
    let viral_prediction_score = estimate_viral_potential(hook_words, scenes.len(), total_dur);

    let (mp4, thumb_png, srt_file, audio_wav, audio_report, synced, windows) =
        render_project_media(workspace_dir, &project_id, title, &scenes, language, &hw.video_hw_encode, &media_cfg, crate::visuals::get_config(db).brand_grade, voice)?;
    // the storyboard keeps the real (voice-synced) durations
    let scenes = synced;

    let script = serde_json::json!({
        "brand": crate::brand::name(),
        "title": title,
        "pillar": pillar,
        "language": language,
        "characters": ["Vektor", "Nova"],
        "hook": scenes[0].narration,
        "scenes": scenes,
        // Set by the critic (accuracy_risk); nothing is marked verified without a review.
        "fact_check_status": draft
            .and_then(|d| d.critic.as_ref())
            .and_then(|c| c.get("accuracy_risk").and_then(|r| r.as_str()))
            .map(|r| format!("critic_accuracy_risk_{r}"))
            .unwrap_or_else(|| "unreviewed".into()),
        "writer": draft.map(|d| d.writer.clone()),
        "critic": draft.and_then(|d| d.critic.clone()),
        "critic_provider": draft.and_then(|d| d.critic_provider.clone()),
        "rewrites": draft.map(|d| d.rewrites).unwrap_or(0),
        "skill": draft.and_then(|d| d.skill.clone()),
        "kling": clip_notes,
        "look": look
    });

    let timeline = serde_json::json!({
        "schema_version": "1.0.0",
        "project_id": project_id,
        "version": 1,
        "aspect_ratio": crate::canvas::name(),
        "width": crate::canvas::dims().0,
        "height": crate::canvas::dims().1,
        "fps": 30,
        "audio_master_lufs": -14.0,
        "audio_mix_report": audio_report,
        "voice_windows": windows,
        "tracks": [
            {"kind": "video", "engine": engine, "clips": scenes.len()},
            {"kind": "voice", "provider": audio_report.tts_engine, "language": language},
            {"kind": "music_sfx", "ducking_db": -12},
            {"kind": "subtitles", "safe_zone": "mobile_and_desktop"}
        ]
    });

    let now = Utc::now().to_rfc3339();
    let project = ProductionProject {
        id: project_id.clone(),
        title: title.to_string(),
        niche: pillar.to_string(),
        pillar: pillar.to_string(),
        language: language.to_string(),
        script,
        storyboard: scenes,
        timeline,
        video_16_9_path: crate::canvas::is_wide().then(|| mp4.to_string_lossy().to_string()),
        video_9_16_path: (!crate::canvas::is_wide()).then(|| mp4.to_string_lossy().to_string()),
        thumbnail_path: Some(thumb_png.to_string_lossy().to_string()),
        subtitle_path: Some(srt_file.to_string_lossy().to_string()),
        audio_path: Some(audio_wav.to_string_lossy().to_string()),
        viral_prediction_score,
        status: "rendered_pending_qa".into(),
        regen_count: 0,
        created_at: now.clone(),
        updated_at: now,
    };

    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO projects
        (id, title, niche, pillar, language, script_json, storyboard_json, timeline_json,
         video_16_9_path, video_9_16_path, thumbnail_path, subtitle_path, audio_path, viral_prediction_score, status, regen_count, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
        params![
            project.id, project.title, project.niche, project.pillar, project.language,
            serde_json::to_string(&project.script)?, serde_json::to_string(&project.storyboard)?,
            serde_json::to_string(&project.timeline)?, project.video_16_9_path, project.video_9_16_path,
            project.thumbnail_path, project.subtitle_path, project.audio_path, project.viral_prediction_score,
            project.status, project.regen_count, project.created_at, project.updated_at,
        ],
    )?;
    Ok(project)
}

/// Made for a wide screen (YouTube) and not for a phone.
pub fn is_wide_project(p: &ProductionProject) -> bool {
    p.video_16_9_path.is_some() && p.video_9_16_path.is_none()
}

pub fn rerender_project(
    db: &DbPool,
    workspace_dir: &Path,
    project_id: &str,
    updated_scenes: Vec<SceneSpec>,
) -> Result<ProductionProject> {
    rerender_with(db, workspace_dir, project_id, updated_scenes, None, None)
}

/// Same, with the scenes and the voice already made (sketches perform their dialogue again).
pub fn rerender_with(
    db: &DbPool,
    workspace_dir: &Path,
    project_id: &str,
    updated_scenes: Vec<SceneSpec>,
    ready: Option<VoiceTake>,
    music: Option<PathBuf>,
) -> Result<ProductionProject> {
    let existing = list_projects(db)?
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| anyhow::anyhow!("Project not found"))?;
    anyhow::ensure!(!updated_scenes.is_empty(), "Scenes cannot be empty");
    // captions and colours of the episode, not the ones of the last production
    let look: Option<crate::art_direction::Look> = existing.script.get("look").and_then(|l| serde_json::from_value(l.clone()).ok());
    crate::motion2d::set_theme(look.map(|l| l.theme));

    // in the shape it was made
    let _shape = crate::canvas::Wide::start(is_wide_project(&existing));
    crate::tuning::load(db);
    let mut media_cfg = media_for_episode(db);
    let mut updated_scenes = updated_scenes;
    let take = match ready {
        Some(t) => {
            media_cfg.music_enabled = music.is_some();
            media_cfg.music_file = music;
            t
        }
        None => {
            let t = record_voice(workspace_dir, project_id, &existing.title, &updated_scenes, &existing.language, &media_cfg)?;
            for (sc, d) in updated_scenes.iter_mut().zip(&t.durations) {
                sc.duration_sec = *d;
            }
            crate::visuals::redraw_cards(workspace_dir, &mut updated_scenes);
            t
        }
    };

    let hw_encoders = crate::hardware::detect_hardware(Some(db))
        .map(|h| h.video_hw_encode)
        .unwrap_or_default();
    let (mp4, thumb_png, srt_file, audio_wav, audio_report, updated_scenes, windows) =
        render_project_media(workspace_dir, project_id, &existing.title, &updated_scenes, &existing.language, &hw_encoders, &media_cfg, crate::visuals::get_config(db).brand_grade, Some(take))?;

    let mut timeline = existing.timeline.clone();
    if let Some(obj) = timeline.as_object_mut() {
        let ver = obj.get("version").and_then(|v| v.as_i64()).unwrap_or(1) + 1;
        obj.insert("version".into(), serde_json::json!(ver));
        obj.insert("audio_mix_report".into(), serde_json::to_value(&audio_report)?);
        obj.insert("voice_windows".into(), serde_json::to_value(&windows)?);
    }

    let now = Utc::now().to_rfc3339();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE projects SET storyboard_json = ?1, timeline_json = ?2, video_16_9_path = ?3,
             video_9_16_path = ?4, thumbnail_path = ?5, subtitle_path = ?6, audio_path = ?7,
             status = 'rendered_pending_qa', updated_at = ?8 WHERE id = ?9",
            params![
                serde_json::to_string(&updated_scenes)?,
                serde_json::to_string(&timeline)?,
                crate::canvas::is_wide().then(|| mp4.to_string_lossy().to_string()),
                (!crate::canvas::is_wide()).then(|| mp4.to_string_lossy().to_string()),
                thumb_png.to_string_lossy().to_string(),
                srt_file.to_string_lossy().to_string(),
                audio_wav.to_string_lossy().to_string(),
                &now,
                project_id,
            ],
        )?;
    }

    list_projects(db)?
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| anyhow::anyhow!("Project lost after update"))
}

/// Test-mode ("Modo prueba") episodes: produced only to train the company, never published.
/// Studio treatment of the voice: no rumble, less boxiness, more presence and an even level.
const VOICE_CHAIN: &str = "highpass=f=75,equalizer=f=300:t=q:w=1:g=-2,equalizer=f=3600:t=q:w=1.1:g=2.5,acompressor=threshold=-21dB:ratio=2.6:attack=6:release=110:makeup=1.6";
/// Final loudness: -14 LUFS integrated (what YouTube/TikTok/Instagram normalise to and what the
/// reference reels measure), true peak under -1.5 dBTP.
const LOUDNORM: &str = "loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000";

pub fn is_demo(db: &DbPool, project_id: &str) -> bool {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT demo FROM projects WHERE id = ?1", [project_id], |r| r.get::<_, i64>(0)).map(|d| d == 1).unwrap_or(false)
}

pub fn set_demo(db: &DbPool, project_id: &str, demo: bool) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute("UPDATE projects SET demo = ?2 WHERE id = ?1", rusqlite::params![project_id, demo as i64])?;
    Ok(())
}

pub fn list_projects(db: &DbPool) -> Result<Vec<ProductionProject>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, title, niche, pillar, language, script_json, storyboard_json, timeline_json,
                video_16_9_path, video_9_16_path, thumbnail_path, subtitle_path, audio_path,
                viral_prediction_score, status, regen_count, created_at, updated_at
         FROM projects ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ProductionProject {
            id: r.get(0)?,
            title: r.get(1)?,
            niche: r.get(2)?,
            pillar: r.get(3)?,
            language: r.get(4)?,
            script: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(serde_json::json!({})),
            storyboard: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
            timeline: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(serde_json::json!({})),
            video_16_9_path: r.get(8)?,
            video_9_16_path: r.get(9)?,
            thumbnail_path: r.get(10)?,
            subtitle_path: r.get(11)?,
            audio_path: r.get(12)?,
            viral_prediction_score: r.get(13)?,
            status: r.get(14)?,
            regen_count: r.get(15)?,
            created_at: r.get(16)?,
            updated_at: r.get(17)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows { out.push(r?); }
    Ok(out)
}

#[cfg(test)]
mod script_lab {
    /// Writes scripts with the local AI, without drawing: ORIVON_LAB_WS=<data folder> ORIVON_LAB_TITLES="a|b".
    #[tokio::test]
    #[ignore]
    async fn lab_scripts() {
        let ws = std::path::PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let db = crate::db::open_database(&ws.join("orivon.db")).unwrap();
        let sk = crate::skills::primary(&db).expect("primary skill");
        for title in std::env::var("ORIVON_LAB_TITLES").unwrap().split('|') {
            let t = std::time::Instant::now();
            let Some(d) = super::draft_with_skill(&db, &ws, &sk, title, "curiosidades", "local", None).await else {
                println!("== {title}: SIN GUION");
                continue;
            };
            let s = d.skill.unwrap();
            println!("== {title} · {} s · {} · crítico {} · skill {} · {} palabras", t.elapsed().as_secs(), s["format"], d.critic.map(|c| c["score"].to_string()).unwrap_or_default(), s["report"]["score"], s["report"]["words"]);
            for c in s["report"]["checks"].as_array().unwrap().iter().filter(|c| c["verdict"] == "fuera") {
                println!("   fuera: {} = {}", c["metric"], c["value"]);
            }
            for b in s["parsed"]["blocks"].as_array().unwrap() {
                println!("   {} · {}", b["name"].as_str().unwrap_or(""), b["voz"].as_str().unwrap_or(""));
            }
        }
    }
}
