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

fn b64(bytes: &[u8]) -> String {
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
    let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build()?;
    let body = json!({
        "model": VISION_MODEL,
        "stream": false,
        "think": false,
        "format": "json",
        "keep_alive": "10m",
        "options": { "num_gpu": 99, "num_ctx": 8192, "temperature": 0.3 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt, "images": frames.iter().map(|f| b64(f)).collect::<Vec<_>>() }
        ]
    });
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

fn strs(v: &Value, k: &str, max: usize) -> Vec<String> {
    v.get(k)
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| s.len() > 3).take(max).collect())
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

const AUDIT_FORMAT: &str = "Responde SOLO JSON: {\"score\": 0-100, \"findings\": [\"hasta 4 observaciones concretas\"], \
\"fixes\": [\"1 o 2 instrucciones imperativas y concretas para el equipo (ej. 'Resalta UNA palabra por subtítulo con píldora de color')\"]}. \
Sé exigente: 90+ solo si iguala o supera a las referencias.";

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
    let (brief, refavg) = reference_brief(db);
    let brief = if brief.is_empty() { "(El dueño todavía no cargó videos de referencia: usa buenas prácticas de reels virales.)".to_string() } else { brief };
    let narration: Vec<String> = project.storyboard.iter().map(|s| s.narration.clone()).collect();
    let words: usize = narration.iter().map(|n| n.split_whitespace().count()).sum();
    let wps = if metrics.duration > 0.0 { words as f64 / metrics.duration } else { 0.0 };
    let captions = project
        .subtitle_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.lines().filter(|l| !l.trim().is_empty() && !l.contains("-->") && l.trim().parse::<u32>().is_err()).take(30).collect::<Vec<_>>().join(" | "))
        .unwrap_or_default();
    let voice = {
        let mc = crate::media::get_config(db);
        if crate::voiceclone::ready(ws) && mc.tts_engine != "piper" && mc.tts_engine != "os" { "voz clonada del dueño".to_string() } else { format!("{} (voz sintética)", mc.tts_engine) }
    };
    crate::local_llm::ensure_ollama().await;

    let mut results = Vec::new();
    for (id, name) in AUDITORS {
        if crate::operation::cancel_requested() {
            break;
        }
        crate::operation::stage("Auditoría", name);
        let ctx = format!("Video: «{}» ({:.0} s)\n{brief}\n", project.title, metrics.duration);
        let res: Result<Value> = match id {
            "audio" => {
                let r = refavg.clone().unwrap_or_default();
                let prompt = format!(
                    "{ctx}MEDICIONES DEL EPISODIO: volumen {} LUFS (referencia {}; objetivo de redes -14), {:.1} pausas/min (referencia {:.1}), \
                     velocidad {:.2} palabras/s (natural en reels: 2.3–3.0), motor de voz: {}.\nNarración:\n{}\n{AUDIT_FORMAT}",
                    metrics.lufs.map(|l| format!("{l:.1}")).unwrap_or("—".into()),
                    r.lufs.map(|l| format!("{l:.1}")).unwrap_or("—".into()),
                    metrics.pauses_per_min,
                    r.pauses_per_min,
                    wps,
                    voice,
                    narration.join("\n")
                );
                let r = crate::brain::think(
                    db,
                    ws,
                    crate::brain::BrainRequest {
                        agent_id: "voice_director".into(),
                        task: crate::brain::TaskKind::Critic,
                        system: format!("{}\n{AUDIT_FORMAT}", system_for(id)),
                        prompt,
                        want_json: true,
                    },
                )
                .await;
                if r.ok { parse_obj(&r.content).ok_or_else(|| anyhow::anyhow!("sin JSON")) } else { Err(anyhow::anyhow!("el cerebro no respondió")) }
            }
            _ => {
                let extra = if id == "text" { format!("Subtítulos del episodio: {captions}\n") } else { String::new() };
                let prompt = format!(
                    "{ctx}{extra}Las imágenes adjuntas son 6 cuadros en orden del EPISODIO a auditar (no de la referencia). \
                     Compáralo con el estilo de referencia descrito y juzga solo tu especialidad.\n{AUDIT_FORMAT}"
                );
                vision_json(system_for(id), &prompt, &frames).await
            }
        };
        let (score, findings, fixes) = match &res {
            Ok(v) => (score_of(v), strs(v, "findings", 4), strs(v, "fixes", 2)),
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
    for r in &results {
        let _ = replace_rules(db, &r.auditor, &r.fixes, r.score, &project.title);
    }
    Ok(AuditReport { project_id: project.id.clone(), overall, results })
}

/// An auditor's newest fixes replace its older rules (owner rules are never touched).
fn replace_rules(db: &DbPool, auditor: &str, fixes: &[String], score: f64, title: &str) -> Result<()> {
    if fixes.is_empty() {
        return Ok(());
    }
    {
        let conn = db.lock().unwrap();
        conn.execute("UPDATE learnings SET active = 0 WHERE origin = ?1 AND active = 1", [format!("auditor:{auditor}")])?;
    }
    for fix in fixes {
        crate::learning::record_learning(
            db,
            crate::learning::LearningTier::PromptImprovement,
            &format!("playbook:{auditor}"),
            "Regla del auditor",
            fix,
            &format!("auditor:{auditor}"),
            &format!("Auditoría de «{title}» ({score:.0}/100)"),
            0.7,
            "playbook",
            "",
        )?;
    }
    Ok(())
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
            name: AUDITORS.iter().find(|(a, _)| *a == id).map(|(_, n)| n.to_string()).unwrap_or_default(),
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
