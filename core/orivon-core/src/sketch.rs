//! Animated comedy sketches (skill "biblia-sketches"): two characters talk, there is no narrator,
//! the joke lands on the last line and an awkward silence closes it.
//!
//! A comedy writer proposes several different jokes, a critic keeps the one that is understood and
//! surprises, a stage director casts it (people, place, faces, gestures) and the puppets of `toon`
//! perform it with the recorded voices: every mouth moves with its own line.

use crate::audio::SpokenLine;
use crate::brain::{BrainRequest, TaskKind};
use crate::db::DbPool;
use crate::production::{ProductionProject, SceneSpec, ScriptDraft, VoiceTake};
use crate::toon::{self, Act, Actor, Mouth};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    /// 0 = first character, 1 = second
    pub who: usize,
    pub text: String,
    pub mood: String,
    pub pose: String,
    /// English description of an object shown alone while the line is said; empty = the speaker.
    pub object: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sketch {
    pub mechanism: String,
    pub cast: Vec<Actor>,
    /// English descriptions of where each one is (the same text = the same room).
    pub places: Vec<String>,
    /// The first shot shows both of them.
    pub together: bool,
    pub lines: Vec<Line>,
    /// Who is left with the awkward face, and whether the other one laughs.
    pub victim: usize,
    pub laugh: bool,
    pub seed: u64,
}

const MECHANISMS: [(&str, &str); 6] = [
    ("promesa engañosa", "A presume un logro increíble, B pregunta cómo, A da la causa real, ridícula y cotidiana"),
    ("literalidad", "A usa una expresión común y B, que la tomó al pie de la letra, ya hizo algo absurdo"),
    ("magnitud que se voltea", "aceptan una equivalencia (para ti X es Y); A intenta aprovecharla y B se la cobra"),
    ("doble sentido", "una frase inocente se entiende de otra manera con la última línea"),
    ("confesión sin querer", "alguien se defiende o halaga y, sin darse cuenta, se delata"),
    ("la lógica del otro en su contra", "A pone una regla y B la cumple hasta donde a A no le conviene"),
];

fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
}

fn plain(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'á' => 'a', 'é' => 'e', 'í' => 'i', 'ó' => 'o', 'ú' | 'ü' => 'u', c if c.is_alphanumeric() => c, _ => ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Jokes everybody knows or that belong to the reference videos: never told again.
const KNOWN: [&str; 9] = [
    "perder 500 calorias", "se me cayo mi hamburguesa", "un millon de años", "hija del helicoptero", "poquito mas", "la otra no sabe cocinar", "tu papa esta en casa", "se me perdio el cargador", "le echaste un ojo a la sopa",
];

/// Problems that make a joke unusable (empty = fine).
pub fn problems(lines: &[Line]) -> Vec<String> {
    let mut p = Vec::new();
    let total: usize = lines.iter().map(|l| words(&l.text)).sum();
    if !(2..=9).contains(&lines.len()) {
        p.push(format!("{} turnos (2 a 9)", lines.len()));
    }
    if !(8..=70).contains(&total) {
        p.push(format!("{total} palabras (16 a 65)"));
    }
    if lines.iter().any(|l| words(&l.text) > 20) {
        p.push("un turno demasiado largo".into());
    }
    if lines.last().map(|l| words(&l.text) > 13).unwrap_or(true) {
        p.push("el remate es largo".into());
    }
    if lines.windows(2).filter(|w| w[0].who == w[1].who).count() > 1 || !lines.iter().any(|l| l.who == 0) || !lines.iter().any(|l| l.who == 1) {
        p.push("no es un diálogo de dos".into());
    }
    let all = plain(&lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" "));
    if KNOWN.iter().any(|k| all.contains(k)) {
        p.push("es un chiste ya contado".into());
    }
    if ["puta", "mierda", "negro de", "maricon", "retrasad", "violar", "suicid", "cancer", "nazi"].iter().any(|k| all.contains(k)) {
        p.push("lenguaje no apto".into());
    }
    p
}

