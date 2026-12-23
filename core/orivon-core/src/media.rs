//! Phase 5 — video quality: neural voice, real stock footage, dynamic captions, music, thumbnails.
//!
//! - **Piper** (rhasspy/piper, MIT): local neural TTS, fast on CPU. Downloaded on demand into
//!   `<data>/bin/piper` with pinned SHA-256 for the binary bundle and every voice.
//!   Narration is synthesized scene by scene, so each scene lasts exactly as long as its line.
//! - **Pexels** (free API key, free-to-use license): real stock clips for scenes Kling does not cover.
//! - **Captions**: ASS karaoke-style chunks (2–3 words, pop-in) timed from the real voice lengths.
//! - **Music**: a track from `<data>/music` mixed under the voice with sidechain ducking.
//! - **Thumbnail**: a frame of the episode with the hook in large type.
use crate::db::DbPool;
use crate::{security, vault};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    /// auto = Piper if installed, otherwise the OS voice. piper | os force one.
    pub tts_engine: String,
    pub piper_voice: String,
    /// Piper length_scale: < 1 speaks faster. Below ~0.9 words start to be hard to understand.
    pub speech_length_scale: f64,
    pub karaoke_captions: bool,
    pub music_enabled: bool,
    pub music_volume: f64,
    pub stock_clips_enabled: bool,
    pub stock_max_per_video: u32,
    pub thumbnail_text: bool,
    /// Captions at the top of the frame (short-form reel style) instead of the bottom.
    pub caption_top: bool,
    /// Small brand name in the top corner of the burned-in captions layer.
    pub brand_watermark: bool,
    /// Music composed for this episode, used instead of a track of the owner's folder.
    #[serde(skip)]
    pub music_file: Option<PathBuf>,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            tts_engine: "auto".into(),
            // recognised with more confidence than the "claude" voice in our listening tests
            piper_voice: "es_MX-ald-medium".into(),
            speech_length_scale: 0.93,
            karaoke_captions: true,
            music_enabled: true,
            music_volume: 0.22,
            stock_clips_enabled: true,
            stock_max_per_video: 4,
            thumbnail_text: true,
            caption_top: true,
            brand_watermark: true,
            music_file: None,
        }
    }
}

pub fn get_config(db: &DbPool) -> MediaConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT media_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    let mut c: MediaConfig = serde_json::from_str(&raw).unwrap_or_default();
    // older versions let the skill auditor speed the voice up to 0.72: words became unintelligible
    if c.speech_length_scale < MIN_LENGTH_SCALE {
        c.speech_length_scale = MediaConfig::default().speech_length_scale;
        // that config never chose its voice by hand after the fix: move it to the clearer one
        if c.piper_voice == "es_MX-claude-high" {
            c.piper_voice = MediaConfig::default().piper_voice;
        }
    }
    c
}

/// Fastest pace at which the voice stays clear.
pub const MIN_LENGTH_SCALE: f64 = 0.90;

