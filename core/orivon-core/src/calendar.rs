//! The week of the channel: what goes out every day on every network, made without anybody asking.
//!
//! 1. The team plans seven days: three vertical videos a day for TikTok, Instagram and Facebook,
//!    and three wide ones for YouTube (some of them chapters of a novel, when novels are on).
//! 2. It makes them in order and leaves each one scheduled at its time on its networks.
//! 3. If the owner takes one out — here, on the phone or in the publishing queue — the team notices
//!    and makes another for that same place.
//! 4. When the week is complete it studies how it went and what is going viral, writes what it will
//!    change, and plans the next one with that.

use crate::brain::TaskKind;
use crate::comedy::{ask, tidy_line};
use crate::db::DbPool;
use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarConfig {
    pub enabled: bool,
    /// Videos a day on every network.
    pub per_day: u32,
    /// Local hours for TikTok, Instagram and Facebook, and for YouTube.
    pub social_hours: Vec<String>,
    pub youtube_hours: Vec<String>,
    /// Length of the YouTube videos.
    pub youtube_minutes: f64,
    pub novels: bool,
    /// Of the YouTube videos of a day, how many are chapters.
    pub novel_per_day: u32,
    pub novel_minutes: f64,
    /// What the owner wants the next novel to be about (empty = the team decides).
    pub novel_idea: String,
    /// The only niche to work on; empty = any.
    pub niche: String,
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            per_day: 3,
            social_hours: vec!["12:00".into(), "18:00".into(), "21:00".into()],
            youtube_hours: vec!["13:00".into(), "17:00".into(), "20:00".into()],
            // from eight minutes on YouTube allows ads in the middle
            youtube_minutes: 8.0,
            novels: false,
            novel_per_day: 1,
            novel_minutes: 7.0,
            novel_idea: String::new(),
            niche: String::new(),
        }
    }
}

fn hours(v: &[String], n: usize, d: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = v.iter().filter_map(|h| NaiveTime::parse_from_str(h.trim(), "%H:%M").ok()).map(|t| t.format("%H:%M").to_string()).collect();
    out.sort();
    out.dedup();
    for h in d {
        if out.len() >= n {
            break;
        }
        if !out.iter().any(|x| x == h) {
            out.push(h.to_string());
        }
    }
    out.sort();
    out.truncate(n);
    out
}

pub fn normalize(mut c: CalendarConfig) -> CalendarConfig {
    c.per_day = c.per_day.clamp(1, 6);
    let n = c.per_day as usize;
    c.social_hours = hours(&c.social_hours, n, &["12:00", "18:00", "21:00", "15:00", "09:00", "10:30"]);
    c.youtube_hours = hours(&c.youtube_hours, n, &["13:00", "17:00", "20:00", "11:00", "15:00", "09:30"]);
    c.youtube_minutes = c.youtube_minutes.clamp(3.0, 11.0);
    c.novel_minutes = c.novel_minutes.clamp(4.0, 11.0);
    c.novel_per_day = c.novel_per_day.clamp(1, c.per_day);
    c.niche = c.niche.trim().chars().take(90).collect();
    c.novel_idea = c.novel_idea.trim().chars().take(400).collect();
    c
}

pub fn get_config(db: &DbPool) -> CalendarConfig {
    let raw: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT calendar_config_json FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_default()
    };
    normalize(serde_json::from_str(&raw).unwrap_or_default())
}

/// Saves the settings; what is planned but not made yet follows them.
pub fn set_config(db: &DbPool, cfg: &CalendarConfig, actor: &str) -> Result<CalendarConfig> {
    let old = get_config(db);
    let c = normalize(cfg.clone());
    {
        let conn = db.lock().unwrap();
        conn.execute("UPDATE company_state SET calendar_config_json = ?1, updated_at = ?2 WHERE id = 1", params![serde_json::to_string(&c)?, Utc::now().to_rfc3339()])?;
        if old.niche != c.niche {
            // ideas of another niche are thought again
            conn.execute("UPDATE plan_slots SET title = '', idea = '' WHERE status = 'idea' AND kind <> 'novela'", [])?;
        }
    }
    if old.novels != c.novels || old.novel_per_day != c.novel_per_day {
        assign_novels(db, &c)?;
    }
    if old.social_hours != c.social_hours || old.youtube_hours != c.youtube_hours || old.per_day != c.per_day {
        refit(db, &c)?;
    }
    crate::security::record_audit(db, actor, "set_calendar", "calendar", true, &serde_json::to_string(&c)?)?;
    Ok(c)
}

/// The niche the owner chose for everything; empty = any.
pub fn set_niche(db: &DbPool, name: &str, option: Option<crate::trends::NicheOption>, actor: &str) -> Result<CalendarConfig> {
    let name = name.trim();
    if name.is_empty() {
        let mut t = crate::trends::get_config(db);
        t.charter = crate::trends::EditorialCharter::default();
        crate::trends::set_config(db, &t, actor)?;
    } else {
        let mut o = option.unwrap_or_default();
        o.name = name.to_string();
        if o.promise.trim().is_empty() {
            o.promise = format!("todo lo mejor sobre {name}, contado de forma que nadie lo olvide");
        }
        if o.pillars.is_empty() {
            o.pillars = vec![name.to_string()];
        }
        crate::trends::apply_niche(db, &o, actor)?;
    }
    set_config(db, &CalendarConfig { niche: name.to_string(), ..get_config(db) }, actor)
}

/// The owner changes what a video that is not made yet will be about.
pub fn edit(db: &DbPool, id: &str, title: &str, idea: &str) -> Result<Slot> {
    let s = slot(db, id).ok_or_else(|| anyhow::anyhow!("Ese video ya no está en el calendario"))?;
    anyhow::ensure!(s.status == "idea" && s.kind == "video", "Ese video ya se hizo: quítalo para que hagan otro");
    let t = tidy_line(title);
    anyhow::ensure!(t.chars().count() >= 4, "Escribe el tema del video");
    update(db, id, "title = ?3, idea = ?4, note = 'Lo pediste tú'", &[&t, &tidy_line(idea)])?;
    Ok(slot(db, id).unwrap_or(s))
}

/// After cancelling a novel its places wait for the next one.
/// The owner does not want this novel any more: its chapters not published yet leave the calendar
/// and their places are filled again.
pub async fn drop_novel(db: &DbPool, ws: &Path, id: &str) -> Result<usize> {
    crate::novela::cancel(db, id)?;
    let mut out = 0;
    let made = query(db, "WHERE kind = 'novela' AND novel_id = ?1 AND status IN ('listo','produciendo','fallido')", &[&id]);
    for s in made {
        // what is already in the network stays there
        out += remove(db, ws, &s.id, "Novela cancelada", "owner").await.is_ok() as usize;
    }
    novel_changed(db)?;
    assign_novels(db, &get_config(db))?;
    Ok(out)
}

pub fn novel_changed(db: &DbPool) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute("UPDATE plan_slots SET novel_id = '', chapter = 0, title = 'Capítulo de una novela nueva', idea = '' WHERE kind = 'novela' AND status = 'idea'", [])?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Slot {
    pub id: String,
    pub week: String,
    pub day: String,
    pub pos: i64,
    /// redes | youtube
    pub track: String,
    pub time: String,
    /// video | novela
    pub kind: String,
    pub skill: String,
    pub title: String,
    pub idea: String,
    /// idea | produciendo | listo | quitado | fallido | vencido
    pub status: String,
    pub project_id: String,
    pub novel_id: String,
    pub chapter: i64,
    pub attempts: i64,
    pub note: String,
}

