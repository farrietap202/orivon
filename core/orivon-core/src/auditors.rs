//! Quality auditors: four specialists that compare every episode with the owner's reference
//! videos and turn the gaps into concrete rules the whole team follows next time.
//!
//! * `visual`  — art direction: composition, colours, motion, presenter, overall look
//! * `audio`   — sound and voice: loudness, pauses, pace, music bed, naturalness
//! * `images`  — the illustrations / pictures: style consistency, relevance, quality
//! * `text`    — captions and on-screen text: chunking, highlight, size, spelling, language
//!
//! Measurements come from FFmpeg (loudness, pauses, cuts). The visual judgement uses the local
//! vision model (Qwen 3.5 in Ollama sees the frames). Each auditor returns a 0–100 score, what it
//! found, and up to two imperative fixes; the fixes become playbook rules (area = auditor) that
//! replace that auditor's previous ones, so the rules keep evolving instead of piling up.

use crate::db::DbPool;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const AUDITORS: [(&str, &str); 4] = [
    ("visual", "Auditor visual y artístico"),
    ("audio", "Auditor de sonido y voz"),
    ("images", "Auditor de imágenes"),
    ("text", "Auditor de subtítulos y texto"),
];

pub const VISION_MODEL: &str = crate::local_llm::PREFERRED_MODEL;

/// The fifth auditor: measures the rendered episode against the primary skill's targets.
pub const SKILL_AUDITOR: (&str, &str) = ("skill", "Auditor de la skill");
pub const VARIETY_AUDITOR: (&str, &str) = ("variety", "Auditor de variedad");
/// Measures what can be measured: empty frames, repeated text, cards without text, bad timing.
pub const TECH_AUDITOR: (&str, &str) = ("tecnico", "Auditor técnico");

/// Frames (4 per second, tiny) that are practically one flat colour: something was not drawn.
fn blank_seconds(ff: &Path, video: &Path) -> f64 {
    let Ok(out) = crate::hardware::quiet_cmd(ff)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-vf", "fps=4,crop=iw:ih*0.55:0:ih*0.25,scale=48:48,format=gray", "-f", "rawvideo", "-"])
        .output()
    else {
        return 0.0;
    };
    let blank = out
        .stdout
        .chunks_exact(48 * 48)
        .filter(|f| {
            let m = f.iter().map(|p| *p as f64).sum::<f64>() / f.len() as f64;
            (f.iter().map(|p| (*p as f64 - m).powi(2)).sum::<f64>() / f.len() as f64).sqrt() < 5.0
        })
        .count();
    blank as f64 / 4.0
}

/// The technical auditor: no opinion, only faults that can be counted.
pub fn tech_audit(ff: &Path, video: &Path, project: &crate::production::ProductionProject, metrics: &Metrics) -> AuditResult {
    let mut faults: Vec<(f64, String)> = Vec::new();
    let cards: Vec<(usize, crate::motion2d::CardScene, &str)> = project
        .storyboard
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i + 1, serde_json::from_value(s.card.clone()?).ok()?, s.narration.as_str())))
        .collect();
    let list = |v: &[usize]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
    let empty: Vec<usize> = cards.iter().filter(|(_, c, _)| matches!(c.layout.as_str(), "flow" | "compare") && (c.left.trim().is_empty() || c.right.trim().is_empty())).map(|c| c.0).collect();
    if !empty.is_empty() {
        faults.push((14.0, format!("Tarjetas con un cuadro sin texto en las escenas {}", list(&empty))));
    }
    if crate::tuning::current().screen_text < 1.5 {
        let twice: Vec<usize> = cards.iter().filter(|(_, c, n)| !c.headline.is_empty() && c.has_text() && crate::motion2d::repeats(&c.headline, n)).map(|c| c.0)
            // the card of a chapter goes without subtitles
            .filter(|n| project.storyboard[n - 1].role != "capitulo").collect();
        if !twice.is_empty() {
            faults.push((4.0 * twice.len() as f64, format!("El texto repite el subtítulo en las escenas {}", list(&twice))));
        }
    }
    let blank = blank_seconds(ff, video);
    if blank >= 0.5 {
        faults.push(((blank * 8.0).min(40.0), format!("{blank:.1} s con el cuadro vacío")));
    }
    // in a wide video a shot may breathe a little more
    let limit = if crate::production::is_wide_project(project) { 13.0 } else { 9.0 };
    let long: Vec<usize> = project.storyboard.iter().enumerate().filter(|(_, s)| s.duration_sec > limit).map(|(i, _)| i + 1).collect();
    if !long.is_empty() {
        faults.push((6.0, format!("Escenas de más de {limit:.0} s: {}", list(&long))));
    }
    let planned: f64 = project.storyboard.iter().map(|s| s.duration_sec).sum();
    if metrics.duration > 0.0 && (metrics.duration - planned).abs() > 0.8 {
        faults.push((12.0, format!("El video dura {:.1} s y la voz {planned:.1} s: imagen y sonido se desfasan", metrics.duration)));
    }
    if let Some(l) = metrics.lufs.filter(|l| !(-16.0..=-12.5).contains(l)) {
        faults.push((10.0, format!("Volumen de {l:.1} LUFS (debe rondar −14)")));
    }
    let failed = project.script.get("kling").and_then(|k| k.as_array()).map(|a| a.iter().filter_map(|n| n.as_str()).filter(|n| n.contains("falló")).count()).unwrap_or(0);
    if failed > 0 {
        faults.push((5.0 * failed as f64, format!("{failed} dibujos o escenas fallaron al generarse")));
    }
    let score = (100.0 - faults.iter().map(|f| f.0).sum::<f64>()).clamp(0.0, 100.0);
    AuditResult {
        auditor: TECH_AUDITOR.0.into(),
        name: TECH_AUDITOR.1.into(),
        score,
        findings: if faults.is_empty() { vec!["Sin fallas técnicas: ningún cuadro vacío, texto repetido ni desfase".into()] } else { faults.into_iter().map(|f| f.1).collect() },
        fixes: vec![],
        metrics: json!({ "blank_seconds": blank, "duration": metrics.duration }),
    }
}

// ---------------------------------------------------------------------------------------------
// Skill compliance (deterministic: no AI needed)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct ColorStats {
    pub luma: f64,
    pub saturation: f64,
    pub temperature: f64,
    pub whites_pct: f64,
}

/// Colour statistics measured like the skill's analizar.py: BT.709 luma, HSV saturation (%),
/// temperature R−B and the share of pixels with luma > 235, on 2 frames per second.
pub fn color_stats(ff: &Path, video: &Path) -> Option<ColorStats> {
    let out = crate::hardware::quiet_cmd(ff)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-vf", "fps=2,scale=108:192,format=rgb24", "-f", "rawvideo", "-"])
        .output()
        .ok()?;
    let px = &out.stdout;
    let n = px.len() / 3;
    if n < 1000 {
        return None;
    }
    let (mut l, mut s, mut t, mut w) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for p in px.chunks_exact(3) {
        let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        l += y;
        s += if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        t += r - b;
        if y > 235.0 {
            w += 1;
        }
    }
    let k = n as f64;
    let r1 = |v: f64| (v * 10.0).round() / 10.0;
    Some(ColorStats { luma: r1(l / k), saturation: r1(s / k * 100.0), temperature: r1(t / k), whites_pct: r1(w as f64 / k * 100.0) })
}

