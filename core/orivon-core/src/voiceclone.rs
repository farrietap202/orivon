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
import json, sys, inspect
from pathlib import Path
import torch, torchaudio as ta
from huggingface_hub import hf_hub_download
import chatterbox.mtl_tts as m

job = json.load(open(sys.argv[1], encoding="utf-8"))
device = "cuda" if torch.cuda.is_available() else ("mps" if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available() else "cpu")
V3 = "t3_mtl23ls_v3.safetensors"
TTS = m.ChatterboxMultilingualTTS
if "t3_model" in inspect.signature(TTS.from_pretrained).parameters:
    model = TTS.from_pretrained(device=device, t3_model="v3")
else:
    # chatterbox-tts 0.1.7 only knows the v2 weights: same network, so the newer ones are loaded in their place
    files = [hf_hub_download(m.REPO_ID, f) for f in ["ve.pt", V3, "s3gen.pt", "grapheme_mtl_merged_expanded_v1.json", "conds.pt", "Cangjie5_TC.json"]]
    load = m.load_safetensors
    m.load_safetensors = lambda p, *a, **k: load(str(p).replace("t3_mtl23ls_v2.safetensors", V3), *a, **k)
    model = TTS.from_local(Path(files[0]).parent, device)
print("loaded", device, flush=True)
if job.get("warmup"):
    sys.exit(0)
# Its watchdog (it ends a line when the text is finished) fails on texts of up to five tokens
# ("¿Qué?") and leaves its hooks behind on every line, which slows down each one a little more.
import torch.nn as nn
from chatterbox.models.t3.inference import alignment_stream_analyzer as asa
_step, _spy = asa.AlignmentStreamAnalyzer.step, asa.AlignmentStreamAnalyzer._add_attention_spy
def safe_step(self, logits, *a, **k):
    try:
        return _step(self, logits, *a, **k)
    except IndexError:
        A = self.alignment
        done = self.completed_at is not None and float(A[self.completed_at:, -3:].sum(dim=0).max()) >= 5
        self.curr_frame_pos += 1
        if done:
            logits = -(2**15) * torch.ones_like(logits)
            logits[..., self.eos_idx] = 2**15
        return logits
def clean_spy(self, tfmr, buffer_idx, layer_idx, head_idx):
    if buffer_idx == 0:
        for layer in tfmr.layers:
            layer.self_attn._forward_hooks.clear()
    return _spy(self, tfmr, buffer_idx, layer_idx, head_idx)
asa.AlignmentStreamAnalyzer.step = safe_step
asa.AlignmentStreamAnalyzer._add_attention_spy = clean_spy

# speech tokens a text can need (25 per second): without a limit a babbling line lasts 40 seconds
_inference = model.t3.inference
LIMIT = [1000]
def limited(*a, **k):
    k["max_new_tokens"] = LIMIT[0]
    return _inference(*a, **k)
model.t3.inference = limited

def spoken_seconds(wav, sr):
    w = wav.abs().squeeze()
    loud = (w > max(0.02, float(w.max()) * 0.06)).nonzero()
    return 0.0 if len(loud) == 0 else float(loud[-1] - loud[0]) / sr

last = None
for i, j in enumerate(job["jobs"]):
    ex = float(j.get("exaggeration", job.get("exaggeration", 0.5)))
    ref = j.get("ref") or job["ref"]
    if (ref, ex) != last:
        model.prepare_conditionals(ref, exaggeration=ex)
        last = (ref, ex)
    # a line that comes out far too long (babble) or too short (cut) is said again
    letters = max(4, sum(c.isalpha() for c in j["text"]))
    lo, hi = letters * 0.028, letters * 0.105 + 0.9
    LIMIT[0] = int((hi + 0.8) * 25) + 10
    best = None
    for attempt in range(4):
        torch.manual_seed(int(job.get("seed", 7)) + int(j.get("n", i)) + attempt * 101)
        wav = model.generate(j["text"], language_id=job.get("lang", "es"), exaggeration=ex, cfg_weight=float(job.get("cfg_weight", 0.5)))
        d = spoken_seconds(wav, model.sr)
        off = max(lo - d, d - hi, 0.0)
        if best is None or off < best[0]:
            best = (off, wav)
        if off == 0.0:
            break
    ta.save(j["out"], best[1].clamp(-1, 1), model.sr, encoding="PCM_S", bits_per_sample=16)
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
/// Why the last installation or narration with the owner's voice failed (shown in the app).
static LAST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub fn set_error(e: Option<String>) {
    *LAST_ERROR.lock().unwrap() = e;
}
pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().unwrap().clone()
}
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
    pub last_error: Option<String>,
}