pub fn set_config(db: &DbPool, cfg: &MediaConfig, actor: &str) -> Result<MediaConfig> {
    let mut c = cfg.clone();
    if !["auto", "clone", "piper", "os"].contains(&c.tts_engine.as_str()) {
        c.tts_engine = "auto".into();
    }
    if voice(&c.piper_voice).is_none() {
        c.piper_voice = MediaConfig::default().piper_voice;
    }
    c.speech_length_scale = c.speech_length_scale.clamp(MIN_LENGTH_SCALE, 1.3);
    c.music_volume = c.music_volume.clamp(0.0, 0.6);
    c.stock_max_per_video = c.stock_max_per_video.min(8);
    // the slider of the owner is also what the learning starts from
    if actor == "owner" && (c.music_volume - get_config(db).music_volume).abs() > 0.004 {
        crate::tuning::set_value(db, "music", c.music_volume);
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET media_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_media_config", "media", true, &serde_json::to_string(&c)?)?;
    Ok(c)
}

// ---------------------------------------------------------------------------------------------
// Piper neural TTS
// ---------------------------------------------------------------------------------------------

pub struct PiperVoice {
    pub id: &'static str,
    pub language: &'static str,
    pub label: &'static str,
    pub onnx_url: &'static str,
    pub onnx_sha256: &'static str,
    pub json_url: &'static str,
    pub json_sha256: &'static str,
}

const HF: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0";

pub const VOICES: &[PiperVoice] = &[
    PiperVoice {
        id: "es_MX-claude-high",
        language: "es",
        label: "Español (México) — Claude, alta calidad",
        onnx_url: "es/es_MX/claude/high/es_MX-claude-high.onnx",
        onnx_sha256: "3ef40a71ea63852cd8ab7e6fa7d2ecdcfa67a0b47c9c48e3f10e02ee02083ea0",
        json_url: "es/es_MX/claude/high/es_MX-claude-high.onnx.json",
        json_sha256: "1afc81f703c0e4cb3b4d7c0dca096b8b54a98806807f0170cf5eb5557723c12d",
    },
    PiperVoice {
        id: "es_MX-ald-medium",
        language: "es",
        label: "Español (México) — Ald",
        onnx_url: "es/es_MX/ald/medium/es_MX-ald-medium.onnx",
        onnx_sha256: "019b3803293c93e34a206dd2e53a3889209a514e786fd7144f7b70196c579b63",
        json_url: "es/es_MX/ald/medium/es_MX-ald-medium.onnx.json",
        json_sha256: "efab736e62e5321dd5d063d1b46e63c59ce655419816355b81d025c1a8d6b03c",
    },
    PiperVoice {
        id: "es_ES-davefx-medium",
        language: "es",
        label: "Español (España) — Davefx",
        onnx_url: "es/es_ES/davefx/medium/es_ES-davefx-medium.onnx",
        onnx_sha256: "6658b03b1a6c316ee4c265a9896abc1393353c2d9e1bca7d66c2c442e222a917",
        json_url: "es/es_ES/davefx/medium/es_ES-davefx-medium.onnx.json",
        json_sha256: "0e0dda87c732f6f38771ff274a6380d9252f327dca77aa2963d5fbdf9ec54842",
    },
    PiperVoice {
        id: "en_US-lessac-medium",
        language: "en",
        label: "English (US) — Lessac",
        onnx_url: "en/en_US/lessac/medium/en_US-lessac-medium.onnx",
        onnx_sha256: "5efe09e69902187827af646e1a6e9d269dee769f9877d17b16b1b46eeaaf019f",
        json_url: "en/en_US/lessac/medium/en_US-lessac-medium.onnx.json",
        json_sha256: "efe19c417bed055f2d69908248c6ba650fa135bc868b0e6abb3da181dab690a0",
    },
];

pub fn voice(id: &str) -> Option<&'static PiperVoice> {
    VOICES.iter().find(|v| v.id == id)
}

/// (url, sha256) of the Piper bundle for this OS/arch.
fn piper_bundle() -> Option<(&'static str, &'static str)> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some((
            "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip",
            "f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea",
        ))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some((
            "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_macos_aarch64.tar.gz",
            "6b1eb03b3735946cb35216e063e7eebcc33a6bbf5dd96ec0217959bf1cdcb0cc",
        ))
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some((
            "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_macos_x64.tar.gz",
            "ced85c0a3df13945b1e623b878a48fdc2854d5c485b4b67f62857cf551deaf8b",
        ))
    } else {
        None
    }
}

fn piper_dir(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join("bin").join("piper")
}

pub fn piper_exe(workspace_dir: &Path) -> Option<PathBuf> {
    let p = piper_dir(workspace_dir).join(if cfg!(windows) { "piper.exe" } else { "piper" });
    p.exists().then_some(p)
}

fn voice_path(workspace_dir: &Path, id: &str) -> PathBuf {
    workspace_dir.join("voices").join(format!("{id}.onnx"))
}

pub fn voice_installed(workspace_dir: &Path, id: &str) -> bool {
    let p = voice_path(workspace_dir, id);
    p.exists() && p.with_extension("onnx.json").exists()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

async fn download_verified(url: &str, sha256: &str) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .user_agent("Orivon-RuntimeInstaller/0.2")
        .timeout(Duration::from_secs(900))
        .build()?;
    let bytes = client.get(url).send().await?.error_for_status()?.bytes().await?.to_vec();
    let got = sha256_hex(&bytes);
    anyhow::ensure!(got == sha256, "checksum mismatch for {url}: got {got}");
    Ok(bytes)
}