pub(crate) fn rng(v: Option<f64>, r: &Value, metric: &str, unit: &str) -> crate::skill_check::Check {
    let (lo, hi) = (r.get("min").and_then(|x| x.as_f64()), r.get("max").and_then(|x| x.as_f64()));
    let verdict = match v {
        None => "sin dato",
        Some(v) if lo.map(|l| v >= l).unwrap_or(true) && hi.map(|h| v <= h).unwrap_or(true) => "ok",
        _ => "fuera",
    };
    crate::skill_check::Check {
        metric: metric.into(),
        value: v.map(|x| (x * 10.0).round() / 10.0),
        unit: unit.into(),
        target: r.get("objetivo").and_then(|x| x.as_f64()),
        min: lo,
        max: hi,
        verdict: verdict.into(),
    }
}

/// Checks the rendered episode (real voice timing, loudness, colours) against the primary skill.
/// Returns None when the episode was not written with a skill.
pub fn skill_audit(project: &crate::production::ProductionProject, sk: &crate::skills::ActiveSkill, metrics: &Metrics, colors: Option<ColorStats>) -> Option<AuditResult> {
    use crate::skill_check::{check, retime, ParsedScript};
    if sk.is_sketch() {
        let mut list = crate::sketch::checks(project, &sk.targets, metrics);
        if list.is_empty() {
            return None;
        }
        if let Some(c) = colors {
            list.push(rng(Some(c.luma), &sk.targets["color"]["luma_media"], "Luma media", "/255"));
            list.push(rng(Some(c.saturation), &sk.targets["color"]["saturacion_pct"], "Saturación media", "%"));
        }
        return Some(skill_result(sk, list, json!({ "colors": colors })));
    }
    let parsed: ParsedScript = serde_json::from_value(project.script.get("skill")?.get("parsed")?.clone()).ok()?;
    let windows: Vec<(f64, f64)> = serde_json::from_value(project.timeline.get("voice_windows").cloned().unwrap_or_default()).unwrap_or_default();
    let spans: Vec<(usize, f64, f64)> = if windows.len() == project.storyboard.len() {
        project.storyboard.iter().zip(&windows).map(|(sc, (a, b))| (sc.block_index, *a, *b)).collect()
    } else {
        let mut t = 0.0;
        project.storyboard.iter().map(|sc| {
            let a = t;
            t += sc.duration_sec;
            (sc.block_index, a, t)
        }).collect()
    };
    let total = if metrics.duration > 0.0 { metrics.duration } else { spans.last().map(|s| s.2).unwrap_or(0.0) };
    let timed = retime(&parsed, &spans, total);
    // The ranges come from fast human narrators in 60 s reels. A cloned voice has its own natural pace
    // and the videos now pass the minute, so those two are judged for what they are.
    let mut own = sk.targets.clone();
    if project.timeline["audio_mix_report"]["tts_engine"].as_str().is_some_and(|e| e.starts_with("clone")) {
        for k in ["ppm_total", "palabras_por_60s"] {
            own["guion"][k]["min"] = json!(126.0);
        }
    }
    own["guion"]["item_dur_s"]["max"] = json!(18.0);
    let t = &own;
    let mut rep = check(&timed, t);
    if total > 0.0 && metrics.duration > 0.0 {
        rep.checks.push(rng(Some(total), &json!({ "objetivo": 70.0, "min": 61.0, "max": 90.0 }), "Duración para poder cobrar", "s"));
    }
    // what only the rendered episode can tell
    let first_word = windows.first().map(|w| w.0);
    rep.checks.push(rng(first_word, &json!({"objetivo": 0.0, "min": 0.0, "max": 0.3}), "Primera palabra", "s"));
    let long_pauses = windows.windows(2).filter(|w| w[1].0 - w[0].1 > 0.5).count() as f64;
    rep.checks.push(rng(Some(long_pauses), &t["guion"]["pausas_mayores_05s"], "Pausas de más de 0,5 s", ""));
    let mins = (total / 60.0).max(0.05);
    // every scene is a visual change and every card brings in at least one more element
    let beats = project.storyboard.len() as f64 * 2.0 / mins;
    rep.checks.push(rng(Some(beats), &t["visual"]["beats_por_minuto"], "Cambios visuales por minuto", ""));
    rep.checks.push(rng(metrics.lufs, &json!({"objetivo": t["audio"]["lufs_integrado"].as_f64().unwrap_or(-14.0), "min": -15.0, "max": -13.0}), "Volumen integrado", "LUFS"));
    // The skill's colour ranges describe ITS palette. Episodes art-directed with another one are not
    // pushed back to it: that pressure is what made every video look the same.
    let own_palette = project.script.get("look").and_then(|l| l.get("skill_palette")).and_then(|b| b.as_bool()).unwrap_or(true);
    if let Some(c) = colors.filter(|_| own_palette) {
        let ct = &t["color_tech"];
        rep.checks.push(rng(Some(c.luma), &ct["luma_media"], "Luma media", "/255"));
        rep.checks.push(rng(Some(c.saturation), &ct["saturacion_pct"], "Saturación media", "%"));
        rep.checks.push(rng(Some(c.temperature), &ct["temperatura_r_menos_b"], "Temperatura (R−B)", ""));
        rep.checks.push(rng(Some(c.whites_pct), &ct["blancos_235_pct"], "Blancos > 235", "%"));
    }
    let min_res = t["formato"]["resolucion_min"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).collect::<Vec<_>>()).unwrap_or_default();
    if min_res.len() == 2 && metrics.width > 0 {
        let ok = metrics.width as u64 >= min_res[0] && metrics.height as u64 >= min_res[1];
        rep.checks.push(crate::skill_check::Check { metric: "Resolución vertical".into(), value: Some(metrics.height as f64), unit: "px".into(), target: None, min: Some(min_res[1] as f64), max: None, verdict: if ok { "ok" } else { "fuera" }.into() });
    }
    let extra = json!({ "words": rep.words, "duration": total, "colors": colors });
    Some(skill_result(sk, rep.checks, extra))
}

