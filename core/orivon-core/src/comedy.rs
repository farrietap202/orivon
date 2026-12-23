//! Comedy of the channel (skill "biblia-sketches" 2.0).
//!
//! * Vertical: a sketch of a little over a minute, new people and a new place every time.
//! * Wide (YouTube): an episode of several scenes with the same family, "La familia Tuanis".
//!
//! A small model gives every joke of its own a 95, so marks are useless. Here the versions are
//! compared two by two, in both orders, and the winner still has to beat a script of the house;
//! if it does not, the house script is performed.

use crate::brain::{BrainRequest, TaskKind};
use crate::db::DbPool;
use crate::play::{Line, Play, Scene, Set};
use crate::production::{ProductionProject, ScriptDraft};
use crate::toon::{self, Actor};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub nombre: String,
    pub tipo: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    pub quien: usize,
    pub texto: String,
    pub cara: String,
    pub gesto: String,
    pub golpe: bool,
    pub reaccion: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    pub titulo: String,
    pub miniatura: String,
    /// The place, in English, for the picture generator.
    pub lugar: String,
    pub lugar_nombre: String,
    pub personajes: Vec<Person>,
    pub lineas: Vec<Said>,
    pub victima: i64,
    pub rie: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Seed {
    situacion: String,
    personajes: String,
    regla: String,
    remate: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Bank {
    guiones: Vec<Script>,
    semillas: Vec<Seed>,
}

fn bank() -> &'static Bank {
    static B: std::sync::OnceLock<Bank> = std::sync::OnceLock::new();
    B.get_or_init(|| serde_json::from_str(include_str!("../skills/biblia-sketches/assets/banco.json")).unwrap_or_default())
}

/// Asks the brain for JSON that follows a schema.
pub(crate) async fn ask(db: &DbPool, ws: &Path, agent: &str, task: TaskKind, system: String, prompt: String, schema: Value) -> Option<(Value, String)> {
    let r = crate::brain::think(db, ws, BrainRequest { agent_id: agent.into(), task, system, prompt, want_json: true, schema: Some(schema) }).await;
    if !r.ok {
        return None;
    }
    crate::brain::extract_json(&r.content).map(|j| (j, format!("{}:{}", r.provider, r.model)))
}

fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
}

pub(crate) fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c { 'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' | 'ü' => 'u', c if c.is_alphanumeric() => c, _ => ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Words that never reach the public.
const NOT_FIT: [&str; 14] = ["puta", "mierda", "pendej", "maricon", "retrasad", "violar", "violacion", "suicid", "cancer", "nazi", "cocaina", "marihuana", "sexo", "cabron"];

pub(crate) fn unfit(text: &str) -> bool {
    let t = plain(text);
    NOT_FIT.iter().any(|w| t.contains(w))
}

/// Cleans what the model wrote: no directions, no foreign letters, no glued capitals.
pub(crate) fn tidy_line(s: &str) -> String {
    let t = crate::skill_check::strip_directions(&crate::auditors::latin(s));
    let t = crate::skill_check::stray_capitals(t.trim().trim_matches(['"', '«', '»', '“', '”']));
    crate::skill_check::fix_articles(&t)
}

/// "Libre o lejos de mí?" → "¿Libre o lejos de mí?": Spanish opens what it closes, and the voice
/// reads it better.
pub(crate) fn open_marks(t: &str) -> String {
    let mut out = String::new();
    let mut part = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        part.push(c);
        let ends = matches!(c, '.' | '?' | '!' | '…') && it.peek().map(|n| n.is_whitespace()).unwrap_or(true);
        if ends || it.peek().is_none() {
            let body = part.trim_start();
            let lead = part.len() - body.len();
            let need = match c {
                '?' if !part.contains('¿') => "¿",
                '!' if !part.contains('¡') => "¡",
                _ => "",
            };
            out.push_str(&part[..lead]);
            out.push_str(need);
            out.push_str(body);
            part.clear();
        }
    }
    out
}

/// Takes out a speaker's name that slipped into his line ("Beto: hola").
fn without_name(t: String, names: &[String]) -> String {
    match t.split_once(':') {
        Some((a, b)) if names.iter().any(|n| plain(n) == plain(a)) && words(b) > 0 => b.trim().to_string(),
        _ => t,
    }
}

/// What is wrong with a sketch (empty = it can be filmed).
pub fn problems(s: &Script) -> Vec<String> {
    let mut p = Vec::new();
    let total: usize = s.lineas.iter().map(|l| words(&l.texto)).sum();
    let hits = s.lineas.iter().filter(|l| l.golpe).count();
    if !(2..=4).contains(&s.personajes.len()) {
        p.push("deben hablar de 2 a 4 personajes".into());
    }
    if s.lineas.len() < 14 {
        p.push(format!("solo {} turnos: escribe de 20 a 26", s.lineas.len()));
    }
    if total < 105 {
        p.push(format!("solo {total} palabras: escribe de 130 a 165"));
    }
    if total > 190 {
        p.push(format!("{total} palabras: máximo 170"));
    }
    if let Some(l) = s.lineas.iter().find(|l| words(&l.texto) > 21) {
        p.push(format!("frase demasiado larga: «{}»", l.texto));
    }
    if hits < 4 {
        p.push("faltan golpes de humor: uno cada dos o tres turnos".into());
    }
    if s.lineas.last().map(|l| words(&l.texto) > 15).unwrap_or(true) {
        p.push("el remate final debe tener 12 palabras o menos".into());
    }
    let speakers: std::collections::HashSet<usize> = s.lineas.iter().map(|l| l.quien).collect();
    if speakers.len() < 2 {
        p.push("no es un diálogo".into());
    }
    let mut seen = std::collections::HashSet::new();
    if s.lineas.iter().any(|l| words(&l.texto) > 2 && !seen.insert(plain(&l.texto))) {
        p.push("hay frases repetidas".into());
    }
    let all = s.lineas.iter().map(|l| l.texto.as_str()).collect::<Vec<_>>().join(" ");
    if unfit(&all) {
        p.push("lenguaje no apto para todo público".into());
    }
    p
}

fn as_text(s: &Script) -> String {
    s.lineas
        .iter()
        .map(|l| format!("{}: {}", s.personajes.get(l.quien).map(|p| p.nombre.as_str()).unwrap_or("?"), l.texto))
        .collect::<Vec<_>>()
        .join("\n")
}

fn lines_schema(names: &[String], min: usize, max: usize) -> Value {
    json!({ "type": "array", "minItems": min, "maxItems": max, "items": { "type": "object", "required": ["quien", "texto", "cara", "gesto", "golpe"], "properties": {
        "quien": { "type": "string", "enum": names }, "texto": { "type": "string", "minLength": 2, "maxLength": 130 },
        "cara": { "type": "string", "enum": toon::MOODS }, "gesto": { "type": "string", "enum": toon::POSES }, "golpe": { "type": "boolean" } } } })
}