fn parse_lines(v: &Value) -> Vec<Line> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| {
                    let text = crate::skill_check::stray_capitals(crate::skill_check::strip_directions(&crate::auditors::latin(l["texto"].as_str()?)).trim().trim_matches('"'));
                    let who = (l["quien"].as_str()?.trim() == "B") as usize;
                    (words(&text) > 0).then(|| Line { who, text, ..Default::default() })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Last lines of the latest sketches, so the writer does not repeat a joke.
/// Mechanism and couple of the latest sketches (newest first): the next one uses others.
fn lately(db: &DbPool) -> Vec<(String, String)> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT COALESCE(json_extract(script_json, '$.skill.sketch.mechanism'), ''), COALESCE(json_extract(script_json, '$.look.hero'), '') FROM projects WHERE json_extract(script_json, '$.skill.id') = ?1 ORDER BY created_at DESC LIMIT 3")
        .and_then(|mut st| st.query_map([crate::skills::SKETCH_ID], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default()
}

/// A new joke that opens like one already told ("Jefe, para mí un minuto…") sounds like the same video.
fn opens_the_same(a: &str, b: &str) -> bool {
    let first = |s: &str| plain(s.split(" / ").next().unwrap_or(""));
    let (x, y) = (first(a), first(b));
    let head = |s: &str| s.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
    (head(&x) == head(&y) && x.split_whitespace().count() > 2) || crate::knowledge::same_rule(&x, &y)
}

fn told(db: &DbPool) -> Vec<String> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT script_json FROM projects WHERE json_extract(script_json, '$.skill.id') = ?1 ORDER BY created_at DESC LIMIT 14")
        .and_then(|mut st| st.query_map([crate::skills::SKETCH_ID], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .iter()
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .filter_map(|j| j.pointer("/skill/sketch/lines").and_then(|l| l.as_array()).map(|l| l.iter().filter_map(|x| x["text"].as_str()).collect::<Vec<_>>().join(" / ")))
        .collect()
}

struct Written {
    /// Title that fits the joke; None keeps the topic of the day.
    name: Option<String>,
    lines: Vec<Line>,
    mechanism: String,
    writer: String,
    critic: Option<Value>,
    critic_by: Option<String>,
    tried: usize,
}

/// Several jokes with different mechanisms, and a critic who picks one.
async fn write(db: &DbPool, ws: &Path, title: &str, pillar: &str, notes: Option<&str>, seed: u64) -> Result<Written> {
    let line = json!({ "type": "object", "required": ["quien", "texto"], "properties": { "quien": { "type": "string", "enum": ["A", "B"] }, "texto": { "type": "string", "minLength": 2, "maxLength": 95 } } });
    let one = json!({ "type": "object", "required": ["quienes", "malentendido", "lineas"], "properties": {
        "quienes": { "type": "string", "maxLength": 80 }, "malentendido": { "type": "string", "maxLength": 160 }, "lineas": { "type": "array", "minItems": 3, "maxItems": 7, "items": line } } });
    let before = told(db);
    let last = lately(db);
    // the mechanisms of the last three sketches rest
    let fresh: Vec<&(&str, &str)> = MECHANISMS.iter().filter(|m| !last.iter().any(|l| l.0 == m.0)).collect();
    let couples: Vec<&str> = last.iter().map(|l| l.1.as_str()).filter(|c| !c.is_empty()).collect();
    let mut reserve: Vec<(Vec<Line>, String, String)> = Vec::new();
    let mut pool: Vec<(Vec<Line>, String, String)> = Vec::new();
    let mut writer = String::new();
    for round in 0..3usize {
        if crate::operation::cancel_requested() || pool.len() >= 8 {
            break;
        }
        crate::operation::stage("Guion", &format!("Guionista de comedia: {} chistes escritos", pool.len()));
        let picks: Vec<&(&str, &str)> = (0..3).map(|k| fresh[(seed as usize + round * 3 + k) % fresh.len()]).collect();
        // only what helps to be funny: the rules of the skill and what the owner liked or disliked
        let system = format!(
            "Eres el mejor guionista de comedia corta en español latino: escribes como en una charla real, con mala leche inocente. Sketches de 12 segundos entre DOS personajes.\n\
             CÓMO SE CONSTRUYE (piénsalo en este orden):\n\
             1. Una situación que todos han vivido (pareja, mamá, jefe, suegra, vecino, doctor, mesero, taxi, escuela, dinero, celular).\n\
             2. Una frase que se puede entender de DOS maneras. El público entiende la normal.\n\
             3. La ÚLTIMA línea (2 a 8 palabras) demuestra que era la otra. Es concreta: nombra una cosa, una persona o un hecho. No es una opinión, ni un insulto, ni una moraleja.\n\
             4. Nadie se ríe ni explica. Cada línea responde de verdad a la anterior.\n\
             EJEMPLOS DE CALIDAD (mecánica, no los copies):\n\
             A: Llevo tres semanas sin discutir con mi esposa. / B: ¿Cuál es el secreto? / A: Se me perdió el cargador.\n\
             A: Doctor, ¿es grave? / B: Siéntese. / A: ¿Tan mal estoy? / B: No, es que me tapa la tele.\n\
             A: Mañana empiezo la dieta más estricta de mi vida. / B: ¿Y qué vas a dejar? / A: Las mentiras.\n\
             A: Mi amor, este mes ahorré la mitad del sueldo. / B: ¡Qué orgullo! ¿Dónde está? / A: En la caja de la tele nueva.\n\
             A: Hijo, ¿por qué llegas tan tarde de la escuela? / B: Por el letrero. / A: ¿Cuál letrero? / B: El de «Despacio, escuela».\n\
             ERRORES QUE LO ARRUINAN: responder sin lógica, que los dos entiendan lo mismo, hablar de ciencia o de datos, frases de libro, chistes que solo son un juego con una palabra.{}{}",
            crate::skills::rules_for_auditor(db, TaskKind::Critic),
            if before.is_empty() { String::new() } else { format!("\nYA CONTADOS, no los repitas ni te parezcas:\n- {}", before.join("\n- ")) }
        );
        let prompt = format!(
            "El video de hoy va de «{title}» ({pillar}): toma de ahí solo el mundo o los objetos (playa, sueldo, sueño, comida…), nunca la explicación. \
             Escribe 3 sketches DISTINTOS, cada uno con personajes y situación diferentes, uno por mecanismo:\n{}\n{}{}\
             Devuelve SOLO JSON {{\"sketches\":[{{\"quienes\":\"quiénes son A y B\",\"malentendido\":\"...\",\"lineas\":[{{\"quien\":\"A\",\"texto\":\"...\"}}]}}]}}",
            picks.iter().enumerate().map(|(i, (n, h))| format!("{}. {n}: {h}", i + 1)).collect::<Vec<_>>().join("\n"),
            if couples.is_empty() { String::new() } else { format!("Estas parejas ya salieron hace poco, usa otras: {}.\n", couples.join("; ")) },
            notes.filter(|n| !n.trim().is_empty()).map(|n| format!("Notas del director (úsalas solo si ayudan):\n{}\n", n.chars().take(700).collect::<String>())).unwrap_or_default()
        );
        let r = crate::brain::think(
            db,
            ws,
            BrainRequest {
                agent_id: "comedy_writer".into(),
                task: TaskKind::Script,
                system,
                prompt,
                want_json: true,
                schema: Some(json!({ "type": "object", "required": ["sketches"], "properties": { "sketches": { "type": "array", "minItems": 3, "maxItems": 3, "items": one } } })),
            },
        )
        .await;
        if !r.ok {
            continue;
        }
        writer = format!("{}:{}", r.provider, r.model);
        let Some(j) = crate::brain::extract_json(&r.content) else { continue };
        for (i, s) in j["sketches"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            let lines = parse_lines(&s["lineas"]);
            let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" / ");
            if problems(&lines).is_empty() && !before.iter().any(|b| crate::knowledge::same_rule(b, &text)) {
                let list = if before.iter().any(|b| opens_the_same(b, &text)) { &mut reserve } else { &mut pool };
                list.push((lines, picks.get(i).map(|p| p.0).unwrap_or("").to_string(), s["malentendido"].as_str().unwrap_or("").to_string()));
            }
        }
    }
    if pool.is_empty() {
        pool = reserve;
    }
    anyhow::ensure!(!pool.is_empty(), "el guionista no entregó ningún sketch utilizable");
    // the critic reads them as the public does: without the explanation
    crate::operation::stage("Guion", &format!("Crítico: elige el mejor de {} chistes", pool.len()));
    let listing: String = pool
        .iter()
        .enumerate()
        .map(|(i, (l, _, _))| format!("CHISTE {}\n{}\n\n", i + 1, l.iter().map(|x| format!("{}: {}", if x.who == 0 { "A" } else { "B" }, x.text)).collect::<Vec<_>>().join("\n")))
        .collect();
    let item = json!({ "type": "object", "required": ["n", "ultima_linea", "que_se_entiende", "claridad", "sorpresa", "gracia", "titulo"], "properties": {
        "n": { "type": "integer" }, "ultima_linea": { "type": "string", "maxLength": 95 }, "que_se_entiende": { "type": "string", "maxLength": 160 }, "claridad": { "type": "integer" }, "sorpresa": { "type": "integer" }, "gracia": { "type": "integer" }, "titulo": { "type": "string", "maxLength": 60 } } });
    let r = crate::brain::think(
        db,
        ws,
        BrainRequest {
            agent_id: "av_evaluator".into(),
            task: TaskKind::Critic,
            system: "Eres un público difícil y buen crítico de comedia. Lees chistes en forma de diálogo. Para cada uno copia su última línea en «ultima_linea», explica después en «que_se_entiende» cuál es el giro \
                     (si no hay giro o no tiene lógica, dilo) y después puntúa de 0 a 10: claridad (se entiende a la primera), sorpresa (la última línea cambia el sentido) y gracia. \
                     Un diálogo normal sin giro no pasa de 3 en sorpresa. Usa toda la escala; un 9 es excepcional. En «titulo» pon el título del video: de 3 a 7 palabras, en español natural, que nombre la situación y dé curiosidad SIN contar el final. Responde SOLO JSON {\"chistes\":[…]}."
                .into(),
            prompt: listing,
            want_json: true,
            schema: Some(json!({ "type": "object", "required": ["chistes"], "properties": { "chistes": { "type": "array", "minItems": pool.len(), "maxItems": pool.len(), "items": item } } })),
        },
    )
    .await;
    let mut best = (0usize, -1.0f64, None::<Value>);
    let mut name = String::new();
    if let Some(j) = r.ok.then(|| crate::brain::extract_json(&r.content)).flatten() {
        for (k, c) in j["chistes"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            // found by its own words: models number from 0, from 1 or skip one, and the wrong joke was filmed
            let Some(n) = which_joke(&pool, c["ultima_linea"].as_str().unwrap_or(""), c["n"].as_u64().unwrap_or(k as u64 + 1) as usize) else { continue };
            let g = |f: &str| c[f].as_f64().unwrap_or(0.0).clamp(0.0, 10.0);
            let total = 0.35 * g("claridad") + 0.30 * g("sorpresa") + 0.35 * g("gracia");
            if n < pool.len() && total > best.1 {
                name = c["titulo"].as_str().map(crate::auditors::latin).unwrap_or_default().trim_matches(['"', '«', '»', '.', ' ']).to_string();
                best = (
                    n,
                    total,
                    Some(json!({ "score": (total * 10.0).round(), "hook": g("claridad"), "clarity": g("claridad"), "retention": g("sorpresa"), "humor": g("gracia"), "accuracy_risk": "low",
                        "issues": if g("gracia") < 6.0 { vec![format!("Chiste flojo: {}", c["que_se_entiende"].as_str().unwrap_or(""))] } else { vec![] }, "fixes": [] })),
                );
            }
        }
    }
    if std::env::var("ORIVON_LAB_TITLES").is_ok() {
        println!("{}", listing_debug(&pool));
    }
    let tried = pool.len();
    let (lines, mechanism, _) = pool.swap_remove(best.0);
    // a title about the joke that is told; one that gives the ending away is not used
    let ending = lines.last().map(|l| l.text.to_lowercase()).unwrap_or_default();
    let spoils = name.to_lowercase().split_whitespace().any(|w| w.chars().count() > 4 && ending.contains(w.trim_matches(|c: char| !c.is_alphanumeric())));
    let name = (!spoils && (2..=9).contains(&name.split_whitespace().count())).then(|| crate::skill_check::stray_capitals(&name));
    Ok(Written { name, lines, mechanism, writer, critic_by: best.2.is_some().then(|| format!("{}:{}", r.provider, r.model)), critic: best.2, tried })
}

/// Joke the critic is talking about: the one whose last line it copied, or else its number (from 1).
fn which_joke(pool: &[(Vec<Line>, String, String)], last: &str, n: usize) -> Option<usize> {
    let said: Vec<String> = plain(last).split_whitespace().map(String::from).collect();
    let score = |l: &[Line]| -> f64 {
        let end: Vec<String> = l.last().map(|x| plain(&x.text).split_whitespace().map(String::from).collect()).unwrap_or_default();
        let hit = end.iter().filter(|w| said.contains(w)).count() as f64;
        hit / end.len().max(said.len()).max(1) as f64
    };
    let best = pool.iter().enumerate().map(|(i, p)| (i, score(&p.0))).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
    if best.1 >= 0.6 { Some(best.0) } else { (1..=pool.len()).contains(&n).then(|| n - 1) }
}

fn listing_debug(pool: &[(Vec<Line>, String, String)]) -> String {
    pool.iter().map(|(l, m, _)| format!("   · [{m}] {}", l.iter().map(|x| x.text.as_str()).collect::<Vec<_>>().join(" / "))).collect::<Vec<_>>().join("\n")
}

fn pick<T: Clone>(v: &[T], n: u64) -> T {
    v[(n % v.len() as u64) as usize].clone()
}

/// A character of that kind that does not look like the recent ones.
pub fn random_actor(kind: &str, r: &mut impl FnMut() -> u64) -> Actor {
    let female = matches!(kind, "mujer" | "nina" | "abuela");
    let old = kind.starts_with("abuel");
    let hairs: &[&str] = match kind {
        "hombre" => &["corto", "flequillo", "rulos", "cresta", "calvo"],
        "nino" => &["corto", "flequillo", "rulos", "cresta"],
        "abuelo" => &["calvo", "corto"],
        "abuela" => &["mono", "rulos", "bob"],
        _ => &["bob", "coleta", "mono", "largo", "rulos"],
    };
    let outfits: &[&str] = match kind {
        "mujer" => &["camiseta", "vestido", "camisa", "sudadera"],
        "nina" => &["camiseta", "vestido", "sudadera"],
        "abuela" => &["vestido", "delantal", "camisa"],
        "hombre" => &["camiseta", "camisa", "sudadera", "traje"],
        "abuelo" => &["camisa", "sudadera"],
        _ => &["camiseta", "sudadera"],
    };
    let extras: &[&str] = match kind {
        "hombre" => &["", "lentes", "barba", "bigote", "gorra"],
        "abuelo" => &["bigote", "lentes", "barba"],
        "abuela" => &["lentes", "aretes"],
        "mujer" => &["aretes", "lentes", "aretes"],
        "nino" => &["", "lentes", "gorra"],
        "nina" => &["", "lentes"],
        _ => &[""],
    };
    Actor {
        name: String::new(),
        kind: kind.into(),
        skin: pick(&toon::SKINS, r()),
        hair: pick(hairs, r()).into(),
        hair_color: if old { [206, 206, 214] } else if kind == "robot" { pick(&[[168, 180, 198], [214, 150, 90], [130, 176, 160]], r()) } else {
            // children have no grey hair
            let grey = |c: &[u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap() < 26 && c[0] > 90;
            let v: Vec<[u8; 3]> = toon::HAIR_COLORS.iter().filter(|c| !kind.starts_with("nin") || !grey(c)).copied().collect();
            pick(&v, r())
        },
        top: pick(&toon::TOPS, r()),
        pants: pick(&toon::PANTS, r()),
        outfit: pick(outfits, r()).into(),
        extra: pick(extras, r()).into(),
        head: 0.92 + (r() % 100) as f32 / 100.0 * if female { 0.10 } else { 0.18 },
    }
}

/// The stage director: who they are, where, and the face and gesture of every line.
async fn stage(db: &DbPool, ws: &Path, title: &str, w: &Written, seed: u64) -> Sketch {
    let mut state = seed | 1;
    let mut r = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state >> 3
    };
    let act = json!({ "type": "object", "required": ["cara", "gesto", "objeto"], "properties": {
        "cara": { "type": "string", "enum": toon::MOODS }, "gesto": { "type": "string", "enum": toon::POSES }, "objeto": { "type": "string", "maxLength": 80 } } });
    let who = json!({ "type": "object", "required": ["tipo", "nombre"], "properties": { "tipo": { "type": "string", "enum": toon::KINDS }, "nombre": { "type": "string", "maxLength": 24 } } });
    let n = w.lines.len();
    let resp = crate::brain::think(
        db,
        ws,
        BrainRequest {
            agent_id: "art_director".into(),
            task: TaskKind::Light,
            system: "Diriges un sketch animado de dos personajes. Decide quiénes son (según lo que se dicen: mamá, jefe, nieta…), dónde están y la actuación de cada línea.\n\
                     - lugar_a y lugar_b: EN INGLÉS, un lugar cotidiano concreto CON tres muebles u objetos (\"a family kitchen with a fridge, blue cupboards and a window\"). El MISMO texto si están juntos; distinto si hablan por teléfono o están en sitios diferentes.\n\
                     - juntos: true si están en el mismo sitio.\n\
                     - cara: la emoción de quien habla en esa línea. gesto: telefono si habla por teléfono; cara = se tapa la cara con la mano; senala = apunta; abiertos = brazos abiertos.\n\
                     - objeto: EN INGLÉS y solo si ESA línea dice un objeto concreto que da risa ver solo: es la cosa nombrada, traducida, nunca otra (\"a burnt pizza\"); vacío en las demás. Máximo 1 en todo el sketch.\n\
                     - victima: quién queda con la cara incómoda al final (A o B). rie: true si el otro se ríe de él.\n\
                     Responde SOLO JSON."
                .into(),
            prompt: format!("Tema: {title}\n{}", w.lines.iter().enumerate().map(|(i, l)| format!("{}. {}: {}", i + 1, if l.who == 0 { "A" } else { "B" }, l.text)).collect::<Vec<_>>().join("\n")),
            want_json: true,
            schema: Some(json!({ "type": "object", "required": ["a", "b", "lugar_a", "lugar_b", "juntos", "lineas", "victima", "rie"], "properties": {
                "a": who, "b": who, "lugar_a": { "type": "string", "minLength": 20, "maxLength": 120 }, "lugar_b": { "type": "string", "minLength": 20, "maxLength": 120 }, "juntos": { "type": "boolean" },
                "lineas": { "type": "array", "minItems": n, "maxItems": n, "items": act }, "victima": { "type": "string", "enum": ["A", "B"] }, "rie": { "type": "boolean" } } })),
        },
    )
    .await;
    let j = resp.ok.then(|| crate::brain::extract_json(&resp.content)).flatten().unwrap_or_default();
    let kind = |k: &str, d: &str| {
        let t = j[k]["tipo"].as_str().filter(|t| toon::KINDS.contains(t)).unwrap_or(d);
        // an employee, a doctor or a waiter is never a child
        let role = plain(j[k]["nombre"].as_str().unwrap_or(""));
        let grown = ["emplead", "jef", "doctor", "paciente", "meser", "client", "vecin", "espos", "novi", "suegr", "mama", "papa", "taxista", "profesor", "maestr", "medic", "vendedor"].iter().any(|w| role.starts_with(w));
        if t.starts_with("nin") && grown { d } else { t }.to_string()
    };
    let (ka, kb) = (kind("a", "hombre"), kind("b", "mujer"));
    let mut a = random_actor(&ka, &mut r);
    let mut b = random_actor(&kb, &mut r);
    // told apart at a glance: different clothes, hair and colours
    for _ in 0..12 {
        if a.top != b.top && a.hair_color != b.hair_color && (a.hair != b.hair || a.kind != b.kind) {
            break;
        }
        b = random_actor(&kb, &mut r);
    }
    a.name = j["a"]["nombre"].as_str().unwrap_or("A").into();
    b.name = j["b"]["nombre"].as_str().unwrap_or("B").into();
    let place = |k: &str| crate::visuals::clean_ai_prompt(j[k].as_str().unwrap_or("")).chars().take(120).collect::<String>();
    let fallback = pick(&["a cosy living room with a blue sofa, a floor lamp and a window", "a family kitchen with a fridge, blue cupboards and a window", "a small office with a desk, a computer and a plant", "a street in front of a bakery with an awning and a tree"], r()).to_string();
    let mut places = vec![place("lugar_a"), place("lugar_b")];
    for p in places.iter_mut() {
        if p.len() < 6 {
            *p = fallback.clone();
        }
    }
    let on_phone = (0..n).any(|i| j["lineas"][i]["gesto"] == "telefono");
    let together = j["juntos"].as_bool().unwrap_or(true) && !on_phone;
    if together {
        places[1] = places[0].clone();
    }
    let mut lines = w.lines.clone();
    let mut objects = 0;
    for (i, l) in lines.iter_mut().enumerate() {
        let o = &j["lineas"][i];
        l.mood = o["cara"].as_str().filter(|m| toon::MOODS.contains(m)).unwrap_or("normal").into();
        l.pose = o["gesto"].as_str().filter(|p| toon::POSES.contains(p)).unwrap_or("cadera").into();
        // nobody laughs or covers the face while speaking the line: the joke would be told early
        if matches!(l.mood.as_str(), "risa") {
            l.mood = "feliz".into();
        }
        if l.pose == "cara" {
            l.pose = "cadera".into();
        }
        if on_phone && !together {
            l.pose = "telefono".into();
        }
        let obj = o["objeto"].as_str().unwrap_or("").trim().to_string();
        // an English noun phrase, not the word "empty" in some language
        let real = obj.is_ascii() && obj.contains(' ') && !["empty", "none", "nothing", "vac", "ning", "no object", "n/a"].iter().any(|b| obj.to_lowercase().starts_with(b));
        if real && objects == 0 && i > 0 {
            l.object = crate::visuals::clean_ai_prompt(&obj);
            objects += 1;
        }
    }
    let last = lines.last().map(|l| l.who).unwrap_or(1);
    let victim = match j["victima"].as_str() {
        Some("A") => 0,
        Some("B") => 1,
        _ => 1 - last,
    };
    Sketch { mechanism: w.mechanism.clone(), cast: vec![a, b], places, together, lines, victim, laugh: j["rie"].as_bool().unwrap_or(false), seed }
}

/// Voice of each character: (pitch, own cloned voice, Piper voice).
fn voices(cast: &[Actor]) -> [(f64, bool, &'static str); 2] {
    const MALE: &str = "es_MX-ald-medium";
    const FEMALE: &str = "es_MX-claude-high";
    // (cloned, pitch of the clone, pitch of Piper, Piper voice)
    let of = |k: &str| -> (bool, f64, f64, &'static str) { match k {
        "mujer" => (false, 1.65, 1.10, FEMALE),
        "nina" => (false, 1.90, 1.42, FEMALE),
        "abuela" => (false, 1.45, 0.96, FEMALE),
        "nino" => (true, 1.62, 1.50, MALE),
        "abuelo" => (true, 0.94, 0.88, MALE),
        "robot" => (true, 1.30, 1.24, MALE),
        _ => (true, 1.06, 1.00, MALE),
    } };
    let (a, b) = (of(&cast[0].kind), of(&cast[1].kind));
    let mut out: [(f64, bool, &'static str); 2] = [(if a.0 { a.1 } else { a.2 }, a.0, a.3), (if b.0 { b.1 } else { b.2 }, b.0, b.3)];
    // the second one is always clearly higher or lower than the first
    if out[0].1 == out[1].1 && out[0].2 == out[1].2 && (out[0].0 / out[1].0 - 1.0).abs() < 0.20 {
        // an old man stays the deeper one
        if out[1].0 < out[0].0 {
            out[0].0 *= 1.25;
        } else {
            out[1].0 *= 1.30;
        }
    }
    out
}

/// The lines as they are recorded: the pause grows before the punchline, and the silence at the end
/// is one more "line".
fn spoken(sk: &Sketch, reaction: f64, pauses: f64) -> Vec<SpokenLine> {
    let v = voices(&sk.cast);
    let n = sk.lines.len();
    let mut out: Vec<SpokenLine> = sk
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let gap = if i + 2 == n { 0.52 } else if i + 1 == n { 0.10 } else { 0.24 };
            let (pitch, own, piper) = v[l.who];
            SpokenLine {
                pitch,
                exaggeration: match l.mood.as_str() { "enojo" | "sorpresa" => 0.75, "orgullo" | "feliz" => 0.65, _ => 0.55 },
                piper_voice: piper.into(),
                own_voice: own,
                ..SpokenLine::new(&l.text, (gap * pauses).min(0.7))
            }
        })
        .collect();
    let mut silence = SpokenLine::new("", if sk.laugh { reaction * 0.62 } else { reaction });
    silence.sfx = "grillos".into();
    out.push(silence);
    if sk.laugh {
        out.push(SpokenLine::new("", reaction * 0.38));
    }
    out
}

/// Pictures of the episode: a room per place and the object shown alone.
#[derive(Default)]
struct Art {
    rooms: [Option<PathBuf>; 2],
    objects: Vec<Option<PathBuf>>,
}

async fn draw_art(db: &DbPool, ws: &Path, sk: &Sketch, dir: &Path, notes: &mut Vec<String>) -> Art {
    let mut art = Art { objects: vec![None; sk.lines.len()], ..Default::default() };
    let cfg = crate::visuals::get_config(db);
    if !cfg.enabled || !cfg.local_ai_enabled || !crate::visuals::local_ai_ready(ws) {
        notes.push("sketch: decorado dibujado por la app (sin generador de imágenes)".into());
        return art;
    }
    let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
    const LOOK: &str = "2D animated TV comedy style, thick clean dark outlines, flat colours with simple two-tone shading, bright friendly palette, simple shapes";
    for k in 0..2 {
        if k == 1 && sk.places[1] == sk.places[0] {
            art.rooms[1] = art.rooms[0].clone();
            break;
        }
        crate::operation::stage("Escenas", &format!("Dibujando el decorado {}", k + 1));
        let out = dir.join(format!("lugar_{}.png", k + 1));
        if out.exists() {
            art.rooms[k] = Some(out); // a re-render keeps its sets
            continue;
        }
        let p = format!("{} view of {}, eye level, wide angle, furniture along the back, floor in the foreground, an empty quiet place. {LOOK}.", if outside(&sk.places[k]) { "Street" } else { "Interior" }, sk.places[k]);
        match crate::visuals::run_sd(ws, &p, &out, sk.seed % 900_000 + k as u64 * 17, cfg.ai_steps, vram).await {
            Ok(()) => art.rooms[k] = Some(out),
            Err(e) => notes.push(format!("sketch: el decorado {} falló ({e})", k + 1)),
        }
    }
    for (i, l) in sk.lines.iter().enumerate().filter(|(_, l)| !l.object.is_empty()) {
        if crate::operation::cancel_requested() {
            break;
        }
        crate::operation::stage("Escenas", "Dibujando el objeto del chiste");
        let out = dir.join(format!("objeto_{}.png", i + 1));
        if out.exists() {
            art.objects[i] = Some(out);
            continue;
        }
        let p = format!("Flat 2D cartoon illustration of {}, single object, thick clean black outlines, flat bright colours with two-tone shading, centred with generous empty margin on a plain pure white background. Its surfaces are blank.", l.object);
        if crate::visuals::run_sd(ws, &p, &out, sk.seed % 900_000 + 300 + i as u64, cfg.ai_steps, vram).await.is_ok() {
            art.objects[i] = Some(out);
        }
    }
    art
}

/// Mouth at a moment of a line: the letter being said, held for three frames like real animation,
/// and closed when the voice is quiet.
pub(crate) fn mouth_at(text: &str, t: f64, start: f64, end: f64, level: f32) -> Option<Mouth> {
    if t < start - 0.02 || t > end + 0.04 {
        return None;
    }
    if level < 0.10 {
        return Some(Mouth::Closed);
    }
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    let k = ((t - start) / (end - start).max(0.1)).clamp(0.0, 0.999);
    // three-frame holds
    let step = (k * ((end - start) * 10.0).max(1.0)).floor() / ((end - start) * 10.0).max(1.0);
    letters.get((step * letters.len() as f64) as usize).map(|c| toon::mouth_for(*c)).or(Some(Mouth::Closed))
}

/// What one scene of the sketch shows.
#[derive(Clone)]
enum Shot {
    /// (who, size of the shot: 1 medium, more = closer)
    One(usize),
    Both,
    Object(usize),
    /// Reaction without words: three straight cuts closer and closer.
    Stare(usize),
    Laugh(usize),
}

struct Stage<'a> {
    sk: &'a Sketch,
    rooms: [Option<Pixmap>; 2],
    objects: Vec<Option<Pixmap>>,
}

pub(crate) fn level(env: &[f32], t: f64) -> f32 {
    let i = (t * crate::audio::ENVELOPE_HZ as f64) as usize;
    let peak = 0.16;
    (env.get(i).copied().unwrap_or(0.0) / peak).min(1.0)
}

/// The image generator sometimes draws the room inside a black frame: only its inside is kept.
pub(crate) fn unframed(img: Pixmap) -> Pixmap {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let px = img.pixels();
    let dark = |x: usize, y: usize| {
        let p = px[y * w + x];
        (p.red() as u32 + p.green() as u32 + p.blue() as u32) < 210
    };
    let col = |x: usize| (h / 6..h * 5 / 6).filter(|y| dark(x, *y)).count() * 10 > (h * 2 / 3) * 7;
    let row = |y: usize| (w / 6..w * 5 / 6).filter(|x| dark(*x, y)).count() * 10 > (w * 2 / 3) * 7;
    let (mx, my) = (w * 14 / 100, h * 14 / 100);
    let l = (0..mx).rev().find(|x| col(*x)).map(|x| x + 4).unwrap_or(0);
    let r = (w - mx..w).find(|x| col(*x)).map(|x| x.saturating_sub(4)).unwrap_or(w);
    let t = (0..my).rev().find(|y| row(*y)).map(|y| y + 4).unwrap_or(0);
    let b = (h - my..h).find(|y| row(*y)).map(|y| y.saturating_sub(4)).unwrap_or(h);
    // one dark line may be furniture; a frame has at least two sides
    if [l > 0, r < w, t > 0, b < h].iter().filter(|v| **v).count() < 2 {
        return img;
    }
    crop(&img, l, t, r - l, b - t).unwrap_or(img)
}

pub(crate) fn outside(place: &str) -> bool {
    ["street", "park", "beach", "garden", "yard", "sidewalk", "bus stop", "outdoor", "road", "playground", "terrace", "patio", "market stall", "football", "soccer"].iter().any(|w| place.to_lowercase().contains(w))
}

/// The object without the empty paper around it, so it is always centred under the subtitles.
pub(crate) fn trimmed(img: Pixmap) -> Pixmap {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (i, p) in img.pixels().iter().enumerate() {
        if p.red().min(p.green()).min(p.blue()) < 225 {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    if x1 <= x0 + 40 || y1 <= y0 + 40 {
        return img;
    }
    let pad = 12;
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w - 1), (y1 + pad).min(h - 1));
    crop(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).unwrap_or(img)
}

fn crop(img: &Pixmap, x: usize, y: usize, w: usize, h: usize) -> Option<Pixmap> {
    let mut out = Pixmap::new(w as u32, h as u32)?;
    out.draw_pixmap(-(x as i32), -(y as i32), img.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    Some(out)
}

impl Stage<'_> {
    fn room(&self, pix: &mut Pixmap, who: usize, zoom: f32, both: bool) {
        // the same room seen from the other side when they are together
        let mirrored = who == 1 && self.sk.places[0] == self.sk.places[1] && !both;
        match &self.rooms[who] {
            Some(img) => {
                let (w, h) = (pix.width() as f32, pix.height() as f32);
                let k = (w / img.width() as f32).max(h / img.height() as f32) * zoom;
                let (tx, ty) = ((w - img.width() as f32 * k) / 2.0, (h - img.height() as f32 * k) * 0.55);
                let tf = if mirrored { Transform::from_row(-k, 0.0, 0.0, k, w - tx, ty) } else { Transform::from_row(k, 0.0, 0.0, k, tx, ty) };
                pix.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, tf, None);
            }
            None => toon::plain_room(pix, self.sk.seed + if self.sk.places[0] == self.sk.places[1] { 0 } else { who as u64 }),
        }
    }

    /// One frame. `t` is the time inside the scene; `mouth` belongs to `speaker`.
    #[allow(clippy::too_many_arguments)]
    fn frame(&self, shot: &Shot, line: Option<&Line>, speaker: usize, t: f32, dur: f32, clock: f32, mouth: Option<Mouth>, energy: f32) -> Result<Pixmap> {
        let mut pix = Pixmap::new(crate::motion2d::W, crate::motion2d::H).ok_or_else(|| anyhow::anyhow!("pixmap"))?;
        let cast = &self.sk.cast;
        let blink = |who: usize| (clock + who as f32 * 1.3) % 3.4 > 3.27;
        // each one looks at the other: A is on the left looking right, B the opposite
        let facing = |who: usize| if who == 0 { 0.62 } else { -0.62 };
        let kid = |who: usize| cast[who].kind.starts_with("nin");
        let act = |who: usize, full: bool| -> Act {
            let talking = who == speaker && line.is_some();
            let mood = if talking { line.map(|l| l.mood.as_str()).unwrap_or("normal") } else { "normal" };
            let pose = if talking || !self.sk.together { line.map(|l| l.pose.as_str()).unwrap_or("cadera") } else { "caidos" };
            Act { mood, pose, mouth: if talking { mouth } else { None }, look: facing(who), blink: blink(who), energy: if talking { energy } else { 0.0 }, t: clock + who as f32 * 0.7, full }
        };
        match shot {
            Shot::One(w) => {
                self.room(&mut pix, *w, 1.22, false);
                let y = if kid(*w) { 900.0 } else { 800.0 };
                toon::draw(&mut pix, &cast[*w], &act(*w, false), 540.0 + if *w == 0 { -30.0 } else { 30.0 }, y, 1.10, *w == 1);
            }
            Shot::Both => {
                self.room(&mut pix, 0, 1.0, true);
                for w in 0..2 {
                    let y = if kid(w) { 1010.0 } else { 800.0 };
                    let mut a = act(w, true);
                    // drawn mirrored, the second one looks towards the first with the same number
                    a.look = 0.62;
                    toon::draw(&mut pix, &cast[w], &a, if w == 0 { 292.0 } else { 788.0 }, y, if kid(w) { 0.60 } else { 0.70 }, w == 1);
                }
            }
            Shot::Object(i) => {
                pix.fill(tiny_skia::Color::from_rgba8(253, 253, 251, 255));
                if let Some(Some(img)) = self.objects.get(*i) {
                    // under the subtitles, as big as the picture allows
                    let k = (900.0 / img.width() as f32).min(1080.0 / img.height() as f32);
                    let hop = 1.0 + 0.05 * (1.0 - (t / 0.22).min(1.0));
                    let tilt = if (clock * 5.0) as i32 % 2 == 0 { -1.2 } else { 1.2 };
                    let tf = Transform::from_rotate_at(tilt, 540.0, 1000.0).pre_translate(540.0, 1000.0).pre_scale(k * hop, k * hop).pre_translate(-(img.width() as f32) / 2.0, -(img.height() as f32) / 2.0);
                    pix.draw_pixmap(0, 0, img.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, tf, None);
                }
            }
            Shot::Stare(w) => {
                // medium, closer, face: straight cuts, never a slow zoom
                let k = (t / dur.max(0.1) * 3.0).min(2.99) as usize;
                let zoom = [1.10f32, 1.42, 1.86][k];
                self.room(&mut pix, *w, 1.22 + (zoom - 1.10) * 0.7, false);
                let y = [800.0f32, 860.0, 930.0][k] + if kid(*w) { 70.0 } else { 0.0 };
                let a = Act {
                    mood: "incomodo",
                    pose: if k == 0 && self.sk.seed % 3 == 0 { "cruzados" } else { "caidos" },
                    mouth: None,
                    // looks at the other, then at the camera
                    look: if k == 1 { 0.0 } else { facing(*w) },
                    blink: (t % 1.9) > 1.76,
                    energy: 0.0,
                    t: clock,
                    full: false,
                };
                toon::draw(&mut pix, &cast[*w], &a, 540.0, y, zoom, *w == 1);
            }
            Shot::Laugh(w) => {
                self.room(&mut pix, *w, 1.22, false);
                let a = Act { mood: "risa", pose: "cadera", mouth: None, look: 0.0, blink: false, energy: 0.0, t: clock, full: false };
                toon::draw(&mut pix, &cast[*w], &a, 540.0, if kid(*w) { 900.0 } else { 800.0 }, 1.10, *w == 1);
            }
        }
        Ok(pix)
    }
}