pub fn status(ws: &Path) -> VoiceCloneStatus {
    let secs = std::fs::metadata(reference_path(ws)).map(|m| (m.len().saturating_sub(44)) as f64 / (24_000.0 * 2.0)).unwrap_or(0.0);
    VoiceCloneStatus {
        supported: uv_bundle().is_some(),
        engine_ready: engine_ready(ws),
        reference_ready: reference_ready(ws),
        reference_secs: (secs * 10.0).round() / 10.0,
        install_progress: PROGRESS.lock().unwrap().clone(),
        last_error: last_error(),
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

/// Ends a program started here together with the ones it opened (Python's launcher opens another).
fn end_tree(child: &mut std::process::Child) {
    if cfg!(windows) {
        let _ = crate::hardware::quiet_cmd("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs a long program that ends at once when the owner presses "Detener".
fn run_stoppable(mut c: std::process::Command, what: &str) -> Result<()> {
    use std::io::Read;
    let mut child = c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().with_context(|| format!("no se pudo ejecutar: {what}"))?;
    let mut pipe = child.stderr.take();
    let said = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = pipe.as_mut().map(|p| p.read_to_end(&mut b));
        String::from_utf8_lossy(&b).to_string()
    });
    // voice samples are made with no operation running: an old "stop" does not count for them
    let stoppable = crate::operation::is_running();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if stoppable && crate::operation::cancel_requested() {
            end_tree(&mut child);
            anyhow::bail!("Detenido por el dueño");
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    if !status.success() {
        let err = said.join().unwrap_or_default();
        let tail: String = err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        anyhow::bail!("{what} falló: {tail}");
    }
    Ok(())
}

/// Free memory of the graphics card, in MB (0 = unknown).
fn free_vram_mb() -> u64 {
    crate::hardware::quiet_cmd("nvidia-smi")
        .args(["--query-gpu=memory.free", "--format=csv,noheader,nounits"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().next().and_then(|l| l.trim().parse().ok()))
        .unwrap_or(0)
}

fn has_nvidia() -> bool {
    crate::hardware::quiet_cmd("nvidia-smi").arg("-L").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn write_script(ws: &Path) -> Result<PathBuf> {
    let script = root(ws).join("orivon_voice.py");
    std::fs::write(&script, SCRIPT)?;
    Ok(script)
}

/// The owner asked for the engine but the installation was cut or failed (it did in 0.3.9 and
/// earlier): with the recording saved and the environment created, it is finished on its own.
pub fn needs_repair(ws: &Path) -> bool {
    !engine_ready(ws) && venv_python(ws).exists() && reference_ready(ws)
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
            // its watermark library still needs pkg_resources, which newer setuptools no longer have
            c.args(["chatterbox-tts==0.1.7", "setuptools<81"]);
            run(c, "instalar Chatterbox")?;
            let script = write_script(&ws)?;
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
    set_error(result.as_ref().err().map(|e| e.to_string()));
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

/// One line to say: text, output file and how expressive it is (0.3 calm – 0.9 very expressive).
pub struct Line {
    pub text: String,
    pub out: PathBuf,
    pub exaggeration: f64,
    /// Character that speaks: "" or "hombre" is the owner as he is; see `RECIPES`.
    pub voice: String,
}

/// The other characters are the owner too. A voice has a pitch and, apart, the size of the throat it
/// comes from (formants): changing both is what tells a woman or a child from a man with a high
/// voice. The recording is changed first and the engine speaks from it, so it sounds natural; the
/// children are changed once more after speaking, because the engine only knows adult throats.
/// Nobody else's voice is ever used. Checked with an age-and-gender classifier: woman 98–100 %,
/// girl 99 %, boy 97–99 %, all understood by a speech recogniser.
struct Recipe {
    name: &'static str,
    /// (pitch, throat, equalizer) of the recording the engine imitates.
    before: (f64, f64, &'static str),
    /// The same for what the engine said, and its tempo; None = left as it is.
    after: Option<(f64, f64, f64, &'static str)>,
}

const W: (f64, f64, &str) = (1.80, 1.14, "highpass=f=110");
const W2: (f64, f64, &str) = (1.95, 1.17, "highpass=f=130,treble=g=5:f=3200");
const W3: (f64, f64, &str) = (2.05, 1.20, "highpass=f=130,treble=g=5:f=3200");
const SAME: (f64, f64, &str) = (1.0, 1.0, "");
const KID: &str = "highpass=f=190,equalizer=f=350:t=q:w=1:g=-3,treble=g=6:f=3000";

const RECIPES: [Recipe; 13] = [
    Recipe { name: "hombre2", before: (0.88, 0.94, "bass=g=2:f=160"), after: None },
    Recipe { name: "hombre3", before: (1.20, 1.07, "treble=g=2:f=3400"), after: None },
    Recipe { name: "mujer", before: W, after: None },
    Recipe { name: "mujer2", before: W2, after: Some((1.10, 1.05, 1.0, "treble=g=1:f=3400")) },
    Recipe { name: "mujer3", before: W3, after: Some((0.90, 0.97, 1.0, "bass=g=1:f=200")) },
    Recipe { name: "abuela", before: W, after: Some((0.94, 0.98, 0.95, "vibrato=f=5.2:d=0.10,treble=g=2:f=2800")) },
    Recipe { name: "abuelo", before: SAME, after: Some((0.93, 0.97, 0.94, "vibrato=f=4.6:d=0.09,treble=g=2:f=2600")) },
    Recipe { name: "nino", before: W3, after: Some((1.40, 1.32, 1.06, KID)) },
    Recipe { name: "nino2", before: W3, after: Some((1.45, 1.25, 1.06, KID)) },
    Recipe { name: "nina", before: W3, after: Some((1.58, 1.27, 1.06, KID)) },
    Recipe { name: "nina2", before: W3, after: Some((1.68, 1.31, 1.06, KID)) },
    Recipe { name: "robot", before: SAME, after: Some((1.08, 1.04, 1.0, "flanger=delay=4:depth=1.2:regen=60:width=90:speed=0.4,aecho=0.8:0.6:11:0.4")) },
    Recipe { name: "narradora", before: W, after: None },
];

/// Characters the owner can listen to in the app.
pub const CHARACTERS: [(&str, &str); 8] = [
    ("hombre", "Tú"), ("mujer", "Mujer"), ("nino", "Niño"), ("nina", "Niña"), ("abuelo", "Abuelo"), ("abuela", "Abuela"), ("hombre2", "Otro hombre"), ("mujer2", "Otra mujer"),
];

/// FFmpeg filters for a pitch, a throat and a tempo.
fn throat_filter(pitch: f64, throat: f64, tempo: f64, eq: &str, rubberband: bool) -> String {
    let k = pitch / throat;
    let first = if (k - 1.0).abs() < 0.004 {
        "anull".to_string()
    } else if rubberband {
        // the pitch alone: the throat stays
        format!("rubberband=pitch={k:.4}:formant=preserved:pitchq=quality:transients=smooth:window=long")
    } else {
        format!("asetrate={},aresample=24000,atempo={:.5}", (24000.0 * k).round(), (1.0 / k).clamp(0.5, 2.0))
    };
    // then everything goes up together and recovers its length
    let eq = if eq.is_empty() { "anull" } else { eq };
    format!("aresample=24000,{first},asetrate={},aresample=24000,atempo={:.5},{eq}", (24000.0 * throat).round(), (tempo / throat).clamp(0.5, 2.0))
}

fn reshape_file(ff: &Path, src: &Path, out: &Path, f: (f64, f64, f64, &str), level: bool) -> bool {
    let tmp = out.with_extension("forma.wav");
    let run = |rb: bool| {
        let mut af = throat_filter(f.0, f.1, f.2, f.3, rb);
        if level {
            af.push_str(",loudnorm=I=-18:TP=-2,aresample=24000");
        }
        crate::hardware::quiet_cmd(ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(src)
            .args(["-af", &af, "-ac", "1", "-ar", "24000", "-c:a", "pcm_s16le"])
            .arg(&tmp)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    // an FFmpeg without rubberband moves pitch and throat together: worse, but it speaks
    (run(true) || run(false)) && std::fs::rename(&tmp, out).is_ok()
}

/// Recording the engine imitates for a character, made from the owner's one the first time (and
/// again when he records a new one).
pub fn character_ref(ws: &Path, voice: &str) -> PathBuf {
    let own = reference_path(ws);
    let Some(r) = RECIPES.iter().find(|r| r.name == voice).filter(|r| r.before != SAME) else { return own };
    let (p, t, eq) = r.before;
    let out = ws.join("voices").join(format!("owner_v2_{:.0}_{:.0}.wav", p * 100.0, t * 100.0));
    let newer = |a: &Path, b: &Path| Some(std::fs::metadata(a).ok()?.modified().ok()? >= std::fs::metadata(b).ok()?.modified().ok()?);
    if newer(&out, &own).unwrap_or(false) {
        return out;
    }
    match crate::runtime_tools::resolve_ffmpeg(ws) {
        Some(ff) if reshape_file(&ff, &own, &out, (p, t, 1.0, eq), true) => out,
        _ => own,
    }
}

/// Last touch on what the engine said, for the characters that need it.
fn finish_characters(ws: &Path, items: &[Line]) {
    let Some(ff) = crate::runtime_tools::resolve_ffmpeg(ws) else { return };
    let jobs: Vec<(&Line, (f64, f64, f64, &'static str))> = items.iter().filter_map(|l| Some((l, RECIPES.iter().find(|r| r.name == l.voice)?.after?))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((l, f)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
                    reshape_file(&ff, &l.out, &l.out, *f, false);
                }
            });
        }
    });
}

/// Where the sample of a character's voice is kept; it is made again when the recording changes.
pub fn sample_path(ws: &Path, voice: &str) -> PathBuf {
    let id = if CHARACTERS.iter().any(|(c, _)| *c == voice) { voice } else { "x" };
    let stamp = std::fs::metadata(reference_path(ws)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    ws.join("voices").join("muestras").join(format!("{id}_{stamp}.wav"))
}

/// One short line per character, so the owner can hear them all.
pub fn make_samples(ws: &Path) -> Result<()> {
    anyhow::ensure!(ready(ws), "Graba tu voz y activa el motor en Calidad de video para escuchar a los personajes");
    let texts = ["Este soy yo, el de siempre.", "Y yo soy la que manda en esta casa, por si había dudas.", "¡Yo no fui! Bueno, un poquito sí.", "¿Me das otra galleta? Es para mi muñeca.",
        "En mis tiempos esto se arreglaba con un golpe.", "Venga, mi amor, que ya está el café.", "Buenas, ¿aquí es la fiesta?", "¿Y a usted quién lo invitó?"];
    let items: Vec<Line> = CHARACTERS
        .iter()
        .zip(texts)
        .map(|((id, _), t)| Line { text: t.into(), out: sample_path(ws, id), exaggeration: 0.6, voice: id.to_string() })
        .collect();
    std::fs::create_dir_all(ws.join("voices").join("muestras"))?;
    synthesize(ws, &items, "es")
}

/// Renders every line with the owner's voice in one Python run.
pub fn synthesize(ws: &Path, items: &[Line], lang: &str) -> Result<()> {
    let r = synthesize_lines(ws, items, lang);
    set_error(r.as_ref().err().map(|e| e.to_string()));
    r
}

fn synthesize_lines(ws: &Path, items: &[Line], lang: &str) -> Result<()> {
    anyhow::ensure!(ready(ws), "la voz clonada no está lista");
    // the script on disk may come from an older version
    let script = write_script(ws)?;
    let part = |which: &[usize]| -> Result<()> {
        let job_path = root(ws).join(format!("job_{}.json", uuid::Uuid::new_v4().simple()));
        let job = serde_json::json!({
            "lang": lang,
            "ref": reference_path(ws),
            "cfg_weight": 0.5,
            "jobs": which.iter().map(|n| { let l = &items[*n]; serde_json::json!({ "n": n, "text": l.text, "out": l.out, "exaggeration": l.exaggeration, "ref": character_ref(ws, &l.voice) }) }).collect::<Vec<_>>(),
        });
        std::fs::write(&job_path, serde_json::to_string(&job)?)?;
        let mut c = cmd(&venv_python(ws), ws);
        c.arg(&script).arg(&job_path);
        let res = run_stoppable(c, "narrar con tu voz");
        let _ = std::fs::remove_file(&job_path);
        res
    };
    // Saying a line leaves half of the card idle: a long script is said by two at once when both
    // fit (about 3.5 GB each). What one of them could not say is said afterwards by one alone.
    let mut res = Ok(());
    if items.len() >= 16 && free_vram_mb() >= 8_500 {
        let (a, b): (Vec<usize>, Vec<usize>) = (0..items.len()).partition(|i| i % 2 == 0);
        std::thread::scope(|s| {
            let other = s.spawn(|| part(&b));
            res = part(&a);
            if let Ok(Err(e)) = other.join() {
                res = Err(e);
            }
        });
        crate::operation::checkpoint()?;
    }
    let left: Vec<usize> = (0..items.len()).filter(|i| !items[*i].out.exists()).collect();
    if !left.is_empty() {
        if let Err(e) = &res {
            tracing::warn!("dos voces a la vez no pudieron terminar ({e}): sigue una sola");
        }
        part(&left)?;
    }
    anyhow::ensure!(items.iter().all(|l| l.out.exists()), "faltan audios de la voz clonada");
    finish_characters(ws, items);
    Ok(())
}
