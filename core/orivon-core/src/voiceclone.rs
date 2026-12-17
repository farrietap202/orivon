//! The owner's own voice, cloned locally so the narration does not sound like an AI voice.
//!
//! Engine: Chatterbox Multilingual V3 (Resemble AI, MIT licence, Spanish supported), zero-shot
//! cloning from a short reference recording. Everything lives in the data folder:
//! * `bin/voiceclone/uv[.exe]` — Astral's uv (pinned SHA-256) creates an isolated Python 3.11,
//! * `bin/voiceclone/venv` — chatterbox-tts + PyTorch (CUDA on NVIDIA, Metal/CPU on Mac),
//! * `models/hf` — the model weights (HF_HOME), downloaded on the first run,
//! * `voices/owner_ref.wav` — the owner's reference clip (recorded or uploaded in the app).
//!
//! Synthesis runs one Python process per episode that loads the model once and renders every
//! scene. Chatterbox embeds an imperceptible watermark (Perth) in what it generates.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

const UV_VERSION: &str = "0.13.17";

fn uv_bundle() -> Option<(&'static str, &'static str)> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(("uv-x86_64-pc-windows-msvc.zip", "36f0b1614657755db8782842a627bc56f293a6275cfc5d14fa2d62b215646a55"))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(("uv-aarch64-apple-darwin.tar.gz", "12d7e5283a4107716389940d8b7b9eff3e5e8152edf3cf51b26d3a7b6736b4ab"))
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(("uv-x86_64-apple-darwin.tar.gz", "eb37547e938896bcaa35fb0d7e52b41cb5f62cf4e41f5ea5cc676216e8ef25ff"))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(("uv-x86_64-unknown-linux-gnu.tar.gz", "aed32e5d7f83da8d91dc5cd266791282eb2c4d0393ae825d26786d1cf72ac55c"))
    } else {
        None
    }
}

const SCRIPT: &str = r#"
import json, sys, os
import torch, torchaudio as ta
from chatterbox.mtl_tts import ChatterboxMultilingualTTS

job = json.load(open(sys.argv[1], encoding="utf-8"))
device = "cuda" if torch.cuda.is_available() else ("mps" if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available() else "cpu")
model = ChatterboxMultilingualTTS.from_pretrained(device=device, t3_model="v3")
print("loaded", device, flush=True)
if job.get("warmup"):
    sys.exit(0)
for j in job["jobs"]:
    wav = model.generate(
        j["text"],
        language_id=job.get("lang", "es"),
        audio_prompt_path=job["ref"],
        exaggeration=float(job.get("exaggeration", 0.5)),
        cfg_weight=float(job.get("cfg_weight", 0.5)),
    )
    ta.save(j["out"], wav, model.sr)
    print("done", j["out"], flush=True)
"#;

fn root(ws: &Path) -> PathBuf {
    ws.join("bin").join("voiceclone")
}