/// Score, findings and fixes from the measured checks.
fn skill_result(sk: &crate::skills::ActiveSkill, checks: Vec<crate::skill_check::Check>, mut extra: Value) -> AuditResult {
    let rated: Vec<&crate::skill_check::Check> = checks.iter().filter(|c| c.verdict != "sin dato").collect();
    let score = if rated.is_empty() { 0.0 } else { rated.iter().map(|c| match c.verdict.as_str() { "ok" => 1.0, "borde" => 0.8, _ => 0.0 }).sum::<f64>() / rated.len() as f64 * 100.0 };
    let fuera: Vec<&crate::skill_check::Check> = checks.iter().filter(|c| c.verdict == "fuera").collect();
    let findings: Vec<String> = fuera
        .iter()
        .take(6)
        .map(|c| {
            let rg = match (c.min, c.max) {
                (Some(a), Some(b)) => format!(" (rango {a}–{b})"),
                (Some(a), None) => format!(" (mínimo {a})"),
                (None, Some(b)) => format!(" (máximo {b})"),
                _ => String::new(),
            };
            format!("{}: {}{}{rg}", c.metric, c.value.map(|v| v.to_string()).unwrap_or("—".into()), if c.unit.is_empty() { String::new() } else { format!(" {}", c.unit) })
        })
        .collect();
    let fixes: Vec<String> = fuera.iter().filter_map(|c| fix_for(c)).take(2).collect();
    extra["checks"] = json!(checks);
    AuditResult {
        auditor: SKILL_AUDITOR.0.into(),
        name: format!("{} ({} v{})", SKILL_AUDITOR.1, sk.name, sk.version_label),
        score: (score * 10.0).round() / 10.0,
        findings: if findings.is_empty() { vec!["Todo dentro de los rangos medidos de la skill".into()] } else { findings },
        fixes,
        metrics: extra,
    }
}

/// A concrete instruction for the team when a measured value is out of the skill's range.
fn fix_for(c: &crate::skill_check::Check) -> Option<String> {
    let v = c.value?;
    let low = c.min.map(|m| v < m).unwrap_or(false);
    Some(match c.metric.as_str() {
        "Palabras por minuto (total)" | "Palabras escaladas a 60 s" if low => "Sube el ritmo: guiones de 175–200 palabras para 60 s, sin pausas largas (nunca aceleres la voz: se deja de entender)".into(),
        "Palabras por minuto (total)" | "Palabras escaladas a 60 s" => "Baja el ritmo: recorta el guion a 175–200 palabras para 60 s".into(),
        "Duración para poder cobrar" if low => "El video debe pasar de 61 s (TikTok solo paga desde el minuto): añade una frase con un ejemplo a cada ítem".into(),
        "Duración para poder cobrar" => "El video debe durar menos de 90 s (tope de Facebook): quita la frase más débil de cada ítem".into(),
        "Duración del gancho" | "Palabras del gancho" => "El gancho debe durar 3,5–4,8 s: una sola frase de 12–15 palabras que diga cuántos ítems vienen o qué se gana".into(),
        "Inicio del CTA" => "Coloca el CTA entre el 85 % y el 94 % del video, justo antes del remate".into(),
        "Duración del CTA" => "El CTA dura 2,4–4,8 s: una frase de 10–13 palabras".into(),
        "Duración media de ítem" => "Cada ítem debe durar 9–18 s: anuncio + problema + solución con nombre propio + beneficio".into(),
        "Re-gancho" => "Pon el re-gancho («Pero espera…», «Letra pequeña:») entre el 65 % y el 80 % del video".into(),
        "Palabras por oración" => "Frases más cortas: 7–13 palabras, con punto en vez de comas encadenadas".into(),
        "Pausas de más de 0,5 s" => "Voz continua: ninguna pausa de más de medio segundo".into(),
        "Primera palabra" => "Arranque en frío: la primera palabra suena en el segundo 0".into(),
        "Cambios visuales por minuto" => "Más ritmo visual: un cambio cada ~1,6 s (una tarjeta por frase y elementos que entran)".into(),
        "Volumen integrado" => "Masteriza la voz a −14 LUFS integrados".into(),
        "Luma media" if low => "Imagen demasiado oscura: más tarjetas e ilustraciones claras sobre el azul noche (luma ~50)".into(),
        "Luma media" => "Imagen demasiado clara: más fondo azul noche (60–80 % del cuadro)".into(),
        "Saturación media" if low => "Colores más vivos: acentos cian y ámbar más presentes".into(),
        "Saturación media" => "Colores menos saturados: planos, sin neones fuertes".into(),
        "Temperatura (R−B)" => "Imagen fría: azul noche de fondo, cálidos solo como acento".into(),
        "Blancos > 235" => "Menos blanco puro: textos en blanco roto (#EAE6E5)".into(),
        "Segunda persona" => "Tutea al espectador (tú, tienes, puedes) en todo el guion".into(),
        "Sin marcadores [DATO] en la voz" => "Nunca escribas [DATO: …] en la VOZ: usa solo datos verificables".into(),
        "Sin saludo al inicio" => "Sin saludo: la primera palabra ya es el gancho".into(),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------
// Measurements
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub duration: f64,
    pub lufs: Option<f64>,
    pub pauses_per_min: f64,
    pub cuts_per_min: f64,
    pub width: u32,
    pub height: u32,
}

fn ffprobe_for(ff: &Path) -> PathBuf {
    let name = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
    ff.parent().map(|p| p.join(name)).filter(|p| p.exists()).unwrap_or_else(|| PathBuf::from(name))
}

fn stderr_of(ff: &Path, args: &[&str], input: &Path, filter_flag: &str, filter: &str) -> String {
    let out = crate::hardware::quiet_cmd(ff)
        .args(["-hide_banner", "-nostats"])
        .args(args)
        .arg("-i")
        .arg(input)
        .args([filter_flag, filter, "-f", "null", "-"])
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default()
}

/// Integrated loudness (EBU R128) of a media file.
pub fn integrated_lufs(ff: &Path, media: &Path) -> Option<f64> {
    let loud = stderr_of(ff, &["-vn"], media, "-af", "ebur128");
    loud.lines().rev().find_map(|l| l.trim().strip_prefix("I:").and_then(|v| v.trim().trim_end_matches("LUFS").trim().parse::<f64>().ok()))
}

pub fn measure(ff: &Path, video: &Path) -> Metrics {
    let mut m = Metrics::default();
    if let Ok(o) = crate::hardware::quiet_cmd(ffprobe_for(ff))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration", "-of", "json"])
        .arg(video)
        .output()
    {
        let j: Value = serde_json::from_slice(&o.stdout).unwrap_or_default();
        m.duration = j["format"]["duration"].as_str().and_then(|d| d.parse().ok()).unwrap_or(0.0);
        m.width = j["streams"][0]["width"].as_u64().unwrap_or(0) as u32;
        m.height = j["streams"][0]["height"].as_u64().unwrap_or(0) as u32;
    }
    let mins = (m.duration / 60.0).max(0.05);
    let loud = stderr_of(ff, &["-vn"], video, "-af", "ebur128");
    m.lufs = loud
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("I:").map(|v| v.trim().trim_end_matches("LUFS").trim().parse::<f64>().ok()))
        .flatten();
    let sil = stderr_of(ff, &["-vn"], video, "-af", "silencedetect=n=-35dB:d=0.35");
    m.pauses_per_min = (sil.matches("silence_end").count() as f64 / mins * 10.0).round() / 10.0;
    let cuts = stderr_of(ff, &["-an"], video, "-vf", "scdet=threshold=12");
    m.cuts_per_min = (cuts.matches("lavfi.scd.time").count() as f64 / mins * 10.0).round() / 10.0;
    m
}

/// `n` frames spread over the video, 360 px wide PNG bytes.
pub fn sample_frames(ff: &Path, video: &Path, duration: f64, n: usize, work: &Path) -> Vec<Vec<u8>> {
    let _ = std::fs::create_dir_all(work);
    let mut out = Vec::new();
    for i in 0..n {
        let t = duration * (i as f64 + 0.5) / n as f64;
        let png = work.join(format!("audit_frame_{}_{i}.png", uuid::Uuid::new_v4().simple()));
        let ok = crate::hardware::quiet_cmd(ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{t:.2}"), "-i"])
            .arg(video)
            .args(["-frames:v", "1", "-vf", "scale=360:-2"])
            .arg(&png)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            if let Ok(b) = std::fs::read(&png) {
                out.push(b);
            }
        }
        let _ = std::fs::remove_file(&png);
    }
    out
}

pub(crate) fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// Asks the local vision model about some frames; returns the parsed JSON object.
pub async fn vision_json(system: &str, prompt: &str, frames: &[Vec<u8>]) -> Result<Value> {
    vision_json_as(system, prompt, frames, None).await
}

/// Same, with the exact shape of the answer.
pub async fn vision_json_as(system: &str, prompt: &str, frames: &[Vec<u8>], schema: Option<Value>) -> Result<Value> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build()?;
    let body = json!({
        "model": VISION_MODEL,
        "stream": false,
        "think": false,
        "format": schema.unwrap_or_else(|| json!("json")),
        "keep_alive": "10m",
        "options": { "num_gpu": 99, "num_ctx": 8192, "temperature": 0.3, "presence_penalty": 0.0 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt, "images": frames.iter().map(|f| b64(f)).collect::<Vec<_>>() }
        ]
    });
    let _turn = crate::local_llm::turn(VISION_MODEL).await;
    let r = client.post("http://127.0.0.1:11434/api/chat").json(&body).send().await.context("Ollama no responde")?;
    anyhow::ensure!(r.status().is_success(), "el modelo de visión respondió {}", r.status());
    let v: Value = r.json().await?;
    let txt = v.pointer("/message/content").and_then(|t| t.as_str()).unwrap_or("");
    parse_obj(txt).ok_or_else(|| anyhow::anyhow!("respuesta sin JSON"))
}