const COLS: &str = "id, week, day, pos, track, time, kind, skill, title, idea, status, project_id, novel_id, chapter, attempts, note";

fn read(r: &rusqlite::Row) -> rusqlite::Result<Slot> {
    Ok(Slot {
        id: r.get(0)?, week: r.get(1)?, day: r.get(2)?, pos: r.get(3)?, track: r.get(4)?, time: r.get(5)?, kind: r.get(6)?, skill: r.get(7)?, title: r.get(8)?, idea: r.get(9)?,
        status: r.get(10)?, project_id: r.get(11)?, novel_id: r.get(12)?, chapter: r.get(13)?, attempts: r.get(14)?, note: r.get(15)?,
    })
}

fn query(db: &DbPool, tail: &str, p: &[&dyn rusqlite::ToSql]) -> Vec<Slot> {
    let conn = db.lock().unwrap();
    conn.prepare(&format!("SELECT {COLS} FROM plan_slots {tail}")).and_then(|mut s| s.query_map(p, read).map(|i| i.flatten().collect())).unwrap_or_default()
}

pub fn slot(db: &DbPool, id: &str) -> Option<Slot> {
    query(db, "WHERE id = ?1", &[&id]).pop()
}

fn zone(db: &DbPool) -> Tz {
    crate::publisher::get_config(db).timezone.parse().unwrap_or(chrono_tz::America::Costa_Rica)
}

fn now_local(db: &DbPool) -> DateTime<Tz> {
    Utc::now().with_timezone(&zone(db))
}

fn when(z: Tz, day: &str, time: &str) -> Option<DateTime<Utc>> {
    let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let t = NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    z.from_local_datetime(&d.and_time(t)).earliest().map(|x| x.with_timezone(&Utc))
}

fn insert(db: &DbPool, s: &Slot) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        &format!("INSERT INTO plan_slots ({COLS}, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?17)"),
        params![s.id, s.week, s.day, s.pos, s.track, s.time, s.kind, s.skill, s.title, s.idea, s.status, s.project_id, s.novel_id, s.chapter, s.attempts, s.note, now],
    )?;
    Ok(())
}

fn update(db: &DbPool, id: &str, set: &str, p: &[&dyn rusqlite::ToSql]) -> Result<()> {
    let conn = db.lock().unwrap();
    let now = Utc::now().to_rfc3339();
    let mut all: Vec<&dyn rusqlite::ToSql> = vec![&id, &now];
    all.extend_from_slice(p);
    conn.execute(&format!("UPDATE plan_slots SET updated_at = ?2, {set} WHERE id = ?1"), all.as_slice())?;
    Ok(())
}

fn new_id() -> String {
    format!("dia_{}", &uuid::Uuid::new_v4().simple().to_string()[..12])
}

// ---------------------------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------------------------

/// Skills that take turns, in order; with a fixed skill, only that one.
fn skills(db: &DbPool) -> Vec<String> {
    let all = crate::skills::list(db);
    if crate::skills::mode(db) == "fixed" {
        return all.iter().filter(|s| s.primary && s.enabled).map(|s| s.id.clone()).collect();
    }
    let v: Vec<String> = all.iter().filter(|s| s.enabled && s.in_rotation && s.drives_format).map(|s| s.id.clone()).collect();
    if v.is_empty() { all.iter().filter(|s| s.primary).map(|s| s.id.clone()).collect() } else { v }
}

/// Last day with something planned.
fn planned_until(db: &DbPool) -> Option<NaiveDate> {
    let conn = db.lock().unwrap();
    let s: Option<String> = conn.query_row("SELECT MAX(day) FROM plan_slots WHERE status NOT IN ('quitado','vencido')", [], |r| r.get(0)).ok().flatten();
    NaiveDate::parse_from_str(&s?, "%Y-%m-%d").ok()
}

/// Opens the places of seven days, still without ideas.
fn open_week(db: &DbPool, start: NaiveDate) -> Result<String> {
    let c = get_config(db);
    let week = start.format("%Y-%m-%d").to_string();
    let sk = skills(db);
    {
        let conn = db.lock().unwrap();
        conn.execute("INSERT OR IGNORE INTO plan_weeks (id, status, report_json, created_at) VALUES (?1, 'en_curso', '{}', ?2)", params![week, Utc::now().to_rfc3339()])?;
    }
    for d in 0..7i64 {
        let day = (start + Duration::days(d)).format("%Y-%m-%d").to_string();
        for (k, (track, times)) in [("redes", &c.social_hours), ("youtube", &c.youtube_hours)].into_iter().enumerate() {
            for (pos, time) in times.iter().enumerate() {
                // the skills take turns by hour and by day, so no hour always has the same kind
                let turn = start.num_days_from_ce() as usize + d as usize + pos + k;
                insert(db, &Slot {
                    id: new_id(), week: week.clone(), day: day.clone(), pos: pos as i64, track: track.into(), time: time.clone(), kind: "video".into(),
                    skill: sk.get(turn % sk.len().max(1)).cloned().unwrap_or_default(), title: String::new(), idea: String::new(), status: "idea".into(),
                    project_id: String::new(), novel_id: String::new(), chapter: 0, attempts: 0, note: String::new(),
                })?;
            }
        }
    }
    assign_novels(db, &c)?;
    Ok(week)
}

/// Turns the last YouTube places of every day still to be made into chapters, or back into videos.
fn assign_novels(db: &DbPool, c: &CalendarConfig) -> Result<()> {
    let open = query(db, "WHERE track = 'youtube' AND status = 'idea' ORDER BY day, pos DESC", &[]);
    let mut per_day: std::collections::HashMap<String, u32> = Default::default();
    {
        // chapters already made count for their day
        let conn = db.lock().unwrap();
        let mut s = conn.prepare("SELECT day, COUNT(*) FROM plan_slots WHERE kind = 'novela' AND status IN ('listo','produciendo') GROUP BY day")?;
        for (d, n) in s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?.flatten() {
            per_day.insert(d, n as u32);
        }
    }
    for s in open {
        let n = per_day.entry(s.day.clone()).or_insert(0);
        let chapter = c.novels && *n < c.novel_per_day;
        if chapter {
            *n += 1;
        }
        if chapter != (s.kind == "novela") {
            update(db, &s.id, "kind = ?3, title = '', idea = '', novel_id = '', chapter = 0", &[&if chapter { "novela" } else { "video" }])?;
        }
    }
    number_chapters(db);
    Ok(())
}

/// Gives every chapter place its number, in the order they will be seen.
fn number_chapters(db: &DbPool) {
    let Some(n) = crate::novela::current(db) else { return };
    let mut left: std::collections::VecDeque<&crate::novela::Chapter> = n.chapters.iter().filter(|c| c.status != "lista").collect();
    for s in query(db, "WHERE kind = 'novela' AND status = 'idea' ORDER BY day, time", &[]) {
        match left.pop_front() {
            Some(c) => {
                let _ = update(db, &s.id, "novel_id = ?3, chapter = ?4, title = ?5, idea = ?6", &[&n.id, &c.n, &format!("{} | Capítulo {}: {}", n.title, c.n, c.title), &c.what]);
            }
            None => {
                let _ = update(db, &s.id, "novel_id = '', chapter = 0, title = 'Capítulo 1 de una novela nueva', idea = ''", &[]);
            }
        }
    }
}