fn uv_exe(ws: &Path) -> PathBuf {
    root(ws).join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

fn venv_python(ws: &Path) -> PathBuf {
    let v = root(ws).join("venv");
    if cfg!(windows) {
        v.join("Scripts").join("python.exe")
    } else {
        v.join("bin").join("python")
    }
}

pub fn reference_path(ws: &Path) -> PathBuf {
    ws.join("voices").join("owner_ref.wav")
}

fn ready_marker(ws: &Path) -> PathBuf {
    root(ws).join(".ready")
}

pub fn engine_ready(ws: &Path) -> bool {
    venv_python(ws).exists() && ready_marker(ws).exists()
}

pub fn reference_ready(ws: &Path) -> bool {
    std::fs::metadata(reference_path(ws)).map(|m| m.len() > 48_000).unwrap_or(false)
}

/// Ready to narrate with the owner's voice.
pub fn ready(ws: &Path) -> bool {
    engine_ready(ws) && reference_ready(ws)
}

static PROGRESS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
fn progress(s: Option<String>) {
    *PROGRESS.lock().unwrap() = s;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceCloneStatus {
    pub supported: bool,
    pub engine_ready: bool,
    pub reference_ready: bool,
    pub reference_secs: f64,
    pub install_progress: Option<String>,
}

pub fn status(ws: &Path) -> VoiceCloneStatus {
    let secs = std::fs::metadata(reference_path(ws)).map(|m| (m.len().saturating_sub(44)) as f64 / (24_000.0 * 2.0)).unwrap_or(0.0);
    VoiceCloneStatus {
        supported: uv_bundle().is_some(),
        engine_ready: engine_ready(ws),
        reference_ready: reference_ready(ws),
        reference_secs: (secs * 10.0).round() / 10.0,
        install_progress: PROGRESS.lock().unwrap().clone(),
    }
}

fn cmd(program: &Path, ws: &Path) -> std::process::Command {
    let mut c = crate::hardware::quiet_cmd(program);
    let r = root(ws);
    // Keep Python, caches and model weights inside the data folder (e.g. drive H), never in C:\Users.
    c.env("UV_PYTHON_INSTALL_DIR", r.join("python"))
        .env("UV_CACHE_DIR", r.join("cache"))
        .env("HF_HOME", ws.join("models").join("hf"))
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");
    c
}

fn run(mut c: std::process::Command, what: &str) -> Result<()> {
    let out = c.output().with_context(|| format!("no se pudo ejecutar: {what}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        anyhow::bail!("{what} falló: {tail}");
    }
    Ok(())
}

fn has_nvidia() -> bool {
    crate::hardware::quiet_cmd("nvidia-smi").arg("-L").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// One-click install (≈5–7 GB with CUDA PyTorch and the model). Idempotent; run in the background.
pub async fn install(ws: &Path) -> Result<String> {
    let (file, sha) = uv_bundle().ok_or_else(|| anyhow::anyhow!("La voz clonada no tiene versión para este equipo"))?;
    let ws = ws.to_path_buf();
    let result = async {
        let r = root(&ws);
        std::fs::create_dir_all(&r)?;
        if !uv_exe(&ws).exists() {
            progress(Some("Descargando el instalador de Python (uv)…".into()));
            let url = format!("https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/{file}");
            let bytes = reqwest::Client::builder().timeout(Duration::from_secs(600)).build()?.get(&url).send().await?.error_for_status()?.bytes().await?;
            let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            anyhow::ensure!(got == sha, "checksum incorrecto para {file}");
            let archive = r.join(file);
            std::fs::write(&archive, &bytes)?;
            let ok = crate::hardware::quiet_cmd("tar").arg("-xf").arg(&archive).arg("-C").arg(&r).status().map(|s| s.success()).unwrap_or(false);
            let _ = std::fs::remove_file(&archive);
            anyhow::ensure!(ok, "no se pudo descomprimir uv");
            // tar.gz bundles keep uv inside a folder: move it up
            if !uv_exe(&ws).exists() {
                if let Some(found) = walk_find(&r, if cfg!(windows) { "uv.exe" } else { "uv" }) {
                    std::fs::rename(found, uv_exe(&ws))?;
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(uv_exe(&ws), std::fs::Permissions::from_mode(0o755));
            }
            anyhow::ensure!(uv_exe(&ws).exists(), "uv no quedó instalado");
        }
        let ws2 = ws.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            let ws = ws2;
            if !venv_python(&ws).exists() {
                progress(Some("Creando el entorno de Python 3.11…".into()));
                let mut c = cmd(&uv_exe(&ws), &ws);
                c.args(["venv", "--python", "3.11"]).arg(root(&ws).join("venv"));
                run(c, "crear el entorno de Python")?;
            }
            progress(Some("Instalando Chatterbox y PyTorch (varios GB, puede tardar)…".into()));
            let mut c = cmd(&uv_exe(&ws), &ws);
            c.args(["pip", "install", "--python"]).arg(venv_python(&ws));
            if cfg!(windows) && has_nvidia() {
                c.args([
                    "--index-url",
                    "https://download.pytorch.org/whl/cu124",
                    "--extra-index-url",
                    "https://pypi.org/simple",
                    "--index-strategy",
                    "unsafe-best-match",
                    "torch==2.6.0",
                    "torchaudio==2.6.0",
                ]);
            }
            c.arg("chatterbox-tts==0.1.7");
            run(c, "instalar Chatterbox")?;
            let script = root(&ws).join("orivon_voice.py");
            std::fs::write(&script, SCRIPT)?;
            progress(Some("Descargando el modelo de voz (~2 GB) y probándolo…".into()));
            let job = root(&ws).join("warmup.json");
            std::fs::write(&job, serde_json::to_string(&serde_json::json!({ "warmup": true }))?)?;
            let mut c = cmd(&venv_python(&ws), &ws);
            c.arg(&script).arg(&job);
            run(c, "descargar el modelo de voz")?;
            std::fs::write(ready_marker(&ws), UV_VERSION)?;
            Ok(())
        })
        .await??;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    progress(None);
    result?;
    Ok("Voz clonada lista: graba o sube tu voz para usarla".into())
}

fn walk_find(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = walk_find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(p);
        }
    }
    None
}

/// Saves the owner's recording (any format FFmpeg reads) as the reference clip:
/// mono 24 kHz, leading silence removed, loudness normalised, at most 25 s.
pub fn save_reference(ws: &Path, bytes: &[u8], ext: &str) -> Result<f64> {
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let dir = ws.join("voices");
    std::fs::create_dir_all(&dir)?;
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).take(5).collect();
    let raw = dir.join(format!("owner_raw.{}", if ext.is_empty() { "webm" } else { &ext }));
    std::fs::write(&raw, bytes)?;
    let out = reference_path(ws);
    let ok = crate::hardware::quiet_cmd(&ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(&raw)
        .args(["-ac", "1", "-ar", "24000", "-af", "silenceremove=start_periods=1:start_threshold=-45dB,loudnorm=I=-18:TP=-2", "-t", "25"])
        .arg(&out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    anyhow::ensure!(ok && out.exists(), "no se pudo convertir la grabación");
    let secs = (std::fs::metadata(&out)?.len().saturating_sub(44)) as f64 / 48_000.0;
    anyhow::ensure!(secs >= 5.0, "la grabación es muy corta ({secs:.1} s): graba al menos 10 segundos");
    Ok(secs)
}

/// Renders every (text, out.wav) with the owner's voice in one Python run.
pub fn synthesize(ws: &Path, items: &[(String, PathBuf)], lang: &str) -> Result<()> {
    anyhow::ensure!(ready(ws), "la voz clonada no está lista");
    let job_path = root(ws).join(format!("job_{}.json", uuid::Uuid::new_v4().simple()));
    let job = serde_json::json!({
        "lang": lang,
        "ref": reference_path(ws),
        "exaggeration": 0.55,
        "cfg_weight": 0.45,
        "jobs": items.iter().map(|(t, o)| serde_json::json!({ "text": t, "out": o })).collect::<Vec<_>>(),
    });
    std::fs::write(&job_path, serde_json::to_string(&job)?)?;
    let mut c = cmd(&venv_python(ws), ws);
    c.arg(root(ws).join("orivon_voice.py")).arg(&job_path);
    let res = run(c, "narrar con tu voz");
    let _ = std::fs::remove_file(&job_path);
    res?;
    anyhow::ensure!(items.iter().all(|(_, o)| o.exists()), "faltan audios de la voz clonada");
    Ok(())
}
