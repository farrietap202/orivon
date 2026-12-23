//! Free, better-looking scene images.
//!
//! For every scene that has no video clip (Kling or Pexels), Orivon now looks for a real image:
//! * **Local AI** — Z-Image-Turbo (Apache-2.0) running on the owner's GPU through
//!   stable-diffusion.cpp. One-click install, every file pinned by SHA-256. Free and private.
//! * **Free photos** — Wikimedia Commons (public domain / CC0 / CC BY only; share-alike and
//!   non-commercial licenses are rejected), NASA (space topics) and Pexels photos (if a key is set).
//!   Credits are kept and added to the video description.
//! * Otherwise the procedural keyframe is used, as before.
//!
//! Every still is composed to the exact frame (blurred fill + brand colour grade) and animated by
//! the existing camera-motion pass.

use crate::db::DbPool;
use crate::production::SceneSpec;
use crate::{security, vault};
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const UA: &str = "Orivon/0.3 (local video studio; https://github.com/farrietap202/orivon)";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualsConfig {
    pub enabled: bool,
    /// "ai": local AI first, photos as fallback. "photos": real photos first.
    pub prefer: String,
    pub local_ai_enabled: bool,
    pub photos_enabled: bool,
    pub nasa_enabled: bool,
    pub commons_enabled: bool,
    pub pexels_photos_enabled: bool,
    /// Subtle colour grade of the channel + vignette on every still.
    pub brand_grade: bool,
    pub ai_steps: u32,
    pub max_images_per_video: u32,
    /// "motion2d": animated cards + presenter (short-form reel look, rendered locally).
    /// "images": AI images / free photos with camera moves.
    pub style: String,
    /// Owner's art direction, injected into the art director (it learns from it).
    pub style_notes: String,
}

pub const DEFAULT_STYLE_NOTES: &str = "Estilo reels explicativos (como los ejemplos del dueño): una idea por escena, \
titular corto (máx. 6 palabras) con UNA palabra clave resaltada. Usa: list para enumeraciones o rankings (Top N), compare para contrastes \
(lo malo arriba, lo bueno abajo), counter o stat para cifras y porcentajes, flow para causa → efecto o \"de X a Y\", stamp para mitos, errores o \
\"no hagas esto\" (verdict bad) y aciertos (verdict good), character para preguntas, reacciones y remates de humor con el protagonista del episodio. \
No repitas el mismo layout en dos escenas seguidas. Humor cotidiano y cercano, lenguaje simple, nada de relleno.";

impl Default for VisualsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            prefer: "ai".into(),
            local_ai_enabled: true,
            photos_enabled: true,
            nasa_enabled: true,
            commons_enabled: true,
            pexels_photos_enabled: true,
            brand_grade: true,
            ai_steps: 8,
            max_images_per_video: 26,
            style: "motion2d".into(),
            style_notes: DEFAULT_STYLE_NOTES.into(),
        }
    }
}

pub fn get_config(db: &DbPool) -> VisualsConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT visuals_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    let mut c: VisualsConfig = serde_json::from_str(&raw).unwrap_or_default();
    // values saved by older versions: they tied every video to one background and one mascot
    if c.style_notes.contains("fondo oscuro tecnológico") && c.style_notes.contains("Vorti") {
        c.style_notes = DEFAULT_STYLE_NOTES.into();
    }
    if c.max_images_per_video == 10 {
        c.max_images_per_video = VisualsConfig::default().max_images_per_video;
    }
    c
}

pub fn set_config(db: &DbPool, cfg: &VisualsConfig, actor: &str) -> Result<VisualsConfig> {
    let mut c = cfg.clone();
    if !["ai", "photos"].contains(&c.prefer.as_str()) {
        c.prefer = "ai".into();
    }
    c.ai_steps = c.ai_steps.clamp(4, 16);
    c.max_images_per_video = c.max_images_per_video.clamp(1, 40);
    if !["motion2d", "images"].contains(&c.style.as_str()) {
        c.style = "motion2d".into();
    }
    if c.style_notes.trim().is_empty() {
        c.style_notes = DEFAULT_STYLE_NOTES.into();
    }
    c.style_notes = c.style_notes.chars().take(3000).collect();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET visuals_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_visuals_config", "visuals", true, &serde_json::to_string(&c)?)?;
    Ok(c)
}

// ---------------------------------------------------------------------------------------------
// Local AI (stable-diffusion.cpp + Z-Image-Turbo)
// ---------------------------------------------------------------------------------------------

pub struct Pinned {
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    pub file: &'static str,
}

const SD_RELEASE: &str = "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1248-c48ce01";

/// Engine bundles for this platform (main zip + optional runtime zip extracted next to the exe).
fn engine_bundles() -> Vec<Pinned> {
    let p = |file: &'static str, sha256: &'static str, size: u64| Pinned { url: "", sha256, size, file };
    let mut v = Vec::new();
    if cfg!(target_os = "windows") {
        if has_nvidia() {
            v.push(p("sd-master-c48ce01-bin-win-cuda12-x64.zip", "67370b8a2b784de229973e43e4409afd08329ad57927781206512078ab3936b4", 443_914_317));
            v.push(p("cudart-sd-bin-win-cu12-x64.zip", "fe20366827d357c00797eebb58244dddab7fd9a348d70090c3871004c320f38d", 563_452_046));
        } else {
            v.push(p("sd-master-c48ce01-bin-win-vulkan-x64.zip", "88d535146a09ba4a3126d1104654169f96c97f5b17bf9771c1979b6dde8bb3b6", 32_690_988));
        }
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        v.push(p("sd-master-c48ce01-bin-Darwin-macOS-26.7.3-arm64.zip", "433e0b33288585e8db454cf8800b99713cc50ce34ced434c72a74e81e8070e55", 48_616_222));
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        v.push(p("sd-master-c48ce01-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip", "1941732181fdeef66f864571ccbb2959dccc5eb9099307fba202a01e906bc79f", 45_990_592));
    }
    v
}

/// Z-Image-Turbo (Apache-2.0), its Qwen3-4B text encoder (Apache-2.0) and the FLUX VAE (Apache-2.0).
pub const MODEL_FILES: [Pinned; 3] = [
    Pinned {
        url: "https://huggingface.co/leejet/Z-Image-Turbo-GGUF/resolve/main/z_image_turbo-Q4_K.gguf",
        sha256: "14b375ab4f226bc5378f68f37e899ef3c2242b8541e61e2bc1aff40976086fbd",
        size: 3_864_250_304,
        file: "z_image_turbo-Q4_K.gguf",
    },
    Pinned {
        url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
        size: 2_497_281_120,
        file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    },
    Pinned {
        url: "https://huggingface.co/Comfy-Org/Z-Image-Turbo/resolve/main/split_files/vae/ae.safetensors",
        sha256: "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
        size: 335_304_388,
        file: "ae.safetensors",
    },
];

fn has_nvidia() -> bool {
    crate::hardware::quiet_cmd("nvidia-smi")
        .arg("-L")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Orivon folder that holds the image engine when it is not the data folder in use (it is ~8 GB, so
/// an engine already installed on another drive is reused instead of ignored).
static ENGINE_ROOT: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

fn has_engine(root: &Path) -> bool {
    find_file(&root.join("bin").join("sd"), SD_NAMES, 3).is_some()
        && MODEL_FILES.iter().all(|m| std::fs::metadata(root.join("models").join("zimage").join(m.file)).map(|md| md.len() == m.size).unwrap_or(false))
}

fn engine_root(ws: &Path) -> PathBuf {
    if has_engine(ws) {
        return ws.to_path_buf();
    }
    if let Some(r) = ENGINE_ROOT.read().ok().and_then(|g| g.clone()).filter(|r| r.exists()) {
        return r;
    }
    ws.to_path_buf()
}

/// Looks for a complete engine in the other places Orivon uses (default folder, X:\Orivon\data).
pub fn discover_engine(ws: &Path) -> Option<PathBuf> {
    if has_engine(ws) {
        return Some(ws.to_path_buf());
    }
    #[allow(unused_mut)]
    let mut places = vec![crate::storage::default_data_dir()];
    #[cfg(windows)]
    for d in b'C'..=b'Z' {
        places.push(PathBuf::from(format!("{}:\\Orivon\\data", d as char)));
    }
    let found = places.into_iter().find(|p| p.exists() && has_engine(p));
    if let Ok(mut g) = ENGINE_ROOT.write() {
        *g = found.clone();
    }
    found
}

/// Makes the image engine usable before a production: reuses one from another folder, or, when the
/// GPU can run it and there is room, starts installing it in the background (this episode uses
/// photos or the animated character meanwhile).
pub async fn ensure_image_engine(ws: &Path) {
    let ws2 = ws.to_path_buf();
    let found = tokio::task::spawn_blocking(move || discover_engine(&ws2)).await.ok().flatten();
    if found.is_some() || progress_text().is_some() || engine_bundles().is_empty() {
        return;
    }
    let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
    if vram < 7_500 || crate::storage::free_space(ws).unwrap_or(0) < 20 * 1024 * 1024 * 1024 {
        return;
    }
    let ws2 = ws.to_path_buf();
    set_progress(Some("Preparando la instalación del generador de imágenes".into()));
    tokio::spawn(async move {
        if let Err(e) = install_local_ai(&ws2).await {
            tracing::warn!("no se pudo instalar el generador de imágenes: {e:#}");
        }
    });
}

/// There is some way to draw the scenes (local engine, Gemini or free photos).
pub fn can_illustrate(db: &DbPool, ws: &Path) -> bool {
    let c = get_config(db);
    c.enabled && ((c.local_ai_enabled && local_ai_ready(ws)) || c.photos_enabled || crate::gemini_images::images_enabled(db, ws))
}

fn sd_dir(ws: &Path) -> PathBuf {
    engine_root(ws).join("bin").join("sd")
}

fn models_dir(ws: &Path) -> PathBuf {
    engine_root(ws).join("models").join("zimage")
}

const SD_NAMES: &[&str] = &["sd-cli.exe", "sd-cli", "sd.exe", "sd"];

fn find_file(dir: &Path, names: &[&str], depth: u32) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
            if names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                return Some(p);
            }
        }
    }
    if depth == 0 {
        return None;
    }
    subdirs.into_iter().find_map(|d| find_file(&d, names, depth - 1))
}