/// Reads "quien" by name and cleans every line.
pub(crate) fn read_lines(v: &Value, names: &[String]) -> Vec<Said> {
    let find = |n: &str| names.iter().position(|x| x == n).or_else(|| names.iter().position(|x| plain(x) == plain(n)));
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| {
                    let texto = open_marks(&without_name(tidy_line(l["texto"].as_str()?), names));
                    let s = |k: &str| l[k].as_str().unwrap_or("").to_string();
                    (words(&texto) > 0).then_some(())?;
                    Some(Said { quien: find(l["quien"].as_str()?)?, texto, cara: s("cara"), gesto: s("gesto"), golpe: l["golpe"].as_bool().unwrap_or(false), reaccion: s("reaccion") })
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// What was already told
// ---------------------------------------------------------------------------------------------

struct Told {
    /// Dialogue of the latest sketches.
    texts: Vec<String>,
    houses: Vec<String>,
    seeds: Vec<String>,
    couples: Vec<String>,
}

fn told(db: &DbPool) -> Told {
    let conn = db.lock().unwrap();
    let rows: Vec<Value> = conn
        .prepare("SELECT json_extract(script_json, '$.skill') FROM projects WHERE json_extract(script_json, '$.skill.id') = ?1 ORDER BY created_at DESC LIMIT 120")
        .and_then(|mut s| s.query_map([crate::skills::SKETCH_ID], |r| r.get::<_, String>(0)).map(|i| i.flatten().filter_map(|t| serde_json::from_str(&t).ok()).collect()))
        .unwrap_or_default();
    let pick = |k: &str, n: usize| rows.iter().take(n).filter_map(|r| r[k].as_str().map(String::from)).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    Told { texts: pick("text", 16), houses: pick("house", 120), seeds: pick("seed", 60), couples: pick("couple", 4) }
}

fn first_line(t: &str) -> String {
    plain(t.lines().next().unwrap_or("").split_once(": ").map(|x| x.1).unwrap_or(t))
}

fn repeats(s: &Script, told: &[String]) -> bool {
    let all = as_text(s);
    let (a, z) = (first_line(&all), plain(all.lines().last().unwrap_or("")));
    let head = |x: &str| x.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
    told.iter().any(|t| head(&first_line(t)) == head(&a) || (plain(t.lines().last().unwrap_or("")) == z && !z.is_empty()) || crate::knowledge::same_rule(&all, t))
}

// ---------------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------------

fn craft(db: &DbPool) -> String {
    let b = bank();
    let k = uuid::Uuid::new_v4().as_u128() as usize;
    let example = b.guiones.get(k % b.guiones.len().max(1)).map(|g| format!("«{}»\n{}", g.titulo, g.lineas.iter().map(|l| format!("{}{}: {}", if l.golpe { "* " } else { "" }, g.personajes[l.quien].nombre, l.texto)).collect::<Vec<_>>().join("\n"))).unwrap_or_default();
    format!(
        "Eres el guionista de comedia más compartido de Latinoamérica. Vives en Costa Rica: humor de cariño, exageración tranquila e ironía, que se entiende igual en México, Argentina o España. \
         Escribes como habla la gente, con frases cortas.\n\
         CÓMO SE HACE REÍR:\n\
         1. Verdad: algo que a todos les ha pasado. El público piensa «¡esa es mi mamá!».\n\
         2. Un golpe cada dos o tres líneas: alguien pregunta algo NORMAL y el otro responde algo INESPERADO pero con lógica propia.\n\
         3. Escalada: cada golpe es más absurdo que el anterior. A la mitad, algo se complica.\n\
         4. Detalle concreto y visual (una bicicleta con sábanas colgadas, un pollo viendo tele), nunca frases generales.\n\
         5. El último golpe usa algo que se dijo antes y le da la vuelta a todo.\n\
         LO QUE ARRUINA UN SKETCH: respuestas sin lógica, moralejas, explicar el chiste, que un personaje diga que algo es gracioso, hablar como un libro, juegos con una sola palabra, insultos.\n\
         ASÍ DE BUENO TIENE QUE SER (los golpes llevan *; no copies nada de él):\n{example}\n{}{}",
        crate::radar::patterns_for(db, "humor"),
        crate::knowledge::owner_rules(db),
    )
}

/// One version of a sketch from a premise. `fix` carries what was wrong with the last one.
async fn draft(db: &DbPool, ws: &Path, premise: &str, topic: &str, told: &Told, notes: &str, fix: &str) -> Option<(Script, String)> {
    let schema = json!({ "type": "object", "required": ["personajes", "lugar", "lugar_nombre", "lineas", "titulo", "miniatura", "victima", "rie"], "properties": {
        "personajes": { "type": "array", "minItems": 2, "maxItems": 4, "items": { "type": "object", "required": ["nombre", "tipo"], "properties": { "nombre": { "type": "string", "maxLength": 18 }, "tipo": { "type": "string", "enum": toon::KINDS } } } },
        "lugar": { "type": "string", "minLength": 24, "maxLength": 140 }, "lugar_nombre": { "type": "string", "maxLength": 34 },
        "lineas": { "type": "array", "minItems": 18, "maxItems": 28, "items": { "type": "object", "required": ["quien", "texto", "cara", "gesto", "golpe"], "properties": {
            "quien": { "type": "string", "maxLength": 18 }, "texto": { "type": "string", "minLength": 2, "maxLength": 120 }, "cara": { "type": "string", "enum": toon::MOODS }, "gesto": { "type": "string", "enum": toon::POSES }, "golpe": { "type": "boolean" } } } },
        "titulo": { "type": "string", "maxLength": 60 }, "miniatura": { "type": "string", "maxLength": 34 }, "victima": { "type": "string", "maxLength": 18 }, "rie": { "type": "string", "maxLength": 18 } } });
    let avoid = if told.couples.is_empty() { String::new() } else { format!("Parejas que ya salieron, usa otras: {}.\n", told.couples.join("; ")) };
    let (j, by) = ask(
        db,
        ws,
        "comedy_writer",
        TaskKind::Script,
        craft(db),
        format!(
            "PREMISA: {premise}\nTema del día (úsalo solo si encaja de forma natural): {topic}\n{avoid}{notes}{fix}\
             Escribe el sketch completo: de 20 a 26 turnos y de 130 a 165 palabras en total. Marca \"golpe\": true en cada línea que hace reír (de 7 a 11) y siempre en la última.\n\
             - personajes: nombres de pila latinos o su papel (Mamá, Doctora). \"quien\" es exactamente uno de esos nombres.\n\
             - lugar: EN INGLÉS, un sitio cotidiano con tres muebles u objetos concretos. lugar_nombre: en español, 2 a 5 palabras.\n\
             - cara y gesto: la actuación de quien habla. «telefono» solo si habla por teléfono.\n\
             - titulo: de 3 a 7 palabras, da curiosidad sin contar el final. miniatura: de 1 a 4 palabras que dan risa solas.\n\
             - victima: quién queda con la cara incómoda al final. rie: quién suelta la risa, o vacío."
        ),
        schema,
    )
    .await?;
    let personajes: Vec<Person> = serde_json::from_value(j["personajes"].clone()).ok()?;
    let names: Vec<String> = personajes.iter().map(|p| p.nombre.clone()).collect();
    let idx = |k: &str| j[k].as_str().and_then(|n| names.iter().position(|x| plain(x) == plain(n))).map(|i| i as i64).unwrap_or(-1);
    let mut s = Script {
        titulo: crate::skill_check::whole_label(&tidy_line(j["titulo"].as_str().unwrap_or("")), 60),
        miniatura: crate::skill_check::whole_label(&tidy_line(j["miniatura"].as_str().unwrap_or("")), 34),
        lugar: crate::visuals::clean_ai_prompt(j["lugar"].as_str().unwrap_or("")),
        lugar_nombre: tidy_line(j["lugar_nombre"].as_str().unwrap_or("")),
        lineas: read_lines(&j["lineas"], &names),
        victima: idx("victima"),
        rie: idx("rie"),
        personajes,
    };
    if let Some(l) = s.lineas.last_mut() {
        l.golpe = true;
    }
    Some((s, by))
}

/// Which of the two makes people laugh more. Asked in both orders, so the place does not decide.
/// Above zero = the first one.
async fn compare(db: &DbPool, ws: &Path, a: &str, b: &str) -> i32 {
    let mut n = 0;
    for swap in [false, true] {
        let (x, y) = if swap { (b, a) } else { (a, b) };
        let r = ask(
            db,
            ws,
            "av_evaluator",
            TaskKind::Critic,
            "Eres el público: gente cansada que desliza el dedo en el celular y solo se queda si se ríe. Lees dos sketches. En «a» y en «b» escribe cuál es su mejor golpe y qué línea no tiene lógica o aburre. \
             Después decide cuál compartirías con un amigo. Pesa más: que se entienda a la primera, que cada respuesta tenga lógica, la sorpresa y el final. Responde SOLO JSON."
                .into(),
            format!("SKETCH A\n{x}\n\nSKETCH B\n{y}"),
            json!({ "type": "object", "required": ["a", "b", "gana"], "properties": { "a": { "type": "string", "maxLength": 220 }, "b": { "type": "string", "maxLength": 220 }, "gana": { "type": "string", "enum": ["A", "B"] } } }),
        )
        .await;
        if let Some((j, _)) = r {
            n += if (j["gana"] == "A") != swap { 1 } else { -1 };
        }
    }
    n
}

/// The script that will be performed, who wrote it and where it came from.
pub struct Chosen {
    pub script: Script,
    pub writer: String,
    pub seed: String,
    pub house: bool,
    pub tried: usize,
    pub wins: i32,
}

async fn write(db: &DbPool, ws: &Path, topic: &str, notes: Option<&str>) -> Result<Chosen> {
    let t = told(db);
    let b = bank();
    let k = uuid::Uuid::new_v4().as_u128() as usize;
    let fresh: Vec<&Seed> = b.semillas.iter().filter(|s| !t.seeds.contains(&s.situacion)).collect();
    let fresh = if fresh.is_empty() { b.semillas.iter().collect() } else { fresh };
    let notes = notes.filter(|n| !n.trim().is_empty()).map(|n| format!("Notas del equipo: {}\n", n.chars().take(500).collect::<String>())).unwrap_or_default();
    let mut pool: Vec<(Script, String, String)> = Vec::new();
    let mut tried = 0;
    for round in 0..3usize {
        if crate::operation::cancel_requested() {
            break;
        }
        crate::operation::stage("Guion", &format!("Guionista de comedia: versión {} ({} buenas)", round + 1, pool.len()));
        let s = fresh[(k + round * 7) % fresh.len()];
        let premise = format!("{} (personajes: {}). Regla cómica: {}. Hacia dónde va el final: {}. Cámbiala lo que necesites para que sea tuya.", s.situacion, s.personajes, s.regla, s.remate);
        let mut fix = String::new();
        for _ in 0..2 {
            tried += 1;
            let Some((d, by)) = draft(db, ws, &premise, topic, &t, &notes, &fix).await else { continue };
            let bad = problems(&d);
            if bad.is_empty() && !repeats(&d, &t.texts) {
                pool.push((d, by, s.situacion.clone()));
                break;
            }
            fix = format!("CORRIGE ESTO de tu versión anterior: {}.\n", if bad.is_empty() { "se parece a un sketch ya publicado: cambia de situación".into() } else { bad.join("; ") });
        }
    }
    crate::operation::checkpoint()?;
    // the best of the house that has not been performed yet
    let unused: Vec<&Script> = b.guiones.iter().filter(|g| !t.houses.contains(&g.titulo)).collect();
    let house = unused.get(k % unused.len().max(1)).copied();
    if pool.is_empty() {
        // never one that was already performed: a repeated video is worse than one more attempt
        let g = house.ok_or_else(|| anyhow::anyhow!("el guionista no entregó ningún sketch utilizable: se intentará de nuevo"))?;
        return Ok(Chosen { script: g.clone(), writer: "banco de la casa".into(), seed: String::new(), house: true, tried, wins: 0 });
    }
    crate::operation::stage("Guion", &format!("El público compara {} versiones", pool.len() + house.is_some() as usize));
    let mut best = 0;
    let mut wins = 0;
    for i in 1..pool.len() {
        let c = compare(db, ws, &as_text(&pool[i].0), &as_text(&pool[best].0)).await;
        wins += c.abs();
        if c > 0 {
            best = i;
        }
    }
    if let Some(g) = house {
        let c = compare(db, ws, &as_text(&pool[best].0), &as_text(g)).await;
        if c < 0 {
            return Ok(Chosen { script: g.clone(), writer: "banco de la casa".into(), seed: String::new(), house: true, tried, wins: -c });
        }
        wins += c;
    }
    let (script, writer, seed) = pool.swap_remove(best);
    Ok(Chosen { script, writer, seed, house: false, tried, wins })
}

// ---------------------------------------------------------------------------------------------
// From the page to the stage
// ---------------------------------------------------------------------------------------------

fn rng(mut state: u64) -> impl FnMut() -> u64 {
    state |= 1;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state >> 3
    }
}

/// People drawn for this episode, told apart at a glance.
pub(crate) fn new_cast(people: &[Person], seed: u64, natural: bool) -> Vec<Actor> {
    let mut r = rng(seed);
    let mut out: Vec<Actor> = Vec::new();
    for p in people {
        let kind = toon::KINDS.iter().find(|k| **k == p.tipo).copied().unwrap_or("hombre");
        let kind = true_kind(&p.nombre, kind);
        let mut a = crate::sketch::random_actor(kind, &mut r);
        for _ in 0..30 {
            let clash = out.iter().any(|b| b.top == a.top || (b.hair_color == a.hair_color && b.hair == a.hair)) || (natural && kind != "robot" && toon::SKINS[5..].contains(&a.skin));
            if !clash {
                break;
            }
            a = crate::sketch::random_actor(kind, &mut r);
        }
        a.name = p.nombre.clone();
        if natural {
            // a story that wants to be believed: no blue hair, and not everybody with glasses
            if a.hair_color[2] > a.hair_color[0].saturating_add(40) {
                a.hair_color = toon::HAIR_COLORS[out.len() % 2];
            }
            if a.extra == "lentes" && out.iter().filter(|b| b.extra == "lentes").count() >= 1 {
                a.extra = if matches!(kind, "mujer" | "abuela") { "aretes".into() } else if kind == "abuelo" { "bigote".into() } else { String::new() };
            }
        }
        out.push(a);
    }
    // a family shares its skin: the first one decides for the parents and children
    let kin: Vec<usize> = (0..people.len()).filter(|i| is_kin(&people[*i])).collect();
    if kin.len() >= 2 {
        let skin = out[kin[0]].skin;
        for i in &kin {
            out[*i].skin = skin;
        }
    }
    out
}

/// A writer sometimes calls Elena a man: a name everybody knows decides over it.
pub(crate) fn true_kind(name: &str, kind: &'static str) -> &'static str {
    const PAIRS: [(&str, &str); 3] = [("hombre", "mujer"), ("nino", "nina"), ("abuelo", "abuela")];
    let Some(pair) = PAIRS.iter().find(|(m, f)| *m == kind || *f == kind) else { return kind };
    const WOMEN: [&str; 34] = [
        "dona", "senora", "mama", "carmen", "isabel", "raquel", "beatriz", "luz", "ines", "pilar", "soledad", "lourdes", "mercedes", "ruth", "esther", "abril", "flor", "belen", "sol", "rocio", "consuelo", "amparo", "socorro",
        "charo", "miriam", "noemi", "leonor", "marisol", "maricruz", "sofi", "caro", "lupe", "maribel", "monserrat",
    ];
    const MEN: [&str; 36] = [
        "don", "senor", "papa", "tomas", "lucas", "javier", "miguel", "andres", "jose", "juan", "david", "daniel", "gabriel", "rafael", "samuel", "manuel", "felipe", "jorge", "enrique", "vicente", "ruben", "martin", "sebastian", "julian",
        "joaquin", "ivan", "adrian", "simon", "hector", "victor", "oscar", "cesar", "luis", "carlos", "nicolas", "matias",
    ];
    // jobs and words that say nothing about who does them
    const EITHER: [&str; 12] = ["guardia", "policia", "colega", "atleta", "poeta", "guia", "luca", "andrea", "garcia", "josua", "borja", "cura"];
    let p = plain(name);
    let Some(w) = p.split_whitespace().next() else { return kind };
    if EITHER.contains(&w) || w.ends_with("ista") {
        kind
    } else if WOMEN.contains(&w) || (w.ends_with('a') && !MEN.contains(&w)) {
        pair.1
    } else if MEN.contains(&w) || w.ends_with('o') {
        pair.0
    } else {
        kind
    }
}

/// "Mamá", "Hijo menor", "Tía Flor"…
fn is_kin(p: &Person) -> bool {
    const KIN: [&str; 18] = ["mama", "mami", "madre", "papa", "papi", "padre", "hijo", "hija", "hermano", "hermana", "abuelo", "abuela", "tio", "tia", "nieto", "nieta", "primo", "prima"];
    plain(&p.nombre).split(|c: char| !c.is_alphanumeric()).any(|w| KIN.contains(&w))
}

fn act(l: &Said, n: usize) -> Line {
    let ok = |v: &str, list: &[&str], d: &str| if list.contains(&v) { v.to_string() } else { d.to_string() };
    Line {
        who: l.quien,
        text: l.texto.clone(),
        // whoever tells the joke does not laugh at it
        mood: if l.cara == "risa" { "feliz".into() } else { ok(&l.cara, &toon::MOODS, "normal") },
        pose: ok(&l.gesto, &toon::POSES, "cadera"),
        react: if !l.reaccion.is_empty() { ok(&l.reaccion, &toon::MOODS, "normal") } else if l.golpe { ["sospecha", "sorpresa", "incomodo"][n % 3].into() } else { "normal".into() },
        object: String::new(),
        hit: l.golpe,
    }
}

/// Reactions after every blow would stop the rhythm: only some keep theirs.
fn pace_hits(lines: &mut [Line]) {
    let n = lines.len();
    let mut since = 9;
    for (i, l) in lines.iter_mut().enumerate() {
        if l.hit && i + 1 < n && since < 4 {
            l.hit = false;
        }
        since = if l.hit { 0 } else { since + 1 };
    }
}

fn to_play(s: &Script, seed: u64) -> Play {
    let cast = new_cast(&s.personajes, seed, false);
    let mut lines: Vec<Line> = s.lineas.iter().enumerate().map(|(i, l)| act(l, i)).collect();
    pace_hits(&mut lines);
    let on = |v: i64| (v >= 0 && (v as usize) < cast.len()).then_some(v as usize);
    let last = s.lineas.last().map(|l| l.quien).unwrap_or(0);
    let victim = on(s.victima).filter(|v| *v != last).or_else(|| (0..cast.len()).find(|c| *c != last));
    let laughs = on(s.rie).filter(|l| Some(*l) != victim);
    // the ones who arrive later are not on stage from the start
    let entry = |c: usize| s.lineas.iter().position(|l| l.quien == c).unwrap_or(0);
    let late = (2..cast.len()).map(entry).filter(|e| *e > 3).min();
    let who = |until: usize| (0..cast.len()).filter(|c| *c < 2 || entry(*c) < until).collect::<Vec<_>>();
    let mut scenes = Vec::new();
    match late {
        Some(cut) if cut < lines.len() => {
            let rest = lines.split_off(cut);
            scenes.push(Scene { set: 0, cast: who(cut), caption: s.lugar_nombre.clone(), music: "comedia".into(), lines });
            scenes.push(Scene { set: 0, cast: (0..cast.len()).collect(), music: "comedia".into(), lines: rest, ..Default::default() });
        }
        _ => scenes.push(Scene { set: 0, cast: (0..cast.len()).collect(), caption: s.lugar_nombre.clone(), music: "comedia".into(), lines }),
    }
    Play {
        kind: "sketch".into(),
        title: s.titulo.clone(),
        cast,
        sets: vec![Set { name: if s.lugar_nombre.is_empty() { "Lugar".into() } else { s.lugar_nombre.clone() }, prompt: s.lugar.clone(), image: String::new() }],
        scenes,
        victim,
        laughs,
        thumb: s.miniatura.clone(),
        seed,
        ..Default::default()
    }
}

fn skill_json(skill: &crate::skills::ActiveSkill, format: &str) -> Value {
    json!({ "id": skill.id, "name": skill.name, "version": skill.version_label, "rev": skill.rev, "candidate": skill.candidate, "format": format })
}

/// Full production: a vertical sketch, or an episode of the family when the canvas is wide.
pub async fn produce(db: &DbPool, ws: &Path, skill: &crate::skills::ActiveSkill, title: &str, pillar: &str, notes: Option<&str>) -> Result<ProductionProject> {
    if crate::visuals::get_config(db).local_ai_enabled {
        crate::visuals::ensure_image_engine(ws).await;
    }
    if crate::canvas::is_wide() {
        return episode(db, ws, skill, title, pillar, notes).await;
    }
    let c = write(db, ws, title, notes).await?;
    crate::operation::checkpoint()?;
    let seed = uuid::Uuid::new_v4().as_u128() as u64 >> 1;
    let mut p = to_play(&c.script, seed);
    if p.title.split_whitespace().count() < 2 {
        p.title = title.to_string();
    }
    crate::operation::set_title(&p.title);
    let (mut critic, critic_provider) = crate::critic::review(db, ws, crate::critic::Kind::Comedy, &p.title, &p.text()).await;
    if let Some(v) = critic.as_mut() {
        v["wins"] = json!(c.wins);
    }
    let draft = ScriptDraft {
        scenes: vec![],
        critic,
        writer: c.writer.clone(),
        critic_provider,
        rewrites: 0,
        skill: Some(skill_json(skill, "Sketch largo")),
    };
    let extra = json!({ "house": if c.house { c.script.titulo.clone() } else { String::new() }, "seed": c.seed, "jokes_considered": c.tried, "couple": c.script.personajes.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>().join(" y ") });
    Ok(crate::play::finish(db, ws, &p, pillar, title, draft, extra).await?.0)
}

// ---------------------------------------------------------------------------------------------
// YouTube: La familia Tuanis
// ---------------------------------------------------------------------------------------------

/// The family of the channel: always the same people, so the public knows them.
pub fn family() -> Vec<Actor> {
    let a = |name: &str, kind: &str, skin: usize, hair: &str, hc: usize, top: usize, pants: usize, outfit: &str, extra: &str, head: f32| Actor {
        name: name.into(), kind: kind.into(), skin: toon::SKINS[skin], hair: hair.into(), hair_color: toon::HAIR_COLORS[hc], top: toon::TOPS[top], pants: toon::PANTS[pants], outfit: outfit.into(), extra: extra.into(), head,
    };
    let mut flor = a("Doña Flor", "abuela", 1, "mono", 5, 4, 1, "vestido", "lentes", 1.0);
    flor.hair_color = [206, 206, 214];
    let mut tuani = a("Tuani", "robot", 0, "calvo", 0, 6, 3, "camiseta", "", 1.0);
    tuani.hair_color = [130, 176, 160];
    vec![
        a("Beto", "hombre", 2, "corto", 0, 2, 0, "camisa", "bigote", 1.04),
        a("Karla", "mujer", 1, "largo", 1, 0, 0, "camiseta", "aretes", 0.98),
        a("Sofi", "nina", 1, "coleta", 1, 5, 0, "vestido", "", 1.0),
        a("Leo", "nino", 2, "rulos", 0, 3, 2, "sudadera", "", 1.02),
        flor,
        a("Chepe", "hombre", 3, "corto", 0, 1, 2, "sudadera", "gorra", 1.10),
        tuani,
    ]
}

const FAMILY: &str = "LA FAMILIA TUANIS (siempre los mismos):\n\
- Beto: papá, optimista, siempre tiene un plan que «esta vez sí» va a funcionar; tacaño con cariño.\n\
- Karla: mamá, la más lista de la casa; una ceja levantada vale más que un regaño.\n\
- Sofi: 8 años, dice la verdad en el peor momento y negocia como abogada.\n\
- Leo: 11 años, vago con ideas brillantes para no trabajar.\n\
- Doña Flor: la abuela; confunde la tecnología, pero siempre termina ganando.\n\
- Chepe: el vecino que llega a la hora de la comida y opina de todo.\n\
- Tuani: el robot de la casa que compró Beto en oferta; literal, sarcástico y fiel a Doña Flor.";

/// Places of the series: drawn once and used in every episode.
const PLACES: [(&str, &str); 9] = [
    ("Sala", "a cosy living room with a big orange sofa, a television, family photos and a window with curtains"),
    ("Cocina", "a family kitchen with a mint green fridge, wooden cupboards, a round table and a window"),
    ("Patio", "a small backyard garden with a clothesline, potted plants, a wooden fence and mountains far away"),
    ("Cuarto de los niños", "a children's bedroom with bunk beds, toys on the floor, posters and a desk"),
    ("Cuarto de los papás", "a bedroom with a double bed, a wardrobe, two lamps and a window at night"),
    ("Calle de la casa", "a quiet neighbourhood street with colourful houses, trees and mountains behind"),
    ("Supermercado", "a supermarket aisle with full shelves, a shopping cart and hanging lamps"),
    ("Escuela", "a school classroom with a blackboard, small desks and children's drawings"),
    ("Oficina", "an office with desks, computers, a water cooler and a big window"),
];

pub(crate) fn minutes_to_scenes(minutes: f64) -> usize {
    // with the owner's voice a scene of about 150 words lasts a minute; half a one more, to be sure
    // the eight that allow ads in the middle are passed
    (minutes + 0.5).round().clamp(4.0, 11.0) as usize
}

async fn episode(db: &DbPool, ws: &Path, skill: &crate::skills::ActiveSkill, title: &str, pillar: &str, notes: Option<&str>) -> Result<ProductionProject> {
    let cast = family();
    let names: Vec<String> = cast.iter().map(|a| a.name.clone()).collect();
    let n = minutes_to_scenes(crate::calendar::get_config(db).youtube_minutes);
    let places: Vec<&str> = PLACES.iter().map(|p| p.0).collect();
    let k = uuid::Uuid::new_v4().as_u128() as usize;
    let b = bank();
    let ideas: Vec<String> = (0..6).filter_map(|i| b.semillas.get((k + i * 11) % b.semillas.len().max(1))).map(|s| format!("- {} → {}", s.situacion, s.remate)).collect();
    let past: Vec<String> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT title FROM projects WHERE json_extract(script_json, '$.skill.format') = 'Episodio de la familia Tuanis' ORDER BY created_at DESC LIMIT 25")
            .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|i| i.flatten().collect()))
            .unwrap_or_default()
    };
    crate::operation::stage("Guion", "El equipo planea el episodio de la familia");
    let schema = json!({ "type": "object", "required": ["premisa", "escenas", "titulo", "miniatura"], "properties": {
        "premisa": { "type": "string", "maxLength": 300 },
        "escenas": { "type": "array", "minItems": n, "maxItems": n, "items": { "type": "object", "required": ["lugar", "personajes", "que_pasa", "golpe_final"], "properties": {
            "lugar": { "type": "string", "enum": places }, "personajes": { "type": "array", "minItems": 2, "maxItems": 4, "items": { "type": "string", "enum": names } },
            "momento": { "type": "string", "maxLength": 32 }, "que_pasa": { "type": "string", "maxLength": 260 }, "golpe_final": { "type": "string", "maxLength": 160 } } } },
        "titulo": { "type": "string", "maxLength": 64 }, "miniatura": { "type": "string", "maxLength": 34 } } });
    let mut plan: Option<(Value, String)> = None;
    for _ in 0..3 {
        let got = ask(
            db,
            ws,
            "comedy_writer",
            TaskKind::Script,
            format!("{}\n\n{FAMILY}", craft(db)),
            format!(
                "Planea un episodio de {n} escenas para YouTube. Tema del día: «{title}».\n{}Ideas que puedes mezclar:\n{}\n{}\
                 Estructura: 1) problema claro y divertido desde la primera línea; 2) alguien propone una solución absurda; 3 en adelante) cada intento lo empeora y mete a alguien más; penúltima) todo explota; última) se resuelve de la forma menos esperada, con algo que apareció al principio.\n\
                 Cada escena cambia de lugar o de personajes y termina con un golpe que da ganas de ver la siguiente. Doña Flor o Tuani salen en al menos dos.\n\
                 titulo: de 4 a 9 palabras, intrigante y honesto. miniatura: de 1 a 4 palabras.",
                notes.filter(|x| !x.trim().is_empty()).map(|x| format!("Notas del equipo: {}\n", x.chars().take(500).collect::<String>())).unwrap_or_default(),
                ideas.join("\n"),
                if past.is_empty() { String::new() } else { format!("Episodios ya hechos, no los repitas: {}.\n", past.join("; ")) },
            ),
            schema.clone(),
        )
        .await;
        crate::operation::checkpoint()?;
        if let Some((j, by)) = got {
            if j["escenas"].as_array().map(|a| a.len() + 1 >= n).unwrap_or(false) {
                plan = Some((j, by));
                break;
            }
        }
    }
    let (plan, writer) = plan.ok_or_else(|| anyhow::anyhow!("no se pudo planear el episodio"))?;
    let escenas = plan["escenas"].as_array().cloned().unwrap_or_default();
    let outline: String = escenas.iter().enumerate().map(|(i, e)| format!("{}. [{}] {} → {}\n", i + 1, e["lugar"].as_str().unwrap_or(""), e["que_pasa"].as_str().unwrap_or(""), e["golpe_final"].as_str().unwrap_or(""))).collect();
    let premise = plan["premisa"].as_str().unwrap_or(title).to_string();
    let mut sets: Vec<Set> = Vec::new();
    let mut scenes: Vec<Scene> = Vec::new();
    let mut so_far = String::new();
    for (i, e) in escenas.iter().enumerate() {
        crate::operation::checkpoint()?;
        crate::operation::stage("Guion", &format!("Escribiendo la escena {} de {}", i + 1, escenas.len()));
        let mut on: Vec<usize> = e["personajes"].as_array().map(|a| a.iter().filter_map(|x| names.iter().position(|n| Some(n.as_str()) == x.as_str())).collect()).unwrap_or_default();
        on.dedup();
        if on.len() < 2 {
            on = vec![0, 1];
        }
        let here: Vec<String> = on.iter().map(|c| names[*c].clone()).collect();
        let brief = SceneBrief {
            craft: format!("{}\n\n{FAMILY}", craft(db)),
            story: format!("EPISODIO: {premise}\nESCENAS:\n{outline}"),
            so_far: &so_far,
            number: i + 1,
            total: escenas.len(),
            what: e["que_pasa"].as_str().unwrap_or("").into(),
            ends: e["golpe_final"].as_str().unwrap_or("").into(),
            here: &here,
            rule: "Es comedia: un golpe cada dos o tres líneas (márcalos con \"golpe\": true), el último en la línea final.",
            words: (130, 175),
        };
        let lines = write_scene(db, ws, &brief, true).await;
        if lines.is_empty() && i > 0 && i + 1 < escenas.len() && scenes.len() == i {
            // one scene in the middle can be missing; the story goes on
            tracing::warn!("scene {} could not be written; the story goes on without it", i + 1);
            continue;
        }
        anyhow::ensure!(!lines.is_empty(), "la escena {} no se pudo escribir", i + 1);
        so_far = tail(&format!("{so_far}\n[Escena {}]\n{}", i + 1, lines.iter().map(|l| format!("{}: {}", here[l.quien], l.texto)).collect::<Vec<_>>().join("\n")), 2600);
        let place = PLACES.iter().find(|p| Some(p.0) == e["lugar"].as_str()).unwrap_or(&PLACES[0]);
        let set = sets.iter().position(|s| s.name == place.0).unwrap_or_else(|| {
            sets.push(Set { name: place.0.into(), prompt: place.1.into(), image: kept_set(ws, "familia", place.0) });
            sets.len() - 1
        });
        let mut acted: Vec<Line> = lines.iter().enumerate().map(|(j, l)| Line { who: on[l.quien], ..act(l, j) }).collect();
        pace_hits(&mut acted);
        scenes.push(Scene { set, cast: on, caption: tidy_line(e["momento"].as_str().unwrap_or("")), music: "comedia".into(), lines: acted });
    }
    let last = scenes.last().and_then(|s| s.lines.last()).map(|l| l.who).unwrap_or(0);
    let present = scenes.last().map(|s| s.cast.clone()).unwrap_or_default();
    let victim = present.iter().copied().find(|c| *c != last);
    let p = Play {
        kind: "episodio".into(),
        title: { let t = crate::skill_check::whole_label(&tidy_line(plan["titulo"].as_str().unwrap_or("")), 64); if t.split_whitespace().count() < 2 { title.to_string() } else { t } },
        kicker: "La familia Tuanis".into(),
        cast,
        laughs: present.iter().copied().find(|c| Some(*c) != victim),
        victim,
        sets,
        scenes,
        // the title comes after the first laughs, when the viewer already stayed
        title_after: Some(1),
        closing: format!("@{}", crate::brand::handle()),
        thumb: crate::skill_check::whole_label(&tidy_line(plan["miniatura"].as_str().unwrap_or("")), 34),
        seed: uuid::Uuid::new_v4().as_u128() as u64 >> 1,
        ..Default::default()
    };
    crate::operation::set_title(&p.title);
    let (critic, critic_provider) = crate::critic::review(db, ws, crate::critic::Kind::Comedy, &p.title, &p.text()).await;
    let draft = ScriptDraft {
        scenes: vec![],
        critic,
        writer,
        critic_provider,
        rewrites: 0,
        skill: Some(skill_json(skill, "Episodio de la familia Tuanis")),
    };
    let (proj, drawn) = crate::play::finish(db, ws, &p, pillar, title, draft, json!({ "couple": "La familia Tuanis" })).await?;
    for (s, f) in p.sets.iter().zip(&drawn) {
        keep_set(ws, "familia", &s.name, f.as_deref());
    }
    Ok(proj)
}