/// New hours or another number of videos a day, for what is not made yet.
fn refit(db: &DbPool, c: &CalendarConfig) -> Result<()> {
    let sk = skills(db);
    let days: Vec<(String, String)> = {
        let conn = db.lock().unwrap();
        let mut s = conn.prepare("SELECT DISTINCT day, week FROM plan_slots WHERE status = 'idea' ORDER BY day")?;
        let v = s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
        v
    };
    for (day, week) in days {
        for (track, times) in [("redes", &c.social_hours), ("youtube", &c.youtube_hours)] {
            let here = query(db, "WHERE day = ?1 AND track = ?2 AND status NOT IN ('quitado','vencido')", &[&day, &track]);
            for s in here.iter().filter(|s| s.status == "idea") {
                match times.get(s.pos as usize) {
                    Some(t) => update(db, &s.id, "time = ?3", &[t])?,
                    None => update(db, &s.id, "status = 'quitado', note = 'Menos videos por día'", &[])?,
                }
            }
            for (pos, t) in times.iter().enumerate() {
                if !here.iter().any(|s| s.pos == pos as i64) {
                    insert(db, &Slot {
                        id: new_id(), week: week.clone(), day: day.clone(), pos: pos as i64, track: track.into(), time: t.clone(), kind: "video".into(), skill: sk.get(pos % sk.len().max(1)).cloned().unwrap_or_default(),
                        title: String::new(), idea: String::new(), status: "idea".into(), project_id: String::new(), novel_id: String::new(), chapter: 0, attempts: 0, note: String::new(),
                    })?;
                }
            }
        }
    }
    assign_novels(db, c)
}

fn is_comedy(db: &DbPool, skill: &str) -> bool {
    crate::skills::get(db, skill).map(|s| s.kind == "sketch").unwrap_or(false)
}

/// Titles already used or planned, so nothing is told twice.
fn known_titles(db: &DbPool) -> Vec<String> {
    let mut v = crate::topics::recent_titles(db, 90);
    let conn = db.lock().unwrap();
    if let Ok(mut s) = conn.prepare("SELECT title FROM plan_slots WHERE title <> '' AND kind = 'video' ORDER BY created_at DESC LIMIT 120") {
        if let Ok(it) = s.query_map([], |r| r.get::<_, String>(0)) {
            v.extend(it.flatten());
        }
    }
    v
}

/// Titles with a place in the calendar from the day before yesterday on.
fn week_titles(db: &DbPool) -> Vec<String> {
    let from = (now_local(db).date_naive() - Duration::days(2)).format("%Y-%m-%d").to_string();
    query(db, "WHERE title <> '' AND kind = 'video' AND status <> 'quitado' AND day >= ?1", &[&from]).into_iter().map(|s| s.title).collect()
}