fn parse_obj(txt: &str) -> Option<Value> {
    let t = txt.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        if v.is_object() {
            return Some(v);
        }
    }
    let (a, b) = (t.find('{')?, t.rfind('}')?);
    serde_json::from_str(&t[a..=b]).ok()
}

// ---------------------------------------------------------------------------------------------
// Reference videos
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceVideo {
    pub id: String,
    pub file_name: String,
    pub duration: f64,
    pub metrics: Metrics,
    pub style: Value,
    pub created_at: String,
}

pub fn references_dir(ws: &Path) -> PathBuf {
    ws.join("references")
}

const STYLE_SYSTEM: &str = "Eres un director de arte experto en reels verticales virales. Analizas cuadros de un video de referencia \
y describes su estilo para que un equipo lo pueda igualar (sin copiar personajes ni marcas). Responde SOLO JSON en español.";

const STYLE_PROMPT: &str = "Estos son cuadros en orden de un reel de referencia. Describe su estilo con este JSON: \
{\"formato\":\"tipo de video (explicador animado, sketch de humor, tutorial con capturas...)\",\
\"estilo_visual\":\"técnica de dibujo/animación y acabado\",\"paleta\":\"colores dominantes\",\
\"fondos\":\"cómo son los fondos\",\"personajes\":\"cómo son y qué hacen\",\
\"subtitulos\":\"posición, tamaño, cuántas palabras a la vez, cómo resaltan palabras\",\
\"texto_en_pantalla\":\"titulares, tarjetas, listas, iconos\",\"ritmo\":\"cada cuánto cambia algo en pantalla\",\
\"gancho\":\"cómo captura la atención al inicio\",\"claves\":[\"3 a 6 rasgos concretos que lo hacen atractivo\"]}";