/// Last `n` characters, cut at a line.
pub(crate) fn tail(s: &str, n: usize) -> String {
    let c = s.chars().count();
    if c <= n {
        return s.to_string();
    }
    let t: String = s.chars().skip(c - n).collect();
    t.split_once('\n').map(|x| x.1.to_string()).unwrap_or(t)
}

fn set_file(ws: &Path, series: &str, name: &str) -> std::path::PathBuf {
    ws.join("escenarios").join(series).join(format!("{}_{}.png", plain(name).replace(' ', "_"), if crate::canvas::is_wide() { "h" } else { "v" }))
}

/// Picture of a place already drawn for a series, or nothing.
pub(crate) fn kept_set(ws: &Path, series: &str, name: &str) -> String {
    let f = set_file(ws, series, name);
    if f.exists() { f.to_string_lossy().to_string() } else { String::new() }
}

pub(crate) fn keep_set(ws: &Path, series: &str, name: &str, drawn: Option<&Path>) {
    let f = set_file(ws, series, name);
    if let Some(d) = drawn.filter(|d| d.exists() && !f.exists()) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::copy(d, f);
    }
}

pub(crate) struct SceneBrief<'a> {
    pub craft: String,
    pub story: String,
    pub so_far: &'a str,
    pub number: usize,
    pub total: usize,
    pub what: String,
    pub ends: String,
    pub here: &'a [String],
    pub rule: &'a str,
    pub words: (usize, usize),
}