fn shots(sk: &Sketch, objects: &[Option<PathBuf>]) -> Vec<Shot> {
    let n = sk.lines.len();
    let mut out: Vec<Shot> = sk
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if objects.get(i).map(|o| o.is_some()).unwrap_or(false) {
                Shot::Object(i)
            } else if sk.together && i == 0 && n > 2 {
                Shot::Both
            } else {
                Shot::One(l.who)
            }
        })
        .collect();
    out.push(Shot::Stare(sk.victim));
    if sk.laugh {
        out.push(Shot::Laugh(1 - sk.victim));
    }
    out
}

fn scenes(sk: &Sketch, take: &VoiceTake) -> Vec<SceneSpec> {
    (0..take.durations.len())
        .map(|i| {
            let l = sk.lines.get(i);
            SceneSpec {
                index: i + 1,
                engine: "sketch".into(),
                duration_sec: take.durations[i],
                narration: l.map(|l| l.text.clone()).unwrap_or_default(),
                visual_prompt: l.map(|l| l.object.clone()).unwrap_or_default(),
                camera_motion: "static".into(),
                block: l.map(|l| format!("{} ({})", if l.who == 0 { "A" } else { "B" }, sk.cast[l.who].name)).unwrap_or_else(|| "SILENCIO".into()),
                block_index: i,
                role: if l.is_some() { "dialogo".into() } else { "reaccion".into() },
                ..Default::default()
            }
        })
        .collect()
}