/// Downloads Piper (if missing) and the voice, verifying pinned checksums.
pub async fn install_piper(workspace_dir: &Path, voice_id: &str) -> Result<String> {
    let v = voice(voice_id).ok_or_else(|| anyhow::anyhow!("unknown voice {voice_id}"))?;
    if piper_exe(workspace_dir).is_none() {
        let (url, sha) = piper_bundle().ok_or_else(|| anyhow::anyhow!("Piper has no build for this platform"))?;
        let bytes = download_verified(url, sha).await?;
        let bin = workspace_dir.join("bin");
        std::fs::create_dir_all(&bin)?;
        let archive = bin.join(if url.ends_with(".zip") { "piper_bundle.zip" } else { "piper_bundle.tar.gz" });
        std::fs::write(&archive, &bytes)?;
        // bsdtar ships with Windows 10+ and macOS and reads both zip and tar.gz.
        let ok = crate::hardware::quiet_cmd("tar")
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&bin)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = std::fs::remove_file(&archive);
        anyhow::ensure!(ok, "could not extract Piper");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Some(exe) = piper_exe(workspace_dir) {
                let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
            }
        }
        anyhow::ensure!(piper_exe(workspace_dir).is_some(), "Piper executable missing after extraction");
    }
    if !voice_installed(workspace_dir, voice_id) {
        let dir = workspace_dir.join("voices");
        std::fs::create_dir_all(&dir)?;
        let onnx = download_verified(&format!("{HF}/{}", v.onnx_url), v.onnx_sha256).await?;
        let json = download_verified(&format!("{HF}/{}", v.json_url), v.json_sha256).await?;
        let path = voice_path(workspace_dir, voice_id);
        std::fs::write(&path, onnx)?;
        std::fs::write(path.with_extension("onnx.json"), json)?;
    }
    Ok(format!("Piper + {} listos", v.label))
}