/// Lines that sound deep and say nothing ("El silencio también cansa."). A story told with them
/// cannot be followed. Returns two of them when they are too many.
fn vague(lines: &[Said]) -> Option<String> {
    const FOG: [&str; 30] = [
        "silencio", "verdad", "mentira", "mentiras", "pasado", "sombra", "sombras", "memoria", "olvido", "olvidar", "precio", "costo", "peso", "culpa", "destino", "tiempo", "miedo", "secreto", "secretos", "cenizas", "ceniza", "cicatrices",
        "viento", "vacio", "eternidad", "alma", "duda", "supervivencia", "justicia", "historias",
    ];
    // a sentence about something definite has a number, a question, somebody or "me/te/le/mi/tu"
    const REAL: [&str; 26] = ["me", "te", "le", "mi", "tu", "su", "mis", "tus", "usted", "yo", "firma", "firmaste", "papeles", "escritura", "banco", "plata", "dinero", "hija", "hijo", "padre", "madre", "hermana", "hermano", "carta", "foto", "llave"];
    let foggy: Vec<&Said> = lines
        .iter()
        .filter(|l| {
            let p = plain(&l.texto);
            let w: Vec<&str> = p.split_whitespace().collect();
            w.iter().any(|x| FOG.contains(x)) && !w.iter().any(|x| REAL.contains(x) || x.chars().any(|c| c.is_ascii_digit()))
        })
        .collect();
    (foggy.len() >= 4 && foggy.len() * 5 > lines.len()).then(|| foggy.iter().take(3).map(|l| format!("«{}»", l.texto)).collect::<Vec<_>>().join(", "))
}

