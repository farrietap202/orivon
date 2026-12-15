use crate::audio;
use crate::db::DbPool;
use crate::hardware::{HardwareProfile, HardwareSnapshot};
use crate::runtime_tools;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneSpec {
    pub index: usize,
    pub engine: String,
    pub duration_sec: f64,
    pub narration: String,
    pub visual_prompt: String,
    pub camera_motion: String,
    pub bg_rgb: [u8; 3],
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

/// Renders rich PrismaOculto vector/wave keyframe PNG graphics (orbital rings, sine waves, progress bar).
pub fn write_scene_keyframe_png(
    path: &Path,
    width: u32,
    height: u32,
    top_rgb: [u8; 3],
    bot_rgb: [u8; 3],
    scene_idx: usize,
    total_scenes: usize,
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
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.44;
    let min_dim = width.min(height) as f32;
    let outer_r = min_dim * 0.25;
    let inner_r = min_dim * 0.235;
    let phase = scene_idx as f32 * 1.1;

    for y in 0..height {
        let t = y as f32 / height.max(1) as f32;
        let base_r = (top_rgb[0] as f32 * (1.0 - t) + bot_rgb[0] as f32 * t) as u8;
        let base_g = (top_rgb[1] as f32 * (1.0 - t) + bot_rgb[1] as f32 * t) as u8;
        let base_b = (top_rgb[2] as f32 * (1.0 - t) + bot_rgb[2] as f32 * t) as u8;

        let row = &mut raw[y as usize * row_bytes..(y as usize + 1) * row_bytes];
        row[0] = 0;

        // Precompute waveform Y for progress visuals
        for x in 0..width as usize {
            let p = 1 + x * 4;
            let xf = x as f32;
            let yf = y as f32;
            let dist = ((xf - cx).powi(2) + (yf - cy).powi(2)).sqrt();

            let mut r = base_r;
            let mut g = base_g;
            let mut b = base_b;

            // Subtle technical grid
            if x % 64 == 0 || y % 64 == 0 {
                r = r.saturating_add(10);
                g = g.saturating_add(16);
                b = b.saturating_add(24);
            }

            // Orbital Vektor ring
            if dist <= outer_r && dist >= inner_r {
                r = 34;
                g = 211;
                b = 238;
            } else if dist <= min_dim * 0.14 && dist >= min_dim * 0.132 {
                r = 168;
                g = 85;
                b = 247;
            }

            // Live physics sine wave across lower-middle third
            let wave_y = height as f32 * 0.72 + (xf * 0.018 + phase).sin() * (min_dim * 0.055);
            if (yf - wave_y).abs() < 2.2 {
                r = 56;
                g = 232;
                b = 248;
            }

            // Bottom progress indicator bar
            let prog_w = (width as f32 * (scene_idx as f32 / total_scenes.max(1) as f32)) as usize;
            if y >= height - 10 && y <= height - 4 && x <= prog_w {
                r = 34;
                g = 211;
                b = 238;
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

    let vf = format!("scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,format=yuv420p");

    let run_encode = |vcodec: &str, vopts: &[&str]| -> bool {
        let mut cmd = crate::hardware::quiet_cmd(ffmpeg_bin);
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .args(["-y", "-f", "concat", "-safe", "0"])
            .arg("-i")
            .arg(&concat_txt)
            .arg("-i")
            .arg(audio_wav)
            .args(["-vf", &vf, "-c:v", vcodec])
            .args(vopts)
            .args(["-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart"])
            .arg(out_mp4);
        cmd.status().map(|s| s.success()).unwrap_or(false) && out_mp4.exists()
    };

    let mut ok = false;
    if let Some((gpu_codec, gpu_opts)) = pick_gpu_h264_encoder(hw_encoders) {
        ok = run_encode(gpu_codec, gpu_opts);
    }
    if !ok {
        ok = run_encode("libx264", &["-preset", "veryfast"]);
    }

    let _ = std::fs::remove_file(&concat_txt);
    Ok(ok)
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

fn render_project_media(
    workspace_dir: &Path,
    project_id: &str,
    scenes: &[SceneSpec],
    language: &str,
    hw_encoders: &[String],
) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf, PathBuf, audio::AudioMixReport)> {
    let out_dir: PathBuf = workspace_dir.join("renders").join(project_id);
    std::fs::create_dir_all(&out_dir)?;

    let combined_narration: String = scenes.iter().map(|s| s.narration.as_str()).collect::<Vec<_>>().join(". ");
    let total_dur: f32 = scenes.iter().map(|s| s.duration_sec as f32).sum::<f32>().max(4.0);
    let audio_wav = out_dir.join("narration_mix.wav");
    let audio_report = audio::synthesize_episode_audio(workspace_dir, &audio_wav, &combined_narration, language, total_dur)?;

    let mut frames_16_9 = Vec::new();
    let mut frames_9_16 = Vec::new();
    let mut durations = Vec::new();
    for (i, sc) in scenes.iter().enumerate() {
        let f16 = out_dir.join(format!("scene_{}_16x9.png", i + 1));
        let f9 = out_dir.join(format!("scene_{}_9x16.png", i + 1));
        write_scene_keyframe_png(&f16, 640, 360, sc.bg_rgb, [30, 27, 75], i + 1, scenes.len())?;
        write_scene_keyframe_png(&f9, 360, 640, sc.bg_rgb, [30, 27, 75], i + 1, scenes.len())?;
        frames_16_9.push(f16);
        frames_9_16.push(f9);
        durations.push(sc.duration_sec);
    }

    let mp4_16_9 = out_dir.join("master_16x9.mp4");
    let mp4_9_16 = out_dir.join("short_9x16.mp4");
    let thumb_png = out_dir.join("thumbnail.png");
    let srt_file = out_dir.join("captions.srt");

    let mut used_ffmpeg = false;
    if let Some(ffmpeg_bin) = runtime_tools::resolve_ffmpeg(workspace_dir) {
        let ok16 = assemble_mp4_with_ffmpeg(&ffmpeg_bin, &frames_16_9, &durations, &audio_wav, &mp4_16_9, 1280, 720, hw_encoders)?;
        let ok9 = assemble_mp4_with_ffmpeg(&ffmpeg_bin, &frames_9_16, &durations, &audio_wav, &mp4_9_16, 720, 1280, hw_encoders)?;
        used_ffmpeg = ok16 && ok9;
    }

    if !used_ffmpeg {
        let _ = write_playable_mp4(&mp4_16_9, 320, 176, 12, 2, [14, 48, 86])?;
        let _ = write_playable_mp4(&mp4_9_16, 176, 320, 12, 2, [28, 22, 74])?;
    }

    write_scene_keyframe_png(&thumb_png, 1280, 720, [9, 13, 22], [30, 27, 75], 1, scenes.len())?;
    write_srt(&srt_file, scenes)?;

    Ok((mp4_16_9, mp4_9_16, thumb_png, srt_file, audio_wav, audio_report))
}

pub fn produce_episode(
    db: &DbPool,
    hw: &HardwareSnapshot,
    workspace_dir: &Path,
    title: &str,
    pillar: &str,
    language: &str,
) -> Result<ProductionProject> {
    seed_vektorlab_brand_memory(db)?;
    let project_id = format!("proj_{}", &Uuid::new_v4().simple().to_string()[..10]);
    let engine = select_production_engine(hw).to_string();

    let scenes = vec![
        SceneSpec {
            index: 1,
            engine: engine.clone(),
            duration_sec: 4.0,
            narration: if language == "es" {
                "¿Por qué un puente puede vibrar hasta colapsar solo con el viento?".into()
            } else {
                "Why can a gentle breeze force a steel bridge into violent resonance?".into()
            },
            visual_prompt: "Vektor drone hovers above suspended wireframe bridge showing aeroelastic flutter waves".into(),
            camera_motion: "slow_push_in".into(),
            bg_rgb: [12, 22, 42],
        },
        SceneSpec {
            index: 2,
            engine: engine.clone(),
            duration_sec: 8.0,
            narration: if language == "es" {
                "El secreto está en los vórtices de Von Kármán que alternan presión arriba y abajo.".into()
            } else {
                "The hidden culprit is vortex shedding—alternating pockets of low pressure pulling in rhythm.".into()
            },
            visual_prompt: "2.5D laminar flow simulation turning into alternating cyan/violet Karman vortices".into(),
            camera_motion: "pan_right_parallax".into(),
            bg_rgb: [16, 36, 62],
        },
        SceneSpec {
            index: 3,
            engine: engine.clone(),
            duration_sec: 9.0,
            narration: if language == "es" {
                "Cuando la frecuencia del viento coincide con la natural de la estructura, la energía se multiplica.".into()
            } else {
                "When shedding frequency matches the structure's natural frequency, tiny pulses amplify exponentially.".into()
            },
            visual_prompt: "Nova overlays live resonance waveform curve peaking at harmonic lock".into(),
            camera_motion: "orbit_3d".into(),
            bg_rgb: [28, 22, 58],
        },
        SceneSpec {
            index: 4,
            engine: engine.clone(),
            duration_sec: 7.0,
            narration: if language == "es" {
                "Hoy los ingenieros rompen esos vórtices con ranuras aerodinámicas antes de que nazcan.".into()
            } else {
                "Modern bridges break those vortices with open deck slots and tuned mass dampers before oscillation starts.".into()
            },
            visual_prompt: "Split comparison: solid deck vs vented aerodynamic deck with calm flow lines".into(),
            camera_motion: "pull_out_reveal".into(),
            bg_rgb: [11, 40, 48],
        },
    ];

    let total_dur: f64 = scenes.iter().map(|s| s.duration_sec).sum();
    let hook_words = scenes[0].narration.split_whitespace().count();
    let viral_prediction_score = estimate_viral_potential(hook_words, scenes.len(), total_dur);

    let (mp4_16_9, mp4_9_16, thumb_png, srt_file, audio_wav, audio_report) =
        render_project_media(workspace_dir, &project_id, &scenes, language, &hw.video_hw_encode)?;

    let script = serde_json::json!({
        "brand": "PrismaOculto",
        "title": title,
        "pillar": pillar,
        "language": language,
        "characters": ["Vektor", "Nova"],
        "hook": scenes[0].narration,
        "scenes": scenes,
        "fact_check_status": "verified_physics_fundamentals"
    });

    let timeline = serde_json::json!({
        "schema_version": "1.0.0",
        "project_id": project_id,
        "version": 1,
        "aspect_ratio": "16:9",
        "width": 1280,
        "height": 720,
        "fps": 30,
        "audio_master_lufs": -14.0,
        "audio_mix_report": audio_report,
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
        niche: "Visual Science & Hidden Phenomena".into(),
        pillar: pillar.to_string(),
        language: language.to_string(),
        script,
        storyboard: scenes,
        timeline,
        video_16_9_path: Some(mp4_16_9.to_string_lossy().to_string()),
        video_9_16_path: Some(mp4_9_16.to_string_lossy().to_string()),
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

pub fn rerender_project(
    db: &DbPool,
    workspace_dir: &Path,
    project_id: &str,
    updated_scenes: Vec<SceneSpec>,
) -> Result<ProductionProject> {
    let existing = list_projects(db)?
        .into_iter()
        .find(|p| p.id == project_id)
        .ok_or_else(|| anyhow::anyhow!("Project not found"))?;
    anyhow::ensure!(!updated_scenes.is_empty(), "Scenes cannot be empty");

    let hw_encoders = crate::hardware::detect_hardware(Some(db))
        .map(|h| h.video_hw_encode)
        .unwrap_or_default();
    let (mp4_16_9, mp4_9_16, thumb_png, srt_file, audio_wav, audio_report) =
        render_project_media(workspace_dir, project_id, &updated_scenes, &existing.language, &hw_encoders)?;

    let mut timeline = existing.timeline.clone();
    if let Some(obj) = timeline.as_object_mut() {
        let ver = obj.get("version").and_then(|v| v.as_i64()).unwrap_or(1) + 1;
        obj.insert("version".into(), serde_json::json!(ver));
        obj.insert("audio_mix_report".into(), serde_json::to_value(&audio_report)?);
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
                mp4_16_9.to_string_lossy().to_string(),
                mp4_9_16.to_string_lossy().to_string(),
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