/// What the last week taught, for the planner.
fn lessons(db: &DbPool) -> String {
    let conn = db.lock().unwrap();
    let raw: Option<String> = conn.query_row("SELECT report_json FROM plan_weeks WHERE status = 'analizada' ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).optional().ok().flatten();
    let j: Value = raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default();
    let list = |k: &str| j[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n")).unwrap_or_default();
    if j["cambios"].is_null() { String::new() } else { format!("\nLO QUE APRENDIMOS LA SEMANA PASADA (cúmplelo):\n{}\nFuncionó:\n{}\n", list("cambios"), list("aciertos")) }
}

/// What the owner took out and why: the next ideas have to be different from that.
fn refused(db: &DbPool) -> String {
    let conn = db.lock().unwrap();
    let list: Vec<String> = conn
        .prepare("SELECT title, note FROM plan_slots WHERE status = 'quitado' AND title <> '' AND note NOT IN ('Menos videos por día','') ORDER BY updated_at DESC LIMIT 8")
        .and_then(|mut s| s.query_map([], |r| Ok(format!("«{}» ({})", r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|i| i.flatten().collect()))
        .unwrap_or_default();
    if list.is_empty() { String::new() } else { format!("\nEL DUEÑO QUITÓ ESTOS VIDEOS (no propongas nada parecido y atiende el motivo): {}.\n", list.join("; ")) }
}

/// Where the ideas of comedy and of curiosities come from. Each place of the week gets one: left
/// alone, a local model writes about the news of the day ten times.
const COMEDY_WELLS: [&str; 24] = [
    "la pareja y sus pequeñas peleas", "la mamá que todo lo sabe", "la suegra de visita", "los hermanos que se acusan", "el grupo de WhatsApp de la familia", "la abuela y el celular", "el jefe y las reuniones que sobran",
    "el primer día en un trabajo", "el amigo que siempre llega tarde", "el vecino ruidoso", "ir a un cumpleaños sin querer", "la dieta que empieza el lunes", "el gimnasio", "la fila del banco o de una oficina", "el médico y el que ya buscó en internet",
    "la primera cita", "el perro o el gato que manda en la casa", "la tarea de los hijos", "un paseo en carro", "la cocina y las recetas de internet", "prestar plata a un conocido", "la visita que no se va", "comprar por internet", "quedarse sin batería o sin internet",
];
const CURIOUS_WELLS: [&str; 24] = [
    "un animal con una habilidad increíble", "algo que tu cuerpo hace sin que lo notes", "un invento que nació por error", "un lugar del planeta que parece imposible", "por qué soñamos, olvidamos o nos distraemos", "un misterio que la ciencia ya resolvió", "el espacio explicado con cosas de la casa",
    "el fondo del mar", "un truco de tiendas o supermercados para que gastes más", "un error que todos cometemos en la cocina", "cosas del celular que casi nadie usa", "una historia real que parece película", "cómo se hacía algo hace cien años", "una costumbre rara de otro país",
    "un objeto de uso diario con un secreto", "plantas o insectos sorprendentes", "volcanes, rayos y otros fenómenos", "ideas falsas que todos creemos", "cómo aprender o recordar mejor", "el origen de una comida famosa", "un récord que cuesta creer", "construcciones que desafían la lógica", "cómo decide tu cerebro sin avisarte", "pequeños hábitos que cambian el día",
];

/// The well of a place: all are used before one comes back.
fn well(s: &Slot, comedy: bool) -> &'static str {
    let day = NaiveDate::parse_from_str(&s.day, "%Y-%m-%d").map(|d| d.num_days_from_ce() as usize).unwrap_or(0);
    let k = day * 6 + s.pos as usize + if s.track == "youtube" { 3 } else { 0 };
    // a step without common factors with 24 walks through the whole list
    if comedy { COMEDY_WELLS[k * 7 % 24] } else { CURIOUS_WELLS[k * 7 % 24] }
}

/// Takes out the notes the model writes to itself ("Fórmula: … . Tema: …").
fn clean_idea(t: &str) -> String {
    let mut t = tidy_line(t);
    for tag in ["Fórmula:", "Formula:", "Tema:", "Uso la fórmula", "Vertical -", "YouTube -", "YouTube Largo -"] {
        if let Some(rest) = t.strip_prefix(tag) {
            t = match (tag.starts_with('F') || tag.starts_with("Uso"), rest.split_once(". ")) {
                (true, Some((_, after))) => after.trim().to_string(),
                _ => rest.trim().to_string(),
            };
        }
    }
    t.trim_start_matches("Tema:").trim().to_string()
}

/// Thinks the ideas of the places of a day that do not have one.
async fn think_day(db: &DbPool, ws: &Path, day: &str) -> Result<()> {
    let left: Vec<Slot> = query(db, "WHERE day = ?1 AND status = 'idea' AND kind = 'video' AND title = '' ORDER BY time", &[&day]);
    // humor and curiosities are thought apart: together, the sketches came out as lectures
    let (funny, curious): (Vec<Slot>, Vec<Slot>) = left.into_iter().partition(|s| is_comedy(db, &s.skill));
    for (places, comedy) in [(funny, true), (curious, false)] {
        think_places(db, ws, day, places, comedy).await?;
    }
    Ok(())
}

/// What happens in a comedy, put together from what the model had to decide.
fn comedy_idea(v: &Value) -> String {
    let f = |k: &str| { let t = clean_idea(v[k].as_str().unwrap_or("")); if t.is_empty() || t.ends_with(['.', '!', '?']) { t } else { format!("{t}.") } };
    [f("quienes"), f("situacion"), f("se_enreda"), f("final")].join(" ").trim().to_string()
}

async fn think_places(db: &DbPool, ws: &Path, day: &str, mut left: Vec<Slot>, comedy: bool) -> Result<()> {
    if left.is_empty() {
        return Ok(());
    }
    crate::operation::stage("Calendario", &format!("Pensando los videos del {}", spanish_day(day)));
    let c = get_config(db);
    let known = known_titles(db);
    let trends = crate::trends::get_config(db);
    let niche = if c.niche.is_empty() { String::new() } else { format!("NICHO ÚNICO, obligatorio en todos: {}. {}\n", c.niche, trends.charter.channel_promise) };
    let signals: String = crate::trends::recent_signals(db, 72, 14).unwrap_or_default().iter().map(|s| format!("{}; ", s.term)).collect();
    let formulas = crate::radar::patterns(db, 40);
    let mut fix = String::new();
    for round in 0..3usize {
        crate::operation::checkpoint()?;
        let n = left.len();
        let listing: String = left
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let format = match (s.track.as_str(), comedy) {
                    ("youtube", true) => "EPISODIO DE COMEDIA para YouTube: a la familia Tuanis (papá Beto, mamá Karla, Sofi, Leo y la abuela Flor) se le enreda algo en la casa",
                    ("youtube", false) => "VIDEO LARGO para YouTube: una pregunta o historia real fascinante que da para ocho capítulos",
                    (_, true) => "SKETCH DE HUMOR de un minuto: dos o tres personas en una situación que a todos les ha pasado, con un final que nadie espera",
                    _ => "CURIOSIDADES en un minuto: una lista con número («3 cosas que…», «5 errores al…») con datos comprobables",
                };
                let mine: Vec<&crate::radar::Pattern> = formulas.iter().filter(|p| p.kind == if comedy { "humor" } else { "info" }).collect();
                let formula = if mine.is_empty() { String::new() } else { format!(" Se puede contar así: {}", mine[(i + round + s.pos as usize + s.day.bytes().map(|b| b as usize).sum::<usize>()) % mine.len()].formula) };
                // with a single niche the wells are only an angle
                let about = if c.niche.is_empty() { format!("Trata de: {}.", well(s, comedy)) } else { format!("Ángulo: {}.", well(s, comedy)) };
                format!("{}. {format}. {about}{formula}\n", i + 1)
            })
            .collect();
        let r = ask(
            db,
            ws,
            "strategy_director",
            TaskKind::Strategy,
            format!(
                "Eres el director de contenido de un canal animado de Costa Rica que publica para toda Latinoamérica y quiere vivir de esto. Piensas videos que la gente termina y manda a un amigo. \
                 Lo que retiene: curiosidad inmediata, una situación propia («eso me pasó»), una promesa que se cumple. Lo concreto gana a lo general: un objeto, una persona, un lugar. \
                 Las plataformas no pagan contenido repetido, genérico o copiado: cada idea es distinta y aporta algo. \
                 Para poder ganar con anuncios, nada de política, guerras, muertes, apuestas, drogas, sexo, marcas ni famosos.\n{niche}Tono: {}. Prohibido: {}.{}{}{}",
                trends.charter.tone,
                trends.charter.banned.join("; "),
                lessons(db),
                refused(db),
                crate::knowledge::owner_rules(db)
            ),
            format!(
                "Videos del {}. Piensa {n}, uno por cada lugar, cumpliendo SU formato y SU tema:\n{listing}\n{fix}Ya hechos o planeados (no los repitas ni los cambies de palabras): {}.\n\
                 Solo si calza de forma natural en UNO de ellos, puedes usar algo de lo que hoy se habla: {signals}\n\
                 titulo: de 4 a 11 palabras, lo que diría una persona, concreto, sin dos puntos. {}",
                spanish_day(day),
                known.iter().take(45).cloned().collect::<Vec<_>>().join("; "),
                if comedy {
                    "Es una ESCENA con gente hablando, no una explicación: quienes (los personajes y qué son entre sí), situacion (qué quiere uno y por qué el otro no lo deja), \
                     se_enreda (cómo se pone cada vez peor), final (lo último que nadie esperaba y que da risa). El titulo dice la situación, nunca «la verdad sobre» ni «por qué»."
                } else {
                    "idea: qué se cuenta y cuál es la sorpresa, en 1 o 2 frases; no nombres la fórmula."
                }
            ),
            json!({ "type": "object", "required": ["videos"], "properties": { "videos": { "type": "array", "minItems": n, "maxItems": n, "items": if comedy {
                json!({ "type": "object", "required": ["quienes", "situacion", "se_enreda", "final", "titulo"], "properties": {
                    "quienes": { "type": "string", "minLength": 8, "maxLength": 90 }, "situacion": { "type": "string", "minLength": 20, "maxLength": 180 },
                    "se_enreda": { "type": "string", "minLength": 20, "maxLength": 180 }, "final": { "type": "string", "minLength": 15, "maxLength": 160 }, "titulo": { "type": "string", "minLength": 12, "maxLength": 90 } } })
            } else {
                json!({ "type": "object", "required": ["titulo", "idea"], "properties": {
                    "titulo": { "type": "string", "minLength": 12, "maxLength": 90 }, "idea": { "type": "string", "minLength": 20, "maxLength": 320 } } })
            } } } }),
        )
        .await;
        let Some((j, _)) = r else { continue };
        let mut again = Vec::new();
        let mut now_known = known_titles(db);
        let videos = j["videos"].as_array().cloned().unwrap_or_default();
        for (i, s) in left.iter().enumerate() {
            let v = videos.get(i).cloned().unwrap_or_default();
            let t = tidy_line(v["titulo"].as_str().unwrap_or("")).trim_end_matches('.').to_string();
            let idea = if comedy { comedy_idea(&v) } else { clean_idea(v["idea"].as_str().unwrap_or("")) };
            let scares = !comedy && !crate::trends::is_health_claim(&c.niche) && crate::trends::is_health_claim(&format!("{t}. {idea}"));
            if t.split_whitespace().count() < 3 || crate::topics::is_repeated(&t, &now_known)
                // the same subject does not come twice in a week, unless the owner wants a single niche
                || (c.niche.is_empty() && week_titles(db).iter().any(|k| crate::topics::same_subject(&t, k))) || crate::comedy::unfit(&t) || scares {
                again.push(s.clone());
                continue;
            }
            update(db, &s.id, "title = ?3, idea = ?4", &[&t, &idea])?;
            now_known.push(t);
        }
        if again.is_empty() {
            return Ok(());
        }
        left = again;
        fix = "Los que propusiste antes ya existen o hablan de lo que daña o cura el cuerpo (prohibido): busca otros muy distintos.\n".into();
    }
    anyhow::ensure!(crate::local_llm::ollama_up().await, "la IA local no responde");
    Ok(())
}

pub fn spanish_day(day: &str) -> String {
    let Ok(d) = NaiveDate::parse_from_str(day, "%Y-%m-%d") else { return day.into() };
    let w = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"][d.weekday().num_days_from_monday() as usize];
    let m = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"][d.month0() as usize];
    format!("{w} {} de {m}", d.day())
}

// ---------------------------------------------------------------------------------------------
// What the owner takes out
// ---------------------------------------------------------------------------------------------

/// The owner takes a video out: its posts are cancelled and another one will take its place.
pub async fn remove(db: &DbPool, ws: &Path, id: &str, reason: &str, actor: &str) -> Result<Slot> {
    let s = slot(db, id).ok_or_else(|| anyhow::anyhow!("Ese video ya no está en el calendario"))?;
    anyhow::ensure!(["idea", "listo", "fallido", "produciendo"].contains(&s.status.as_str()), "Ese video ya no se puede quitar");
    if !s.project_id.is_empty() {
        let out = published(db, &s.project_id);
        anyhow::ensure!(!out, "Ya se publicó: bórralo en la red social");
        crate::publisher::withdraw_project(db, ws, &s.project_id).await;
    }
    if s.status == "produciendo" {
        crate::operation::request_cancel();
    }
    crate::security::record_audit(db, actor, "calendar_remove", id, true, &format!("{} · {reason}", s.title))?;
    replace(db, &s, if reason.trim().is_empty() { "Quitado por ti" } else { reason.trim() })
}

fn published(db: &DbPool, project: &str) -> bool {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT COUNT(*) FROM scheduled_posts WHERE project_id = ?1 AND status IN ('published','sent_to_inbox','publishing')", [project], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0
}

/// Closes a place and opens the same one again, empty.
fn replace(db: &DbPool, s: &Slot, note: &str) -> Result<Slot> {
    update(db, &s.id, "status = 'quitado', note = ?3", &[&note])?;
    let mut n = Slot { id: new_id(), title: String::new(), idea: String::new(), status: "idea".into(), project_id: String::new(), attempts: 0, note: "Reemplazo".into(), ..s.clone() };
    if s.kind == "novela" && !s.novel_id.is_empty() {
        // a chapter cannot be missing: the same one is told again
        crate::novela::reopen(db, &s.novel_id, s.chapter);
        n.title = s.title.clone();
        n.idea = s.idea.clone();
    }
    insert(db, &n)?;
    Ok(n)
}

/// Notices what was taken out somewhere else: posts cancelled in the queue or a deleted video.
fn reconcile(db: &DbPool) -> Vec<String> {
    let mut out = Vec::new();
    // only one thing is made at a time: whatever still says "produciendo" was cut by a restart
    {
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE plan_slots SET status = 'idea', attempts = MAX(attempts - 1, 0) WHERE status = 'produciendo'", []);
    }
    for s in query(db, "WHERE status = 'listo'", &[]) {
        let (exists, live, cancelled) = {
            let conn = db.lock().unwrap();
            let n = |q: &str| conn.query_row(q, [&s.project_id], |r| r.get::<_, i64>(0)).unwrap_or(0);
            (
                n("SELECT COUNT(*) FROM projects WHERE id = ?1") > 0,
                n("SELECT COUNT(*) FROM scheduled_posts WHERE project_id = ?1 AND status <> 'cancelled_by_owner'"),
                n("SELECT COUNT(*) FROM scheduled_posts WHERE project_id = ?1 AND status = 'cancelled_by_owner'"),
            )
        };
        if (!exists || (cancelled > 0 && live == 0)) && replace(db, &s, "Quitado por ti en publicaciones").is_ok() {
            out.push(format!("«{}» salió del calendario: se hará otro para el {}", s.title, spanish_day(&s.day)));
        }
    }
    // days gone with the computer off
    let today = now_local(db).format("%Y-%m-%d").to_string();
    let conn = db.lock().unwrap();
    let _ = conn.execute("UPDATE plan_slots SET status = 'vencido', note = 'El equipo estuvo apagado' WHERE status IN ('idea','fallido') AND day < ?1", [today]);
    out
}

// ---------------------------------------------------------------------------------------------
// Making the week
// ---------------------------------------------------------------------------------------------

/// Makes the video of a place and leaves it scheduled. Returns what happened, for the owner.
async fn make(db: &DbPool, ws: &Path, s: &Slot) -> Result<String> {
    let wide = s.track == "youtube";
    update(db, &s.id, "status = 'produciendo', attempts = attempts + 1", &[])?;
    let made: Result<crate::production::ProductionProject> = if s.kind == "novela" {
        make_chapter(db, ws, s).await
    } else {
        crate::operation::set_title(&s.title);
        let pillar = crate::trends::get_config(db).charter.pillars.first().cloned().unwrap_or_default();
        // the name under which the results are compared in the analytics
        let about = if !get_config(db).niche.is_empty() && !pillar.is_empty() { pillar.as_str() } else if is_comedy(db, &s.skill) { "Humor de todos los días" } else { "Curiosidades" };
        crate::production::produce_for(db, ws, &s.title, about, Some(&s.idea), wide, &s.skill).await
    };
    let proj = match made {
        Ok(p) => p,
        Err(e) => {
            let stopped = crate::operation::cancel_requested();
            // taken out while it was being made: its place is already open again
            if slot(db, &s.id).map(|x| x.status == "produciendo").unwrap_or(false) {
                let give_up = !stopped && s.attempts + 1 >= 3;
                update(db, &s.id, "status = ?3, note = ?4, attempts = attempts - ?5", &[&if give_up { "fallido" } else { "idea" }, &if stopped { "Detenido".to_string() } else { format!("{e:#}").chars().take(300).collect() }, &(stopped as i64)])?;
            }
            return Err(e);
        }
    };
    let _shape = crate::canvas::Wide::start(wide);
    update(db, &s.id, "project_id = ?3, title = ?4", &[&proj.id, &proj.title])?;
    let done = crate::pipeline::review_and_learn(db, ws, &proj, false).await?;
    let score = done.qa.total_score;
    let now = slot(db, &s.id).map(|x| x.status).unwrap_or_default();
    if now != "produciendo" {
        crate::publisher::withdraw_project(db, ws, &proj.id).await;
        return Ok(format!("«{}» se quitó mientras se hacía", proj.title));
    }
    let good = done.qa.verdict == "approved";
    let serious = done.qa.verdict == "blocked_legal" || done.audit.as_ref().map(|a| a.results.iter().any(|r| r.auditor == "tecnico" && r.score < 60.0)).unwrap_or(false);
    // a weak one is thought again; the second time it is used if nothing is broken
    if !good && (serious || (s.attempts < 1 && s.kind != "novela") || score < 60.0) && s.attempts < 2 {
        if s.kind == "novela" {
            crate::novela::reopen(db, &s.novel_id, s.chapter);
        }
        update(db, &s.id, if s.kind == "novela" { "status = 'idea', project_id = '', note = ?3" } else { "status = 'idea', project_id = '', title = '', idea = '', note = ?3" }, &[&format!("La versión anterior sacó {score:.0}: se hace otra")])?;
        return Ok(format!("«{}» sacó {score:.0}/100: el equipo hará otro mejor", proj.title));
    }
    if serious {
        update(db, &s.id, "status = 'fallido', note = ?3", &[&format!("Fallas técnicas ({score:.0}/100)")])?;
        return Ok(format!("«{}» quedó con fallas y no se publica", proj.title));
    }
    let z = zone(db);
    let soon = Utc::now() + Duration::minutes(12);
    let at = when(z, &s.day, &s.time).filter(|t| *t > soon).unwrap_or(soon);
    let nets: &[&str] = if wide { &["youtube"] } else { &["tiktok", "instagram", "facebook"] };
    crate::operation::stage("Publicación", &format!("Programando para el {} a las {}", spanish_day(&s.day), s.time));
    let rep = crate::publisher::schedule_at(db, ws, &proj.id, at, nets, "calendario").await?;
    update(db, &s.id, "status = 'listo', note = ?3", &[&format!("Calidad {score:.0}/100")])?;
    let _ = crate::vector_store::index_document(db, "scripts", &proj.id, &proj.title);
    let _ = crate::orchestrator::publish_event(db, "calendar.ready", "publishing_director", json!({ "title": proj.title, "day": s.day, "time": s.time, "track": s.track }));
    Ok(format!("«{}» listo ({score:.0}/100) para el {} a las {} · {}", proj.title, spanish_day(&s.day), s.time, if rep.created.is_empty() { "sin redes activadas".into() } else { rep.created.join(", ") }))
}

async fn make_chapter(db: &DbPool, ws: &Path, s: &Slot) -> Result<crate::production::ProductionProject> {
    if crate::novela::current(db).is_none() {
        let idea = get_config(db).novel_idea;
        crate::novela::create(db, ws, &idea).await?;
        if !idea.is_empty() {
            // used: the next novel is the team's idea unless he writes another
            let mut c = get_config(db);
            c.novel_idea.clear();
            let conn = db.lock().unwrap();
            conn.execute("UPDATE company_state SET calendar_config_json = ?1 WHERE id = 1", [serde_json::to_string(&c)?])?;
        }
    }
    let n = crate::novela::current(db).ok_or_else(|| anyhow::anyhow!("no hay novela en curso"))?;
    let ch = crate::novela::next_chapter(db, &n.id).ok_or_else(|| anyhow::anyhow!("la novela ya terminó"))?;
    update(db, &s.id, "novel_id = ?3, chapter = ?4", &[&n.id, &(ch as i64)])?;
    let p = crate::novela::produce_chapter(db, ws, &n.id, ch).await?;
    number_chapters(db);
    Ok(p)
}

/// The next place to fill: the closest day first.
fn next(db: &DbPool) -> Option<Slot> {
    query(db, "WHERE status = 'idea' ORDER BY day, time, track LIMIT 1", &[]).pop()
}

/// Studies the finished week and writes what will change in the next one.
async fn review_week(db: &DbPool, ws: &Path, week: &str) -> Result<String> {
    crate::operation::stage("Análisis", "Estudiando cómo salió la semana");
    let rows: Vec<Value> = {
        let conn = db.lock().unwrap();
        let mut s = conn.prepare(
            "SELECT s.title, s.track, s.skill, s.kind,
                (SELECT total_score FROM quality_reviews q WHERE q.project_id = s.project_id ORDER BY created_at DESC LIMIT 1),
                (SELECT owner_stars FROM script_examples e WHERE e.project_id = s.project_id), COALESCE((SELECT owner_note FROM script_examples e WHERE e.project_id = s.project_id), ''),
                (SELECT SUM(views) FROM metrics_windows m WHERE m.project_id = s.project_id),
                COALESCE((SELECT findings_json FROM audits a WHERE a.project_id = s.project_id ORDER BY score LIMIT 1), '[]')
             FROM plan_slots s WHERE s.week = ?1 AND s.status = 'listo'",
        )?;
        let v = s.query_map([week], |r| {
            Ok(json!({ "titulo": r.get::<_, String>(0)?, "red": r.get::<_, String>(1)?, "skill": r.get::<_, String>(2)?, "tipo": r.get::<_, String>(3)?, "calidad": r.get::<_, Option<f64>>(4)?, "estrellas": r.get::<_, Option<i64>>(5)?,
                "comentario": r.get::<_, String>(6)?, "vistas": r.get::<_, Option<i64>>(7)?, "peor": serde_json::from_str::<Vec<String>>(&r.get::<_, String>(8)?).unwrap_or_default().into_iter().next().unwrap_or_default() }))
        })?.flatten().collect();
        v
    };
    let taken: Vec<String> = query(db, "WHERE week = ?1 AND status = 'quitado' AND title <> ''", &[&week]).into_iter().map(|s| format!("{} ({})", s.title, s.note)).collect();
    let viral = crate::radar::scan(db, ws).await.unwrap_or_default();
    let _ = crate::trends::refresh(db, ws).await;
    let changes = crate::tuning::evaluate(db);
    let score = |f: &dyn Fn(&Value) -> bool| { let v: Vec<f64> = rows.iter().filter(|r| f(r)).filter_map(|r| r["calidad"].as_f64()).collect(); if v.is_empty() { None } else { Some((v.iter().sum::<f64>() / v.len() as f64 * 10.0).round() / 10.0) } };
    let listing: String = rows
        .iter()
        .map(|r| format!("- {} [{} · {}] calidad {:.0}{}{}{} | lo peor según los auditores: {}\n", r["titulo"].as_str().unwrap_or(""), r["red"].as_str().unwrap_or(""), r["skill"].as_str().unwrap_or(""), r["calidad"].as_f64().unwrap_or(0.0),
            r["estrellas"].as_i64().map(|s| format!(", {s} estrellas del dueño")).unwrap_or_default(), r["vistas"].as_i64().map(|v| format!(", {v} vistas")).unwrap_or_default(),
            r["comentario"].as_str().filter(|c| !c.is_empty()).map(|c| format!(", dijo: «{c}»")).unwrap_or_default(), r["peor"].as_str().unwrap_or("").chars().take(120).collect::<String>()))
        .collect();
    let r = ask(
        db,
        ws,
        "learning_supervisor",
        TaskKind::Strategy,
        "Eres el analista del canal. Con los datos de la semana decides qué se repite y qué cambia. Pesa más lo que dijo el dueño, después las vistas, después la calidad. Cada cambio es una instrucción concreta que un guionista o dibujante puede cumplir. No inventes datos. Responde SOLO JSON.".into(),
        format!(
            "SEMANA DEL {}\n{listing}\nVideos que el dueño quitó: {}\nFórmulas virales nuevas: {}\n\nresumen: 2 frases para el dueño. aciertos: de 2 a 4. errores: de 2 a 4. cambios: de 3 a 6 instrucciones para la semana siguiente.",
            spanish_day(week),
            if taken.is_empty() { "ninguno".into() } else { taken.join("; ") },
            if viral.is_empty() { "sin datos nuevos".into() } else { viral.join(" | ") }
        ),
        json!({ "type": "object", "required": ["resumen", "aciertos", "errores", "cambios"], "properties": { "resumen": { "type": "string", "maxLength": 400 },
            "aciertos": { "type": "array", "minItems": 1, "maxItems": 4, "items": { "type": "string", "maxLength": 170 } }, "errores": { "type": "array", "minItems": 1, "maxItems": 4, "items": { "type": "string", "maxLength": 170 } },
            "cambios": { "type": "array", "minItems": 2, "maxItems": 6, "items": { "type": "string", "maxLength": 170 } } } }),
    )
    .await;
    let mut rep = r.map(|x| x.0).unwrap_or_else(|| json!({ "resumen": "La semana quedó completa.", "aciertos": [], "errores": [], "cambios": [] }));
    rep["videos"] = json!(rows.len());
    rep["calidad"] = json!(score(&|_| true));
    rep["calidad_redes"] = json!(score(&|r| r["red"] == "redes"));
    rep["calidad_youtube"] = json!(score(&|r| r["red"] == "youtube"));
    rep["formulas"] = json!(viral);
    rep["ajustes"] = json!(changes);
    rep["fecha"] = json!(Utc::now().to_rfc3339());
    let conn = db.lock().unwrap();
    conn.execute("UPDATE plan_weeks SET status = 'analizada', report_json = ?2 WHERE id = ?1", params![week, rep.to_string()])?;
    Ok(format!("Semana analizada: {}", rep["resumen"].as_str().unwrap_or("")))
}

/// What the team would do now, in words, when it is not going to work.
pub fn waiting_reason(db: &DbPool) -> Option<String> {
    let c = get_config(db);
    if !c.enabled || !crate::autonomous_loop::is_autonomy_enabled(db) {
        return Some("El calendario automático está pausado".into());
    }
    if next(db).is_some() {
        return None;
    }
    let until = planned_until(db)?;
    let left = (until - now_local(db).date_naive()).num_days();
    if pending_review(db).is_none() && left > LEAD_DAYS {
        return Some(format!("Semana completa hasta el {}. La próxima se planea en {} días, con lo aprendido", spanish_day(&until.format("%Y-%m-%d").to_string()), left - LEAD_DAYS));
    }
    None
}

/// The next week starts being made when this many days are left, so what was already published
/// this week can teach something.
const LEAD_DAYS: i64 = 3;

fn pending_review(db: &DbPool) -> Option<String> {
    let conn = db.lock().unwrap();
    conn.query_row(
        "SELECT w.id FROM plan_weeks w WHERE w.status = 'en_curso' AND NOT EXISTS (SELECT 1 FROM plan_slots s WHERE s.week = w.id AND s.status IN ('idea','produciendo')) ORDER BY w.id LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

/// One step of the work of the week. None = there is nothing to do now.
pub async fn step(db: &DbPool, ws: &Path) -> Result<Option<String>> {
    for m in reconcile(db) {
        let _ = crate::orchestrator::publish_event(db, "calendar.changed", "coo", json!({ "title": m }));
    }
    let today = now_local(db).date_naive();
    let until = planned_until(db);
    // a finished week is studied before thinking the next one
    if let Some(w) = pending_review(db) {
        return review_week(db, ws, &w).await.map(Some);
    }
    if until.map(|u| (u - today).num_days() <= LEAD_DAYS).unwrap_or(true) && next(db).is_none() {
        let start = until.map(|u| u + Duration::days(1)).filter(|d| *d > today).unwrap_or_else(|| {
            // the first week starts today only if there is still a day ahead
            if now_local(db).format("%H").to_string().parse::<u32>().unwrap_or(12) < 9 { today } else { today + Duration::days(1) }
        });
        if crate::radar::last_scan(db).map(|t| (Utc::now() - t).num_hours() > 36).unwrap_or(true) {
            if let Err(e) = crate::radar::scan(db, ws).await {
                tracing::info!("radar: {e}");
            }
            crate::operation::checkpoint()?;
        }
        let _ = crate::trends::maybe_refresh(db, ws).await;
        crate::operation::checkpoint()?;
        let c = get_config(db);
        if c.novels && crate::novela::current(db).is_none() {
            let _ = crate::novela::create(db, ws, &c.novel_idea).await;
        }
        let w = open_week(db, start)?;
        for d in 0..7i64 {
            think_day(db, ws, &(start + Duration::days(d)).format("%Y-%m-%d").to_string()).await?;
            crate::operation::checkpoint()?;
        }
        return Ok(Some(format!("Semana del {} planeada", spanish_day(&w))));
    }
    let Some(s) = next(db) else { return Ok(None) };
    // with the owner's voice on and not ready, a script would be written to be thrown away
    if crate::media::get_config(db).tts_engine == "clone" && !crate::voiceclone::ready(ws) {
        anyhow::ensure!(!crate::voiceclone::needs_repair(ws), "Tu voz se está terminando de instalar: los videos siguen en cuanto esté lista");
        anyhow::bail!("Tu voz está activada pero falta la grabación o el motor de voz: revísalo en Calidad de video → Tu voz, o desactívala");
    }
    if s.kind == "video" && s.title.is_empty() {
        think_day(db, ws, &s.day).await?;
    }
    let s = slot(db, &s.id).ok_or_else(|| anyhow::anyhow!("el lugar ya no existe"))?;
    anyhow::ensure!(s.kind == "novela" || !s.title.is_empty(), "no se encontró una idea nueva para el {}", spanish_day(&s.day));
    make(db, ws, &s).await.map(Some)
}

// ---------------------------------------------------------------------------------------------
// What the owner sees
// ---------------------------------------------------------------------------------------------

/// The calendar as the app and the phone show it.
pub fn view(db: &DbPool, from: Option<&str>, days: i64) -> Value {
    let z = zone(db);
    let today = now_local(db).date_naive();
    let start = from.and_then(|f| NaiveDate::parse_from_str(f, "%Y-%m-%d").ok()).unwrap_or(today);
    let days = days.clamp(1, 42);
    let (a, b) = (start.format("%Y-%m-%d").to_string(), (start + Duration::days(days - 1)).format("%Y-%m-%d").to_string());
    let slots = query(db, "WHERE day BETWEEN ?1 AND ?2 AND status NOT IN ('quitado') ORDER BY day, time, track", &[&a, &b]);
    let gone = query(db, "WHERE day BETWEEN ?1 AND ?2 AND status = 'quitado' AND title <> '' ORDER BY updated_at DESC", &[&a, &b]);
    let names: std::collections::HashMap<String, String> = crate::skills::list(db).into_iter().map(|s| (s.id, s.name)).collect();
    let conn = db.lock().unwrap();
    let posts = |p: &str| -> Vec<Value> {
        conn.prepare("SELECT id, platform, status, scheduled_at_utc, COALESCE(external_url,''), COALESCE(last_error,'') FROM scheduled_posts WHERE project_id = ?1 AND status <> 'cancelled_by_owner' ORDER BY platform")
            .and_then(|mut s| s.query_map([p], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "platform": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)?, "at": r.get::<_, String>(3)?, "url": r.get::<_, String>(4)?, "note": r.get::<_, String>(5)? }))).map(|i| i.flatten().collect()))
            .unwrap_or_default()
    };
    let extra = |p: &str| -> (Option<f64>, Option<i64>, f64) {
        conn.query_row(
            "SELECT (SELECT total_score FROM quality_reviews q WHERE q.project_id = p.id ORDER BY created_at DESC LIMIT 1), (SELECT owner_stars FROM script_examples e WHERE e.project_id = p.id), COALESCE(json_extract(timeline_json, '$.audio_mix_report.duration_sec'), 0) FROM projects p WHERE id = ?1",
            [p],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((None, None, 0.0))
    };
    let out: Vec<Value> = (0..days)
        .map(|d| {
            let day = (start + Duration::days(d)).format("%Y-%m-%d").to_string();
            let items: Vec<Value> = slots
                .iter()
                .filter(|s| s.day == day)
                .map(|s| {
                    let p = if s.project_id.is_empty() { vec![] } else { posts(&s.project_id) };
                    let (qa, stars, secs) = if s.project_id.is_empty() { (None, None, 0.0) } else { extra(&s.project_id) };
                    let out = p.iter().filter(|x| matches!(x["status"].as_str(), Some("published" | "sent_to_inbox"))).count();
                    let status = if s.status == "listo" && !p.is_empty() && out == p.len() { "publicado" } else { s.status.as_str() };
                    json!({ "id": s.id, "track": s.track, "time": s.time, "kind": s.kind, "skill": names.get(&s.skill).cloned().unwrap_or_default(), "title": s.title, "idea": s.idea, "status": status, "project_id": s.project_id,
                        "chapter": s.chapter, "note": s.note, "posts": p, "qa": qa, "stars": stars, "secs": secs, "can_remove": out == 0 && matches!(s.status.as_str(), "idea" | "listo" | "fallido" | "produciendo") && when(z, &s.day, "23:59").map(|t| t > Utc::now()).unwrap_or(true) })
                })
                .collect();
            json!({ "day": day, "label": spanish_day(&day), "today": day == today.format("%Y-%m-%d").to_string(), "items": items })
        })
        .collect();
    let weeks: Vec<Value> = conn
        .prepare("SELECT w.id, w.status, w.report_json, (SELECT COUNT(*) FROM plan_slots s WHERE s.week = w.id AND s.status NOT IN ('quitado','vencido')), (SELECT COUNT(*) FROM plan_slots s WHERE s.week = w.id AND s.status = 'listo') FROM plan_weeks w ORDER BY w.id DESC LIMIT 8")
        .and_then(|mut s| s.query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?, "report": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or_default(), "total": r.get::<_, i64>(3)?, "ready": r.get::<_, i64>(4)? }))).map(|i| i.flatten().collect()))
        .unwrap_or_default();
    drop(conn);
    json!({ "from": a, "to": b, "today": today.format("%Y-%m-%d").to_string(), "days": out, "removed": gone.iter().take(20).map(|s| json!({ "day": s.day, "title": s.title, "track": s.track, "note": s.note })).collect::<Vec<_>>(), "weeks": weeks, "config": get_config(db), "waiting": waiting_reason(db) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (DbPool, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("orivon_cal_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::bootstrap_enterprise(&dir.join("t.db")).unwrap();
        crate::skills::ensure_builtin(&db, &dir).unwrap();
        (db, dir)
    }

    fn count(db: &DbPool, w: &str) -> usize {
        query(db, &format!("WHERE {w}"), &[]).len()
    }

    #[tokio::test]
    async fn a_week_has_three_a_day_and_what_is_taken_out_comes_back() {
        let (db, dir) = db();
        let start = now_local(&db).date_naive() + Duration::days(1);
        open_week(&db, start).unwrap();
        assert_eq!(count(&db, "track = 'redes'"), 21);
        assert_eq!(count(&db, "track = 'youtube'"), 21);
        // both skills work every day
        let day = start.format("%Y-%m-%d").to_string();
        let sk: std::collections::HashSet<String> = query(&db, "WHERE day = ?1", &[&day]).into_iter().map(|s| s.skill).collect();
        assert_eq!(sk.len(), 2);
        let first = next(&db).unwrap();
        update(&db, &first.id, "title = 'Tres cosas del café'", &[]).unwrap();
        let n = remove(&db, &dir, &first.id, "", "owner").await.unwrap();
        assert_eq!((n.day.as_str(), n.pos, n.track.as_str(), n.status.as_str(), n.title.as_str()), (first.day.as_str(), first.pos, first.track.as_str(), "idea", ""));
        assert_eq!(count(&db, "status = 'idea'"), 42);
        let v = view(&db, Some(&day), 7);
        assert_eq!(v["days"].as_array().unwrap().iter().map(|d| d["items"].as_array().unwrap().len()).sum::<usize>(), 42);
        assert_eq!(v["removed"][0]["title"], "Tres cosas del café");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn every_place_of_a_week_has_its_own_subject() {
        let (db, dir) = db();
        open_week(&db, now_local(&db).date_naive() + Duration::days(1)).unwrap();
        for comedy in [true, false] {
            let v: Vec<&str> = query(&db, "WHERE status = 'idea' ORDER BY day, track, pos", &[]).iter().take(24).map(|s| well(s, comedy)).collect();
            assert_eq!(v.iter().collect::<std::collections::HashSet<_>>().len(), 24);
        }
        assert_eq!(clean_idea("Fórmula: Choque cultural. Tema: Fútbol. Un hincha se pierde."), "Fútbol. Un hincha se pierde.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn novels_only_touch_youtube_and_can_be_switched_off() {
        let (db, dir) = db();
        open_week(&db, now_local(&db).date_naive() + Duration::days(1)).unwrap();
        let mut c = CalendarConfig { novels: true, novel_per_day: 2, ..Default::default() };
        set_config(&db, &c, "owner").unwrap();
        assert_eq!(count(&db, "kind = 'novela'"), 14);
        assert_eq!(count(&db, "kind = 'novela' AND track = 'redes'"), 0);
        c.novels = false;
        set_config(&db, &c, "owner").unwrap();
        assert_eq!(count(&db, "kind = 'novela'"), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_cancelled_novel_leaves_the_calendar() {
        let (db, dir) = db();
        let day = now_local(&db).date_naive() + Duration::days(1);
        set_config(&db, &CalendarConfig { novels: true, ..Default::default() }, "owner").unwrap();
        open_week(&db, day).unwrap();
        db.lock().unwrap().execute("INSERT INTO novels (id, title, genre, status, bible_json, created_at) VALUES ('n1','Una','drama','en_produccion','{}','2026-01-01')", []).unwrap();
        let s = query(&db, "WHERE kind = 'novela' ORDER BY day LIMIT 1", &[]).remove(0);
        update(&db, &s.id, "novel_id = 'n1', chapter = 1, status = 'listo', project_id = 'p1', title = 'Una | Capítulo 1'", &[]).unwrap();
        assert_eq!(drop_novel(&db, &dir, "n1").await.unwrap(), 1);
        assert_eq!(count(&db, "novel_id = 'n1' AND status <> 'quitado'"), 0);
        assert_eq!(count(&db, "kind = 'novela' AND status = 'idea'"), 7);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn posts_cancelled_elsewhere_are_noticed() {
        let (db, dir) = db();
        open_week(&db, now_local(&db).date_naive() + Duration::days(1)).unwrap();
        let s = next(&db).unwrap();
        update(&db, &s.id, "status = 'listo', project_id = 'p1', title = 'Hola'", &[]).unwrap();
        {
            let conn = db.lock().unwrap();
            conn.execute("INSERT INTO projects (id, title, niche, pillar, language, script_json, storyboard_json, timeline_json, status, created_at, updated_at) VALUES ('p1','Hola','','','es','{}','[]','{}','qa_approved','2026','2026')", []).unwrap();
            for (i, p) in ["tiktok", "instagram"].iter().enumerate() {
                conn.execute("INSERT INTO scheduled_posts (id, project_id, platform, scheduled_at_utc, scheduled_at_cr, day_role, status, idempotency_key, created_at) VALUES (?1,'p1',?2,'2030','2030','x','queued',?1,'2026')", params![format!("s{i}"), p]).unwrap();
            }
        }
        assert!(reconcile(&db).is_empty());
        db.lock().unwrap().execute("UPDATE scheduled_posts SET status = 'cancelled_by_owner'", []).unwrap();
        assert_eq!(reconcile(&db).len(), 1);
        assert_eq!(slot(&db, &s.id).unwrap().status, "quitado");
        assert_eq!(count(&db, "status = 'idea'"), 42);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hours_follow_the_settings() {
        let (db, dir) = db();
        open_week(&db, now_local(&db).date_naive() + Duration::days(1)).unwrap();
        let c = CalendarConfig { per_day: 2, social_hours: vec!["07:30".into(), "19:00".into(), "xx".into()], ..Default::default() };
        let c = set_config(&db, &c, "owner").unwrap();
        assert_eq!(c.social_hours, vec!["07:30", "19:00"]);
        assert_eq!(count(&db, "status = 'idea' AND track = 'redes'"), 14);
        assert_eq!(count(&db, "status = 'idea' AND track = 'redes' AND time = '07:30'"), 7);
        let _ = std::fs::remove_dir_all(dir);
    }
}