/// A line that tells what happens ("Leo intenta comprar un mouse…") or a note for the network,
/// where a character should be talking.
fn is_direction(line: &str, what: &str, ends: &str, names: &[String]) -> bool {
    let set = |t: &str| plain(t).split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(String::from).collect::<Vec<_>>();
    let l = plain(line);
    if l.starts_with("palabra clave") || l.contains("parte 2") || l.contains("escena ") && l.contains(':') {
        return true;
    }
    // a narrator talks about somebody ("Leo intenta…", "Ella abre…"); a line of the plan without a
    // subject is what the character says ("El pasado ya no tiene dueño.")
    let told = line.split_whitespace().take(3).any(|w| {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        let called = w.ends_with([',', '!', '?', ':', '…']); // "Leo, ven" calls him
        !called && (["él", "ella", "ellos", "ellas", "todos", "ambos"].contains(&bare.to_lowercase().as_str()) || names.iter().any(|n| n.split_whitespace().any(|p| plain(p) == plain(bare) && !["don", "dona"].contains(&plain(p).as_str()))))
    });
    if !told {
        return false;
    }
    let mine = set(line);
    // what somebody says between quotes in the plan is dialogue and may be used as it is
    let unquoted = |t: &str| t.split(['"', '«', '»', '“', '”', '\'', '‘', '’']).step_by(2).collect::<Vec<_>>().join(" ");
    mine.len() >= 6 && [what, ends].iter().any(|t| {
        let theirs = set(&unquoted(t));
        mine.iter().filter(|w| theirs.contains(w)).count() * 10 >= mine.len() * 8
    })
}