/// Records the voices, draws everything and returns the scenes with their clips.
async fn perform(db: &DbPool, ws: &Path, sk: &Sketch, project_id: &str, media: &crate::media::MediaConfig, notes: &mut Vec<String>) -> Result<(Vec<SceneSpec>, VoiceTake)> {
    let tune = crate::tuning::current();
    crate::operation::stage("Voz", if media.tts_engine == "clone" { "Grabando el diálogo con tu voz y la del otro personaje" } else { "Grabando el diálogo" });
    crate::visuals::unload_ollama().await;
    let lines = spoken(sk, tune.reaction, tune.pauses);
    let out_dir = ws.join("renders").join(project_id);
    std::fs::create_dir_all(&out_dir)?;
    let (ws2, wav, mc) = (ws.to_path_buf(), out_dir.join("narration_mix.wav"), media.clone());
    let track = tokio::task::spawn_blocking(move || crate::audio::synthesize_lines(&ws2, &wav, &lines, "es", &mc, false, 0.10, 0.10))
        .await?;
    crate::operation::checkpoint()?;
    let track = track.ok_or_else(|| anyhow::anyhow!("no se pudieron grabar las voces ({})", crate::voiceclone::last_error().unwrap_or_default()))?;
    let mut take = VoiceTake { report: track.report, windows: track.windows, durations: track.scene_durations, envelope: track.envelope };
    crate::production::fit_sketch(ws, &out_dir.join("narration_mix.wav"), &mut take);
    crate::operation::checkpoint()?;
    let dir = ws.join("motion2d").join(&project_id[project_id.len().saturating_sub(10)..]);
    std::fs::create_dir_all(&dir)?;
    let art = draw_art(db, ws, sk, &dir, notes).await;
    crate::operation::checkpoint()?;
    let mut scenes = scenes(sk, &take);
    animate(ws, sk, &take, &art.rooms, &art.objects, &dir, &mut scenes).await?;
    let drawn = scenes.len();
    notes.push(format!("look: Sketch animado · {} y {} · {drawn}/{drawn} escenas con imagen", sk.cast[0].name, sk.cast[1].name));
    Ok((scenes, take))
}

