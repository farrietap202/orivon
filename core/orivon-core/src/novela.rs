//! Novel mode: animated soap operas of fifteen chapters, wide, only for YouTube.
//!
//! The whole story is decided before the first chapter — who hides what, who finds out and when,
//! how it ends — so it starts, grows and closes. The structure comes from studying classic
//! Latin American telenovelas (see skills/biblia-novelas): their engines, not their characters.

use crate::brain::TaskKind;
use crate::comedy::{ask, tidy_line, Person, Said, SceneBrief};
use crate::db::DbPool;
use crate::play::{Line, Play, Scene, Set};
use crate::production::{ProductionProject, ScriptDraft};
use crate::toon::{self, Actor};
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

pub const CHAPTERS: usize = 15;

const BIBLE: &str = include_str!("../skills/biblia-novelas/PROMPT_SISTEMA.md");

/// Story engines of the great telenovelas, reduced to their mechanism.
const ENGINES: [(&str, &str); 10] = [
    ("identidad cambiada", "dos personas idénticas o un nombre falso; la impostora termina amando la vida que robó"),
    ("la patita fea del trabajo", "una persona brillante a la que todos subestiman sostiene en secreto la empresa y a su dueño"),
    ("el amor de otra clase", "la hija del jornalero y el heredero; una cosecha, una promesa y una familia que lo impide"),
    ("la venganza que se enamora", "alguien entra a una casa para vengarse y se enamora de quien debía destruir"),
    ("la herencia", "un testamento con una condición imposible obliga a los enemigos a vivir juntos"),
    ("el hijo que no sabía", "un secreto de nacimiento que todos conocen menos quien lo lleva"),
    ("el regreso", "quien daban por muerto vuelve con otro nombre el día de la boda"),
    ("la memoria perdida", "despierta sin recuerdos junto a quien le hizo daño"),
    ("el matrimonio por contrato", "se casan por conveniencia con reglas claras y las rompen una por una"),
    ("el pueblo que calla", "todo un pueblo guarda el mismo secreto y llega alguien que hace preguntas"),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub name: String,
    pub kind: String,
    pub age: u32,
    /// protagonista | amor | villano | aliado | familia | humor
    pub role: String,
    pub wants: String,
    pub secret: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub name: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Outline {
    pub title: String,
    pub what: String,
    /// The last image of the chapter: what makes the viewer need the next one.
    pub hook: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bible {
    pub engine: String,
    pub logline: String,
    pub truth: String,
    pub ending: String,
    pub characters: Vec<Character>,
    pub places: Vec<Place>,
    pub outline: Vec<Outline>,
    /// Drawn once: the same faces in the fifteen chapters.
    pub cast: Vec<Actor>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Novel {
    pub id: String,
    pub title: String,
    pub genre: String,
    /// escribiendo | en_produccion | terminada | cancelada
    pub status: String,
    pub created_at: String,
    pub bible: Bible,
    pub chapters: Vec<Chapter>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Chapter {
    pub n: i64,
    pub title: String,
    pub what: String,
    pub project_id: String,
    /// pendiente | lista
    pub status: String,
    pub recap: String,
}

pub fn list(db: &DbPool) -> Vec<Novel> {
    let conn = db.lock().unwrap();
    let mut out: Vec<Novel> = conn
        .prepare("SELECT id, title, genre, status, created_at, bible_json FROM novels ORDER BY created_at DESC LIMIT 40")
        .and_then(|mut s| {
            s.query_map([], |r| {
                Ok(Novel { id: r.get(0)?, title: r.get(1)?, genre: r.get(2)?, status: r.get(3)?, created_at: r.get(4)?, bible: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(), chapters: vec![] })
            })
            .map(|i| i.flatten().collect())
        })
        .unwrap_or_default();
    for n in out.iter_mut() {
        n.chapters = conn
            .prepare("SELECT n, title, what, project_id, status, recap FROM novel_chapters WHERE novel_id = ?1 ORDER BY n")
            .and_then(|mut s| {
                s.query_map([&n.id], |r| Ok(Chapter { n: r.get(0)?, title: r.get(1)?, what: r.get(2)?, project_id: r.get(3)?, status: r.get(4)?, recap: r.get(5)? })).map(|i| i.flatten().collect())
            })
            .unwrap_or_default();
    }
    out
}

pub fn get(db: &DbPool, id: &str) -> Option<Novel> {
    list(db).into_iter().find(|n| n.id == id)
}

/// The novel that is being told: the oldest one with chapters left.
pub fn current(db: &DbPool) -> Option<Novel> {
    list(db).into_iter().rev().find(|n| n.status == "en_produccion" && n.chapters.iter().any(|c| c.status != "lista"))
}

pub fn cancel(db: &DbPool, id: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute("UPDATE novels SET status = 'cancelada' WHERE id = ?1 AND status <> 'terminada'", [id])?;
    anyhow::ensure!(n > 0, "Esa novela ya terminó o no existe");
    Ok(())
}

fn system(db: &DbPool) -> String {
    format!("{BIBLE}\n{}", crate::radar::patterns_for(db, "novela"))
}

/// Decides a whole new novel: engine, people, places, fifteen chapters and its ending.
pub async fn create(db: &DbPool, ws: &Path, idea: &str) -> Result<Novel> {
    let past = list(db);
    let used: Vec<&str> = past.iter().take(6).map(|n| n.bible.engine.as_str()).collect();
    let k = uuid::Uuid::new_v4().as_u128() as usize;
    let free: Vec<&(&str, &str)> = ENGINES.iter().filter(|e| !used.contains(&e.0)).collect();
    let pick = |i: usize| free[(k + i * 3) % free.len().max(1)];
    let (a, b) = (pick(0), pick(1));
    crate::operation::stage("Novela", "Inventando una novela nueva: personajes, secretos y final");
    let mut concept: Option<Value> = None;
    let mut fix = String::new();
    for _ in 0..3 {
        crate::operation::checkpoint()?;
        let r = ask(
            db,
            ws,
            "scriptwriter",
            TaskKind::Script,
            system(db),
            format!(
                "Crea una novela animada ORIGINAL de {CHAPTERS} capítulos cortos.\n{}Motor principal: {} ({}). Motor secundario: {} ({}).\n{}{fix}\
                 Que pase en Latinoamérica hoy, en un lugar con personalidad (finca de café, puerto, panadería, hotel, pueblo de montaña). \
                 titulo: de 2 a 5 palabras, memorable. logline: una frase que dé ganas de verla. verdad: el gran secreto completo, que el público sabrá por partes. \
                 personajes: de 6 a 7. nombre: solo el nombre de pila (o «Don Rodrigo», «Doña Inés»), que ninguno se parezca a otro; edad y sexo; exactamente UN protagonista, UN amor (entre 18 y 45 años los dos) y UN villano, los demás aliado, familia o humor (al menos uno de humor). quiere y oculta: concretos. \
                 lugares: de 5 a 6; descripcion EN INGLÉS con tres objetos concretos. final: cómo se cierra todo, con justicia y emoción.",
                if idea.trim().is_empty() { String::new() } else { format!("Idea del dueño, respétala: {}\n", idea.trim()) },
                a.0, a.1, b.0, b.1,
                if past.is_empty() { String::new() } else { format!("Novelas ya hechas, que no se parezca: {}.\n", past.iter().take(6).map(|n| format!("{} ({})", n.title, n.bible.logline)).collect::<Vec<_>>().join("; ")) }
            ),
            json!({ "type": "object", "required": ["titulo", "genero", "logline", "verdad", "personajes", "lugares", "final"], "properties": {
                "titulo": { "type": "string", "maxLength": 40 }, "genero": { "type": "string", "maxLength": 40 }, "logline": { "type": "string", "maxLength": 220 }, "verdad": { "type": "string", "maxLength": 500 },
                "personajes": { "type": "array", "minItems": 5, "maxItems": 7, "items": { "type": "object", "required": ["nombre", "sexo", "edad", "papel", "quiere", "oculta"], "properties": {
                    "nombre": { "type": "string", "maxLength": 18 }, "sexo": { "type": "string", "enum": ["mujer", "hombre"] }, "edad": { "type": "integer", "minimum": 5, "maximum": 90 },
                    "papel": { "type": "string", "enum": ["protagonista", "amor", "villano", "aliado", "familia", "humor"] }, "quiere": { "type": "string", "maxLength": 130 }, "oculta": { "type": "string", "maxLength": 130 } } } },
                "lugares": { "type": "array", "minItems": 4, "maxItems": 6, "items": { "type": "object", "required": ["nombre", "descripcion"], "properties": { "nombre": { "type": "string", "maxLength": 30 }, "descripcion": { "type": "string", "minLength": 30, "maxLength": 150 } } } },
                "final": { "type": "string", "maxLength": 400 } } }),
        )
        .await;
        let Some((j, _)) = r else { continue };
        let p = concept_problems(&j, &past.iter().map(|n| n.title.as_str()).collect::<Vec<_>>());
        if p.is_empty() {
            concept = Some(j);
            break;
        }
        fix = format!("CORRIGE: {}.\n", p.join("; "));
        concept = concept.or(Some(j));
    }
    let c = concept.ok_or_else(|| anyhow::anyhow!("la IA no pudo inventar la novela"))?;
    let s = |v: &Value| tidy_line(v.as_str().unwrap_or(""));
    let characters = people(&c);
    anyhow::ensure!(characters.len() >= 3, "la novela quedó sin personajes");
    let places: Vec<Place> = c["lugares"].as_array().cloned().unwrap_or_default().iter().map(|p| Place { name: s(&p["nombre"]), prompt: crate::visuals::clean_ai_prompt(p["descripcion"].as_str().unwrap_or("")) }).filter(|p| p.prompt.len() > 12).collect();
    anyhow::ensure!(places.len() >= 2, "la novela quedó sin lugares");
    let title = crate::skill_check::whole_label(&s(&c["titulo"]), 40);
    let mut bible = Bible {
        engine: a.0.into(),
        logline: s(&c["logline"]),
        truth: s(&c["verdad"]),
        ending: s(&c["final"]),
        cast: dressed(crate::comedy::new_cast(&characters.iter().map(|p| Person { nombre: p.name.clone(), tipo: p.kind.clone() }).collect::<Vec<_>>(), k as u64 >> 2, true), &characters),
        characters,
        places,
        outline: vec![],
    };
    // the fifteen chapters, in three acts of five so none is forgotten
    let acts = ["ACTO 1 (capítulos 1 a 5): presenta el mundo y el deseo, el encuentro, la mentira, la primera prueba de amor y el golpe que cambia todo.",
        "ACTO 2 (capítulos 6 a 10): el villano aprieta, un aliado cae, el público descubre la mitad de la verdad, los protagonistas se separan y en el 10 todo parece perdido.",
        "ACTO 3 (capítulos 11 a 15): vuelve la esperanza, el villano se equivoca, la verdad sale delante de todos en el 14 y en el 15 cada historia se cierra con justicia y emoción."];
    for (k, act) in acts.iter().enumerate() {
        crate::operation::checkpoint()?;
        crate::operation::stage("Novela", &format!("Planeando los capítulos {} a {}", k * 5 + 1, k * 5 + 5));
        let mut got = Vec::new();
        for _ in 0..3 {
            let r = ask(
                db,
                ws,
                "scriptwriter",
                TaskKind::Script,
                system(db),
                format!(
                    "{}\nCAPÍTULOS YA PLANEADOS:\n{}\n\n{act}\nPlanea esos 5 capítulos. Cada uno: algo cambia de verdad (nadie queda igual), y termina con un gancho distinto: una puerta que se abre, una frase, alguien que escucha, un objeto. \
                     que_pasa: 2 o 3 frases con quién hace qué y dónde. gancho: lo ÚLTIMO que se ve o se oye, con quién y qué objeto o qué frase; nunca el nombre de una fórmula ni el efecto que busca. titulo: de 2 a 6 palabras.",
                    bible_text(&title, &bible),
                    bible.outline.iter().enumerate().map(|(i, o)| format!("{}. {}: {} Gancho: {}", i + 1, o.title, o.what, o.hook)).collect::<Vec<_>>().join("\n")
                ),
                json!({ "type": "object", "required": ["capitulos"], "properties": { "capitulos": { "type": "array", "minItems": 5, "maxItems": 5, "items": { "type": "object", "required": ["titulo", "que_pasa", "gancho"], "properties": {
                    "titulo": { "type": "string", "maxLength": 48 }, "que_pasa": { "type": "string", "minLength": 60, "maxLength": 420 }, "gancho": { "type": "string", "minLength": 30, "maxLength": 200 } } } } } }),
            )
            .await;
            if let Some((j, _)) = r {
                got = j["capitulos"].as_array().cloned().unwrap_or_default().iter().map(|x| Outline { title: crate::skill_check::whole_label(&s(&x["titulo"]), 48), hook: seen_hook(&s(&x["gancho"]), &s(&x["que_pasa"])), what: s(&x["que_pasa"]) }).filter(|o| o.what.len() > 30).collect();
                // a chapter already planned, told again, is not a chapter
                let mut titles: Vec<String> = bible.outline.iter().map(|o| crate::comedy::plain(&o.title)).collect();
                got.retain(|o| {
                    let t = crate::comedy::plain(&o.title);
                    let new = !t.is_empty() && !titles.contains(&t);
                    titles.push(t);
                    new
                });
                if got.len() == 5 {
                    break;
                }
            }
        }
        anyhow::ensure!(got.len() == 5, "no se pudo planear el {}", &act[..6]);
        bible.outline.extend(got);
    }
    let id = format!("nov_{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO novels (id, title, genre, status, bible_json, created_at) VALUES (?1,?2,?3,'en_produccion',?4,?5)",
            params![id, title, s(&c["genero"]), serde_json::to_string(&bible)?, Utc::now().to_rfc3339()],
        )?;
        for (i, o) in bible.outline.iter().enumerate() {
            conn.execute("INSERT INTO novel_chapters (novel_id, n, title, what, project_id, status, recap) VALUES (?1,?2,?3,?4,'','pendiente','')", params![id, i as i64 + 1, o.title, o.what])?;
        }
    }
    crate::security::record_audit(db, "scriptwriter", "novel_created", &id, true, &title)?;
    get(db, &id).ok_or_else(|| anyhow::anyhow!("la novela no se guardó"))
}

/// Everybody looks the age and the place in the story they have: a young dock worker does not wear
/// a grey moustache and a tie next to a mother younger than him.
fn dressed(mut cast: Vec<Actor>, who: &[Character]) -> Vec<Actor> {
    let grey = |c: [u8; 3]| c[0] > 90 && c.iter().max().unwrap() - c.iter().min().unwrap() < 26;
    for (i, (a, c)) in cast.iter_mut().zip(who).enumerate() {
        let adult = matches!(a.kind.as_str(), "hombre" | "mujer");
        if !adult || c.age == 0 {
            continue;
        }
        if c.age >= 48 {
            a.hair_color = [150, 150, 158];
            a.extra = if a.kind == "hombre" { ["bigote", "barba"][i % 2].into() } else { a.extra.clone() };
            a.hair = if a.kind == "mujer" { "mono".into() } else { "corto".into() };
        } else {
            if grey(a.hair_color) {
                a.hair_color = toon::HAIR_COLORS[i % 4];
            }
            if a.kind == "hombre" && c.age < 38 && (a.extra == "bigote" || a.extra == "barba") {
                a.extra = String::new();
            }
            if a.hair == "calvo" {
                a.hair = "corto".into();
            }
        }
        if a.kind == "mujer" && a.hair == "mono" && c.age < 38 {
            a.hair = "largo".into();
        }
        // the suit belongs to whoever gives the orders
        if a.outfit == "traje" && c.role != "villano" {
            a.outfit = "camisa".into();
        } else if a.kind == "hombre" && c.role == "villano" {
            a.outfit = "traje".into();
        }
    }
    cast
}

/// The end of a chapter as something that can be filmed. Writers sometimes note the technique
/// instead ("La fórmula de 'Confrontación Directa'"): then the last thing that happens is the end.
fn seen_hook(hook: &str, what: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for x in crate::skill_check::sentences(hook) {
        let p = crate::comedy::plain(&x);
        if p.contains("formula") || p.contains("alta carga") {
            continue;
        }
        let note = ["cambio de estado", "el capitulo", "gancho", "capitulo", "el publico", "todo parece perdido", "el villano aprieta"].iter().any(|n| p.starts_with(n));
        let x = match x.split_once(':') {
            Some((_, rest)) if note => rest.trim().to_string(),
            None if note => continue,
            _ => x,
        };
        if x.split_whitespace().count() >= 4 {
            out.push(x);
        }
    }
    if out.is_empty() {
        out.extend(crate::skill_check::sentences(what).pop());
    }
    out.join(" ")
}

/// What keeps a concept from being a novel (empty = it can be told).
fn concept_problems(j: &Value, past: &[&str]) -> Vec<String> {
    let mut p = Vec::new();
    let all = j["personajes"].as_array().cloned().unwrap_or_default();
    for role in ["protagonista", "amor", "villano"] {
        match all.iter().filter(|x| x["papel"].as_str() == Some(role)).count() {
            0 => p.push(format!("falta el {role}")),
            1 => {}
            _ => p.push(format!("solo puede haber un {role}")),
        }
    }
    let mut names: Vec<String> = all.iter().map(|x| crate::comedy::plain(x["nombre"].as_str().unwrap_or(""))).collect();
    names.sort();
    names.dedup();
    if names.len() < all.len() {
        p.push("hay dos personajes con el mismo nombre".into());
    }
    if past.iter().any(|t| crate::topics::same_idea(t, j["titulo"].as_str().unwrap_or(""))) {
        p.push("el título ya se usó".into());
    }
    p
}

/// The people of the concept, each one once, with the look its age and name ask for.
fn people(c: &Value) -> Vec<Character> {
    let s = |v: &Value| tidy_line(v.as_str().unwrap_or(""));
    let mut out: Vec<Character> = Vec::new();
    for p in c["personajes"].as_array().into_iter().flatten() {
        let raw = s(&p["nombre"]);
        let name = raw.split(['(', ',', '/']).next().unwrap_or("").trim().to_string();
        if name.is_empty() || out.iter().any(|x| crate::comedy::plain(&x.name) == crate::comedy::plain(&name)) {
            continue;
        }
        let kind = match (p["edad"].as_u64().unwrap_or(30), p["sexo"].as_str() == Some("mujer")) {
            (0..=12, true) => "nina",
            (0..=12, false) => "nino",
            (62.., true) => "abuela",
            (62.., false) => "abuelo",
            (_, true) => "mujer",
            _ => "hombre",
        };
        // only one of each of the three that hold the story
        let role = s(&p["papel"]);
        let role = if ["protagonista", "amor", "villano"].contains(&role.as_str()) && out.iter().any(|x| x.role == role) { "aliado".into() } else { role };
        out.push(Character { kind: crate::comedy::true_kind(&name, kind).into(), age: p["edad"].as_u64().unwrap_or(0) as u32, name, role, wants: s(&p["quiere"]), secret: s(&p["oculta"]) });
    }
    out
}

fn bible_text(title: &str, b: &Bible) -> String {
    format!(
        "NOVELA «{title}»: {}\nLA VERDAD (secreta, se revela por partes): {}\nFINAL: {}\nPERSONAJES:\n{}\nLUGARES: {}.",
        b.logline,
        b.truth,
        b.ending,
        b.characters.iter().map(|c| format!("- {} ({}, {}): quiere {}; oculta {}", c.name, c.kind, c.role, c.wants, c.secret)).collect::<Vec<_>>().join("\n"),
        b.places.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
    )
}

fn act_line(l: &Said, who: usize) -> Line {
    let ok = |v: &str, list: &[&str], d: &str| if list.contains(&v) { v.to_string() } else { d.to_string() };
    let mut pose = ok(&l.gesto, &toon::POSES, "caidos");
    // face to face nobody talks on the phone
    let said = crate::comedy::plain(&l.texto);
    if pose == "telefono" && !["alo", "llama", "telefono", "celular", "colg", "cuelg"].iter().any(|w| said.contains(w)) {
        pose = "cruzados".into();
    }
    Line { who, text: l.texto.clone(), mood: ok(&l.cara, &toon::MOODS, "normal"), pose, react: if l.golpe { "sorpresa".into() } else { "normal".into() }, object: String::new(), hit: l.golpe }
}

/// What the corner says when a scene opens: when it happens, or else where. The mood of the scene
/// ("Tensión", "Clímax") is the team's business, never the viewer's.
fn scene_caption(moment: &str, place: &str, new_place: bool) -> String {
    const WHEN: [&str; 34] = ["noche", "manana", "tarde", "mediodia", "amanecer", "atardecer", "madrugada", "hora", "horas", "minutos", "minuto", "dia", "dias", "semana", "semanas", "mes", "meses", "ano", "anos", "despues", "antes", "luego", "ayer", "hoy", "lunes", "martes", "miercoles", "jueves", "viernes", "sabado", "domingo", "medianoche", "anochecer", "alba"];
    let m = tidy_line(moment.split(['/', '(', ',']).next().unwrap_or(""));
    let p = crate::comedy::plain(&m);
    if p.split_whitespace().any(|w| WHEN.contains(&w)) || p.chars().any(|c| c.is_ascii_digit()) {
        m
    } else if new_place {
        tidy_line(place)
    } else {
        String::new()
    }
}

/// The chapter written and ready to be filmed, and how it ended (for the summary).
async fn write_chapter(db: &DbPool, ws: &Path, nov: &Novel, n: usize) -> Result<(Play, String, Outline)> {
    let novel_id = nov.id.as_str();
    let b = &nov.bible;
    let mut o = b.outline.get(n - 1).cloned().ok_or_else(|| anyhow::anyhow!("Ese capítulo no existe"))?;
    o.hook = seen_hook(&o.hook, &o.what);
    let o = &o;
    crate::operation::set_title(&format!("{} · Capítulo {n}: {}", nov.title, o.title));
    crate::operation::stage("Novela", &format!("Dividiendo el capítulo {n} en escenas"));
    let names: Vec<String> = b.characters.iter().map(|c| c.name.clone()).collect();
    let places: Vec<String> = b.places.iter().map(|p| p.name.clone()).collect();
    let recaps: String = nov.chapters.iter().filter(|c| (c.n as usize) < n && !c.recap.is_empty()).map(|c| format!("{}. {}\n", c.n, c.recap)).collect();
    let next = b.outline.get(n).map(|x| format!("En el siguiente capítulo: {}", x.what)).unwrap_or_else(|| "Es el ÚLTIMO capítulo: cierra todas las historias y termina con una imagen feliz que recuerde al primero.".into());
    let count = crate::comedy::minutes_to_scenes(crate::calendar::get_config(db).novel_minutes);
    let base = bible_text(&nov.title, b);
    let mut plan: Option<Value> = None;
    for _ in 0..3 {
        crate::operation::checkpoint()?;
        let r = ask(
            db,
            ws,
            "scriptwriter",
            TaskKind::Script,
            system(db),
            format!(
                "{base}\n\nLO QUE YA PASÓ:\n{}\nCAPÍTULO {n} DE {CHAPTERS}: «{}». {}\nGancho final: {}\n{next}\n\n\
                 Divide el capítulo en {count} escenas. Alterna lugares y tonos (tensión, ternura, un respiro de humor). Cada escena tiene de 2 a 3 personajes con deseos que chocan. \
                 La última termina exactamente en el gancho. momento: cuándo pasa, como lo leería el público («Esa misma noche», «Al día siguiente», «Una hora después»), nunca el tono. resumen_anterior: 2 o 3 frases del narrador, con nombres y hechos, {}. miniatura: de 2 a 4 palabras con tensión.",
                if recaps.is_empty() { "Nada: es el primer capítulo.\n".to_string() } else { recaps.clone() },
                o.title,
                o.what,
                o.hook,
                if n == 1 { "que presentan la historia: quién es el protagonista, qué le quitaron o qué busca, y qué esconde" } else { "para quien no vio el capítulo pasado" }
            ),
            json!({ "type": "object", "required": ["resumen_anterior", "escenas", "miniatura"], "properties": { "resumen_anterior": { "type": "string", "minLength": 60, "maxLength": 300 }, "miniatura": { "type": "string", "maxLength": 34 },
                "escenas": { "type": "array", "minItems": count, "maxItems": count, "items": { "type": "object", "required": ["lugar", "momento", "personajes", "que_pasa", "termina", "musica"], "properties": {
                    "lugar": { "type": "string", "enum": places }, "momento": { "type": "string", "maxLength": 32 }, "personajes": { "type": "array", "minItems": 2, "maxItems": 3, "items": { "type": "string", "enum": names } },
                    "que_pasa": { "type": "string", "maxLength": 300 }, "termina": { "type": "string", "maxLength": 180 }, "musica": { "type": "string", "enum": ["drama", "romance", "suspenso", "triste", "alegre"] } } } } } }),
        )
        .await;
        if let Some((j, _)) = r {
            if j["escenas"].as_array().map(|a| a.len() + 1 >= count).unwrap_or(false) {
                plan = Some(j);
                break;
            }
        }
    }
    let plan = plan.ok_or_else(|| anyhow::anyhow!("no se pudo planear el capítulo"))?;
    let escenas = plan["escenas"].as_array().cloned().unwrap_or_default();
    let outline: String = escenas.iter().enumerate().map(|(i, e)| format!("{}. [{}] {}\n", i + 1, e["lugar"].as_str().unwrap_or(""), e["que_pasa"].as_str().unwrap_or(""))).collect();
    let mut so_far = String::new();
    let mut scenes = Vec::new();
    let mut sets: Vec<Set> = Vec::new();
    for (i, e) in escenas.iter().enumerate() {
        crate::operation::checkpoint()?;
        crate::operation::stage("Guion", &format!("Capítulo {n}: escribiendo la escena {} de {}", i + 1, escenas.len()));
        let mut on: Vec<usize> = e["personajes"].as_array().map(|a| a.iter().filter_map(|x| names.iter().position(|m| Some(m.as_str()) == x.as_str())).collect()).unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        on.retain(|c| seen.insert(*c));
        if on.len() < 2 {
            on = vec![0, 1];
        }
        let here: Vec<String> = on.iter().map(|c| names[*c].clone()).collect();
        let lines = crate::comedy::write_scene(
            db,
            ws,
            &SceneBrief {
                craft: system(db),
                story: format!("{base}\n\nLO QUE YA PASÓ:\n{recaps}\nCAPÍTULO {n}: {}\nESCENAS:\n{outline}", o.what),
                so_far: &so_far,
                number: i + 1,
                total: escenas.len(),
                what: format!(
                    "en {} ({}). {}{}",
                    e["lugar"].as_str().unwrap_or(""),
                    e["momento"].as_str().unwrap_or(""),
                    e["que_pasa"].as_str().unwrap_or(""),
                    // the viewer has to be in on the secret from the start: that is what makes them wait
                    match b.characters.iter().find(|c| c.role == "protagonista") {
                        Some(h) if n == 1 && i == 0 => format!(" En esta escena el público se entera, por algo que se dice o se lee en voz alta, de quién es {} de verdad ({}) y de qué viene a hacer ({}).", h.name, h.secret, h.wants),
                        _ => String::new(),
                    }
                ),
                ends: if i + 1 == escenas.len() { o.hook.clone() } else { e["termina"].as_str().unwrap_or("").into() },
                here: &here,
                rule: "Es drama: marca \"golpe\": true solo en las 2 o 3 frases que cambian la escena. Alguien quiere algo concreto de otro y se lo pide, se lo niega o se lo quita. Al terminar la escena, algo cambió y el público puede contarlo en una frase. Cosas y hechos, no reflexiones. Cada persona trata a cada persona siempre igual, de usted o de tú, sin mezclar. No revelen la verdad completa antes de tiempo, pero sí una pista clara.",
                words: (105, 150),
            },
            false,
        )
        .await;
        if lines.is_empty() && i > 0 && i + 1 < escenas.len() && scenes.len() == i {
            // one scene in the middle can be missing; the story goes on
            tracing::warn!("scene {} could not be written; the story goes on without it", i + 1);
            continue;
        }
        anyhow::ensure!(!lines.is_empty(), "la escena {} del capítulo {n} no se pudo escribir", i + 1);
        so_far = crate::comedy::tail(&format!("{so_far}\n[Escena {}]\n{}", i + 1, lines.iter().map(|l| format!("{}: {}", here[l.quien], l.texto)).collect::<Vec<_>>().join("\n")), 3000);
        let pi = places.iter().position(|p| Some(p.as_str()) == e["lugar"].as_str()).unwrap_or(0);
        let set = sets.iter().position(|s| s.name == places[pi]).unwrap_or_else(|| {
            sets.push(Set { name: places[pi].clone(), prompt: b.places[pi].prompt.clone(), image: crate::comedy::kept_set(ws, novel_id, &places[pi]) });
            sets.len() - 1
        });
        scenes.push(Scene {
            set,
            caption: scene_caption(e["momento"].as_str().unwrap_or(""), &places[pi], scenes.last().map(|s: &Scene| s.set != set).unwrap_or(true)),
            music: e["musica"].as_str().unwrap_or("drama").into(),
            lines: lines.iter().map(|l| act_line(l, on[l.quien])).collect(),
            cast: on,
        });
    }
    let last = scenes.last().and_then(|s| s.lines.last()).map(|l| l.who).unwrap_or(0);
    let victim = scenes.last().and_then(|s| s.cast.iter().copied().find(|c| *c != last));
    let recap_before = tidy_line(plan["resumen_anterior"].as_str().unwrap_or(""));
    let p = Play {
        kind: "novela".into(),
        title: nov.title.clone(),
        kicker: if n == CHAPTERS { "Gran final".into() } else { format!("Capítulo {n}") },
        cast: b.cast.clone(),
        sets,
        scenes,
        title_after: Some(0),
        title_voice: if recap_before.split_whitespace().count() > 5 { if n > 1 { format!("Anteriormente, en {}. {recap_before}", nov.title) } else { format!("{}. {recap_before}", nov.title) } } else { format!("{}. {}", nov.title, b.logline) },
        closing: if n == CHAPTERS { "Fin".into() } else { "Continuará…".into() },
        closing_voice: if n == CHAPTERS { "Fin. Gracias por acompañarnos hasta aquí. ¿Qué historia quieres que contemos ahora?".into() } else { format!("No te pierdas el capítulo {} de {}.", n + 1, nov.title) },
        victim,
        thumb: crate::skill_check::whole_label(&tidy_line(plan["miniatura"].as_str().unwrap_or("")), 34),
        seed: 1000 + n as u64,
        ..Default::default()
    };
    Ok((p, so_far, o.clone()))
}

/// Writes and films one chapter.
pub async fn produce_chapter(db: &DbPool, ws: &Path, novel_id: &str, n: usize) -> Result<ProductionProject> {
    let nov = get(db, novel_id).ok_or_else(|| anyhow::anyhow!("La novela no existe"))?;
    let _wide = crate::canvas::Wide::start(true);
    if crate::visuals::get_config(db).local_ai_enabled {
        crate::visuals::ensure_image_engine(ws).await;
    }
    crate::tuning::load(db);
    let (p, so_far, o) = write_chapter(db, ws, &nov, n).await?;
    let mut film = p.clone();
    // the project carries the chapter in its title; on screen the title is the novel's
    film.title = nov.title.clone();
    let (critic, critic_provider) = crate::critic::review(db, ws, crate::critic::Kind::Novel, &format!("{} · {}", nov.title, o.title), &p.text()).await;
    let draft = ScriptDraft {
        scenes: vec![],
        critic,
        writer: "sala de novelas".into(),
        critic_provider,
        rewrites: 0,
        skill: Some(json!({ "id": "biblia-novelas", "name": "biblia-novelas", "version": "1.0", "rev": 0, "candidate": false, "format": "Capítulo de novela" })),
    };
    let (mut proj, drawn) = crate::play::finish(db, ws, &film, &nov.title, &o.title, draft, json!({ "novel_id": novel_id, "chapter": n })).await?;
    for (s, f) in film.sets.iter().zip(&drawn) {
        crate::comedy::keep_set(ws, novel_id, &s.name, f.as_deref());
    }
    let title = format!("{} | Capítulo {n}: {}", nov.title, o.title);
    // what happened, for the writers of the next chapter
    let recap = ask(
        db,
        ws,
        "scriptwriter",
        TaskKind::Light,
        "Resumes capítulos de una novela para el siguiente guionista. Solo hechos: quién hizo o supo qué. Responde SOLO JSON.".into(),
        format!("CAPÍTULO {n}: {}\nFINAL DEL CAPÍTULO:\n{so_far}\nResume en 2 frases, incluido cómo terminó.", o.what),
        json!({ "type": "object", "required": ["resumen"], "properties": { "resumen": { "type": "string", "maxLength": 380 } } }),
    )
    .await
    .map(|(j, _)| tidy_line(j["resumen"].as_str().unwrap_or("")))
    .filter(|r| r.len() > 20)
    .unwrap_or_else(|| format!("{} {}", o.what, o.hook));
    {
        let conn = db.lock().unwrap();
        conn.execute("UPDATE projects SET title = ?2 WHERE id = ?1", params![proj.id, title])?;
        conn.execute("UPDATE novel_chapters SET project_id = ?3, status = 'lista', recap = ?4 WHERE novel_id = ?1 AND n = ?2", params![novel_id, n as i64, proj.id, recap])?;
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM novel_chapters WHERE novel_id = ?1 AND status <> 'lista'", [novel_id], |r| r.get(0)).unwrap_or(1);
        if left == 0 {
            conn.execute("UPDATE novels SET status = 'terminada' WHERE id = ?1", [novel_id])?;
        }
    }
    proj.title = title;
    Ok(proj)
}

/// The chapter that comes next in a novel.
pub fn next_chapter(db: &DbPool, novel_id: &str) -> Option<usize> {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT MIN(n) FROM novel_chapters WHERE novel_id = ?1 AND status <> 'lista'", [novel_id], |r| r.get::<_, Option<i64>>(0)).optional().ok().flatten().flatten().map(|n| n as usize)
}

/// A chapter whose video was removed is told again.
pub fn reopen(db: &DbPool, novel_id: &str, n: i64) {
    let conn = db.lock().unwrap();
    let _ = conn.execute("UPDATE novel_chapters SET status = 'pendiente', project_id = '' WHERE novel_id = ?1 AND n = ?2", params![novel_id, n]);
    let _ = conn.execute("UPDATE novels SET status = 'en_produccion' WHERE id = ?1 AND status = 'terminada'", [novel_id]);
}

#[cfg(test)]
mod concept_tests {
    use super::*;

    /// Writes a chapter of a novel of a real data folder without filming it (needs Ollama):
    /// ORIVON_TEST_DATA=<folder> cargo test -p orivon-core --lib real_chapter -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_chapter() {
        let ws = std::path::PathBuf::from(std::env::var("ORIVON_TEST_DATA").unwrap());
        let db = crate::db::open_database(&ws.join("orivon.db")).unwrap();
        crate::local_llm::refresh_writer(false).await;
        let nov = current(&db).unwrap();
        let (p, _, o) = write_chapter(&db, &ws, &nov, 1).await.unwrap();
        println!("{} · {} >> {}\nNARRADOR: {}\n{}", nov.title, o.title, o.hook, p.title_voice, p.text());
    }

    #[test]
    fn the_young_look_young_and_the_boss_wears_the_suit() {
        let c = |name: &str, kind: &str, age: u32, role: &str| Character { name: name.into(), kind: kind.into(), age, role: role.into(), ..Default::default() };
        let who = [c("Mateo", "hombre", 24, "protagonista"), c("Inés", "mujer", 52, "familia"), c("Julián", "hombre", 55, "villano"), c("Elena", "mujer", 23, "amor")];
        let old = |a: &Actor| a.hair_color == [150, 150, 158];
        for seed in 1..60u64 {
            let cast = dressed(crate::comedy::new_cast(&who.iter().map(|p| Person { nombre: p.name.clone(), tipo: p.kind.clone() }).collect::<Vec<_>>(), seed * 7919, true), &who);
            assert_eq!(cast.iter().map(old).collect::<Vec<_>>(), [false, true, true, false]);
            assert!(!["bigote", "barba"].contains(&cast[0].extra.as_str()) && cast[0].outfit != "traje" && cast[2].outfit == "traje");
        }
    }

    #[test]
    fn the_corner_never_shows_the_mood_of_the_scene() {
        assert_eq!(scene_caption("Tensión", "Oficina del puerto", true), "Oficina del puerto");
        assert_eq!(scene_caption("Clímax", "Oficina del puerto", false), "");
        assert_eq!(scene_caption("Esa misma noche", "Oficina del puerto", false), "Esa misma noche");
        assert_eq!(scene_caption("Al día siguiente / tensión", "Muelle", true), "Al día siguiente");
    }

    #[test]
    fn a_chapter_ends_in_something_seen() {
        let what = "Elena observa desde la colina. Ella se quita el velo y entra a La Casa Grande como una extraña.";
        assert_eq!(seen_hook("La fórmula de 'Ruptura Definitiva' .", what), "Ella se quita el velo y entra a La Casa Grande como una extraña.");
        assert_eq!(seen_hook("Cambio de estado: Traición/Descubrimiento.", what), "Ella se quita el velo y entra a La Casa Grande como una extraña.");
        assert_eq!(seen_hook("Cambio de estado: El héroe se sacrifica. Don Rodrigo le entrega a Elena una llave pequeña.", what), "El héroe se sacrifica. Don Rodrigo le entrega a Elena una llave pequeña.");
        assert_eq!(seen_hook("Una puerta se abre: es Julián.", what), "Una puerta se abre: es Julián.");
    }

    #[test]
    fn a_novel_has_one_hero_and_nobody_twice() {
        let c = json!({ "titulo": "Cosecha", "personajes": [
            { "nombre": "Elena (La Impostora", "sexo": "hombre", "edad": 28, "papel": "protagonista" }, { "nombre": "Julián", "sexo": "hombre", "edad": 31, "papel": "amor" },
            { "nombre": "Don Rodrigo", "sexo": "hombre", "edad": 66, "papel": "villano" }, { "nombre": "Don Rodrigo", "sexo": "hombre", "edad": 66, "papel": "villano" }, { "nombre": "Sofía", "sexo": "mujer", "edad": 9, "papel": "protagonista" }] });
        let p = concept_problems(&c, &[]);
        assert!(p.iter().any(|x| x.contains("mismo nombre")) && p.iter().any(|x| x.contains("solo puede haber un villano")), "{p:?}");
        let who = people(&c);
        assert_eq!(who.iter().map(|x| (x.name.as_str(), x.kind.as_str(), x.role.as_str())).collect::<Vec<_>>(), [("Elena", "mujer", "protagonista"), ("Julián", "hombre", "amor"), ("Don Rodrigo", "abuelo", "villano"), ("Sofía", "nina", "aliado")]);
    }
}