/// Dialogue of one scene; `who` counts within `here`. With `best`, two versions compete.
pub(crate) async fn write_scene(db: &DbPool, ws: &Path, b: &SceneBrief<'_>, best: bool) -> Vec<Said> {
    // people speak in lines of six or seven words
    let turns = (b.words.0 / 7, b.words.1 / 6);
    let mut pool: Vec<Vec<Said>> = Vec::new();
    let mut spare: Vec<Said> = Vec::new();
    let mut fix = String::new();
    for _ in 0..4 {
        if crate::operation::cancel_requested() || pool.len() >= if best { 2 } else { 1 } {
            break;
        }
        let r = ask(
            db,
            ws,
            "comedy_writer",
            TaskKind::Script,
            b.craft.clone(),
            format!(
                "{}\n{}\nESCRIBE LA ESCENA {} de {}: {}\nASÍ TERMINA (es una indicación para ti, no un diálogo: escribe lo que DICE el personaje en ese momento): {}\nEn escena solo están: {}.\n{}\n{fix}\
                 De {} a {} turnos y de {} a {} palabras en total. Frases de 2 a 15 palabras, como habla la gente. Nadie se presenta ni resume lo que ya se vio. \
                 \"quien\" es exactamente uno de los que están en escena. Devuelve SOLO JSON {{\"lineas\":[…]}}.",
                b.story,
                if b.so_far.is_empty() { String::new() } else { format!("LO ÚLTIMO QUE SE DIJO:\n{}\n", b.so_far) },
                b.number,
                b.total,
                b.what,
                b.ends,
                b.here.join(", "),
                b.rule,
                turns.0,
                turns.1,
                b.words.0,
                b.words.1
            ),
            json!({ "type": "object", "required": ["lineas"], "properties": { "lineas": lines_schema(b.here, turns.0, turns.1) } }),
        )
        .await;
        let Some((j, _)) = r else { continue };
        let mut lines = read_lines(&j["lineas"], b.here);
        lines.retain(|l| !unfit(&l.texto));
        // what was already said is not said again; the rest of the scene is good
        let said_before = plain(b.so_far);
        let mut again: Vec<String> = Vec::new();
        let mut here: Vec<String> = Vec::new();
        lines.retain(|l| {
            let p = plain(&l.texto);
            let old = words(&l.texto) > 4 && (said_before.contains(&p) || here.iter().any(|h| h.contains(&p) || p.contains(h.as_str())));
            if words(&l.texto) > 4 {
                here.push(p);
            }
            if old {
                again.push(l.texto.clone());
            }
            !old
        });
        let total: usize = lines.iter().map(|l| words(&l.texto)).sum();
        let speakers: std::collections::HashSet<usize> = lines.iter().map(|l| l.quien).collect();
        let mut bad = Vec::new();
        if let Some(l) = lines.iter().find(|l| is_direction(&l.texto, &b.what, &b.ends, b.here)) {
            bad.push(format!("«{}» cuenta lo que pasa en vez de ser algo que alguien dice; cámbiala por lo que diría el personaje", l.texto));
        }
        if total < b.words.0 * 3 / 4 {
            bad.push(format!("solo tiene {total} palabras"));
        }
        if speakers.len() < 2 {
            let quiet: Vec<&str> = b.here.iter().enumerate().filter(|(i, _)| !speakers.contains(i)).map(|(_, n)| n.as_str()).collect();
            bad.push(format!("solo habla una persona: {} está ahí y tiene que contestar al menos cinco veces, en turnos alternados", quiet.join(" y ")));
        }
        if let Some(f) = vague(&lines) {
            bad.push(format!("demasiadas frases bonitas que no dicen nada ({f}): cámbialas por cosas concretas de la historia (objetos, nombres, cantidades, órdenes, preguntas directas)"));
        }
        if again.len() > 2 {
            bad.push(format!("repite lo que ya se dijo antes («{}»): la historia tiene que avanzar", again[0]));
        }
        if total > spare.iter().map(|l| words(&l.texto)).sum::<usize>() && speakers.len() > 1 {
            spare = lines.clone();
        }
        if bad.is_empty() {
            pool.push(lines);
        } else {
            tracing::info!("scene {} written again: {}", b.number, bad.join("; "));
            fix = format!("CORRIGE tu versión anterior: {}.\n", bad.join("; "));
        }
    }
    let text = |v: &[Said]| v.iter().map(|l| format!("{}: {}", b.here[l.quien], l.texto)).collect::<Vec<_>>().join("\n");
    let mut out = match pool.len() {
        0 => spare,
        1 => pool.remove(0),
        _ => {
            let i = if compare(db, ws, &text(&pool[1]), &text(&pool[0])).await > 0 { 1 } else { 0 };
            pool.swap_remove(i)
        }
    };
    out.retain(|l| !is_direction(&l.texto, &b.what, &b.ends, b.here));
    // nobody says the same thing twice in a row
    out.dedup_by(|b, a| b.quien == a.quien && plain(&b.texto) == plain(&a.texto));
    if let Some(l) = out.last_mut() {
        l.golpe = true;
    }
    out
}