async fn animate(ws: &Path, sk: &Sketch, take: &VoiceTake, rooms: &[Option<PathBuf>; 2], objects: &[Option<PathBuf>], dir: &Path, scenes: &mut [SceneSpec]) -> Result<()> {
    crate::operation::stage("Escenas", "Animando a los personajes");
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let load = |p: &Option<PathBuf>| p.as_ref().and_then(|p| Pixmap::load_png(p).ok());
    let plan = shots(sk, objects);
    let (sk2, take2, dir2) = (sk.clone(), take.clone(), dir.to_path_buf());
    let (r, o) = ([load(&rooms[0]).map(unframed), load(&rooms[1]).map(unframed)], objects.iter().map(|p| load(p).map(trimmed)).collect::<Vec<_>>());
    let clips: Vec<Result<PathBuf>> = tokio::task::spawn_blocking(move || {
        let st = Stage { sk: &sk2, rooms: r, objects: o };
        let starts: Vec<f64> = take2.durations.iter().scan(0.0, |t, d| { let s = *t; *t += d; Some(s) }).collect();
        std::thread::scope(|sc| {
            let handles: Vec<_> = plan
                .iter()
                .enumerate()
                .map(|(i, shot)| {
                    let (st, ff, take, starts, dir) = (&st, &ff, &take2, &starts, &dir2);
                    sc.spawn(move || {
                        let line = st.sk.lines.get(i);
                        let speaker = line.map(|l| l.who).unwrap_or(0);
                        let (a, b) = take.windows[i];
                        let dur = take.durations[i] as f32;
                        crate::motion2d::encode_frames(ff, dur, &dir.join(format!("scene_{}.mp4", i + 1)), |t| {
                            let now = starts[i] + t as f64;
                            let e = level(&take.envelope, now);
                            let mouth = line.and_then(|l| mouth_at(&l.text, now, a, b, e));
                            st.frame(shot, line, speaker, t, dur, now as f32, mouth, e)
                        })
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(anyhow::anyhow!("la animación se interrumpió")))).collect()
        })
    })
    .await?;
    for (s, c) in scenes.iter_mut().zip(clips) {
        s.clip_path = Some(c?.to_string_lossy().to_string());
    }
    Ok(())
}

/// Captions, signature and colours of a sketch.
pub(crate) fn theme(seed: u64) -> crate::motion2d::Theme {
    crate::motion2d::Theme {
        composition: "full".into(),
        caption_style: "sketch".into(),
        font: if seed % 2 == 0 { "titan".into() } else { "poppins".into() },
        caption_text: [255, 255, 255],
        caption_outline: [18, 16, 20],
        muted: [245, 243, 238],
        signature: format!("@{}", crate::brand::handle()),
        slow_zoom: false,
        from_skill: true,
        ..Default::default()
    }
}

/// Full production of a sketch: joke, casting, voices, animation, captions and project record.
pub async fn produce(db: &DbPool, ws: &Path, skill: &crate::skills::ActiveSkill, title: &str, pillar: &str, notes: Option<&str>) -> Result<ProductionProject> {
    let seed = uuid::Uuid::new_v4().as_u128() as u64 >> 1;
    crate::operation::checkpoint()?;
    if crate::visuals::get_config(db).local_ai_enabled {
        crate::visuals::ensure_image_engine(ws).await;
    }
    let w = write(db, ws, title, pillar, notes, seed).await?;
    finish(db, ws, skill, title, pillar, w, seed).await
}

/// From the written joke to the finished video.
async fn finish(db: &DbPool, ws: &Path, skill: &crate::skills::ActiveSkill, title: &str, pillar: &str, w: Written, seed: u64) -> Result<ProductionProject> {
    let hw = crate::hardware::detect_hardware(Some(db))?;
    crate::operation::checkpoint()?;
    let topic = title;
    let own = w.name.clone().unwrap_or_else(|| title.to_string());
    let title = own.as_str();
    crate::operation::stage("Dirección de arte", "Reparto, decorado y actuación");
    let sk = stage(db, ws, title, &w, seed).await;
    crate::operation::checkpoint()?;
    let media = crate::media::MediaConfig { music_enabled: false, karaoke_captions: true, ..crate::production::media_for_episode(db) };
    let project_id = crate::production::new_project_id();
    let mut clip_notes = Vec::new();
    let (scenes, take) = perform(db, ws, &sk, &project_id, &media, &mut clip_notes).await?;
    if media.tts_engine == "clone" && voices(&sk.cast).iter().any(|v| v.1) && !take.report.tts_engine.contains("clone") {
        clip_notes.push(format!("voz: tu voz no se pudo usar ({})", crate::voiceclone::last_error().unwrap_or_default()));
    }
    let th = theme(seed);
    crate::motion2d::set_theme(Some(th.clone()));
    let describe = |a: &Actor| format!("{} ({}, {}, {})", a.name, a.kind, a.hair, a.outfit);
    let look = crate::art_direction::Look {
        style: "sketch".into(),
        style_label: "Sketch animado".into(),
        palette: format!("{:02X}{:02X}{:02X}", sk.cast[0].top[0], sk.cast[0].top[1], sk.cast[0].top[2]),
        composition: "full".into(),
        font: th.font.clone(),
        surface: "none".into(),
        hero: format!("{} y {}", sk.cast[0].name, sk.cast[1].name),
        hero_prompt: format!("{}; {}", describe(&sk.cast[0]), describe(&sk.cast[1])),
        world: sk.places[0].clone(),
        concept: format!("Chiste de {}", sk.mechanism),
        seed,
        skill_palette: false,
        theme: th,
    };
    let text = sk.lines.iter().map(|l| format!("{}: {}", sk.cast[l.who].name, l.text)).collect::<Vec<_>>().join("\n");
    let draft = ScriptDraft {
        scenes: scenes.clone(),
        critic: w.critic.clone(),
        writer: w.writer.clone(),
        critic_provider: w.critic_by.clone(),
        rewrites: 0,
        skill: Some(json!({ "id": skill.id, "name": skill.name, "version": skill.version_label, "rev": skill.rev, "candidate": skill.candidate,
            "format": format!("Sketch: {}", sk.mechanism), "text": text, "topic": topic, "sketch": sk, "jokes_considered": w.tried })),
    };
    crate::operation::stage("Voz y montaje", "Subtítulos y render final");
    let (db2, ws2, t2, p2) = (db.clone(), ws.to_path_buf(), title.to_string(), pillar.to_string());
    let look_json = serde_json::to_value(&look)?;
    tokio::task::spawn_blocking(move || {
        crate::production::produce_episode_recorded(&db2, &hw, &ws2, &t2, &p2, "es", Some(scenes), Some(&draft), &clip_notes, Some(&look_json), &project_id, Some(take), &media)
    })
    .await?
}

/// The owner edited the dialogue: the same cast performs it again on the same sets.
pub async fn rerender(db: &DbPool, ws: &Path, project: &ProductionProject, edited: &[SceneSpec]) -> Result<ProductionProject> {
    let mut sk: Sketch = serde_json::from_value(project.script.pointer("/skill/sketch").cloned().ok_or_else(|| anyhow::anyhow!("no es un sketch"))?)?;
    for (l, s) in sk.lines.iter_mut().zip(edited.iter().filter(|s| s.role != "reaccion")) {
        if !s.narration.trim().is_empty() {
            l.text = s.narration.trim().to_string();
        }
    }
    crate::tuning::load(db);
    let media = crate::media::MediaConfig { music_enabled: false, ..crate::production::media_for_episode(db) };
    let (scenes, take) = perform(db, ws, &sk, &project.id, &media, &mut Vec::new()).await?;
    crate::motion2d::set_theme(Some(theme(sk.seed)));
    let (db2, ws2, id) = (db.clone(), ws.to_path_buf(), project.id.clone());
    tokio::task::spawn_blocking(move || crate::production::rerender_with(&db2, &ws2, &id, scenes, Some(take), None)).await?
}

/// Measures a rendered sketch against the numbers of its skill.
pub fn checks(project: &ProductionProject, targets: &Value, metrics: &crate::auditors::Metrics) -> Vec<crate::skill_check::Check> {
    let windows: Vec<(f64, f64)> = serde_json::from_value(project.timeline.get("voice_windows").cloned().unwrap_or_default()).unwrap_or_default();
    let said: Vec<(&SceneSpec, (f64, f64))> = project.storyboard.iter().zip(windows.iter().copied()).filter(|(s, _)| !s.narration.trim().is_empty()).collect();
    if said.is_empty() {
        return vec![];
    }
    let n: Vec<f64> = said.iter().map(|(s, _)| words(&s.narration) as f64).collect();
    let total: f64 = n.iter().sum();
    let talk: f64 = said.iter().map(|(_, (a, b))| b - a).sum();
    let mut sorted = n.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let gaps: Vec<f64> = said.windows(2).map(|w| w[1].1 .0 - w[0].1 .1).collect();
    let dur = if metrics.duration > 0.0 { metrics.duration } else { project.storyboard.iter().map(|s| s.duration_sec).sum() };
    let tail = dur - said.last().map(|s| s.1 .1).unwrap_or(dur);
    let t = &targets["sketch"];
    let r = crate::auditors::rng;
    let last = project.storyboard.iter().map(|s| s.duration_sec);
    let mut v = vec![
        r(Some(dur), &targets["duracion_s"], "Duración", "s"),
        r(Some(n.len() as f64), &t["turnos"], "Turnos de diálogo", ""),
        r(Some(total), &t["palabras"], "Palabras del sketch", ""),
        r(Some(sorted[sorted.len() / 2]), &t["palabras_por_turno"], "Palabras por turno", ""),
        r(Some(sorted[sorted.len() - 1]), &t["palabras_turno_max"], "Turno más largo", "palabras"),
        r(n.last().copied(), &t["remate_palabras"], "Palabras del remate", ""),
        r(Some(total / talk.max(0.1) * 60.0), &t["ppm_habla"], "Ritmo al hablar", "ppm"),
        r(gaps.iter().copied().reduce(f64::max), &t["pausa_entre_turnos_s"], "Pausa más larga entre turnos", "s"),
        r(said.first().map(|s| s.1 .0), &t["primera_palabra_s"], "Primera palabra", "s"),
        r(Some(tail), &t["silencio_final_s"], "Silencio final", "s"),
        r(Some(tail / dur.max(0.1) * 100.0), &t["silencio_final_pct"], "Silencio final", "%"),
        r(Some(project.storyboard.len() as f64 + 2.0), &targets["visual"]["tomas"], "Tomas", ""),
        r(metrics.lufs, &json!({ "objetivo": -14.0, "min": -15.5, "max": -13.0 }), "Volumen integrado", "LUFS"),
    ];
    v.push(r(last.reduce(f64::max), &json!({ "min": 0.6, "max": 6.5 }), "Toma más larga", "s"));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(who: usize, t: &str) -> Line {
        Line { who, text: t.into(), mood: "normal".into(), pose: "cadera".into(), ..Default::default() }
    }

    #[test]
    fn only_short_new_dialogues_pass() {
        let good = vec![l(0, "Mañana empiezo la dieta más estricta de mi vida."), l(1, "¿Y qué vas a dejar?"), l(0, "Las mentiras.")];
        assert!(problems(&good).is_empty(), "{:?}", problems(&good));
        assert!(!problems(&[l(0, "Acabo de perder 500 calorías en 3 segundos."), l(1, "¿Cómo lo lograste?"), l(0, "Se me cayó mi hamburguesa.")]).is_empty());
        assert!(!problems(&[l(0, "Hola amigo cómo estás hoy en este día tan bonito."), l(0, "Yo muy bien."), l(0, "Adiós.")]).is_empty());
    }

    #[test]
    fn voices_are_always_told_apart() {
        for a in toon::KINDS {
            for b in toon::KINDS {
                let c = |k: &str| Actor { kind: k.into(), ..Default::default() };
                let v = voices(&[c(a), c(b)]);
                assert!(v[0].1 != v[1].1 || v[0].2 != v[1].2 || (v[0].0 / v[1].0 - 1.0).abs() >= 0.16, "{a} {b} {v:?}");
            }
        }
    }

    #[test]
    fn the_critic_and_the_studio_talk_about_the_same_joke() {
        let j = |t: &str| (vec![l(0, "Hola, ¿qué tal todo?"), l(1, t)], String::new(), String::new());
        let pool = vec![j("A bañar a los perros."), j("En la cuenta de mi ex."), j("Las mentiras.")];
        assert_eq!(which_joke(&pool, "En la cuenta de mi ex", 1), Some(1), "its words win over a wrong number");
        assert_eq!(which_joke(&pool, "", 3), Some(2));
        assert_eq!(which_joke(&pool, "otra cosa distinta", 9), None);
        assert!(opens_the_same("Jefe, para mí un minuto de su tiempo es oro. / Me encanta.", "Jefe, para mí un descanso vale una cena. / Bien."));
        assert!(!opens_the_same("Doctor, ¿es grave? / Siéntese.", "Mi amor, este mes ahorré. / ¡Qué orgullo!"));
    }

    #[test]
    fn frames_and_empty_paper_are_cut() {
        use tiny_skia::{Color, Paint, Rect};
        let mut p = Pixmap::new(400, 700).unwrap();
        p.fill(Color::from_rgba8(250, 240, 200, 255));
        assert_eq!(unframed(p.clone()).width(), 400, "a picture without a frame stays whole");
        let mut black = Paint::default();
        black.set_color_rgba8(0, 0, 0, 255);
        for (x, y, w, h) in [(24.0, 24.0, 6.0, 650.0), (370.0, 24.0, 6.0, 650.0), (24.0, 24.0, 350.0, 6.0), (24.0, 670.0, 350.0, 6.0)] {
            p.fill_rect(Rect::from_xywh(x, y, w, h).unwrap(), &black, Transform::identity(), None);
        }
        let c = unframed(p);
        assert!(c.width() < 345 && c.width() > 320 && c.height() < 645, "{}x{}", c.width(), c.height());
        let mut o = Pixmap::new(400, 700).unwrap();
        o.fill(Color::WHITE);
        o.fill_rect(Rect::from_xywh(100.0, 50.0, 200.0, 180.0).unwrap(), &black, Transform::identity(), None);
        assert_eq!((trimmed(o).width(), 224), (224, 224));
    }

    #[test]
    fn the_mouth_moves_only_while_speaking() {
        assert_eq!(mouth_at("Hola mamá", 0.2, 1.0, 2.0, 1.0), None);
        assert!(mouth_at("Hola mamá", 1.5, 1.0, 2.0, 1.0).is_some());
        assert_eq!(mouth_at("Hola mamá", 1.5, 1.0, 2.0, 0.0), Some(Mouth::Closed));
        let sk = Sketch { cast: vec![Actor { kind: "hombre".into(), ..Default::default() }, Actor { kind: "mujer".into(), ..Default::default() }], lines: vec![l(0, "¿Ya comiste?"), l(1, "Sí."), l(0, "¿Y lo mío?")], laugh: true, ..Default::default() };
        let s = spoken(&sk, 3.6, 1.0);
        assert_eq!(s.len(), 5);
        assert!(s[3].text.is_empty() && s[3].gap_after > 2.0 && s[3].sfx == "grillos");
    }

    /// Performs a written joke with the real voices and drawings:
    /// ORIVON_LAB_WS=<data folder> ORIVON_LAB_JOKE="A: … / B: … / A: …" ORIVON_LAB_TITLES=<title>
    #[tokio::test]
    #[ignore]
    async fn lab_perform() {
        let ws = PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let db = crate::db::open_database(&ws.join("orivon.db")).unwrap();
        crate::skills::ensure_builtin(&db, &ws).unwrap();
        crate::local_llm::refresh_writer(false).await;
        crate::skills::take_turn(crate::skills::SKETCH_ID);
        crate::tuning::load(&db);
        let title = std::env::var("ORIVON_LAB_TITLES").unwrap();
        let lines = std::env::var("ORIVON_LAB_JOKE").unwrap().split(" / ").map(|s| { let (w, t) = s.split_once(':').unwrap(); l((w.trim() == "B") as usize, t.trim()) }).collect::<Vec<_>>();
        let w = Written { name: None, lines, mechanism: "prueba".into(), writer: "lab".into(), critic: None, critic_by: None, tried: 1 };
        let s = std::time::Instant::now();
        let sk = crate::skills::primary(&db).unwrap();
        let p = finish(&db, &ws, &sk, &title, "Vida cotidiana", w, s.elapsed().as_nanos() as u64 + title.len() as u64 * 977).await.unwrap();
        println!("LISTO {:.0} s {} {}", s.elapsed().as_secs_f32(), p.id, p.video_9_16_path.clone().unwrap());
        println!("{}", p.script["kling"]);
        println!("{}", p.script["skill"]["sketch"]);
        let ff = crate::runtime_tools::resolve_ffmpeg(&ws).unwrap();
        let m = crate::auditors::measure(&ff, Path::new(p.video_9_16_path.as_ref().unwrap()));
        for c in checks(&p, &sk.targets, &m) {
            println!("{:9} {} = {:?} {} ({:?}–{:?})", c.verdict, c.metric, c.value, c.unit, c.min, c.max);
        }
        let t = crate::auditors::tech_audit(&ff, Path::new(p.video_9_16_path.as_ref().unwrap()), &p, &m);
        println!("técnico {} {:?}", t.score, t.findings);
    }

    /// Writes jokes with the real models: ORIVON_LAB_WS=<data folder> ORIVON_LAB_TITLES="a|b"
    #[tokio::test]
    #[ignore]
    async fn lab_jokes() {
        let ws = PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let db = crate::db::open_database(&ws.join("orivon.db")).unwrap();
        crate::skills::ensure_builtin(&db, &ws).unwrap();
        crate::local_llm::refresh_writer(false).await;
        crate::skills::take_turn(crate::skills::SKETCH_ID);
        for (i, t) in std::env::var("ORIVON_LAB_TITLES").unwrap().split('|').enumerate() {
            let s = std::time::Instant::now();
            match write(&db, &ws, t, "Vida cotidiana", None, 1000 + i as u64 * 7).await {
                Ok(w) => {
                    println!("\n== {t} ({}) [{} · {} chistes · {:.0} s · crítico {}]", w.writer, w.mechanism, w.tried, s.elapsed().as_secs_f32(), w.critic.as_ref().map(|c| c["score"].to_string()).unwrap_or_default());
                    for l in &w.lines {
                        println!("  {}: {}", if l.who == 0 { "A" } else { "B" }, l.text);
                    }
                }
                Err(e) => println!("\n== {t}: {e:#}"),
            }
        }
    }
}