pub fn sd_exe(ws: &Path) -> Option<PathBuf> {
    find_file(&sd_dir(ws), SD_NAMES, 3)
}

pub fn models_installed(ws: &Path) -> bool {
    MODEL_FILES.iter().all(|m| {
        let p = models_dir(ws).join(m.file);
        std::fs::metadata(&p).map(|md| md.len() == m.size).unwrap_or(false)
    })
}

pub fn local_ai_ready(ws: &Path) -> bool {
    sd_exe(ws).is_some() && models_installed(ws)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualsStatus {
    pub local_ai_supported: bool,
    pub engine_installed: bool,
    pub models_installed: bool,
    pub download_bytes_remaining: u64,
    pub gpu: String,
    pub vram_mb: u64,
    pub pexels_key_set: bool,
    pub install_progress: Option<String>,
}

static PROGRESS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn set_progress(msg: Option<String>) {
    *PROGRESS.lock().unwrap() = msg;
}

fn progress_text() -> Option<String> {
    PROGRESS.lock().unwrap().clone()
}

pub fn status(ws: &Path) -> VisualsStatus {
    discover_engine(ws);
    let hw = crate::hardware::detect_hardware(None).ok();
    let bundles = engine_bundles();
    let mut remaining = 0;
    if sd_exe(ws).is_none() {
        remaining += bundles.iter().map(|b| b.size).sum::<u64>();
    }
    for m in MODEL_FILES.iter() {
        let ok = std::fs::metadata(models_dir(ws).join(m.file)).map(|md| md.len() == m.size).unwrap_or(false);
        if !ok {
            remaining += m.size;
        }
    }
    VisualsStatus {
        local_ai_supported: !bundles.is_empty(),
        engine_installed: sd_exe(ws).is_some(),
        models_installed: models_installed(ws),
        download_bytes_remaining: remaining,
        gpu: hw.as_ref().map(|h| h.gpu_name.clone()).unwrap_or_default(),
        vram_mb: hw.as_ref().map(|h| h.vram_mb).unwrap_or(0),
        pexels_key_set: vault::has_secret(ws, "pexels_api_key"),
        install_progress: PROGRESS.lock().unwrap().clone(),
    }
}

/// Streams a large file to disk while hashing it; the file only appears under its final name
/// when the SHA-256 matches.
async fn download_to(url: &str, sha256: &str, dest: &Path, label: &str) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("partial");
    let client = reqwest::Client::builder().user_agent(UA).connect_timeout(Duration::from_secs(30)).build()?;
    let mut resp = client.get(url).send().await?.error_for_status().with_context(|| format!("descarga {url}"))?;
    let total = resp.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&tmp)?;
    let mut hasher = Sha256::new();
    let mut done: u64 = 0;
    let mut last_report = 0u64;
    use std::io::Write;
    while let Some(chunk) = resp.chunk().await? {
        hasher.update(&chunk);
        file.write_all(&chunk)?;
        done += chunk.len() as u64;
        if done - last_report > 50 * 1024 * 1024 {
            last_report = done;
            let pct = if total > 0 { done * 100 / total } else { 0 };
            set_progress(Some(format!("{label}: {pct}% ({} / {} MB)", done / 1_048_576, total / 1_048_576)));
        }
    }
    file.flush()?;
    drop(file);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha256 {
        let _ = std::fs::remove_file(&tmp);
        anyhow::bail!("checksum incorrecto para {label}");
    }
    std::fs::rename(&tmp, dest)?;
    Ok(())
}

fn extract_zip(archive: &Path, into: &Path) -> Result<()> {
    std::fs::create_dir_all(into)?;
    let ok = crate::hardware::quiet_cmd("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    anyhow::ensure!(ok, "no se pudo descomprimir {}", archive.display());
    Ok(())
}

/// Installs the engine and the model files (about 7–8 GB on NVIDIA/Windows). Idempotent.
pub async fn install_local_ai(ws: &Path) -> Result<String> {
    let bundles = engine_bundles();
    anyhow::ensure!(!bundles.is_empty(), "La generación local de imágenes no tiene versión para este equipo");
    let result = async {
        if sd_exe(ws).is_none() {
            let dir = sd_dir(ws);
            for (i, b) in bundles.iter().enumerate() {
                let archive = ws.join("bin").join(b.file);
                download_to(&format!("{SD_RELEASE}/{}", b.file), b.sha256, &archive, &format!("Motor ({}/{})", i + 1, bundles.len())).await?;
                // The runtime zip (CUDA DLLs) goes next to the executable.
                let target = if i == 0 { dir.clone() } else { sd_exe(ws).and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or(dir.clone()) };
                extract_zip(&archive, &target)?;
                let _ = std::fs::remove_file(&archive);
            }
            #[cfg(unix)]
            if let Some(exe) = sd_exe(ws) {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
            }
            anyhow::ensure!(sd_exe(ws).is_some(), "No se encontró sd-cli después de descomprimir");
        }
        for (i, m) in MODEL_FILES.iter().enumerate() {
            let dest = models_dir(ws).join(m.file);
            if std::fs::metadata(&dest).map(|md| md.len() == m.size).unwrap_or(false) {
                continue;
            }
            download_to(m.url, m.sha256, &dest, &format!("Modelo ({}/{})", i + 1, MODEL_FILES.len())).await?;
        }
        Ok::<_, anyhow::Error>(())
    }
    .await;
    set_progress(None);
    result?;
    Ok("Generador de imágenes local listo (Z-Image-Turbo)".into())
}

/// Frees VRAM held by Ollama before generating images (best effort).
pub(crate) async fn unload_ollama() {
    let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(5)).build() else { return };
    let Ok(r) = c.get("http://127.0.0.1:11434/api/ps").send().await else { return };
    let Ok(j) = r.json::<serde_json::Value>().await else { return };
    for m in j["models"].as_array().cloned().unwrap_or_default() {
        if let Some(name) = m["name"].as_str() {
            let _ = c
                .post("http://127.0.0.1:11434/api/generate")
                .json(&serde_json::json!({ "model": name, "keep_alive": 0 }))
                .send()
                .await;
        }
    }
}

/// Z-Image renders text very well, so anything that looks like a caption is removed from the
/// prompt: quoted fragments, the brand, and words that invite lettering.
pub fn clean_ai_prompt(p: &str) -> String {
    let mut out = String::new();
    let mut quote: Option<char> = None;
    for ch in p.chars() {
        match (quote, ch) {
            (None, '"' | '«' | '“') => quote = Some(match ch { '«' => '»', '“' => '”', _ => '"' }),
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, c) => out.push(c),
        }
    }
    // counters, ticks and speech asked for in the script are drawn by the renderer: the image model
    // would write them again, badly ("PPERO ESPERA", "2/4")
    let is_counter = |w: &str| w.split_once('/').map(|(a, b)| !a.is_empty() && !b.is_empty() && (a.to_string() + b).chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
    let banned = ["counter", "contador", "checkmark", "tick", "speech", "bubble", "subtitle", "subtitles", "headline", "says", "saying", "written", "writing", "number", "numbers", "text", "title", "titles", "caption", "captions", "logo", "logos", "sign", "signs", "label", "labels", "words", "letters", "lettering", "typography", "font", "watermark", "vórtica", "vortica"];
    out.split_whitespace()
        .filter(|w| {
            let l = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            !banned.contains(&l.as_str()) && !is_counter(w.trim_matches(|c: char| !c.is_ascii_digit() && c != '/'))
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .trim_end_matches('.')
        .to_string()
}

pub const AI_STYLE: &str = "cinematic, highly detailed, dramatic volumetric lighting, rich deep colors, sharp focus, \
     award-winning science documentary still";

/// Generates one 9:16 image with Z-Image-Turbo.
pub async fn generate_ai_image(ws: &Path, prompt: &str, out: &Path, seed: u64, steps: u32, vram_mb: u64) -> Result<()> {
    let full = format!("Wordless photograph. {}. {AI_STYLE}. Surfaces and screens are blank.", clean_ai_prompt(prompt));
    run_sd(ws, &full, out, seed, steps, vram_mb).await
}

/// Flat 2D cartoon illustration (the look of the reference reels) for the motion-2D style.
/// One picture in the drawing style of the episode's look.
pub async fn generate_illustration(ws: &Path, look: &crate::art_direction::Look, prompt: &str, index: usize, second_shot: bool, out: &Path, steps: u32, vram_mb: u64) -> Result<()> {
    let full = crate::art_direction::illustration_prompt(look, prompt, index, second_shot);
    let seed = look.seed % 1_000_000 + index as u64 * 31 + second_shot as u64 * 7;
    // the model sometimes answers with a page of stacked panels: another seed usually draws one scene
    for attempt in 0..3 {
        run_sd(ws, &full, out, seed + attempt * 9973, steps, vram_mb).await?;
        if !is_split(out) || stop_drawing() {
            break;
        }
        tracing::info!("imagen {index}: salió partida en viñetas, se dibuja otra vez");
    }
    Ok(())
}

/// A picture made of stacked panels has a hard line from side to side in its middle zone.
pub(crate) fn is_split(path: &Path) -> bool {
    let Ok(p) = tiny_skia::Pixmap::load_png(path) else { return false };
    let (w, h) = (p.width() as usize, p.height() as usize);
    const N: usize = 240;
    if w < N || h < N {
        return false;
    }
    let data = p.data();
    // average colour of every cell of a 240 × 240 grid
    let mut small = vec![[0i32; 3]; N * N];
    for y in 0..N {
        for x in 0..N {
            let (x0, x1, y0, y1) = (x * w / N, (x + 1) * w / N, y * h / N, (y + 1) * h / N);
            let mut sum = [0i32; 3];
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let k = (yy * w + xx) * 4;
                    for c in 0..3 {
                        sum[c] += data[k + c] as i32;
                    }
                }
            }
            let n = ((x1 - x0) * (y1 - y0)).max(1) as i32;
            small[y * N + x] = sum.map(|s| s / n);
        }
    }
    let differs = |a: [i32; 3], b: [i32; 3]| (0..3).any(|c| (a[c] - b[c]).abs() > 22);
    (N * 3 / 10..N * 7 / 10).any(|k| {
        let across = (0..N).filter(|i| differs(small[(k + 1) * N + i], small[(k - 1) * N + i])).count();
        let down = (0..N).filter(|i| differs(small[i * N + k + 1], small[i * N + k - 1])).count();
        across.max(down) * 100 > N * 93
    })
}