pub fn list_references(db: &DbPool) -> Result<Vec<ReferenceVideo>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare("SELECT id, file_name, duration, metrics_json, style_json, created_at FROM reference_videos ORDER BY created_at")?;
    let rows = stmt
        .query_map([], |r| {
            let m: String = r.get(3)?;
            let s: String = r.get(4)?;
            Ok(ReferenceVideo {
                id: r.get(0)?,
                file_name: r.get(1)?,
                duration: r.get(2)?,
                metrics: serde_json::from_str(&m).unwrap_or_default(),
                style: serde_json::from_str(&s).unwrap_or(json!({})),
                created_at: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn reference_path(db: &DbPool, id: &str) -> Option<PathBuf> {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT path FROM reference_videos WHERE id = ?1", [id], |r| r.get::<_, String>(0)).ok().map(PathBuf::from)
}

pub fn delete_reference(db: &DbPool, id: &str) -> Result<()> {
    if let Some(p) = reference_path(db, id) {
        let _ = std::fs::remove_file(p);
    }
    let conn = db.lock().unwrap();
    conn.execute("DELETE FROM reference_videos WHERE id = ?1", [id])?;
    Ok(())
}

/// Stores a reference video, measures it and asks the vision model to describe its style.
pub async fn add_reference(db: &DbPool, ws: &Path, file_name: &str, bytes: &[u8]) -> Result<ReferenceVideo> {
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let dir = references_dir(ws);
    std::fs::create_dir_all(&dir)?;
    let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
    let path = dir.join(format!("{id}.mp4"));
    std::fs::write(&path, bytes)?;
    let (ff2, p2) = (ff.clone(), path.clone());
    let metrics = tokio::task::spawn_blocking(move || measure(&ff2, &p2)).await?;
    anyhow::ensure!(metrics.duration > 1.0, "no parece un video válido");
    let style = describe_style(ws, &ff, &path, metrics.duration).await.unwrap_or_else(|e| json!({ "error": e.to_string() }));
    let clean_name: String = file_name.chars().filter(|c| !c.is_control()).take(120).collect();
    let rv = ReferenceVideo { id: id.clone(), file_name: clean_name, duration: metrics.duration, metrics, style, created_at: Utc::now().to_rfc3339() };
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO reference_videos (id, file_name, path, duration, metrics_json, style_json, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![rv.id, rv.file_name, path.to_string_lossy(), rv.duration, serde_json::to_string(&rv.metrics)?, rv.style.to_string(), rv.created_at],
    )?;
    Ok(rv)
}

async fn describe_style(ws: &Path, ff: &Path, video: &Path, duration: f64) -> Result<Value> {
    let (ff, v, work) = (ff.to_path_buf(), video.to_path_buf(), ws.join("tmp"));
    let frames = tokio::task::spawn_blocking(move || sample_frames(&ff, &v, duration, 6, &work)).await?;
    anyhow::ensure!(!frames.is_empty(), "no se pudieron extraer cuadros");
    crate::local_llm::ensure_ollama().await;
    vision_json(STYLE_SYSTEM, STYLE_PROMPT, &frames).await
}

/// Re-runs the style description of references that failed (e.g. Ollama was off).
pub async fn redescribe_missing(db: &DbPool, ws: &Path) -> usize {
    let Some(ff) = crate::runtime_tools::resolve_ffmpeg(ws) else { return 0 };
    let mut n = 0;
    for r in list_references(db).unwrap_or_default() {
        if r.style.get("error").is_none() && r.style.get("estilo_visual").is_some() {
            continue;
        }
        let Some(p) = reference_path(db, &r.id) else { continue };
        if let Ok(style) = describe_style(ws, &ff, &p, r.duration).await {
            let conn = db.lock().unwrap();
            let _ = conn.execute("UPDATE reference_videos SET style_json = ?2 WHERE id = ?1", params![r.id, style.to_string()]);
            n += 1;
        }
    }
    n
}

/// Averages of the reference measurements plus every style description, as text for prompts.
pub fn reference_brief(db: &DbPool) -> (String, Option<Metrics>) {
    let refs = list_references(db).unwrap_or_default();
    if refs.is_empty() {
        return (String::new(), None);
    }
    let n = refs.len() as f64;
    let lufs: Vec<f64> = refs.iter().filter_map(|r| r.metrics.lufs).collect();
    let avg = Metrics {
        duration: refs.iter().map(|r| r.duration).sum::<f64>() / n,
        lufs: if lufs.is_empty() { None } else { Some(lufs.iter().sum::<f64>() / lufs.len() as f64) },
        pauses_per_min: refs.iter().map(|r| r.metrics.pauses_per_min).sum::<f64>() / n,
        cuts_per_min: refs.iter().map(|r| r.metrics.cuts_per_min).sum::<f64>() / n,
        width: 0,
        height: 0,
    };
    let mut text = format!(
        "VIDEOS DE REFERENCIA DEL DUEÑO ({} videos; duración media {:.0} s, volumen medio {} LUFS, {:.1} pausas/min, {:.1} cortes/min):\n",
        refs.len(),
        avg.duration,
        avg.lufs.map(|l| format!("{l:.1}")).unwrap_or("—".into()),
        avg.pauses_per_min,
        avg.cuts_per_min
    );
    for (i, r) in refs.iter().enumerate() {
        if r.style.get("error").is_some() {
            continue;
        }
        let s = &r.style;
        let get = |k: &str| s.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let claves: Vec<String> = s.get("claves").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        text.push_str(&format!(
            "{}. {} | visual: {} | paleta: {} | subtítulos: {} | texto: {} | ritmo: {} | gancho: {} | claves: {}\n",
            i + 1,
            get("formato"),
            get("estilo_visual"),
            get("paleta"),
            get("subtitulos"),
            get("texto_en_pantalla"),
            get("ritmo"),
            get("gancho"),
            claves.join("; ")
        ));
    }
    (text, Some(avg))
}

// ---------------------------------------------------------------------------------------------
// Audits
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditResult {
    pub auditor: String,
    pub name: String,
    pub score: f64,
    pub findings: Vec<String>,
    pub fixes: Vec<String>,
    pub metrics: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub project_id: String,
    pub overall: f64,
    pub results: Vec<AuditResult>,
}

/// Small vision models sometimes slip letters of other alphabets into a Spanish sentence.
pub(crate) fn latin(s: &str) -> String {
    s.chars().filter(|c| (*c as u32) < 0x250 || matches!(*c as u32, 0x2010..=0x2026 | 0x20AC | 0x2190..=0x2193 | 0x2264 | 0x2265)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strs(v: &Value, k: &str, max: usize) -> Vec<String> {
    v.get(k)
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(latin)).filter(|s| s.len() > 3).take(max).collect())
        .unwrap_or_default()
}

fn score_of(v: &Value) -> f64 {
    let s = v.get("score").and_then(|s| s.as_f64().or_else(|| s.as_str().and_then(|t| t.trim().parse().ok()))).unwrap_or(0.0);
    (if s <= 10.0 && s > 0.0 { s * 10.0 } else { s }).clamp(0.0, 100.0)
}

fn system_for(id: &str) -> &'static str {
    match id {
        "visual" => "Eres el auditor visual y artístico de un estudio de reels. Juzgas composición, colores, movimiento, personajes, \
                     legibilidad y si el conjunto se ve profesional y atractivo como los videos de referencia.",
        "images" => "Eres el auditor de imágenes de un estudio de reels. Juzgas las ilustraciones/fotos de cada escena: estilo coherente \
                     entre escenas, relación con lo que se narra, calidad (sin deformaciones, sin texto basura) y parecido al estilo de referencia.",
        "text" => "Eres el auditor de subtítulos y texto en pantalla de un estudio de reels. Juzgas subtítulos (pocas palabras a la vez, \
                   palabra clave resaltada, tamaño, posición, contraste), titulares y tarjetas: ortografía, español natural, sin palabras \
                   en inglés innecesarias, claridad.",
        _ => "Eres el auditor de sonido y voz de un estudio de reels. Juzgas volumen, naturalidad y ritmo de la voz, pausas, música y \
              mezcla comparando con las mediciones de los videos de referencia.",
    }
}

/// The sound auditor reads numbers, and sometimes complains about one that is right (−14.3 LUFS "too
/// loud"). What is measured and inside its range is not a fault and teaches nothing.
fn only_real_faults(mut v: Value, m: &Metrics) -> Value {
    let volume_ok = m.lufs.map(|l| (-16.0..=-12.5).contains(&l)).unwrap_or(false);
    let pauses_ok = (6.0..=22.0).contains(&m.pauses_per_min);
    let wrong = |t: &str| {
        let t = t.to_lowercase();
        (volume_ok && (t.contains("lufs") || t.contains("volumen"))) || (pauses_ok && (t.contains("pausas") || t.contains("pausa ")))
    };
    let mut gone = 0;
    if let Some(a) = v["findings"].as_array_mut() {
        let n = a.len();
        a.retain(|x| !wrong(x.as_str().unwrap_or("")));
        gone = n - a.len();
        if a.is_empty() {
            a.push(json!("Volumen, pausas y ritmo dentro de lo correcto"));
        }
    }
    if v["fix"].as_str().map(wrong).unwrap_or(false) {
        v["fix"] = json!("");
    }
    if let Some(a) = v["ajustes"].as_array_mut() {
        a.retain(|x| !wrong(x["motivo"].as_str().unwrap_or("")) && !(pauses_ok && x["ajuste"] == "pauses"));
    }
    if gone > 0 {
        // each false fault had taken something from the mark
        v["score"] = json!((score_of(&v) + 5.0 * gone as f64).min(88.0).max(score_of(&v)));
    }
    v
}

/// A character who moves, acts and changes face from scene to scene is a story, not a fault; and the
/// same finding written four times is one finding. Real deformities stay.
fn only_real_picture_faults(mut v: Value) -> Value {
    let wrong = |t: &str| {
        let t = t.to_lowercase();
        let moves = ["pose", "postura", "expresión", "expresion", "gesto"].iter().any(|w| t.contains(w));
        let complains = ["cambia", "misma", "mismo", "diferente", "distinta", "consisten", "incoheren", "coherencia", "continuidad"].iter().any(|w| t.contains(w));
        let real = ["deform", "malform", "dedos", "extremidad", "fusion", "duplicad", "cortad", "borros", "anatom", "color", "ropa", "vestuario"].iter().any(|w| t.contains(w));
        moves && complains && !real
    };
    let mut gone = 0;
    if let Some(a) = v["findings"].as_array_mut() {
        let n = a.len();
        let mut seen = std::collections::HashSet::new();
        a.retain(|x| {
            let t = x.as_str().unwrap_or("");
            !wrong(t) && seen.insert(t.chars().take(80).collect::<String>())
        });
        gone = n - a.len();
        if a.is_empty() {
            a.push(json!("Personaje, encuadre y escenas correctos"));
        }
    }
    if v["fix"].as_str().map(wrong).unwrap_or(false) {
        v["fix"] = json!("");
    }
    if let Some(a) = v["ajustes"].as_array_mut() {
        a.retain(|x| !wrong(x["motivo"].as_str().unwrap_or("")));
    }
    if gone > 0 {
        v["score"] = json!((score_of(&v) + 10.0 * gone as f64).min(85.0).max(score_of(&v)));
    }
    v
}

/// What an auditor answers. `ajustes` are the only production values it may ask to move.
fn audit_schema() -> Value {
    let knobs: Vec<&str> = crate::tuning::KNOBS.iter().map(|k| k.id).collect();
    json!({ "type": "object", "required": ["findings", "score", "fix", "ajustes"], "properties": {
        "findings": { "type": "array", "maxItems": 4, "items": { "type": "string", "maxLength": 170 } },
        "score": { "type": "integer" },
        "fix": { "type": "string", "maxLength": 170 },
        "ajustes": { "type": "array", "maxItems": 2, "items": { "type": "object", "required": ["ajuste", "direccion", "motivo"], "properties": {
            "ajuste": { "type": "string", "enum": knobs }, "direccion": { "type": "string", "enum": ["mas", "menos"] }, "motivo": { "type": "string", "maxLength": 110 } } } }
    } })
}

fn audit_format() -> String {
    format!(
        "Responde SOLO JSON con: findings (hasta 4 observaciones concretas de lo que ves u oyes en ESTE episodio, primero los defectos), score (0-100: 90+ solo si es mejor que un reel profesional, \
         70 es correcto, menos de 50 tiene defectos graves), fix (UNA instrucción imperativa y concreta para que el equipo mejore el PRÓXIMO episodio; vacía si no hace falta) y \
         ajustes (vacío salvo defecto claro) eligiendo entre: {}.",
        crate::tuning::KNOBS.iter().map(|k| format!("{} = {}", k.id, k.label.to_lowercase())).collect::<Vec<_>>().join("; ")
    )
}

/// What this episode set out to look like. The auditors judge it against THIS, not against the
/// colours of a skill: that is what made them ask for the same night-blue background every time.
fn intention(project: &crate::production::ProductionProject) -> String {
    let l = project.script.get("look").cloned().unwrap_or_default();
    let g = |k: &str| l[k].as_str().unwrap_or("").to_string();
    if g("style_label").is_empty() {
        return String::new();
    }
    format!(
        "DIRECCIÓN DE ARTE DE ESTE EPISODIO (es a propósito, no pidas cambiarla): técnica «{}», protagonista {}, escenario {}. Cada episodio usa otra técnica, paleta, letra y protagonista.\n",
        g("style_label"),
        g("hero"),
        g("world")
    )
}

/// What kind of video it is, so that each one is judged for what it is meant to be.
fn format_of(project: &crate::production::ProductionProject) -> (&'static str, &'static str) {
    match project.script.pointer("/skill/play/kind").and_then(|k| k.as_str()) {
        Some("novela") => ("novela", "capítulo de novela animada, horizontal, para YouTube: melodrama con música y varios personajes"),
        Some("episodio") => ("episodio", "episodio de comedia animada, horizontal, para YouTube: una familia y sus enredos"),
        Some(_) => ("sketch", "sketch cómico animado, vertical"),
        None if crate::production::is_wide_project(project) => ("largo", "video largo animado, horizontal, para YouTube"),
        None if project.script.pointer("/skill/name").is_some() => ("reel", "reel vertical narrado"),
        None => ("reel", "video vertical"),
    }
}

/// Runs the four auditors on a produced episode, stores the results and updates their rules.
pub async fn audit_project(db: &DbPool, ws: &Path, project: &crate::production::ProductionProject) -> Result<AuditReport> {
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let video = project
        .video_9_16_path
        .as_ref()
        .or(project.video_16_9_path.as_ref())
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .ok_or_else(|| anyhow::anyhow!("el episodio no tiene video"))?;
    let (ff2, v2, work) = (ff.clone(), video.clone(), ws.join("tmp"));
    let (metrics, frames) = tokio::task::spawn_blocking(move || {
        let m = measure(&ff2, &v2);
        let f = sample_frames(&ff2, &v2, m.duration, 6, &work);
        (m, f)
    })
    .await?;
    // the music hides the silences of the voice from the detector: the real pauses are known
    let mut metrics = metrics;
    let spoken: Vec<(f64, f64)> = serde_json::from_value(project.timeline.get("voice_windows").cloned().unwrap_or_default()).unwrap_or_default();
    if spoken.len() > 1 && metrics.duration > 0.0 {
        let n = spoken.windows(2).filter(|w| w[1].0 - w[0].1 >= 0.12).count();
        metrics.pauses_per_min = (n as f64 / (metrics.duration / 60.0) * 10.0).round() / 10.0;
    }
    // soft changes of picture escape the detector: the cuts of the storyboard are known too
    if metrics.duration > 0.0 {
        let real = project.storyboard.len().saturating_sub(1) as f64 / (metrics.duration / 60.0);
        metrics.cuts_per_min = metrics.cuts_per_min.max((real * 10.0).round() / 10.0);
    }
    // what is being said in each of the six pictures, to compare it with what is read in them
    let mut t = 0.0;
    let starts: Vec<f64> = project.storyboard.iter().map(|s| { let a = t; t += s.duration_sec; a }).collect();
    let heard: String = (0..6)
        .map(|i| metrics.duration * (i as f64 + 0.5) / 6.0)
        .map(|at| starts.iter().rposition(|s| *s <= at).map(|i| project.storyboard[i].narration.clone()).unwrap_or_default())
        .enumerate()
        .map(|(i, n)| format!("Cuadro {}: «{n}»", i + 1))
        .collect::<Vec<_>>()
        .join("\n");
    let (brief, refavg) = reference_brief(db);
    let brief = if brief.is_empty() { "(El dueño todavía no cargó videos de referencia: usa buenas prácticas de reels virales.)".to_string() } else { brief };
    let narration: Vec<String> = project.storyboard.iter().map(|s| s.narration.clone()).collect();
    let words: usize = narration.iter().map(|n| n.split_whitespace().count()).sum();
    // pace while speaking: the silent ending of a sketch is not slow speech
    let speaking: f64 = project.storyboard.iter().zip(&spoken).filter(|(s, _)| !s.narration.trim().is_empty()).map(|(_, w)| w.1 - w.0).sum();
    let wps = if speaking > 1.0 { words as f64 / speaking } else if metrics.duration > 0.0 { words as f64 / metrics.duration } else { 0.0 };
    let captions = project
        .subtitle_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.lines().filter(|l| !l.trim().is_empty() && !l.contains("-->") && l.trim().parse::<u32>().is_err()).take(30).collect::<Vec<_>>().join(" | "))
        .unwrap_or_default();
    let voice = match project.timeline.pointer("/audio_mix_report/tts_engine").and_then(|v| v.as_str()).unwrap_or("") {
        v if v.starts_with("clone") => "voz clonada del dueño".to_string(),
        v => format!("{v} (voz sintética)"),
    };
    // judged by the skill that made it, whoever is in charge now
    let made_by = project.script.pointer("/skill/id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if !made_by.is_empty() {
        crate::skills::take_turn(&made_by);
    }
    let look = intention(project);
    let sketch = crate::skills::primary(db).map(|s| s.is_sketch()).unwrap_or(false);
    let (format, described) = format_of(project);
    let played = matches!(format, "novela" | "episodio" | "sketch");
    let look = if played {
        format!("{look}Los personajes son muñecos de dibujo simple A PROPÓSITO: cabeza grande, contorno negro, ojos redondos y manos redondas sin dedos. Eso no es una deformación ni un defecto.\n")
    } else {
        look
    };
    crate::local_llm::ensure_ollama().await;

    let mut results = Vec::new();
    crate::operation::stage("Auditoría", TECH_AUDITOR.1);
    {
        let (ff4, v4, p4, m4) = (ff.clone(), video.clone(), project.clone(), metrics.clone());
        if let Ok(r) = tokio::task::spawn_blocking(move || tech_audit(&ff4, &v4, &p4, &m4)).await {
            results.push(r);
        }
    }
    // 0. the skill auditor: pure measurement, runs first and in a few seconds
    let skill = crate::skills::primary(db);
    if let Some(sk) = skill.as_ref().filter(|s| matches!(format, "sketch" | "reel") && (s.has_script_targets() || s.is_sketch())) {
        crate::operation::stage("Auditoría", SKILL_AUDITOR.1);
        let (ff3, v3) = (ff.clone(), video.clone());
        let colors = tokio::task::spawn_blocking(move || color_stats(&ff3, &v3)).await.ok().flatten();
        if let Some(r) = skill_audit(project, sk, &metrics, colors) {
                if !sketch {
                    tune_voice_speed(db, &r);
                }
            results.push(r);
        }
    }
    if let Some(r) = crate::art_direction::variety_audit(db, project) {
        results.push(r);
    }
    let fmt = audit_format();
    // the seers get the script and subtitle rules of the skill, never its colours
    // and only in the formats the skill was written for: a one-minute rule fails any long video
    let skill_ctx = |task: crate::brain::TaskKind| match format {
        "largo" => "\nEs un video LARGO y horizontal de YouTube, de unos 8 minutos y dividido en capítulos. No es un reel: no le pidas durar 60 segundos, una lista con número, un máximo de palabras ni un llamado a comentar. Lo que importa: que cada capítulo aporte algo nuevo, que se entienda y que dé ganas de seguir.\n".to_string(),
        "sketch" | "reel" => crate::skills::rules_for_auditor(db, task),
        _ => "\nEs una historia actuada, horizontal y de varios minutos. No es un reel: no le apliques duraciones, listas ni llamados a comentar.\n".to_string(),
    };
    for (id, name) in AUDITORS {
        if crate::operation::cancel_requested() {
            break;
        }
        crate::operation::stage("Auditoría", name);
        let ctx = format!("Video: «{}» ({:.0} s, {described})\n{look}{brief}\n", project.title, metrics.duration);
        let res: Result<Value> = match id {
            "audio" => {
                let r = refavg.clone().unwrap_or_default();
                let prompt = format!(
                    "{ctx}MEDICIONES DEL EPISODIO: volumen {} LUFS (referencia {}; objetivo de redes -14), {:.1} pausas/min entre frases (natural en una narración: 8–20), \
                     velocidad {:.2} palabras/s (natural en reels: 2.3–3.0), motor de voz: {}.{}\nTexto que se oye:\n{}\n{fmt}",
                    metrics.lufs.map(|l| format!("{l:.1}")).unwrap_or("—".into()),
                    r.lufs.map(|l| format!("{l:.1}")).unwrap_or("—".into()),
                    metrics.pauses_per_min,
                    wps,
                    voice,
                    if played { " Es una actuación: los silencios entre turnos, la pausa antes del remate y la risa del final son a propósito; no los critiques." } else { "" },
                    // a ten-minute script does not fit whole: its beginning, middle and end do
                    if narration.len() > 60 { [&narration[..22], &narration[narration.len() / 2..narration.len() / 2 + 16], &narration[narration.len() - 18..]].iter().map(|p| p.join("\n")).collect::<Vec<_>>().join("\n(…)\n") } else { narration.join("\n") }
                );
                let r = crate::brain::think(
                    db,
                    ws,
                    crate::brain::BrainRequest {
                        agent_id: "voice_director".into(),
                        task: crate::brain::TaskKind::Critic,
                        system: format!("{}{}\nNo has oído el audio: juzga por las mediciones y por el texto (frases que cuesta decir, palabras raras, monotonía).\n{fmt}", system_for(id), skill_ctx(crate::brain::TaskKind::Critic)),
                        prompt,
                        want_json: true,
                        schema: Some(audit_schema()),
                    },
                )
                .await;
                if r.ok { parse_obj(&r.content).ok_or_else(|| anyhow::anyhow!("sin JSON")) } else { Err(anyhow::anyhow!("el cerebro no respondió")) }
            }
            _ => {
                let extra = if id == "text" {
                    format!("Lo que dice la voz en cada cuadro:\n{heard}\nComienzo de los subtítulos del episodio: {captions}\nEn pantalla salen por trozos, al ritmo de la voz: que un cuadro muestre un trozo de frase es normal, no lo critiques.\n")
                } else {
                    "Los subtítulos salen por trozos de frase: no los critiques, los revisa otro auditor.\n".to_string()
                };
                let prompt = format!(
                    "{ctx}{extra}Las imágenes adjuntas son 6 cuadros en orden del EPISODIO a auditar (no de la referencia). \
                     Son imágenes fijas: no opines de movimiento, transiciones, sonido ni duración. Busca defectos visibles: cajas vacías, texto cortado, encimado o repetido, \
                     palabras mal escritas dentro del dibujo, caras o manos deformes, personaje que pasa a ser otro (que cambie de pose, de cara o de lugar es normal: está contando algo), algo importante tapado. Juzga solo tu especialidad.\n{fmt}"
                );
                // the vision model gets the skill's visual rules (and its script rules for the text auditor)
                let task = if id == "text" { crate::brain::TaskKind::Critic } else { crate::brain::TaskKind::Light };
                vision_json_as(&format!("{}{}", system_for(id), skill_ctx(task)), &prompt, &frames, Some(audit_schema())).await
            }
        };
        let res = res.map(|v| match id {
            "audio" => only_real_faults(v, &metrics),
            "visual" | "images" => only_real_picture_faults(v),
            _ => v,
        });
        let (score, findings, fixes) = match &res {
            Ok(v) => {
                for a in v["ajustes"].as_array().cloned().unwrap_or_default().iter().take(2) {
                    if let (Some(k), Some(d)) = (a["ajuste"].as_str(), a["direccion"].as_str()) {
                        // each one may only move what it is an expert in
                        let mine = crate::tuning::knob(k).map(|x| x.auditor == id || (id == "images" && x.auditor == "visual")).unwrap_or(false);
                        if mine {
                            crate::tuning::request(db, k, d == "mas", id, &latin(a["motivo"].as_str().unwrap_or("")), &project.id);
                        }
                    }
                }
                let fix = v["fix"].as_str().unwrap_or("").trim().to_string();
                (score_of(v), strs(v, "findings", 4), if fix.chars().count() > 12 { vec![fix] } else { vec![] })
            }
            Err(e) => (0.0, vec![format!("No se pudo auditar: {e}")], vec![]),
        };
        if res.is_err() {
            continue;
        }
        results.push(AuditResult {
            auditor: id.into(),
            name: name.into(),
            score,
            findings,
            fixes,
            metrics: json!({ "lufs": metrics.lufs, "pauses_per_min": metrics.pauses_per_min, "cuts_per_min": metrics.cuts_per_min, "words_per_sec": (wps * 100.0).round() / 100.0 }),
        });
    }
    anyhow::ensure!(!results.is_empty(), "ningún auditor pudo revisar el episodio (¿Ollama apagado?)");
    let overall = results.iter().map(|r| r.score).sum::<f64>() / results.len() as f64;
    {
        let conn = db.lock().unwrap();
        conn.execute("DELETE FROM audits WHERE project_id = ?1", [&project.id])?;
        for r in &results {
            conn.execute(
                "INSERT INTO audits (id, project_id, auditor, score, findings_json, fixes_json, metrics_json, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    project.id,
                    r.auditor,
                    r.score,
                    serde_json::to_string(&r.findings)?,
                    serde_json::to_string(&r.fixes)?,
                    r.metrics.to_string(),
                    Utc::now().to_rfc3339()
                ],
            )?;
        }
    }
    // the measured auditors' fixes are already in the skill's own numbers; the others need a second opinion
    for r in results.iter().filter(|r| AUDITORS.iter().any(|(a, _)| *a == r.auditor)) {
        for f in &r.fixes {
            crate::knowledge::propose_rule(db, &r.auditor, f, r.score, &project.title);
        }
    }
    Ok(AuditReport { project_id: project.id.clone(), overall, results })
}

/// Piper speaks a bit faster or slower when the skill's pace (ppm) is out of range, within
/// safe bounds. The cloned voice keeps its natural pace.
fn tune_voice_speed(db: &DbPool, r: &AuditResult) {
    let Some(c) = r.metrics["checks"].as_array().and_then(|a| a.iter().find(|c| c["metric"] == "Palabras por minuto (total)")) else { return };
    let (Some(v), Some(lo), Some(hi)) = (c["value"].as_f64(), c["min"].as_f64(), c["max"].as_f64()) else { return };
    let mut cfg = crate::media::get_config(db);
    if cfg.tts_engine == "clone" || cfg.tts_engine == "os" {
        return;
    }
    let target = c["target"].as_f64().unwrap_or((lo + hi) / 2.0);
    // length_scale is inverse to the pace; move a third of the way, at most 0.06 per round
    let step = ((v / target) - 1.0).clamp(-0.18, 0.18) / 3.0;
    if (v - target).abs() < 6.0 {
        return;
    }
    let new = (cfg.speech_length_scale * (1.0 + step)).clamp(0.92, 1.06);
    if (new - cfg.speech_length_scale).abs() >= 0.01 {
        cfg.speech_length_scale = (new * 100.0).round() / 100.0;
        let _ = crate::media::set_config(db, &cfg, "auditor:skill");
    }
}

pub fn audits_for(db: &DbPool, project_id: &str) -> Vec<AuditResult> {
    let conn = db.lock().unwrap();
    let Ok(mut stmt) = conn.prepare("SELECT auditor, score, findings_json, fixes_json, metrics_json FROM audits WHERE project_id = ?1") else { return vec![] };
    stmt.query_map([project_id], |r| {
        let id: String = r.get(0)?;
        let f: String = r.get(2)?;
        let x: String = r.get(3)?;
        let m: String = r.get(4)?;
        Ok(AuditResult {
            name: AUDITORS.iter().chain([&SKILL_AUDITOR, &VARIETY_AUDITOR, &TECH_AUDITOR]).find(|(a, _)| *a == id).map(|(_, n)| n.to_string()).unwrap_or_default(),
            auditor: id,
            score: r.get(1)?,
            findings: serde_json::from_str(&f).unwrap_or_default(),
            fixes: serde_json::from_str(&x).unwrap_or_default(),
            metrics: serde_json::from_str(&m).unwrap_or(json!({})),
        })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn scores_accept_tens_and_strings() {
        assert_eq!(score_of(&json!({"score": 8})), 80.0);
        assert_eq!(score_of(&json!({"score": "72"})), 72.0);
        assert_eq!(score_of(&json!({"score": 140})), 100.0);
    }
}

#[cfg(test)]
mod sound_tests {
    use super::*;

    #[test]
    fn a_right_measure_is_not_a_fault() {
        let m = Metrics { lufs: Some(-14.3), pauses_per_min: 13.0, ..Default::default() };
        let v = json!({ "findings": ["El volumen a -14.3 LUFS es alto", "Demasiadas pausas entre frases", "Repite «cómo es posible»"], "score": 68, "fix": "Reduce la cantidad de pausas entre frases", "ajustes": [] });
        let p = "El personaje cambia de forma y pose en cada escena, rompe la coherencia";
        let same = only_real_picture_faults(json!({ "score": 45, "findings": [p, p, p, p], "fix": "Mantener la misma pose en todas las escenas", "ajustes": [] }));
        assert_eq!((same["score"].as_f64(), same["fix"].as_str(), same["findings"].as_array().map(|a| a.len())), (Some(85.0), Some(""), Some(1)));
        let hand = only_real_picture_faults(json!({ "score": 60, "findings": ["La mano tiene dedos malformados y cambia de pose"], "fix": "Repetir la imagen", "ajustes": [] }));
        assert_eq!((hand["score"].as_f64(), hand["fix"].as_str()), (Some(60.0), Some("Repetir la imagen")));
        let r = only_real_faults(v.clone(), &m);
        assert_eq!(r["findings"], json!(["Repite «cómo es posible»"]));
        assert_eq!((score_of(&r), r["fix"].as_str()), (78.0, Some("")));
        // and a wrong one stays
        assert_eq!(only_real_faults(v, &Metrics { lufs: Some(-20.0), pauses_per_min: 40.0, ..Default::default() })["findings"].as_array().unwrap().len(), 3);
    }
}