/// Synthesizes `text` to a WAV with Piper. Text goes through stdin (UTF-8, accents safe).
pub fn piper_synthesize(workspace_dir: &Path, voice_id: &str, length_scale: f64, text: &str, out_wav: &Path) -> Result<()> {
    use std::io::Write;
    let exe = piper_exe(workspace_dir).ok_or_else(|| anyhow::anyhow!("Piper not installed"))?;
    anyhow::ensure!(voice_installed(workspace_dir, voice_id), "voice {voice_id} not installed");
    let mut child = crate::hardware::quiet_cmd(&exe)
        .current_dir(piper_dir(workspace_dir))
        .arg("--model")
        .arg(voice_path(workspace_dir, voice_id))
        .arg("--output_file")
        .arg(out_wav)
        .arg("--length_scale")
        .arg(format!("{length_scale:.2}"))
        .arg("--sentence_silence")
        .arg("0.18")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // One line = one utterance for Piper.
        stdin.write_all(text.replace(['\r', '\n'], " ").trim().as_bytes())?;
        stdin.write_all(b"\n")?;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    loop {
        if let Some(st) = child.try_wait()? {
            anyhow::ensure!(st.success() && out_wav.exists(), "Piper failed ({st})");
            return Ok(());
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            anyhow::bail!("Piper timed out");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaStatus {
    pub piper_installed: bool,
    pub piper_supported: bool,
    pub voices: Vec<(String, String, bool)>,
    pub pexels_key_set: bool,
    pub music_dir: String,
    pub music_tracks: usize,
}

pub fn status(workspace_dir: &Path) -> MediaStatus {
    let music = music_tracks(workspace_dir);
    MediaStatus {
        piper_installed: piper_exe(workspace_dir).is_some(),
        piper_supported: piper_bundle().is_some(),
        voices: VOICES.iter().map(|v| (v.id.to_string(), v.label.to_string(), voice_installed(workspace_dir, v.id))).collect(),
        pexels_key_set: vault::has_secret(workspace_dir, "pexels_api_key"),
        music_dir: music_dir(workspace_dir).to_string_lossy().to_string(),
        music_tracks: music.len(),
    }
}

// ---------------------------------------------------------------------------------------------
// Music
// ---------------------------------------------------------------------------------------------

pub fn music_dir(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join("music")
}

pub fn music_tracks(workspace_dir: &Path) -> Vec<PathBuf> {
    let dir = music_dir(workspace_dir);
    let _ = std::fs::create_dir_all(&dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| ["mp3", "wav", "m4a", "ogg", "flac"].contains(&e.to_lowercase().as_str()))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Deterministic track per episode so re-renders keep the same music.
pub fn pick_music(workspace_dir: &Path, seed: u64) -> Option<PathBuf> {
    let t = music_tracks(workspace_dir);
    (!t.is_empty()).then(|| t[(seed as usize) % t.len()].clone())
}

// ---------------------------------------------------------------------------------------------
// Pexels stock footage
// ---------------------------------------------------------------------------------------------

const STOP: &[&str] = &[
    "a", "an", "the", "of", "in", "on", "at", "to", "and", "or", "with", "for", "from", "by", "into", "over", "under", "its",
    "is", "are", "as", "that", "this", "cinematic", "shot", "camera", "slow", "close", "closeup", "close-up", "macro",
    "lighting", "light", "dramatic", "showing", "view", "scene", "visualization", "realistic", "photorealistic", "4k",
    "detailed", "wide", "angle", "motion", "push", "pull", "pan", "tilt", "orbit", "background", "foreground", "no", "text",
];

/// Turns a cinematic English prompt into a short stock-search query.
pub fn stock_query(visual_prompt: &str) -> String {
    visual_prompt
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() > 2 && !STOP.contains(&w.as_str()))
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Picks the best file of a Pexels video: matching orientation, closest to 1080p, never above 4K.
pub fn pick_pexels_file(video: &serde_json::Value, portrait: bool) -> Option<String> {
    let files = video.get("video_files")?.as_array()?;
    let target = 1080i64;
    files
        .iter()
        .filter_map(|f| {
            let w = f.get("width")?.as_i64()?;
            let h = f.get("height")?.as_i64()?;
            let link = f.get("link")?.as_str()?;
            let is_portrait = h > w;
            if is_portrait != portrait || w.max(h) > 3840 || f.get("file_type").and_then(|t| t.as_str()) != Some("video/mp4") {
                return None;
            }
            Some(((w.min(h) - target).abs(), link.to_string()))
        })
        .min_by_key(|(d, _)| *d)
        .map(|(_, l)| l)
}

/// Downloads a stock clip for a scene. Returns the clip path and a credit line.
pub async fn fetch_stock_clip(
    workspace_dir: &Path,
    query: &str,
    portrait: bool,
    exclude_ids: &mut Vec<i64>,
    out: &Path,
) -> Result<String> {
    let key = vault::get_secret(workspace_dir, "pexels_api_key").ok_or_else(|| anyhow::anyhow!("no pexels_api_key"))?;
    anyhow::ensure!(!query.trim().is_empty(), "empty stock query");
    let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).user_agent("Orivon").build()?;
    let orientation = if portrait { "portrait" } else { "landscape" };
    let url = format!(
        "https://api.pexels.com/videos/search?query={}&orientation={orientation}&size=medium&per_page=8",
        urlencode(query)
    );
    let v: serde_json::Value = client.get(&url).header("Authorization", key).send().await?.error_for_status()?.json().await?;
    let videos = v.get("videos").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    for video in videos {
        let id = video.get("id").and_then(|i| i.as_i64()).unwrap_or(0);
        let dur = video.get("duration").and_then(|d| d.as_i64()).unwrap_or(0);
        if exclude_ids.contains(&id) || dur < 4 {
            continue;
        }
        let Some(link) = pick_pexels_file(&video, portrait) else { continue };
        let bytes = client.get(&link).timeout(Duration::from_secs(300)).send().await?.error_for_status()?.bytes().await?;
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(out, &bytes)?;
        exclude_ids.push(id);
        let author = video.pointer("/user/name").and_then(|n| n.as_str()).unwrap_or("Pexels");
        return Ok(format!("Video: {author} (Pexels)"));
    }
    anyhow::bail!("no Pexels clip for \"{query}\"")
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Captions (ASS)
// ---------------------------------------------------------------------------------------------

fn ass_time(sec: f64) -> String {
    let cs = (sec.max(0.0) * 100.0).round() as u64;
    format!("{}:{:02}:{:02}.{:02}", cs / 360_000, (cs / 6000) % 60, (cs / 100) % 60, cs % 100)
}

fn ass_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "(").replace('}', ")").replace('\n', " ")
}

/// Splits narration into short caption chunks (max 3 words, breaking after punctuation).
pub fn caption_chunks(text: &str) -> Vec<String> {
    // about what fits in one line with an average typeface
    caption_chunks_that(text, |s| s.chars().count() <= 22)
}

/// Groups of up to three words that fit in one line; a second line would fall on the picture.
fn caption_chunks_that(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && !fits(&format!("{} {w}", cur.join(" "))) {
            out.push(cur.join(" "));
            cur.clear();
        }
        cur.push(w);
        let ends = w.ends_with(['.', ',', '?', '!', ';', ':']);
        if cur.len() >= 3 || ends {
            out.push(cur.join(" "));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    out
}

/// Subtitles of a wide video: phrases of up to `max` letters that end where the sentence breathes.
pub fn phrase_chunks(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > max {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
        let stop = w.ends_with(['.', '?', '!', '…', ':', ';']) || (w.ends_with(',') && cur.chars().count() > max / 2);
        if stop {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        // a lone last word joins the line before
        match out.last_mut() {
            Some(l) if cur.split_whitespace().count() == 1 && l.chars().count() + cur.chars().count() < max + 8 && !l.ends_with(['.', '?', '!']) => {
                l.push(' ');
                l.push_str(&cur);
            }
            _ => out.push(cur),
        }
    }
    // a comma left at the end of a subtitle looks like a mistake
    out.iter().map(|l| l.trim_end_matches([',', ';', ':']).to_string()).collect()
}

/// Captions of a sketch: one or two words, first letter in capitals, no loose punctuation.
pub fn sketch_chunks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    for w in text.split_whitespace() {
        let long = |v: &[&str]| v.iter().map(|x| x.chars().count()).sum::<usize>();
        if !cur.is_empty() && long(&cur) + w.chars().count() > 13 {
            out.push(cur.join(" "));
            cur.clear();
        }
        cur.push(w);
        if cur.len() == 2 || w.ends_with(['.', ',', '?', '!', ';', ':', '…']) {
            out.push(cur.join(" "));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.join(" "));
    }
    out.iter()
        .map(|c| {
            let c = c.trim_end_matches([',', '.', ';', ':']);
            let mut done = false;
            c.chars().map(|x| if !done && x.is_alphabetic() { done = true; x.to_uppercase().next().unwrap_or(x) } else { x }).collect()
        })
        .collect()
}

/// Short-form captions: 2–3 word chunks with a pop-in, timed inside each scene's voice window
/// proportionally to their length. `scene_windows` = (start, end, text) of the spoken part.
pub fn write_karaoke_ass(path: &Path, scene_windows: &[(f64, f64, String)], width: u32, height: u32) -> Result<()> {
    write_karaoke_ass_at(path, scene_windows, width, height, false)
}

/// Copies the bundled Poppins fonts into `dir` (for libass via fontsdir).
pub fn install_fonts(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in crate::motion2d::FONT_FILES {
        let p = dir.join(name);
        if !p.exists() {
            std::fs::write(p, bytes)?;
        }
    }
    Ok(())
}

/// Karaoke captions; `top` puts them in the upper band (reel style, keyword highlighted).
pub fn write_karaoke_ass_at(path: &Path, scene_windows: &[(f64, f64, String)], width: u32, height: u32, top: bool) -> Result<()> {
    let vertical = height > width;
    let th = crate::motion2d::theme();
    let (family, k) = crate::motion2d::font_family(&th.font).unwrap_or(("Poppins ExtraBold", 1.0));
    let style = th.caption_style.as_str();
    let font_size = (if vertical { height as f64 * 0.050 } else { height as f64 * 0.058 } * k as f64 * crate::tuning::current().caption_scale).round();
    // the composition of the episode decides where the captions live, so they never cover the subject
    let (align, margin_v) = match th.composition.as_str() {
        "poster" if vertical => (2, (height as f64 * 0.185).round()),
        "split" if vertical => (2, (height as f64 * 0.372).round()),
        "frame" if vertical => (8, (height as f64 * 0.115).round()),
        // on a wide screen they always go at the bottom, clear of the picture
        _ if !vertical => (2, (height as f64 * 0.065).round()),
        _ if top => (8, (height as f64 * 0.12).round()),
        _ => (2, (height as f64 * 0.30).round()),
    };
    let bgr = |c: [u8; 3]| format!("&H00{:02X}{:02X}{:02X}", c[2], c[1], c[0]);
    let over = |c: [u8; 3]| if crate::motion2d::luma(c) > 140.0 { [0x15, 0x15, 0x1A] } else { [0xFA, 0xF8, 0xF3] };
    let (primary, accent, line) = (bgr(th.caption_text), bgr(th.caption_accent), bgr(th.caption_outline));
    // box: every chunk on a solid plate; pill: only the active word gets a coloured plate
    let (border_style, outline, back, outline_w) = match style {
        "box" => (3, bgr(th.caption_outline), "&HFF000000".to_string(), (font_size * 0.20).round()),
        "marker" => (1, line.clone(), "&HFF000000".to_string(), (font_size * 0.05).round()),
        "sketch" => (1, line.clone(), "&HFF000000".to_string(), (font_size * 0.13).round()),
        _ => (1, line.clone(), "&H96000000".to_string(), (font_size * 0.09).round()),
    };
    let shadow = if matches!(style, "box" | "marker") { 0.0 } else { (font_size * 0.05).round() };
    // tags that switch the active word on and off
    let (on, off) = match style {
        "pill" => {
            let plate = th.warm2;
            (format!("\\c{}&\\3c{}&\\bord{}", bgr(over(plate)), bgr(plate), (font_size * 0.17).round()), format!("\\c{primary}&\\3c{line}&\\bord{outline_w}"))
        }
        _ => (format!("\\c{accent}&"), format!("\\c{primary}&")),
    };
    let mut s = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Pop,{family},{font_size},{primary},{accent},{outline},{back},0,0,0,0,100,100,0,0,{border_style},{outline_w},{shadow},{align},60,60,{margin_v},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    let sketch = style == "sketch";
    for (start, end, text) in scene_windows.iter().filter(|w| !w.2.trim().is_empty()) {
        if sketch {
            // comedy: one or two words, as written, without highlighting any of them
            let chunks = if vertical { sketch_chunks(text) } else { phrase_chunks(text, 42) };
            let total: usize = chunks.iter().map(|c| c.chars().count() + 1).sum();
            let mut t = *start;
            for c in &chunks {
                let e = t + (end - start).max(0.2) * (c.chars().count() + 1) as f64 / total.max(1) as f64;
                s.push_str(&format!("Dialogue: 0,{},{},Pop,,0,0,0,,{{\\fscx88\\fscy88\\t(0,70,\\fscx100\\fscy100)}}{}\n", ass_time(t), ass_time(e), ass_escape(c)));
                t = e;
            }
            continue;
        }
        // measured with the real typeface: some are twice as wide as others
        let room = (width as f32 - 120.0 - 2.0 * outline_w as f32) / 1.05;
        let fits = |s: &str| {
            let shown = if style == "marker" { s.to_string() } else { s.to_uppercase() };
            crate::motion2d::caption_width(&th.font, font_size as f32, &shown).map(|w| w <= room).unwrap_or(s.chars().count() <= 22)
        };
        let chunks = if vertical { caption_chunks_that(text, fits) } else { phrase_chunks(text, 40) };
        let total: usize = chunks.iter().map(|c| c.chars().count().max(1)).sum();
        let span = (end - start).max(0.3);
        let mut t = *start;
        for (i, c) in chunks.iter().enumerate() {
            let d = span * c.chars().count().max(1) as f64 / total.max(1) as f64;
            let e = if i + 1 == chunks.len() { *end } else { t + d };
            // Karaoke: the chunk pops in once, then the active word is highlighted word by word.
            let ws: Vec<String> = c.split_whitespace().map(|w| ass_escape(&if style == "marker" { w.to_string() } else { w.to_uppercase() })).collect();
            let wtotal: usize = ws.iter().map(|w| w.chars().count().max(1)).sum();
            let mut wt = t;
            for (j, _) in ws.iter().enumerate() {
                let wd = (e - t) * ws[j].chars().count().max(1) as f64 / wtotal.max(1) as f64;
                let we = if j + 1 == ws.len() { e } else { wt + wd };
                let line: Vec<String> = ws
                    .iter()
                    .enumerate()
                    .map(|(k, w)| if k == j { format!("{{{on}}}{w}{{{off}}}") } else { w.clone() })
                    .collect();
                let pop = if j == 0 { "{\\fscx78\\fscy78\\t(0,90,\\fscx104\\fscy104)\\t(90,150,\\fscx100\\fscy100)}" } else { "" };
                s.push_str(&format!("Dialogue: 0,{},{},Pop,,0,0,0,,{pop}{}\n", ass_time(wt), ass_time(we), line.join(" ")));
                wt = we;
            }
            t = e;
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, s)?;
    Ok(())
}

/// Big hook text for the thumbnail (shown from 0 s for 10 s; the frame is taken at 0 s).
pub fn write_thumbnail_ass(path: &Path, text: &str, width: u32, height: u32) -> Result<()> {
    let words: Vec<&str> = text.split_whitespace().collect();
    // Two balanced lines, max ~7 words in total.
    let words: Vec<&str> = words.into_iter().take(7).collect();
    let mid = words.len().div_ceil(2);
    let line = format!("{}\\N{}", words[..mid].join(" "), words[mid..].join(" "));
    let th = crate::motion2d::theme();
    let (family, k) = crate::motion2d::font_family(&th.font).unwrap_or(("Poppins ExtraBold", 1.0));
    let fs = (height as f64 * 0.13 * k as f64).round();
    let s = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Thumb,{family},{fs},&H00FFFFFF,&H0000E5FF,&H00000000,&HA0000000,1,0,0,0,100,100,0,0,1,{o},{sh},1,70,70,70,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
         Dialogue: 0,0:00:00.00,0:00:10.00,Thumb,,0,0,0,,{}\n",
        ass_escape(&line.to_uppercase()).replace("\\\\N", "\\N"),
        o = (fs * 0.08).round(),
        sh = (fs * 0.06).round(),
    );
    std::fs::write(path, s)?;
    Ok(())
}

/// Adds a discreet brand watermark (top-right, semi-transparent) to an existing captions ASS file.
pub fn append_watermark(path: &Path, text: &str, width: u32, height: u32) -> Result<()> {
    let s = std::fs::read_to_string(path)?;
    let fs = (width.min(height) as f64 * 0.034).round();
    let margin = (width.min(height) as f64 * 0.045).round();
    let style = format!(
        "Style: Brand,Arial Black,{fs},&H70FFFFFF,&H70FFFFFF,&H90101010,&HFF000000,1,0,0,0,100,100,2,0,1,{o},0,9,{margin},{margin},{margin},1",
        o = (fs * 0.06).round().max(1.0)
    );
    let mut out = String::with_capacity(s.len() + 256);
    let mut inserted = false;
    for line in s.lines() {
        out.push_str(line);
        out.push('\n');
        if !inserted && line.starts_with("Style:") {
            out.push_str(&style);
            out.push('\n');
            inserted = true;
        }
    }
    anyhow::ensure!(inserted, "ASS file has no style section");
    out.push_str(&format!("Dialogue: 1,0:00:00.00,9:59:59.00,Brand,,0,0,0,,{}\n", ass_escape(&text.to_uppercase())));
    std::fs::write(path, out)?;
    Ok(())
}

/// "@usuario" signature centred in the bottom 10 % of the frame, above the app's own UI strip.
pub fn append_signature(path: &Path, text: &str, width: u32, height: u32) -> Result<()> {
    let s = std::fs::read_to_string(path)?;
    let fs = (width.min(height) as f64 * 0.036).round();
    // in a wide video the subtitles live down there: the signature goes to the corner
    let wide = width > height;
    let margin_v = (height as f64 * if wide { 0.04 } else { 0.105 }).round();
    let at = if wide { 9 } else { 2 };
    let th = crate::motion2d::theme();
    let c = th.muted;
    let style = format!(
        "Style: Sign,Poppins Bold,{fs},&H30{:02X}{:02X}{:02X},&H30FFFFFF,&H90101010,&HFF000000,1,0,0,0,100,100,1,0,1,{o},0,{at},40,40,{margin_v},1",
        c[2],
        c[1],
        c[0],
        o = (fs * 0.05).round().max(1.0)
    );
    let mut out = String::with_capacity(s.len() + 256);
    let mut inserted = false;
    for line in s.lines() {
        out.push_str(line);
        out.push('\n');
        if !inserted && line.starts_with("Style:") {
            out.push_str(&style);
            out.push('\n');
            inserted = true;
        }
    }
    anyhow::ensure!(inserted, "ASS file has no style section");
    out.push_str(&format!("Dialogue: 1,0:00:00.00,9:59:59.00,Sign,,0,0,0,,{}\n", ass_escape(text)));
    std::fs::write(path, out)?;
    Ok(())
}

/// Escapes a path for use inside an FFmpeg filter argument (subtitles='...').
pub fn ffmpeg_filter_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").replace(':', "\\:").replace('\'', "\\'")
}
