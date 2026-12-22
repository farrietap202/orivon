//! What the company learns about HOW it makes the videos, as numbers the renderer, the voice and the
//! editor really use. A prompt rule ("less abrupt transitions") cannot change a renderer; a knob can.
//!
//! * The owner's comments (desktop or phone) are translated into knob changes and one short rule.
//! * The auditors may ask for a change too, but it is only applied when two different episodes ask
//!   for the same thing, and never against something the owner asked for.
//! * Every change is written down with its reason and, three episodes later, compared with the
//!   episodes before it: an auditor's change that did not help is undone.

use crate::brain::{BrainRequest, TaskKind};
use crate::db::DbPool;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    /// Size of the subtitles (1 = the size of the style).
    pub caption_scale: f64,
    /// How much text goes on screen besides the subtitles: 0 none, 1 only what adds something, 2 a title in every scene.
    pub screen_text: f64,
    /// Seconds each picture stays before the shot changes.
    pub shot_seconds: f64,
    /// Length of the dissolve between pictures, in seconds (0 = straight cut).
    pub transition: f64,
    /// Camera movement on the pictures: 0 still, 1 lively.
    pub motion: f64,
    /// Pauses between sentences (1 = the skill's rhythm).
    pub pauses: f64,
    /// Speed of the voice (1 = natural).
    pub voice_speed: f64,
    /// Music level (0–0.6).
    pub music: f64,
    /// Seconds of silent reaction after the punchline of a sketch.
    pub reaction: f64,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { caption_scale: 1.0, screen_text: 1.0, shot_seconds: 3.8, transition: 0.45, motion: 0.4, pauses: 1.0, voice_speed: 1.0, music: 0.22, reaction: 3.6 }
    }
}

pub struct Knob {
    pub id: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// The auditor whose score tells whether a change helped.
    pub auditor: &'static str,
    /// Words of the owner that mean "more" and "less" of it.
    more: &'static [&'static str],
    less: &'static [&'static str],
}

pub const KNOBS: &[Knob] = &[
    Knob { id: "caption_scale", label: "Tamaño de los subtítulos", min: 0.8, max: 1.4, step: 0.12, auditor: "text",
        more: &["letra pequeña", "letra mas grande", "subtitulos pequeños", "subtitulos mas grandes", "no se lee", "no se leen", "texto pequeño", "letras pequeñas"],
        less: &["letra muy grande", "subtitulos muy grandes", "subtitulos mas pequeños", "letra mas pequeña", "texto muy grande"] },
    Knob { id: "screen_text", label: "Texto en pantalla además de los subtítulos", min: 0.0, max: 2.0, step: 1.0, auditor: "text",
        more: &["mas texto", "mas cosas en pantalla", "mas titulos", "faltan titulos"],
        less: &["doble subtitulo", "subtitulos doble", "salen doble", "subtitulo doble", "texto repetido", "se repite el texto", "mucho texto", "menos texto", "demasiado texto", "texto encima", "doble texto", "dos subtitulos"] },
    Knob { id: "shot_seconds", label: "Duración de cada toma", min: 2.0, max: 6.5, step: 0.8, auditor: "visual",
        more: &["cambia muy rapido", "cambian muy rapido", "muy rapidas las imagenes", "imagenes muy rapidas", "marea", "muchos cortes"],
        less: &["mas dinamico", "muy estatico", "mas cambios", "aburrido", "la misma imagen", "imagen fija", "congelamiento", "congelado", "congelada", "se congela"] },
    Knob { id: "transition", label: "Suavidad de las transiciones", min: 0.0, max: 0.9, step: 0.2, auditor: "visual",
        more: &["transicion brusca", "transiciones bruscas", "transicion rara", "transiciones raras", "brusco", "brusca", "bruscos", "transicion fea", "mas fluidez", "mas fluido", "mas fluida", "poco fluido"],
        less: &["transicion lenta", "transiciones lentas", "cortes directos"] },
    Knob { id: "motion", label: "Movimiento de cámara", min: 0.0, max: 1.0, step: 0.25, auditor: "visual",
        more: &["mas movimiento", "falta movimiento", "sin movimiento", "mas animacion", "mejor animacion"],
        less: &["movimiento brusco", "movimiento de imagenes brusco", "se mueve mucho", "mucho movimiento", "menos movimiento", "tiembla", "vibra"] },
    Knob { id: "pauses", label: "Pausas entre frases", min: 0.5, max: 2.0, step: 0.3, auditor: "audio",
        more: &["sin pausas", "no respira", "mas pausas", "frases pegadas", "todo seguido"],
        less: &["muchas pausas", "pausas largas", "muy pausado", "menos pausas"] },
    Knob { id: "voice_speed", label: "Velocidad de la voz", min: 0.85, max: 1.15, step: 0.05, auditor: "audio",
        more: &["voz lenta", "habla lento", "habla muy lento", "mas rapida la voz", "voz mas rapida"],
        less: &["voz rapida", "habla rapido", "habla muy rapido", "no se entiende la voz", "no se entienden las palabras", "voz mas lenta", "muy acelerada"] },
    Knob { id: "music", label: "Volumen de la música", min: 0.0, max: 0.45, step: 0.07, auditor: "audio",
        more: &["musica baja", "no se oye la musica", "mas musica", "sube la musica"],
        less: &["musica alta", "musica muy alta", "musica muy fuerte", "tapa la voz", "baja la musica", "menos musica"] },
    Knob { id: "reaction", label: "Silencio cómico al final del sketch", min: 1.8, max: 5.5, step: 0.7, auditor: "visual",
        more: &["mas silencio al final", "termina muy rapido", "alarga el final"],
        less: &["final muy largo", "mucho silencio", "se alarga el final"] },
];