/// How long one picture may take. With everything in VRAM it is ~10 s; far beyond that the card
/// has run out of memory and is swapping, and starting again is faster than waiting.
fn sd_time_limit(vram_mb: u64) -> Duration {
    Duration::from_secs(if vram_mb >= 10_000 { 150 } else { 600 })
}

/// Draws one picture. If another program (usually the text model) takes the card's memory in the
/// middle, the attempt is dropped, the memory freed and the picture tried once more.
pub(crate) async fn run_sd(ws: &Path, full: &str, out: &Path, seed: u64, steps: u32, vram_mb: u64) -> Result<()> {
    unload_ollama().await;
    match run_sd_once(ws, full, out, seed, steps, vram_mb).await {
        Err(e) if !stop_drawing() => {
            tracing::warn!("imagen: {e}; se libera la memoria de la tarjeta y se reintenta");
            unload_ollama().await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            run_sd_once(ws, full, out, seed, steps, vram_mb).await
        }
        r => r,
    }
}

/// "Detener todo" while an operation is drawing (previews outside an operation are not affected).
fn stop_drawing() -> bool {
    crate::operation::is_running() && crate::operation::cancel_requested()
}

async fn run_sd_once(ws: &Path, full: &str, out: &Path, seed: u64, steps: u32, vram_mb: u64) -> Result<()> {
    let exe = sd_exe(ws).ok_or_else(|| anyhow::anyhow!("motor de imágenes no instalado"))?;
    let md = models_dir(ws);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let (w, h) = crate::canvas::picture();
    let mut cmd = tokio::process::Command::new(&exe);
    cmd.arg("--diffusion-model")
        .arg(md.join(MODEL_FILES[0].file))
        .arg("--llm")
        .arg(md.join(MODEL_FILES[1].file))
        .arg("--vae")
        .arg(md.join(MODEL_FILES[2].file))
        .arg("-p")
        .arg(&full)
        .args(["--cfg-scale", "1.0", "--steps", &steps.to_string(), "-W", &w.to_string(), "-H", &h.to_string(), "-s", &seed.to_string()])
        .arg("-o")
        .arg(out)
        .current_dir(exe.parent().unwrap_or(ws))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if vram_mb > 0 && vram_mb < 10_000 {
        cmd.arg("--offload-to-cpu");
    }
    if vram_mb >= 8_000 {
        cmd.arg("--diffusion-fa");
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let child = cmd.spawn().context("no se pudo iniciar sd-cli")?;
    let limit = sd_time_limit(vram_mb);
    let stopped = async {
        while !stop_drawing() {
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
    };
    // dropping the child kills it (kill_on_drop)
    let output = tokio::select! {
        r = tokio::time::timeout(limit, child.wait_with_output()) => {
            r.map_err(|_| anyhow::anyhow!("la imagen tardó más de {} s", limit.as_secs()))??
        }
        _ = stopped => anyhow::bail!("Detenido por el dueño"),
    };
    if !output.status.success() || !out.exists() {
        let err = String::from_utf8_lossy(&output.stderr);
        let tail: String = err.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        anyhow::bail!("sd-cli falló: {tail}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Free photos
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoCandidate {
    pub url: String,
    /// File title / alt text, used for the relevance check.
    pub title: String,
    pub width: u64,
    pub height: u64,
    pub credit: String,
    pub source: String,
}

/// Only licenses that allow commercial reuse without share-alike obligations.
pub fn commons_license_ok(short_name: &str) -> bool {
    let l = short_name.to_lowercase();
    let tokens: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    if tokens.iter().any(|t| matches!(*t, "sa" | "nc" | "nd" | "gfdl")) || l.contains("fair use") || l.contains("copyright") || l.contains("all rights") {
        return false;
    }
    l.contains("public domain") || l.starts_with("pd") || l.contains("cc0") || l.starts_with("cc by") || l.starts_with("cc-by")
}

pub fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(UA).timeout(Duration::from_secs(40)).build()?)
}

pub fn parse_commons(j: &serde_json::Value) -> Vec<PhotoCandidate> {
    let mut pages: Vec<&serde_json::Value> = j["query"]["pages"].as_object().map(|o| o.values().collect()).unwrap_or_default();
    pages.sort_by_key(|p| p["index"].as_i64().unwrap_or(999));
    let mut out = Vec::new();
    for p in pages {
        let ii = &p["imageinfo"][0];
        let mime = ii["mime"].as_str().unwrap_or("");
        if !(mime == "image/jpeg" || mime == "image/png") {
            continue;
        }
        let (w, h) = (ii["width"].as_u64().unwrap_or(0), ii["height"].as_u64().unwrap_or(0));
        if w.max(h) < 1000 {
            continue;
        }
        let meta = &ii["extmetadata"];
        let license = meta["LicenseShortName"]["value"].as_str().unwrap_or("");
        if !commons_license_ok(license) {
            continue;
        }
        let artist = strip_html(meta["Artist"]["value"].as_str().unwrap_or("Wikimedia Commons"));
        let url = ii["thumburl"].as_str().or(ii["url"].as_str()).unwrap_or("").to_string();
        if url.is_empty() {
            continue;
        }
        let title = p["title"].as_str().unwrap_or("").trim_start_matches("File:");
        out.push(PhotoCandidate {
            url,
            title: title.to_string(),
            width: w,
            height: h,
            credit: format!("«{title}» — {artist}, {license}, vía Wikimedia Commons"),
            source: "commons".into(),
        });
    }
    out
}

async fn search_commons(query: &str) -> Result<Vec<PhotoCandidate>> {
    let j: serde_json::Value = client()?
        .get("https://commons.wikimedia.org/w/api.php")
        .query(&[
            ("action", "query"),
            ("format", "json"),
            ("generator", "search"),
            ("gsrsearch", &format!("{query} filetype:bitmap")),
            ("gsrnamespace", "6"),
            ("gsrlimit", "15"),
            ("prop", "imageinfo"),
            ("iiprop", "url|size|mime|extmetadata"),
            ("iiurlwidth", "1600"),
            ("iiextmetadatafilter", "LicenseShortName|Artist"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(parse_commons(&j))
}

const SPACE_WORDS: [&str; 22] = [
    "space", "planet", "star", "galaxy", "moon", "sun", "nebula", "rocket", "astronaut", "mars", "jupiter", "saturn", "comet",
    "asteroid", "black hole", "orbit", "universe", "telescope", "eclipse", "aurora", "solar", "cosmic",
];

pub fn is_space_topic(q: &str) -> bool {
    let l = q.to_lowercase();
    SPACE_WORDS.iter().any(|w| l.contains(w))
}

async fn search_nasa(query: &str) -> Result<Vec<PhotoCandidate>> {
    let j: serde_json::Value = client()?
        .get("https://images-api.nasa.gov/search")
        .query(&[("q", query), ("media_type", "image")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut out = Vec::new();
    for it in j["collection"]["items"].as_array().cloned().unwrap_or_default().into_iter().take(12) {
        let href = it["links"][0]["href"].as_str().unwrap_or("");
        // Preview links come as ~thumb, ~small or ~medium; ~large is the 1–2k px rendition.
        let Some(size_tag) = ["~thumb", "~small", "~medium", "~large"].into_iter().find(|t| href.contains(t)) else { continue };
        let d = &it["data"][0];
        let center = d["center"].as_str().unwrap_or("NASA");
        out.push(PhotoCandidate {
            url: href.replace(size_tag, "~large"),
            title: format!("{} {}", d["title"].as_str().unwrap_or(""), d["description"].as_str().unwrap_or("").chars().take(300).collect::<String>()),
            width: 0,
            height: 0,
            credit: format!("«{}» — NASA ({center}), dominio público", d["title"].as_str().unwrap_or("NASA")),
            source: "nasa".into(),
        });
    }
    Ok(out)
}

async fn search_pexels_photos(ws: &Path, query: &str) -> Result<Vec<PhotoCandidate>> {
    let key = vault::get_secret(ws, "pexels_api_key").ok_or_else(|| anyhow::anyhow!("sin clave de Pexels"))?;
    let j: serde_json::Value = client()?
        .get("https://api.pexels.com/v1/search")
        .header("Authorization", key)
        .query(&[("query", query), ("orientation", "portrait"), ("per_page", "10")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(j["photos"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            Some(PhotoCandidate {
                url: p["src"]["large2x"].as_str()?.to_string(),
                title: p["alt"].as_str().unwrap_or("").to_string(),
                width: p["width"].as_u64().unwrap_or(0),
                height: p["height"].as_u64().unwrap_or(0),
                credit: format!("Foto: {} (Pexels)", p["photographer"].as_str().unwrap_or("Pexels")),
                source: "pexels".into(),
            })
        })
        .collect())
}

async fn download_image(url: &str, out: &Path) -> Result<()> {
    let resp = client()?.get(url).send().await?.error_for_status()?;
    let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    anyhow::ensure!(ct.starts_with("image/"), "no es una imagen ({ct})");
    let bytes = resp.bytes().await?;
    anyhow::ensure!(bytes.len() > 20_000 && bytes.len() < 25_000_000, "tamaño de imagen inesperado");
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out, &bytes)?;
    Ok(())
}

/// A photo is relevant when its title/alt text mentions at least one meaningful query word
/// (search engines return loose matches, e.g. Jupiter for "ice particles").
pub fn relevant(title: &str, query: &str) -> bool {
    let t = title.to_lowercase();
    let stop = ["with", "from", "into", "over", "under", "close", "view", "shot", "image", "photo", "detail", "detailed"];
    query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 3 && !stop.contains(w))
        .any(|w| t.contains(w.trim_end_matches('s')))
}

/// Tries the enabled photo sources for one scene, with broader fallback queries.
async fn find_photo_any(ws: &Path, cfg: &VisualsConfig, queries: &[String], used: &mut Vec<String>, out: &Path) -> Result<String> {
    let mut last = anyhow::anyhow!("sin búsquedas");
    for q in queries.iter().filter(|q| !q.trim().is_empty()) {
        match find_photo(ws, cfg, q, used, out).await {
            Ok(c) => return Ok(c),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Tries the enabled photo sources for one query; returns the credit line on success.
async fn find_photo(ws: &Path, cfg: &VisualsConfig, query: &str, used: &mut Vec<String>, out: &Path) -> Result<String> {
    let mut candidates = Vec::new();
    if cfg.nasa_enabled && is_space_topic(query) {
        candidates.extend(search_nasa(query).await.unwrap_or_default());
    }
    if cfg.pexels_photos_enabled && vault::has_secret(ws, "pexels_api_key") {
        candidates.extend(search_pexels_photos(ws, query).await.unwrap_or_default());
    }
    if cfg.commons_enabled {
        candidates.extend(search_commons(query).await.unwrap_or_default());
    }
    for c in candidates {
        if used.contains(&c.url) || (c.source != "pexels" && !relevant(&c.title, query)) {
            continue;
        }
        if download_image(&c.url, out).await.is_ok() {
            used.push(c.url.clone());
            return Ok(c.credit);
        }
    }
    anyhow::bail!("sin foto libre para «{query}»")
}

// ---------------------------------------------------------------------------------------------
// Per-episode orchestration
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ScenePlan {
    pub query: String,
    pub prompt: String,
    /// 1–3 word English name of the episode's main subject (broad fallback search).
    pub topic: String,
}

/// One cheap brain call turns the script into English search queries and image prompts.
/// Returns the plans and whether they came from the brain (false = keyword fallback, whose
/// prompts are not good enough for AI images).
pub async fn plan_scenes(db: &DbPool, ws: &Path, title: &str, scenes: &[SceneSpec]) -> (Vec<ScenePlan>, bool) {
    let fallback: Vec<ScenePlan> = scenes
        .iter()
        .map(|s| {
            let q = crate::media::stock_query(&s.visual_prompt);
            ScenePlan { query: if q.is_empty() { crate::media::stock_query(title) } else { q }, prompt: s.visual_prompt.clone(), topic: String::new() }
        })
        .collect();
    let listing: String = scenes.iter().enumerate().map(|(i, s)| format!("{}. {}\n", i + 1, s.narration)).collect();
    let resp = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "art_director".into(),
            task: crate::brain::TaskKind::Light,
            system: "You are the art director of a short science video channel. The narration is in Spanish but EVERY \
                     query, prompt and topic you write MUST be in English (for example \"Saturn rings\", never \"anillos de Saturno\"). \
                     For each numbered narration line, \
                     give (a) an English photo search query of 2-4 words naming a concrete, photographable subject, and \
                     (b) an English image prompt (one sentence) describing a striking, scientifically accurate visual for that line, \
                     with subject, setting, lighting and camera angle. Never ask for text in the image. \
                     Also give \"topic\": the main subject of the whole video in 1-3 English words. \
                     Answer ONLY JSON: {\"topic\":\"...\",\"scenes\":[{\"n\":1,\"query\":\"...\",\"prompt\":\"...\"}]}"
                .into(),
            prompt: format!("Video title: {title}\n{listing}"),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !resp.ok {
        return (fallback, false);
    }
    let Some(j) = crate::brain::extract_json(&resp.content) else { return (fallback, false) };
    let mut plans = fallback;
    let mut from_brain = 0;
    if let Some(t) = j["topic"].as_str().map(str::trim).filter(|t| !t.is_empty() && t.len() < 60) {
        for p in plans.iter_mut() {
            p.topic = t.to_string();
        }
    }
    // Models vary: {"scenes":[...]}, a bare array, or n as a string. Missing n = list position.
    let items = j["scenes"].as_array().or_else(|| j.as_array()).cloned().unwrap_or_default();
    for (pos, s) in items.into_iter().enumerate() {
        let n = s["n"]
            .as_u64()
            .or_else(|| s["n"].as_str().and_then(|x| x.trim().parse().ok()))
            .unwrap_or(pos as u64 + 1) as usize;
        if n == 0 || n > plans.len() {
            continue;
        }
        if let Some(q) = s["query"].as_str().map(str::trim).filter(|q| !q.is_empty() && q.len() < 80) {
            tracing::debug!("art_director scene {n}: {q}");
            plans[n - 1].query = q.to_string();
        }
        if let Some(p) = s["prompt"].as_str().map(str::trim).filter(|p| p.len() > 10) {
            plans[n - 1].prompt = p.chars().take(600).collect();
            from_brain += 1;
        }
    }
    (plans, from_brain > 0)
}

/// Fills `image_path` for scenes without a video clip. Returns notes; credits start with "credit: ".
pub async fn fetch_scene_images(db: &DbPool, ws: &Path, title: &str, scenes: &mut [SceneSpec], look: &crate::art_direction::Look) -> Vec<String> {
    let cfg = get_config(db);
    let mut notes = Vec::new();
    if !cfg.enabled {
        return notes;
    }
    if cfg.style == "motion2d" {
        return motion2d_scenes(db, ws, title, scenes, &cfg, look).await;
    }
    let pending: Vec<usize> = scenes.iter().enumerate().filter(|(_, s)| s.clip_path.is_none()).map(|(i, _)| i).collect();
    if pending.is_empty() {
        return notes;
    }
    let ai_ready = cfg.local_ai_enabled && local_ai_ready(ws);
    if !ai_ready && !cfg.photos_enabled {
        return notes;
    }
    let (plans, planned) = plan_scenes(db, ws, title, scenes).await;
    // Without the art director's English prompts the AI would draw the template text: use photos.
    let ai_ready = ai_ready && planned;
    if !planned {
        notes.push("image: el director de arte no respondió (¿Ollama apagado?); solo fotos libres".into());
    }
    let batch = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let dir = ws.join("stills").join(&batch);
    let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
    if ai_ready {
        unload_ollama().await;
    }
    let mut used = Vec::new();
    let mut ai_failed = false;
    for (count, i) in pending.into_iter().enumerate() {
        if count as u32 >= cfg.max_images_per_video {
            break;
        }
        let plan = &plans[i];
        let order: Vec<&str> = if cfg.prefer == "photos" { vec!["photo", "ai"] } else { vec!["ai", "photo"] };
        for src in order {
            match src {
                "ai" if ai_ready && !ai_failed => {
                    let out = dir.join(format!("scene_{}_ai.png", i + 1));
                    let seed = 1000 + (i as u64) * 7919 + batch.bytes().map(|b| b as u64).sum::<u64>();
                    match generate_ai_image(ws, &plan.prompt, &out, seed, cfg.ai_steps, vram).await {
                        Ok(()) => {
                            scenes[i].image_path = Some(out.to_string_lossy().to_string());
                            notes.push(format!("image: scene {} IA local", i + 1));
                            break;
                        }
                        Err(e) => {
                            notes.push(format!("image: scene {} IA falló ({e})", i + 1));
                            ai_failed = true; // don't retry a broken engine for every scene
                        }
                    }
                }
                "photo" if cfg.photos_enabled => {
                    let out = dir.join(format!("scene_{}_photo.jpg", i + 1));
                    let first_two: String = plan.query.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                    let queries = vec![plan.query.clone(), first_two, plan.topic.clone()];
                    match find_photo_any(ws, &cfg, &queries, &mut used, &out).await {
                        Ok(credit) => {
                            scenes[i].image_path = Some(out.to_string_lossy().to_string());
                            notes.push(format!("image: scene {} foto «{}»", i + 1, plan.query));
                            notes.push(format!("credit: {credit}"));
                            break;
                        }
                        Err(e) => notes.push(format!("image: scene {} {e}", i + 1)),
                    }
                }
                _ => {}
            }
        }
    }
    notes
}

/// Builds the ffmpeg filter that fits any still into an exact frame: cover-crop when the aspect
/// is close, otherwise a blurred, darkened fill behind the fitted image. Optional brand grade.
pub fn compose_filter(src_w: u32, src_h: u32, w: u32, h: u32, grade: bool) -> String {
    let src_ratio = src_w as f64 / src_h.max(1) as f64;
    let dst_ratio = w as f64 / h as f64;
    let close = (src_ratio / dst_ratio - 1.0).abs() < 0.18 || src_w == 0;
    // Landscape photo in a vertical frame: make it fill ~62% of the height and trim the sides,
    // so the subject reads on a phone instead of floating in a thin strip.
    let portrait_from_landscape = h > w && src_w > src_h && src_w > 0;
    let base = if portrait_from_landscape && !close {
        let fh = (h as f64 * 0.62).round() as u32 / 2 * 2;
        format!(
            "[0:v]split[a][b];[a]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=28:3,eq=brightness=-0.12:saturation=0.8[bg];\
             [b]scale=-2:{fh}:flags=lanczos,crop='min(iw,{w})':ih[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2"
        )
    } else if close {
        format!("[0:v]scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h}")
    } else {
        format!(
            "[0:v]split[a][b];[a]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=28:3,eq=brightness=-0.12:saturation=0.8[bg];\
             [b]scale={w}:{h}:force_original_aspect_ratio=decrease:flags=lanczos[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2"
        )
    };
    if grade {
        // Lift contrast a touch, warm highlights / violet shadows (house palette), soft vignette.
        format!("{base},eq=contrast=1.06:saturation=1.08,colorbalance=rs=-0.03:bs=0.05:rh=0.04:bh=-0.02,vignette=PI/5,format=rgb24")
    } else {
        format!("{base},format=rgb24")
    }
}

fn probe_size(ffmpeg: &Path, src: &Path) -> (u32, u32) {
    let out = crate::hardware::quiet_cmd(ffmpeg).arg("-hide_banner").arg("-i").arg(src).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
    for line in text.lines().filter(|l| l.contains("Video:")) {
        for tok in line.split(|c: char| c == ',' || c == ' ') {
            if let Some((a, b)) = tok.split_once('x') {
                if let (Ok(w), Ok(h)) = (a.parse::<u32>(), b.parse::<u32>()) {
                    if w > 16 && h > 16 {
                        return (w, h);
                    }
                }
            }
        }
    }
    (0, 0)
}

/// Renders a still into an exact `w`×`h` PNG frame.
pub fn compose_frame(ffmpeg: &Path, src: &Path, out: &Path, w: u32, h: u32, grade: bool) -> Result<()> {
    let (sw, sh) = probe_size(ffmpeg, src);
    let vf = compose_filter(sw, sh, w, h, grade);
    let ok = crate::hardware::quiet_cmd(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(src)
        .args(["-filter_complex", &vf, "-frames:v", "1"])
        .arg(out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    anyhow::ensure!(ok && out.exists(), "ffmpeg no pudo componer {}", src.display());
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Motion 2D (reel style): art director plans one card per narration line
// ---------------------------------------------------------------------------------------------

/// Asks the art director (hybrid routing: Claude/Gemini if enabled, else local) for one card per
/// scene. Returns specs normalized for rendering, plus whether the brain answered.
pub async fn plan_cards(db: &DbPool, ws: &Path, title: &str, scenes: &[SceneSpec], cfg: &VisualsConfig, look: &crate::art_direction::Look) -> (Vec<crate::motion2d::CardScene>, bool) {
    use crate::motion2d::{fallback_scene, CardScene};
    let fallback: Vec<CardScene> = scenes.iter().enumerate().map(|(i, s)| fallback_scene(&s.narration, i)).collect();
    let roles = scenes.iter().any(|s| !s.role.is_empty());
    let listing: String = scenes
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if roles {
                let on = clean_on_screen(&s.on_screen);
                let extra = [(!on.is_empty()).then(|| format!("texto: {on}")), (!s.visual_note.is_empty()).then(|| format!("visual: {}", s.visual_note))]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" | ");
                format!("{}. [{}{}] {}{}\n", i + 1, role_label(&s.role), if s.item_no > 0 { format!(" {}/{}", s.item_no, s.items_total) } else { String::new() }, s.narration, if extra.is_empty() { String::new() } else { format!("  ({extra})") })
            } else {
                format!("{}. {}\n", i + 1, s.narration)
            }
        })
        .collect();
    let role_guide = if roles {
        "\nCada frase trae su ROL según la skill. Úsalo así: gancho → title (titular del gancho; usa el texto si viene); \
         anuncio de ítem → title con badge = número del ítem; problema → stamp verdict bad (X roja); solución → title, flow, compare o counter \
         con el nombre propio de la herramienta o la idea; beneficio → stamp verdict good (✓ verde); giro → character mood surprised; \
         cta → cta con keyword = la PALABRA que se pide comentar (o una palabra corta del llamado); remate → character o title. \
         Dibuja lo que se dice: illustration muestra el sustantivo importante de esa frase.\n"
    } else {
        ""
    };
    let system = format!(
        "Eres el director de arte de un canal de videos cortos verticales en español. Para cada frase numerada diseña UNA escena animada.\n\
         GUÍA DE ESTILO DEL DUEÑO:\n{}\n\
         DIRECCIÓN DE ARTE DE ESTE EPISODIO (única, no uses otra): técnica «{}»; protagonista: {} ({}); escenario: {}. Idea visual: {}\n\
         Layouts posibles: title, list, compare, counter, stat, flow, stamp, character, cta.{role_guide}\n\
         MUY IMPORTANTE: los subtítulos ya escriben en pantalla TODO lo que dice la frase. headline, subtitle, say, left, right e items solo sirven para AÑADIR algo que la frase no dice \
         (el nombre de la cosa, una cifra, un contraste); si repetirían la frase, deja headline vacío y usa layout title. La mayoría de las escenas son solo dibujo y subtítulos. \
         flow y compare llevan SIEMPRE left y right con texto distinto. Máximo 1 de cada 3 escenas con list, compare, flow, counter o stat.\n\
         Campos: layout; headline (máx 4 palabras, en español, o vacío); highlight (UNA palabra del headline); subtitle (opcional, corto); \
         items (solo list, 2-5 elementos de máx 4 palabras); left y right (compare: malo/bueno; flow: origen/destino); number y unit (counter/stat, \
         usa la cifra que dice la frase); verdict (stamp: good|bad); mood (neutral|happy|surprised|thinking|worried); say (character: lo que dice el protagonista, máx 10 palabras); \
         badge (1-3 letras, opcional); keyword (solo cta: la palabra a comentar); illustration (EN INGLÉS, máx 30 palabras: UNA acción concreta y exagerada que muestre LITERALMENTE lo que dice la frase, con objetos \
         reconocibles; escribe HERO donde salga el protagonista, sin describirlo; ej. \"HERO drowning in a tsunami of unpaid bills, holding a tiny umbrella\").\n\
         Cada ilustración es distinta: cambia la acción, los objetos y el lugar dentro del escenario. HERO sale en TODAS y es el único personaje: nunca inventes otras personas. Si otra guía o regla menciona colores, fondos o mascotas fijas, manda la dirección de arte de este episodio. Nada de gente mirando una pantalla.\n\
         Todo texto visible (headline, subtitle, items, left, right, unit, say) va en español natural, sin palabras en inglés. \
         Cada escena DEBE llevar illustration.\n\
         Responde SOLO JSON: {{\"scenes\":[{{\"n\":1,\"layout\":\"...\",\"headline\":\"...\",\"highlight\":\"...\",\"illustration\":\"...\"}}]}}{}",
        cfg.style_notes,
        look.style_label,
        look.hero,
        look.hero_prompt,
        look.world,
        look.concept,
        crate::knowledge::context_for(db, crate::brain::TaskKind::Light, title)
    );
    let resp = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "art_director".into(),
            task: crate::brain::TaskKind::Light,
            system,
            prompt: format!("Video: {title}\n{listing}"),
            want_json: true,
            schema: None,
        },
    )
    .await;
    if !resp.ok {
        return (fallback, false);
    }
    let Some(j) = crate::brain::extract_json(&resp.content) else { return (fallback, false) };
    let items = j["scenes"].as_array().or_else(|| j.as_array()).cloned().unwrap_or_default();
    let mut out = fallback;
    let mut got = 0;
    for (pos, it) in items.into_iter().enumerate() {
        let n = it["n"].as_u64().or_else(|| it["n"].as_str().and_then(|x| x.trim().parse().ok())).unwrap_or(pos as u64 + 1) as usize;
        if n == 0 || n > out.len() {
            continue;
        }
        if let Ok(mut card) = serde_json::from_value::<CardScene>(it.clone()) {
            for t in [&mut card.headline, &mut card.subtitle, &mut card.left, &mut card.right, &mut card.say, &mut card.unit] {
                *t = clean_on_screen(t);
            }
            card.items = card.items.iter().map(|t| clean_on_screen(t)).collect();
            out[n - 1] = card.normalized(&scenes[n - 1].narration);
            got += 1;
        }
    }
    if roles {
        apply_skill_roles(&mut out, scenes);
    }
    (out, got > 0)
}

/// Removes stage directions that models leave inside the visible text ("Verdict Bad: …",
/// "Píldora violeta: …", "[MUELLES]", "| Flecha…", "#0D161F", "Vorti: …"). Empty = nothing usable.
pub fn clean_on_screen(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in s.chars() {
        match ch {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    // keep the first part of "texto | dirección" lists that reads as text
    let directions = [
        "flecha", "píldora", "pildora", "fondo", "animación", "animacion", "aparece", "crash", "zoom", "esquina", "verdict", "layout", "badge", "sello", "icono", "ícono", "tarjeta",
        "casilla", "contador", "subtítulo", "subtitulo", "highlight", "resaltad", "transición", "personaje", "mascota", "cámara", "plano ", "stamp", "headline", "texto en pantalla", "muelle",
    ];
    let is_direction = |t: &str| {
        let l = t.trim().to_lowercase();
        l.contains('#') || directions.iter().any(|d| l.starts_with(d)) || (l.split_whitespace().count() <= 3 && directions.iter().any(|d| l.contains(d)))
    };
    for part in out.split(['|', '\n', '•', '→']) {
        let mut p = part.trim();
        // "Etiqueta: texto" — drop the label when it is a direction or a speaker
        while let Some((label, rest)) = p.split_once(':') {
            let words = label.split_whitespace().count();
            if words <= 4 && (is_direction(label) || ["vorti", "hero", "protagonista", "narrador", "voz", "texto", "título", "titular", "globo", "bocadillo"].iter().any(|k| label.to_lowercase().contains(k))) {
                p = rest.trim();
            } else {
                break;
            }
        }
        let p = p.trim_matches(|c: char| c == '"' || c == '«' || c == '»' || c == '“' || c == '”' || c == '*' || c == '-' || c.is_whitespace());
        if p.chars().filter(|c| c.is_alphanumeric()).count() >= 2 && !is_direction(p) {
            return p.split_whitespace().filter(|w| !w.starts_with('#')).collect::<Vec<_>>().join(" ");
        }
    }
    String::new()
}

fn role_label(role: &str) -> &str {
    match role {
        "hook" => "gancho",
        "item_intro" => "anuncio de ítem",
        "problem" => "problema",
        "solution" => "solución",
        "benefit" => "beneficio",
        "giro" => "giro",
        "cta" => "cta",
        "remate" => "remate",
        _ => "escena",
    }
}

/// Enforces the skill's visual grammar whatever the art director wrote: list counter, red X on
/// the problem, green ✓ on the benefit, the CTA box, and 1–3 crash zooms on the punchlines.
pub fn apply_skill_roles(cards: &mut [crate::motion2d::CardScene], scenes: &[SceneSpec]) {
    let items_total = scenes.iter().map(|s| s.items_total).max().unwrap_or(0);
    let last_item = scenes.iter().map(|s| s.item_no).max().unwrap_or(0);
    let mut zooms = 0;
    for (i, (c, s)) in cards.iter_mut().zip(scenes).enumerate() {
        let first_of_block = i == 0 || scenes[i - 1].block_index != s.block_index;
        let on_screen = clean_on_screen(&s.on_screen);
        if first_of_block && c.headline.trim().is_empty() && !on_screen.is_empty() {
            c.headline = on_screen.clone();
        }
        match s.role.as_str() {
            "item_intro" => {
                c.layout = "title".into();
                c.badge = s.item_no.to_string();
                if first_of_block && !on_screen.is_empty() {
                    c.headline = on_screen.clone();
                }
            }
            "problem" => {
                c.layout = "stamp".into();
                c.verdict = "bad".into();
            }
            "benefit" => {
                c.layout = "stamp".into();
                c.verdict = "good".into();
            }
            "solution" if c.layout == "stamp" || c.layout == "character" => c.layout = "title".into(),
            "giro" => {
                c.layout = "character".into();
                c.mood = "surprised".into();
                if c.say.trim().is_empty() {
                    // what fits the balloon, cut between words
                    c.say = crate::motion2d::short_chars(&s.narration, 70);
                }
            }
            "cta" => {
                c.layout = "cta".into();
                // the word typed in the box is the one the voice asks for, whatever the model wrote
                c.keyword = crate::production::cta_word(&s.narration).unwrap_or_else(|| cta_keyword(&s.narration));
            }
            "remate" if c.layout != "character" && c.layout != "title" => c.layout = "title".into(),
            _ => {}
        }
        if items_total >= 2 {
            if s.item_no > 0 {
                c.progress = format!("{}/{items_total}", s.item_no);
            } else if s.role == "hook" {
                c.progress = format!("0/{items_total}");
            }
        }
        let punch = s.role == "remate" || (s.role == "benefit" && s.item_no == last_item && last_item > 0) || s.role == "giro";
        if punch && zooms < 3 && first_of_block_or_benefit(s, i, scenes) {
            c.crash_zoom = true;
            zooms += 1;
        }
        c.shake = s.narration.trim_end().ends_with('!');
        *c = std::mem::take(c).normalized(&s.narration);
    }
}

fn first_of_block_or_benefit(s: &SceneSpec, i: usize, scenes: &[SceneSpec]) -> bool {
    s.role == "benefit" || i == 0 || scenes[i - 1].block_index != s.block_index
}

/// Re-encodes a downloaded picture (JPEG/WebP saved as .png) as a real PNG for the renderer.
fn normalize_png(ff: &Path, p: &Path) -> bool {
    let tmp = p.with_extension("tmp.png");
    let ok = crate::hardware::quiet_cmd(ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(p)
        .args(["-vf", &{ let (w, h) = crate::canvas::dims(); format!("scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h}") }, "-frames:v", "1"])
        .arg(&tmp)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    ok && std::fs::rename(&tmp, p).is_ok()
}

/// "Comenta ATAJOS y te…" → "ATAJOS": the first all-caps word, else the word after "comenta".
pub fn cta_keyword(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if let Some(w) = words.iter().find(|w| {
        let t: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
        t.chars().count() >= 3 && t.chars().all(|c| !c.is_lowercase()) && t.chars().any(|c| c.is_alphabetic())
    }) {
        return w.chars().filter(|c| c.is_alphanumeric()).collect();
    }
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    if let Some(p) = low.iter().position(|w| w.starts_with("comenta")) {
        if let Some(n) = words.get(p + 1) {
            return n.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase();
        }
    }
    "COMENTA".into()
}

/// Renders every scene without a clip as an animated card clip (in parallel, off the async runtime).
async fn motion2d_scenes(db: &DbPool, ws: &Path, title: &str, scenes: &mut [SceneSpec], cfg: &VisualsConfig, look: &crate::art_direction::Look) -> Vec<String> {
    let mut notes = Vec::new();
    let Some(ff) = crate::runtime_tools::resolve_ffmpeg(ws) else {
        notes.push("motion2d: FFmpeg no está instalado".into());
        return notes;
    };
    // a long video is planned in parts: the art director forgets scenes when there are too many
    let (mut cards, mut planned) = (Vec::new(), true);
    let size = if scenes.len() > 30 { 14 } else { scenes.len().max(1) };
    for (k, part) in scenes.chunks(size).enumerate() {
        if scenes.len() > size {
            crate::operation::stage("Escenas", &format!("Director de arte: escenas {} a {} de {}", k * size + 1, k * size + part.len(), scenes.len()));
        }
        let (c, ok) = plan_cards(db, ws, title, part, cfg, look).await;
        cards.extend(c);
        planned &= ok;
        if crate::operation::cancel_requested() {
            break;
        }
    }
    while cards.len() < scenes.len() {
        cards.push(crate::motion2d::fallback_scene(&scenes[cards.len()].narration, cards.len()));
    }
    // the title of each part of a long video
    for (c, s) in cards.iter_mut().zip(scenes.iter()).filter(|(_, s)| s.role == "capitulo") {
        c.layout = "chapter".into();
        c.headline = s.on_screen.clone();
        c.badge = s.item_no.to_string();
        c.progress.clear();
    }
    if !planned {
        notes.push("motion2d: el director de arte no respondió; se usaron tarjetas automáticas".into());
    }
    let level = crate::tuning::current().screen_text;
    let mut cards = cards;
    for (c, s) in cards.iter_mut().zip(scenes.iter()).filter(|(_, s)| s.role != "capitulo") {
        c.declutter(&s.narration, level);
    }
    // on a long video a picture lasts longer on screen: about one every seven seconds
    let budget = if crate::canvas::is_wide() { ((scenes.iter().map(|s| s.duration_sec).sum::<f64>() / 6.5) as usize).clamp(20, 90) } else { cfg.max_images_per_video as usize };
    let batch = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();
    let dir = ws.join("motion2d").join(&batch);
    // One illustration per scene (two for long ones), all in the drawing style of the episode.
    let mut illus: std::collections::HashMap<usize, Vec<PathBuf>> = std::collections::HashMap::new();
    let prompt_of = |i: usize| -> String {
        let p = if cards[i].illustration.trim().is_empty() { scenes[i].visual_prompt.trim() } else { cards[i].illustration.trim() };
        if p.is_empty() {
            format!("HERO reacting to: {}", scenes[i].narration)
        } else if p.contains("HERO") {
            p.to_string()
        } else {
            // without the protagonist the engine invents a different person in every scene
            format!("HERO, the only character of the picture, in this scene: {p}")
        }
    };
    let wanted: Vec<usize> = (0..scenes.len()).filter(|i| scenes[*i].clip_path.is_none()).collect();
    if cfg.prefer == "photos" && cfg.photos_enabled {
        let mut used = Vec::new();
        for (n, i) in wanted.iter().copied().enumerate() {
            if n as u32 >= cfg.max_images_per_video || crate::operation::cancel_requested() {
                break;
            }
            crate::operation::stage("Escenas", &format!("Buscando foto real {}/{}", n + 1, wanted.len()));
            let out = dir.join(format!("illus_{}.png", i + 1));
            let q = crate::media::stock_query(&prompt_of(i).replace("HERO", ""));
            let two: String = q.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            if let Ok(credit) = find_photo_any(ws, cfg, &[q, two], &mut used, &out).await {
                if normalize_png(&ff, &out) {
                    illus.insert(i, vec![out]);
                    notes.push(format!("credit: {credit}"));
                }
            }
        }
    }
    let to_draw: Vec<usize> = wanted.iter().copied().filter(|i| !illus.contains_key(i)).collect();
    if cfg.local_ai_enabled && local_ai_ready(ws) && !to_draw.is_empty() {
        unload_ollama().await;
        let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
        // first shot of every scene, then a second one for the longest scenes while the budget lasts
        let mut jobs: Vec<(usize, bool)> = to_draw.iter().map(|i| (*i, false)).collect();
        jobs.extend(to_draw.iter().filter(|i| scenes[**i].duration_sec >= 3.2).map(|i| (*i, true)));
        if crate::canvas::is_wide() && to_draw.len() > budget {
            // the titles of the parts and one of every few sentences, spread over the whole video
            let step = to_draw.len() as f64 / budget as f64;
            let mut keep: Vec<usize> = (0..budget).filter_map(|k| to_draw.get((k as f64 * step) as usize).copied()).collect();
            keep.extend(to_draw.iter().copied().filter(|i| scenes[*i].role == "capitulo" || *i == 0));
            keep.sort_unstable();
            keep.dedup();
            jobs = keep.into_iter().map(|i| (i, false)).collect();
        } else {
            jobs.truncate(budget);
        }
        let total = jobs.len();
        let mut failed = 0;
        for (n, (i, second)) in jobs.into_iter().enumerate() {
            if crate::operation::cancel_requested() {
                break;
            }
            crate::operation::stage("Escenas", &format!("Dibujando en «{}»: imagen {}/{total}", look.style_label, n + 1));
            let out = dir.join(format!("illus_{}{}.png", i + 1, if second { "b" } else { "" }));
            match generate_illustration(ws, look, &prompt_of(i), i, second, &out, cfg.ai_steps, vram).await {
                Ok(()) => {
                    failed = 0;
                    illus.entry(i).or_default().push(out);
                }
                Err(e) => {
                    notes.push(format!("motion2d: ilustración {} falló ({e})", i + 1));
                    // one bad picture doesn't cost the rest; two in a row means the engine is broken
                    failed += 1;
                    if failed >= 2 {
                        break;
                    }
                }
            }
        }
    }
    // Without the local engine: Gemini pictures when the owner enabled them, then free photos.
    let missing: Vec<usize> = wanted.iter().copied().filter(|i| !illus.contains_key(i)).collect();
    if !missing.is_empty() && !crate::operation::cancel_requested() {
        // a photo among drawings looks like a mistake: with most scenes drawn, the rest show the
        // nearest drawing
        let photos = cfg.photos_enabled && (cfg.prefer == "photos" || illus.len() * 2 < wanted.len());
        let mut gemini_ok = true;
        let mut used = Vec::new();
        for (n, i) in missing.iter().copied().enumerate() {
            if n as u32 >= cfg.max_images_per_video || crate::operation::cancel_requested() || (!gemini_ok && !photos) {
                break;
            }
            crate::operation::stage("Escenas", &format!("Buscando imagen {}/{}", n + 1, missing.len()));
            let out = dir.join(format!("illus_{}.png", i + 1));
            if gemini_ok {
                let full = crate::art_direction::illustration_prompt(look, &prompt_of(i), i, false);
                let g = crate::gemini_images::generate_image_if_enabled(db, ws, &full, crate::canvas::name(), &out).await;
                if g.used_gemini && out.exists() && normalize_png(&ff, &out) {
                    illus.insert(i, vec![out]);
                    continue;
                }
                gemini_ok = false; // disabled, no key or out of quota: don't insist on every scene
            }
            if photos {
                let q = crate::media::stock_query(&prompt_of(i).replace("HERO", ""));
                let two: String = q.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                if let Ok(credit) = find_photo_any(ws, cfg, &[q, two], &mut used, &out).await {
                    if normalize_png(&ff, &out) {
                        illus.insert(i, vec![out]);
                        notes.push(format!("credit: {credit}"));
                    }
                }
            }
        }
    }
    let drawn = illus.len();
    // The poster and split layouts reserve a band for a headline: without headlines it would be an
    // empty strip, so those episodes use the whole frame.
    if drawn > 0 {
        let mut t = crate::motion2d::theme();
        let titled = wanted.iter().filter(|i| !cards[**i].headline.is_empty()).count();
        if matches!(t.composition.as_str(), "poster" | "split") && titled * 10 < wanted.len() * 7 {
            t.composition = "full".into();
            crate::motion2d::set_theme(Some(t));
        }
    }
    if drawn == 0 {
        // nothing to show in the picture area: use the layout made for cards and character
        let mut t = crate::motion2d::theme();
        t.composition = "full".into();
        if t.surface == "none" {
            t.surface = "flat".into();
        }
        crate::motion2d::set_theme(Some(t));
    } else {
        // a scene without its own picture shows the nearest one instead of an empty frame
        for i in wanted.iter().copied() {
            if !illus.contains_key(&i) {
                if let Some(k) = illus.keys().copied().min_by_key(|k| k.abs_diff(i)) {
                    let p = illus[&k].last().cloned().into_iter().collect();
                    illus.insert(i, p);
                }
            }
        }
    }
    notes.push(format!("look: {} · {} · {drawn}/{} escenas con imagen", look.style_label, look.hero, wanted.len()));
    let first_prompts: Vec<String> = (0..scenes.len().min(8)).map(&prompt_of).collect();
    notes.extend(kling_first_scenes(db, ws, title, scenes, &illus, &dir, look, &first_prompts).await);
    crate::operation::stage("Escenas", "Animando las escenas");
    for (i, s) in scenes.iter_mut().enumerate() {
        s.card = serde_json::to_value(&cards[i]).ok();
        s.shots = illus.get(&i).map(|v| v.iter().map(|p| p.to_string_lossy().to_string()).collect()).unwrap_or_default();
    }
    let results = render_cards(&ff, &dir, scenes).await;
    for (i, layout, res) in results {
        match res {
            Ok(p) => {
                scenes[i].clip_path = Some(p.to_string_lossy().to_string());
                notes.push(format!("motion2d: escena {} {layout}", i + 1));
            }
            Err(e) => notes.push(format!("motion2d: escena {} falló ({e})", i + 1)),
        }
    }
    notes
}

/// Kling animates the drawing of the first scenes (the hook), so its clip has the same protagonist
/// and style as the rest. Off, out of budget or failing: the scene keeps its own animation.
async fn kling_first_scenes(
    db: &DbPool,
    ws: &Path,
    title: &str,
    scenes: &mut [SceneSpec],
    illus: &std::collections::HashMap<usize, Vec<PathBuf>>,
    dir: &Path,
    look: &crate::art_direction::Look,
    prompts: &[String],
) -> Vec<String> {
    let cfg = crate::kling::get_config(db);
    let mut notes = Vec::new();
    if !cfg.enabled || !crate::kling::credentials_set(ws) {
        return notes;
    }
    for i in 0..prompts.len().min(cfg.clips_per_video as usize) {
        if scenes[i].clip_path.is_some() || crate::operation::cancel_requested() {
            continue;
        }
        crate::operation::stage("Escenas", &format!("Kling anima la escena {}", i + 1));
        let what = clean_ai_prompt(&prompts[i]).replacen("HERO", &look.hero_prompt, 1).replace("HERO", "the same character");
        let prompt = format!("{what}. Lively character motion, smooth camera, keep the drawing style, the character and the colours of the first frame. No text. Topic: {title}");
        let out = dir.join(format!("kling_{}.mp4", i + 1));
        let first = illus.get(&i).and_then(|v| v.first()).cloned();
        match crate::kling::generate_clip_from(db, ws, None, Some(i + 1), &prompt, first.as_deref(), &out).await {
            Ok(p) => {
                scenes[i].clip_path = Some(p.to_string_lossy().to_string());
                notes.push(format!("kling: scene {} ok", i + 1));
            }
            Err(e) => {
                notes.push(format!("kling: scene {} skipped ({e})", i + 1));
                break;
            }
        }
    }
    notes
}

/// Animates the card of every scene that has no clip yet, each one starting from the picture the
/// scene before left on screen. A few at a time: every one draws full-HD frames.
async fn render_cards(ff: &Path, dir: &Path, scenes: &[SceneSpec]) -> Vec<(usize, String, Result<PathBuf>)> {
    struct Job {
        i: usize,
        card: crate::motion2d::CardScene,
        dur: f32,
        shots: Vec<PathBuf>,
        before: Option<(PathBuf, f32, usize)>,
    }
    let paths = |s: &SceneSpec| s.shots.iter().map(PathBuf::from).filter(|p| p.exists()).collect::<Vec<_>>();
    let jobs: Vec<Job> = scenes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.clip_path.is_none())
        .filter_map(|(i, s)| {
            let card = serde_json::from_value(s.card.clone()?).ok()?;
            let before = (i > 0 && scenes[i - 1].clip_path.is_none()).then(|| &scenes[i - 1]).and_then(|p| {
                let v = paths(p);
                v.last().cloned().map(|l| (l, p.duration_sec as f32, v.len()))
            });
            Some(Job { i, card, dur: s.duration_sec as f32, shots: paths(s), before })
        })
        .collect();
    let (ff, dir) = (ff.to_path_buf(), dir.to_path_buf());
    tokio::task::spawn_blocking(move || {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new(Vec::new());
        let workers = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(4).clamp(2, 10);
        std::thread::scope(|sc| {
            for _ in 0..workers {
                sc.spawn(|| loop {
                    let Some(j) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) else { break };
                    let file = dir.join(format!("scene_{}.mp4", j.i + 1));
                    let r = crate::motion2d::render_scene_clip_after(&ff, &j.card, j.dur, 1000 + j.i as u64, &dir, &file, &j.shots, j.before.clone());
                    out.lock().unwrap().push((j.i, j.card.layout.clone(), r));
                });
            }
        });
        let mut v = out.into_inner().unwrap();
        v.sort_by_key(|(i, _, _)| *i);
        v
    })
    .await
    .unwrap_or_default()
}

/// Draws the scenes again with their saved cards and pictures, for a new narration (re-render).
pub fn redraw_cards(ws: &Path, scenes: &mut [SceneSpec]) {
    let Some(ff) = crate::runtime_tools::resolve_ffmpeg(ws) else { return };
    let dir = ws.join("motion2d").join(&uuid::Uuid::new_v4().simple().to_string()[..10]);
    for i in 0..scenes.len() {
        let Some(card) = scenes[i].card.clone().and_then(|c| serde_json::from_value::<crate::motion2d::CardScene>(c).ok()) else { continue };
        let shots: Vec<PathBuf> = scenes[i].shots.iter().map(PathBuf::from).filter(|p| p.exists()).collect();
        if shots.is_empty() {
            continue; // its pictures are gone: the clip it already has is kept
        }
        let mut card = card;
        card.declutter(&scenes[i].narration, crate::tuning::current().screen_text);
        let file = dir.join(format!("scene_{}.mp4", i + 1));
        if crate::motion2d::render_scene_clip_with(&ff, &card, scenes[i].duration_sec as f32, 1000 + i as u64, &dir, &file, &shots).is_ok() {
            scenes[i].clip_path = Some(file.to_string_lossy().to_string());
        }
    }
}

/// Owner preview: one image from the chosen source, composed as a final 9:16 frame.
/// Returns (PNG path, description of where it came from).
pub async fn sample_image(db: &DbPool, ws: &Path, source: &str, text: &str) -> Result<(PathBuf, String)> {
    let cfg = get_config(db);
    let dir = ws.join("stills").join("sample");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let (raw, label) = if source == "ai" {
        anyhow::ensure!(local_ai_ready(ws), "Primero instala el generador de imágenes local");
        unload_ollama().await;
        let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
        let raw = dir.join("raw.png");
        let started = std::time::Instant::now();
        generate_ai_image(ws, text, &raw, 7, cfg.ai_steps, vram).await?;
        (raw, format!("IA local (Z-Image-Turbo) en {:.0} s", started.elapsed().as_secs_f64()))
    } else {
        let raw = dir.join("raw.jpg");
        let mut used = Vec::new();
        let credit = find_photo_any(ws, &VisualsConfig { photos_enabled: true, ..cfg.clone() }, &[text.to_string()], &mut used, &raw).await?;
        (raw, credit)
    };
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let out = dir.join("frame.png");
    compose_frame(&ff, &raw, &out, 1080, 1920, cfg.brand_grade)?;
    Ok((out, label))
}

/// Credits collected for an episode (lines that start with "credit: " in the production notes).
pub fn credits_from_script(script: &serde_json::Value) -> Vec<String> {
    script["kling"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).filter_map(|s| s.strip_prefix("credit: ")).map(String::from).collect())
        .unwrap_or_default()
}

/// Encyclopedia articles the script was written with.
pub fn sources_from_script(script: &serde_json::Value) -> Vec<String> {
    script["kling"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).filter_map(|s| s.strip_prefix("source: ")).map(|t| format!("«{t}»")).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_filter_rejects_share_alike_and_nc() {
        for ok in ["Public domain", "CC0", "CC BY 4.0", "CC BY 2.0", "PD-USGov-NASA", "cc-by-3.0", "Public domain and CC0 (Fund)"] {
            assert!(commons_license_ok(ok), "{ok}");
        }
        for bad in ["CC BY-SA 4.0", "CC BY-NC 2.0", "CC BY-ND 3.0", "GFDL", "CC BY-NC-SA 3.0", "All rights reserved", ""] {
            assert!(!commons_license_ok(bad), "{bad}");
        }
    }

    #[test]
    fn commons_parser_keeps_only_reusable_large_images() {
        let j = serde_json::json!({"query": {"pages": {
            "2": {"index": 2, "title": "File:Hummingbird.jpg", "imageinfo": [{"mime": "image/jpeg", "width": 3000, "height": 2000,
                  "thumburl": "https://upload.wikimedia.org/t/h.jpg",
                  "extmetadata": {"LicenseShortName": {"value": "CC BY 4.0"}, "Artist": {"value": "<a href='x'>Ana Pérez</a>"}}}]},
            "1": {"index": 1, "title": "File:SA.jpg", "imageinfo": [{"mime": "image/jpeg", "width": 3000, "height": 2000,
                  "thumburl": "https://upload.wikimedia.org/t/sa.jpg",
                  "extmetadata": {"LicenseShortName": {"value": "CC BY-SA 4.0"}, "Artist": {"value": "X"}}}]},
            "3": {"index": 3, "title": "File:Small.png", "imageinfo": [{"mime": "image/png", "width": 400, "height": 300,
                  "thumburl": "https://upload.wikimedia.org/t/s.png",
                  "extmetadata": {"LicenseShortName": {"value": "CC0"}, "Artist": {"value": "Y"}}}]}
        }}});
        let c = parse_commons(&j);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].url, "https://upload.wikimedia.org/t/h.jpg");
        assert!(c[0].credit.contains("Ana Pérez") && c[0].credit.contains("CC BY 4.0"), "{}", c[0].credit);
    }

    #[test]
    fn compose_filter_picks_crop_or_blur_fill() {
        assert!(!compose_filter(768, 1344, 1080, 1920, false).contains("boxblur"));
        assert!(compose_filter(768, 1344, 1920, 1080, false).contains("boxblur"));
        assert!(compose_filter(3000, 2000, 1080, 1920, false).contains("scale=-2:1190"));
        assert!(compose_filter(1920, 1080, 1920, 1080, true).contains("vignette"));
    }

    #[test]
    fn relevance_needs_a_query_word_in_the_title() {
        assert!(relevant("Saturn during Equinox.jpg", "Saturn rings ice"));
        assert!(!relevant("Jupiter Global Map (2019).png", "ice particles swirling"));
        assert!(relevant("Hummingbirds in flight", "hummingbird wings"));
    }

    #[test]
    fn ai_prompts_lose_anything_that_looks_like_a_caption() {
        let p = clean_ai_prompt("Vórtica visual scene 2 for \"Por qué los volcanes\" with the title text «Hola» on a sign. Lava fountain at night.");
        assert!(!p.contains("Por qué") && !p.contains("Hola") && !p.to_lowercase().contains("vórtica"), "{p}");
        assert!(!p.contains("title") && !p.contains(" text ") && !p.contains("sign"), "{p}");
        assert!(p.contains("Lava fountain at night"), "{p}");
    }

    #[test]
    fn space_topics_detected() {
        assert!(is_space_topic("Saturn rings close up"));
        assert!(!is_space_topic("hummingbird wings"));
    }

    #[test]
    fn credits_are_extracted() {
        let s = serde_json::json!({"kling": ["image: scene 1 foto", "credit: Foto: Ana (Pexels)", "stock: x"]});
        assert_eq!(credits_from_script(&s), vec!["Foto: Ana (Pexels)".to_string()]);
    }
}

#[cfg(test)]
mod split_tests {
    #[test]
    fn stacked_panels_are_told_from_one_scene() {
        let dir = std::env::temp_dir().join(format!("orivon_split_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let draw = |name: &str, seam: bool| {
            let mut p = tiny_skia::Pixmap::new(480, 480).unwrap();
            for y in 0..480usize {
                for x in 0..480usize {
                    let v = if seam && y >= 240 { 40 } else { (120 + y / 8) as u8 };
                    // one scene: a table edge that only crosses part of the picture
                    let v = if !seam && y >= 240 && x < 300 { 40 } else { v };
                    let k = (y * 480 + x) * 4;
                    p.data_mut()[k..k + 4].copy_from_slice(&[v, v, v, 255]);
                }
            }
            let f = dir.join(name);
            p.save_png(&f).unwrap();
            f
        };
        assert!(super::is_split(&draw("a.png", true)));
        assert!(!super::is_split(&draw("b.png", false)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