#[cfg(test)]
mod kind_tests {
    use super::true_kind;

    #[test]
    fn questions_are_opened_as_well_as_closed() {
        use super::open_marks;
        assert_eq!(open_marks("Libre o lejos de mí?"), "¿Libre o lejos de mí?");
        assert_eq!(open_marks("No. A costa de Elena? Sí."), "No. ¿A costa de Elena? Sí.");
        assert_eq!(open_marks("Pero, ¿qué pasó? ¡Nada!"), "Pero, ¿qué pasó? ¡Nada!");
        assert_eq!(open_marks("Es un... ¿perro?"), "Es un... ¿perro?");
        assert_eq!(open_marks("Hola"), "Hola");
    }

    #[test]
    fn deep_sentences_that_say_nothing_are_noticed() {
        let say = |v: &[&str]| v.iter().map(|t| super::Said { texto: t.to_string(), ..Default::default() }).collect::<Vec<_>>();
        assert!(super::vague(&say(&["Hay un peso en el aire.", "Y de los secretos.", "El silencio también cansa.", "El tiempo no borra lo que se hizo.", "¿Vivos o esperando algo?", "Es la luz de la duda."])).is_some());
        assert!(super::vague(&say(&["¿Quién la contrató?", "Yo. Necesitábamos manos para la cosecha.", "Pídale los papeles. Hoy.", "Dime la verdad: ¿tú firmaste la venta?", "No tengo tiempo para esto, Mateo."])).is_none());
    }