pub fn knob(id: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.id == id)
}

impl Tuning {
    pub fn get(&self, id: &str) -> f64 {
        serde_json::to_value(self).ok().and_then(|v| v[id].as_f64()).unwrap_or(0.0)
    }
    fn set(&mut self, id: &str, value: f64) {
        let Some(k) = knob(id) else { return };
        let mut v = serde_json::to_value(&*self).unwrap_or_default();
        v[id] = json!((value.clamp(k.min, k.max) * 100.0).round() / 100.0);
        if let Ok(t) = serde_json::from_value(v) {
            *self = t;
        }
    }
    fn clamped(mut self) -> Self {
        for k in KNOBS {
            let v = self.get(k.id);
            self.set(k.id, v);
        }
        self
    }
}

pub fn get(db: &DbPool) -> Tuning {
    let conn = db.lock().unwrap();
    let raw: String = conn.query_row("SELECT tuning_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_default();
    serde_json::from_str::<Tuning>(&raw).unwrap_or_default().clamped()
}

fn save(db: &DbPool, t: &Tuning) {
    let conn = db.lock().unwrap();
    let _ = conn.execute("UPDATE company_state SET tuning_json = ?1 WHERE id = 1", [serde_json::to_string(t).unwrap_or_default()]);
}

/// The values of the production in progress (the renderer has no database at hand).
static CURRENT: std::sync::RwLock<Option<Tuning>> = std::sync::RwLock::new(None);

/// Loads the learned values for the next production.
pub fn load(db: &DbPool) -> Tuning {
    let t = get(db);
    set_current(Some(t.clone()));
    t
}

pub fn set_current(t: Option<Tuning>) {
    if let Ok(mut g) = CURRENT.write() {
        *g = t;
    }
}

pub fn current() -> Tuning {
    CURRENT.read().ok().and_then(|g| g.clone()).unwrap_or_default()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub knob: String,
    pub label: String,
    pub from: f64,
    pub to: f64,
    pub reason: String,
    /// owner | manual | auditor:<id>
    pub source: String,
    pub project_id: String,
    pub created_at: String,
    pub before_score: Option<f64>,
    pub after_score: Option<f64>,
    /// requested (one episode asked for it) | active | kept | reverted
    pub status: String,
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Change> {
    let k: String = r.get(1)?;
    Ok(Change {
        id: r.get(0)?,
        label: knob(&k).map(|x| x.label.to_string()).unwrap_or_default(),
        knob: k,
        from: r.get(2)?,
        to: r.get(3)?,
        reason: r.get(4)?,
        source: r.get(5)?,
        project_id: r.get(6)?,
        created_at: r.get(7)?,
        before_score: r.get(8)?,
        after_score: r.get(9)?,
        status: r.get(10)?,
    })
}

const COLS: &str = "id, knob, from_value, to_value, reason, source, project_id, created_at, before_score, after_score, status";

pub fn changes(db: &DbPool, limit: usize) -> Vec<Change> {
    let conn = db.lock().unwrap();
    conn.prepare(&format!("SELECT {COLS} FROM tuning_changes ORDER BY created_at DESC LIMIT ?1"))
        .and_then(|mut st| st.query_map([limit as i64], row).map(|it| it.flatten().collect()))
        .unwrap_or_default()
}

/// Mean score of an auditor in up to `n` audited episodes before (or after) a moment.
fn auditor_mean(db: &DbPool, auditor: &str, moment: &str, after: bool, n: i64) -> (usize, Option<f64>) {
    let conn = db.lock().unwrap();
    let sql = format!(
        "SELECT score FROM audits WHERE auditor = ?1 AND created_at {} ?2 ORDER BY created_at {} LIMIT ?3",
        if after { ">" } else { "<=" },
        if after { "ASC" } else { "DESC" }
    );
    let v: Vec<f64> = conn
        .prepare(&sql)
        .and_then(|mut st| st.query_map(params![auditor, moment, n], |r| r.get(0)).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    let mean = (!v.is_empty()).then(|| (v.iter().sum::<f64>() / v.len() as f64 * 10.0).round() / 10.0);
    (v.len(), mean)
}

fn insert(db: &DbPool, c: &Change) {
    let conn = db.lock().unwrap();
    let _ = conn.execute(
        &format!("INSERT INTO tuning_changes ({COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"),
        params![c.id, c.knob, c.from, c.to, c.reason, c.source, c.project_id, c.created_at, c.before_score, c.after_score, c.status],
    );
}

fn new_change(db: &DbPool, k: &Knob, from: f64, to: f64, source: &str, reason: &str, project_id: &str, status: &str) -> Change {
    let now = Utc::now().to_rfc3339();
    Change {
        id: uuid::Uuid::new_v4().to_string(),
        knob: k.id.into(),
        label: k.label.into(),
        from,
        to,
        reason: reason.chars().take(240).collect(),
        source: source.into(),
        project_id: project_id.into(),
        before_score: auditor_mean(db, k.auditor, &now, false, 3).1,
        after_score: None,
        created_at: now,
        status: status.into(),
    }
}

/// Moves a knob one step. None when it is already at its limit.
pub fn apply(db: &DbPool, id: &str, up: bool, source: &str, reason: &str, project_id: &str) -> Option<Change> {
    let k = knob(id)?;
    let mut t = get(db);
    let from = t.get(id);
    t.set(id, from + if up { k.step } else { -k.step });
    let to = t.get(id);
    if (to - from).abs() < 0.001 {
        return None;
    }
    save(db, &t);
    let c = new_change(db, k, from, to, source, reason, project_id, "active");
    insert(db, &c);
    let _ = crate::security::record_audit(db, source, "tuning", id, true, &format!("{from} → {to}: {reason}"));
    Some(c)
}

/// The owner sets a value by hand in the app.
pub fn set_value(db: &DbPool, id: &str, value: f64) -> Option<Change> {
    let k = knob(id)?;
    let mut t = get(db);
    let from = t.get(id);
    t.set(id, value);
    save(db, &t);
    let c = new_change(db, k, from, t.get(id), "manual", "Ajustado a mano por el dueño", "", "kept");
    insert(db, &c);
    Some(c)
}

/// The owner undoes a change: the value goes back and it is not tried again.
pub fn undo(db: &DbPool, change_id: &str) -> anyhow::Result<()> {
    let c = changes(db, 500).into_iter().find(|c| c.id == change_id).ok_or_else(|| anyhow::anyhow!("ese cambio no existe"))?;
    anyhow::ensure!(c.status == "active" || c.status == "kept", "ese cambio ya no está aplicado");
    let mut t = get(db);
    t.set(&c.knob, c.from);
    save(db, &t);
    let conn = db.lock().unwrap();
    conn.execute("UPDATE tuning_changes SET status = 'reverted' WHERE id = ?1", [change_id])?;
    Ok(())
}

/// The owner's latest word on a knob: +1 more, -1 less, 0 nothing said.
fn owner_direction(db: &DbPool, id: &str) -> i32 {
    changes(db, 200)
        .iter()
        .find(|c| c.knob == id && (c.source == "owner" || c.source == "manual") && c.status != "reverted")
        .map(|c| if c.to > c.from { 1 } else { -1 })
        .unwrap_or(0)
}

/// An auditor asks for a change. It is applied when another recent episode asked for the same.
pub fn request(db: &DbPool, id: &str, up: bool, auditor: &str, reason: &str, project_id: &str) -> Option<Change> {
    let k = knob(id)?;
    let said = owner_direction(db, id);
    if said != 0 && (said > 0) != up {
        return None; // the owner asked for the opposite
    }
    // "there are no pauses" asking for shorter pauses: the reason contradicts the request
    if id == "pauses" {
        let r = reason.to_lowercase();
        let lacks = ["sin pausas", "falta", "no tiene pausas", "0.0 pausas", "más pausas", "micro-pausas", "no permite"].iter().any(|w| r.contains(w));
        let too_many = ["exces", "demasiad", "muchas pausas", "muy alta"].iter().any(|w| r.contains(w));
        if (lacks && !up) || (too_many && up) {
            return None;
        }
    }
    let source = format!("auditor:{auditor}");
    let recent: Vec<Change> = changes(db, 40);
    // something is already being tried on this knob: wait for its result
    if recent.iter().any(|c| c.knob == id && c.status == "active" && c.source.starts_with("auditor")) {
        return None;
    }
    // tried before in this direction and it did not help
    if recent.iter().any(|c| c.knob == id && c.status == "reverted" && (c.to > c.from) == up) {
        return None;
    }
    let seconded = recent.iter().any(|c| c.knob == id && c.status == "requested" && (c.to > c.from) == up && c.project_id != project_id);
    if seconded {
        let conn = db.lock().unwrap();
        let _ = conn.execute("DELETE FROM tuning_changes WHERE knob = ?1 AND status = 'requested'", [id]);
        drop(conn);
        return apply(db, id, up, &source, reason, project_id);
    }
    let from = get(db).get(id);
    let to = (from + if up { k.step } else { -k.step }).clamp(k.min, k.max);
    if (to - from).abs() > 0.001 {
        insert(db, &new_change(db, k, from, to, &source, reason, project_id, "requested"));
    }
    None
}

/// Three audited episodes after a change: did it help? Returns what was decided, for the owner.
pub fn evaluate(db: &DbPool) -> Vec<String> {
    let mut out = Vec::new();
    for c in changes(db, 60).into_iter().filter(|c| c.status == "active") {
        let Some(k) = knob(&c.knob) else { continue };
        let (n, after) = auditor_mean(db, k.auditor, &c.created_at, true, 3);
        let (3.., Some(after)) = (n, after) else { continue };
        let worse = c.before_score.map(|b| after < b - 1.5).unwrap_or(false);
        // the owner's requests are never undone, only measured
        let undo = worse && c.source.starts_with("auditor");
        if undo {
            let mut t = get(db);
            if (t.get(&c.knob) - c.to).abs() < 0.001 {
                t.set(&c.knob, c.from);
                save(db, &t);
            }
        }
        let status = if undo { "reverted" } else { "kept" };
        {
            let conn = db.lock().unwrap();
            let _ = conn.execute("UPDATE tuning_changes SET status = ?2, after_score = ?3 WHERE id = ?1", params![c.id, status, after]);
        }
        out.push(format!(
            "{}: {} ({} → {after:.0})",
            c.label,
            if undo { "no ayudó, se deshace" } else { "se queda" },
            c.before_score.map(|b| format!("{b:.0}")).unwrap_or("—".into())
        ));
    }
    out
}

fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Changes a comment asks for, by its words: works even with the AI switched off.
pub fn read_comment(note: &str) -> Vec<(&'static str, bool)> {
    let t = plain(note);
    let mut out: Vec<(&'static str, bool)> = Vec::new();
    for k in KNOBS {
        // the longest expression that matches decides ("movimiento brusco" before "brusco")
        let best = |list: &[&str]| list.iter().filter(|w| t.contains(&plain(w))).map(|w| w.len()).max().unwrap_or(0);
        let (m, l) = (best(k.more), best(k.less));
        if m.max(l) > 0 {
            out.push((k.id, m > l));
        }
    }
    // "salen dobles" / "doble subtítulo" in any order
    if !out.iter().any(|(k, _)| *k == "screen_text") && t.contains("doble") && (t.contains("subtitul") || t.contains("texto") || t.contains("letra")) {
        out.push(("screen_text", false));
    }
    out
}

/// The quoted words really are in the comment.
fn grounded(note: &str, quote: &str) -> bool {
    let (n, q) = (plain(note), plain(quote));
    let words: Vec<&str> = q.split_whitespace().filter(|w| w.chars().count() > 3).collect();
    !words.is_empty() && words.iter().filter(|w| n.contains(**w)).count() * 10 >= words.len() * 7
}

/// Turns one comment of the owner into changes and a rule. The words are read first; the local AI
/// (or Claude in hybrid mode) adds what the words did not catch.
pub async fn learn_from_comment(db: &DbPool, ws: &Path, project_id: &str, title: &str, stars: i64, note: &str, moved: &mut Vec<&'static str>) -> Option<Vec<String>> {
    let mut done = Vec::new();
    let mut wanted = read_comment(note);
    let mut rule = String::new();
    let mut area = "general".to_string();
    let ids: Vec<&str> = KNOBS.iter().map(|k| k.id).collect();
    let menu: String = KNOBS.iter().map(|k| format!("- {}: {}\n", k.id, k.label)).collect();
    let r = crate::brain::think(
        db,
        ws,
        BrainRequest {
            agent_id: "learning_supervisor".into(),
            task: TaskKind::Critic,
            system: format!(
                "El dueño de un canal comenta un video. Traduce su comentario a cambios concretos de producción.\nAJUSTES DISPONIBLES:\n{menu}\
                 En \"cambios\" pon SOLO los ajustes que el comentario pide de forma clara (puede quedar vacío); direccion «mas» o «menos» de ese ajuste, y en «frase» las palabras exactas del comentario que lo piden. \
                 En \"regla\" escribe una sola frase imperativa y concreta para el equipo (guion, dibujos, ritmo o tema) que evite que vuelva a pasar, o que repita lo que le gustó; \
                 vacía si los ajustes ya lo resuelven todo. Los fallos (voz e imagen desfasadas, video congelado, texto que no sale) no son ajustes: no los pongas en «cambios». No inventes nada que el dueño no diga. \"area\": hook, structure, language, visual, accuracy, pacing, topic, audio o text."
            ),
            prompt: format!("Video «{title}», {stars} de 5 estrellas.\nComentario del dueño: {note}"),
            want_json: true,
            schema: Some(json!({ "type": "object", "required": ["cambios", "regla", "area"], "properties": {
                "cambios": { "type": "array", "maxItems": 3, "items": { "type": "object", "required": ["frase", "ajuste", "direccion"], "properties": { "frase": { "type": "string", "maxLength": 120 }, "ajuste": { "type": "string", "enum": ids }, "direccion": { "type": "string", "enum": ["mas", "menos"] } } } },
                "regla": { "type": "string", "maxLength": 200 }, "area": { "type": "string" } } })),
        },
    )
    .await;
    // nobody read it (company stopped, Ollama off) and its words say nothing by themselves: it waits
    if !r.ok && wanted.is_empty() {
        return None;
    }
    {
        // marked before applying: a failure later on must not repeat the same change on every try
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE script_examples SET note_learned = 1 WHERE project_id = ?1", [project_id]);
    }
    if let Some(j) = r.ok.then(|| crate::brain::extract_json(&r.content)).flatten() {
        for c in j["cambios"].as_array().cloned().unwrap_or_default() {
            let (Some(k), Some(d)) = (c["ajuste"].as_str().and_then(knob), c["direccion"].as_str()) else { continue };
            // the owner has to have said it, and one complaint is one change: "subtítulos dobles" asks
            // for no repeated text, not for smaller letters as well
            let quote = c["frase"].as_str().unwrap_or("").trim().to_string();
            if !grounded(note, &quote) || !read_comment(&quote).is_empty() {
                continue;
            }
            // what the words say wins over what the model guesses
            if !wanted.iter().any(|(id, _)| *id == k.id) && wanted.len() < 4 {
                wanted.push((k.id, d == "mas"));
            }
        }
        rule = j["regla"].as_str().unwrap_or("").trim().to_string();
        area = j["area"].as_str().unwrap_or("general").trim().to_lowercase();
    }
    for (id, up) in wanted {
        // the same complaint in several comments is one step, not four
        if moved.contains(&id) {
            continue;
        }
        moved.push(id);
        if let Some(c) = apply(db, id, up, "owner", note, project_id) {
            done.push(format!("{}: {} → {}", c.label, c.from, c.to));
        }
    }
    if rule.chars().count() > 14 && crate::knowledge::usable_rule(&rule) && crate::knowledge::add_learned_owner_rule(db, &area, &rule, title, note) {
        done.push(format!("Regla nueva: {rule}"));
    }
    Some(done)
}

/// Learns every comment that has not been processed yet. Safe to call often.
pub async fn learn_pending(db: &DbPool, ws: &Path) -> Vec<String> {
    // with "Detener todo" pressed the AI does not think: the comments wait for "Reanudar"
    if crate::security::is_emergency_stop(db).unwrap_or(false) {
        return Vec::new();
    }
    let rows: Vec<(String, String, i64, String)> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT project_id, title, COALESCE(owner_stars, 3), owner_note FROM script_examples WHERE note_learned = 0 AND TRIM(owner_note) != '' ORDER BY created_at DESC LIMIT 12")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    // newest first: on each setting the latest opinion is the one that counts
    let mut moved = Vec::new();
    for (pid, title, stars, note) in rows {
        match learn_from_comment(db, ws, &pid, &title, stars, &note, &mut moved).await {
            Some(done) => out.extend(done),
            None => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owners_words_become_changes() {
        // typical comments, with and without accents
        let a = read_comment("Falla en subtitulos, salen dobles y hace la letra ilegible.");
        assert!(a.contains(&("screen_text", false)), "{a:?}");
        let b = read_comment("Doble subtitulo el cual hace ilegible la letra. movimiento de imagenes brusco");
        assert!(b.contains(&("screen_text", false)) && b.contains(&("motion", false)) && b.contains(&("transition", true)), "{b:?}");
        assert!(read_comment("me encantó, sigue así").is_empty());
        let c = read_comment("Mejorar congelamiento de video, mas fluidez, mas cosas en pantalla durante la voz");
        assert!(c.contains(&("shot_seconds", false)) && c.contains(&("transition", true)) && c.contains(&("screen_text", true)), "{c:?}");
        assert!(grounded("la voz va muy rápido", "voz va muy rapido") && !grounded("la voz va muy rápido", "letra más pequeña") && !grounded("ok", ""));
        assert_eq!(read_comment("la música muy alta tapa la voz"), vec![("music", false)]);
    }

    #[test]
    fn changes_need_a_second_opinion_and_can_be_undone() {

        let db = crate::db::open_in_memory().unwrap();
        assert_eq!(get(&db), Tuning::default());
        assert!(request(&db, "music", false, "audio", "música alta", "p1").is_none());
        assert!(request(&db, "music", false, "audio", "música alta", "p1").is_none(), "the same episode does not count twice");
        let c = request(&db, "music", false, "audio", "música alta", "p2").unwrap();
        assert!((get(&db).music - 0.15).abs() < 0.001 && c.status == "active");
        // the owner is heard at once and the auditors cannot contradict it
        apply(&db, "caption_scale", true, "owner", "no se lee", "p2").unwrap();
        assert!(request(&db, "caption_scale", false, "text", "x", "p3").is_none() && request(&db, "caption_scale", false, "text", "x", "p4").is_none());
        // three worse episodes: the auditor's change is undone
        {
            let conn = db.lock().unwrap();
            conn.execute("UPDATE tuning_changes SET before_score = 85 WHERE knob = 'music'", []).unwrap();
            for i in 0..3 {
                conn.execute("INSERT INTO audits (id, project_id, auditor, score, created_at) VALUES (?1, ?1, 'audio', 70, ?2)", params![format!("a{i}"), Utc::now().to_rfc3339()]).unwrap();
            }
        }
        let r = evaluate(&db);
        assert!(r.iter().any(|m| m.contains("se deshace")), "{r:?}");
        assert!((get(&db).music - 0.22).abs() < 0.001);
        assert!(request(&db, "music", false, "audio", "x", "p8").is_none() && request(&db, "music", false, "audio", "x", "p9").is_none(), "not tried again");

    }
}