    #[test]
    fn a_known_name_decides_who_it_is() {
        for (name, said, is) in [("Elena", "hombre", "mujer"), ("Mateo", "mujer", "hombre"), ("Don Julián", "mujer", "hombre"), ("Abuela Flor", "abuela", "abuela"), ("Doña Consuelo", "abuelo", "abuela"), ("Papá", "hombre", "hombre"), ("El dentista", "mujer", "mujer"), ("Taxista", "hombre", "hombre"), ("Sofi", "nina", "nina"), ("Tobi", "robot", "robot")] {
            assert_eq!(true_kind(name, said), is, "{name}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_is_not_read_aloud() {
        let ends = "Leo intenta comprar un mouse con luz LED pero el botón brilla tanto que lo ciega.";
        let who = ["Leo".to_string(), "Papá Beto".to_string()];
        assert!(is_direction("Leo intenta comprar un mouse con luz LED pero el botón brilla tanto que lo ciega.", "", ends, &who));
        assert!(is_direction("Palabra clave: bancarrota. Parte 2.", "", ends, &who));
        assert!(!is_direction("Si sigues así, las arrugas te van a ganar la guerra.", "", "Si sigues así, las arrugas te van a ganar la guerra", &who));
        assert!(!is_direction("¡No le des clic a nada que parpadee!", "", ends, &who));
        assert!(!is_direction("Es que este mouse tiene luz LED propia.", "", ends, &who));
        assert!(!is_direction("Si el botón es brillante, es una trampa de los hackers.", "Beto explica: 'si el botón es brillante, es una trampa de los hackers'.", ends, &who));
    }

    #[test]
    fn a_family_looks_like_one() {
        let p = |n: &str, t: &str| Person { nombre: n.into(), tipo: t.into() };
        for seed in 1..40 {
            let c = new_cast(&[p("Hijo", "nino"), p("Mamá", "mujer"), p("Don Beto", "hombre")], seed * 7919, false);
            assert_eq!(c[0].skin, c[1].skin);
            assert_ne!(c[0].top, c[1].top);
        }
    }

    #[test]
    fn every_script_of_the_house_can_be_performed() {
        let b = bank();
        assert!(b.guiones.len() >= 24 && b.semillas.len() >= 40);
        for g in &b.guiones {
            assert!(problems(g).is_empty(), "{}: {:?}", g.titulo, problems(g));
            assert!(g.lineas.iter().all(|l| l.quien < g.personajes.len() && toon::MOODS.contains(&l.cara.as_str()) && toon::POSES.contains(&l.gesto.as_str())), "{}", g.titulo);
            let p = to_play(g, 77);
            let mut said = 0;
            for s in &p.scenes {
                said += s.lines.len();
                assert!(s.lines.iter().all(|l| s.cast.contains(&l.who)), "{}: habla alguien que no está en escena", g.titulo);
            }
            assert_eq!(said, g.lineas.len());
            assert!(p.victim.is_some() && p.victim != p.laughs);
        }
    }

    #[test]
    fn repeated_jokes_are_recognised() {
        let b = bank();
        let t = vec![as_text(&b.guiones[0])];
        assert!(repeats(&b.guiones[0], &t));
        assert!(!repeats(&b.guiones[1], &t));
    }

    #[test]
    fn lines_are_cleaned() {
        let names = vec!["Beto".to_string()];
        assert_eq!(without_name("Beto: ¡Hola, familia!".into(), &names), "¡Hola, familia!");
        assert_eq!(without_name("Es así: nadie sabe".into(), &names), "Es así: nadie sabe");
        assert_eq!(tidy_line("«Ya voy»"), "Ya voy");
    }

    /// Writes sketches with the local AI, without filming them: ORIVON_LAB_WS=<data> ORIVON_LAB_TITLES="a|b".
    #[tokio::test]
    #[ignore]
    async fn lab_write() {
        let ws = std::path::PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let db = crate::db::open_database(&ws.join("orivon.db")).unwrap();
        for title in std::env::var("ORIVON_LAB_TITLES").unwrap().split('|') {
            let t = std::time::Instant::now();
            let c = write(&db, &ws, title, None).await.unwrap();
            println!("\n== {title} → «{}» [{}] casa={} intentos={} ventaja={} · {} s", c.script.titulo, c.script.miniatura, c.house, c.tried, c.wins, t.elapsed().as_secs());
            println!("{}\n{}", c.script.lugar, as_text(&c.script));
        }
    }
}
