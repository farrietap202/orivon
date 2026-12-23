//! Script and timeline checks against a skill's measured targets (`assets/objetivos.json`).
//!
//! A faithful port of the skill's own `scripts/validar_guion.py` (same block names, same word
//! counting, same ranges and the same "ok / borde / fuera" verdicts), plus the correction
//! messages of `generar_local.py`, so small local models get told exactly what to fix.
//! Nothing from the skill package is executed: Orivon runs this Rust version instead.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Words per second at the skill's target pace (180 ppm).
pub const PPS: f64 = 3.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Block {
    pub ini: Option<f64>,
    pub fin: Option<f64>,
    pub name: String,
    /// gancho | promesa | item | giro | cta | remate | otro
    pub kind: String,
    pub voz: String,
    pub visual: String,
    pub texto: String,
}

impl Block {
    pub fn words(&self) -> usize {
        words(&self.voz).len()
    }
    pub fn dur(&self) -> Option<f64> {
        Some(self.fin? - self.ini?)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedScript {
    pub title: String,
    pub format: String,
    pub blocks: Vec<Block>,
    pub duration: f64,
    pub timed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub metric: String,
    pub value: Option<f64>,
    pub unit: String,
    pub target: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// ok | borde | fuera | sin dato
    pub verdict: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    /// 0–100: share of checks in range (borde counts 0.8).
    pub score: f64,
    pub words: usize,
    pub duration: f64,
    pub checks: Vec<Check>,
    /// Concrete corrections for the writer (Spanish).
    pub fixes: Vec<String>,
}

impl Report {
    pub fn out_of_range(&self) -> usize {
        self.checks.iter().filter(|c| c.verdict == "fuera").count()
    }
}

const SEGUNDA: [&str; 31] = [
    "tu", "tú", "te", "ti", "tus", "tienes", "quieres", "sabías", "cambias", "dale", "comenta", "sígueme", "compártelo", "guárdalo",
    "búscalo", "vuelvas", "pides", "llegas", "estás", "preguntas", "crees", "creas", "copias", "escribes", "usas", "buscas",
    "renombras", "necesitas", "puedes", "haces", "sabes",
];

/// Same tokenization as the Python validator: letters/digits, keeping "1.000" and "3,5" whole.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_alphanumeric() || c == '_' {
            cur.push(c);
        } else if (c == '.' || c == ',' || c == '\'') && !cur.is_empty() && chars.get(i + 1).map(|n| n.is_ascii_digit()).unwrap_or(false) && cur.chars().last().map(|l| l.is_ascii_digit()).unwrap_or(false) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Sentences split after . ! ? … (fragments without words are dropped).
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?' | '…');
        let next_space = chars.get(i + 1).map(|n| n.is_whitespace()).unwrap_or(true);
        // "1.000" or "3.5" are not sentence ends
        let digit_dot = c == '.' && chars.get(i + 1).map(|n| n.is_ascii_digit()).unwrap_or(false);
        if end && next_space && !digit_dot {
            let s = cur.trim().to_string();
            if !words(&s).is_empty() {
                out.push(s);
            }
            cur.clear();
        }
    }
    let s = cur.trim().to_string();
    if !words(&s).is_empty() {
        out.push(s);
    }
    out
}

pub fn kind_of(name: &str) -> &'static str {
    let n = name.to_lowercase();
    for (k, t) in [
        ("ítem", "item"),
        ("item", "item"),
        ("paso", "item"),
        ("re-gancho", "giro"),
        ("regancho", "giro"),
        ("gancho", "gancho"),
        ("promesa", "promesa"),
        ("giro", "giro"),
        ("cta", "cta"),
        ("remate", "remate"),
        ("conclus", "remate"),
        ("problema", "item"),
        ("regla", "item"),
    ] {
        if n.contains(k) {
            return t;
        }
    }
    "otro"
}

const DIRECTION_WORDS: &[&str] = &[
    "píldora", "pildora", "flecha", "crash", "zoom", "sello", "contador", "fondo", "tarjeta", "titular", "subtítulo", "subtitulo", "animación", "animacion", "mascota", "personaje", "icono", "ícono",
    "transición", "transicion", "corte", "cámara", "camara", "efecto", "sonido", "sfx", "música", "musica", "visual", "texto", "pantalla", "badge", "verdict", "highlight", "layout", "globo",
];

/// "Píldora magenta: …", "Crash zoom al billete" — written for the editor, not for the narrator.
fn is_direction(s: &str) -> bool {
    let l = s.trim().trim_start_matches(['(', '[', '*', '-', '•', ' ']).to_lowercase();
    let first = words(&l).into_iter().next().unwrap_or_default();
    if !DIRECTION_WORDS.contains(&first.as_str()) {
        return false;
    }
    let label = l.split_once(':').map(|(a, _)| words(a).len() <= 4).unwrap_or(false);
    label || matches!(first.as_str(), "píldora" | "pildora" | "crash" | "zoom" | "sfx" | "badge" | "verdict" | "highlight" | "layout" | "visual")
}

/// The voice text without bracketed notes nor sentences that are stage directions.
pub fn strip_directions(voz: &str) -> String {
    let mut flat = String::new();
    let mut depth = 0i32;
    // an unclosed bracket must not swallow the rest of the line
    // and a [DATO: …] placeholder is kept so the check can reject it
    let balanced = !voz.to_uppercase().contains("DATO") && voz.matches(['[', '(', '{']).count() == voz.matches([']', ')', '}']).count();
    for ch in voz.chars() {
        match ch {
            '[' | '(' | '{' if balanced => depth += 1,
            ']' | ')' | '}' if balanced => depth = (depth - 1).max(0),
            _ if depth == 0 => flat.push(ch),
            _ => {}
        }
    }
    // "@canal" on its own is the logo of the last shot, not something to read aloud
    let handle = |s: &str| s.trim().starts_with('@') && s.split_whitespace().count() <= 2;
    let kept: Vec<String> = sentences(&flat).into_iter().filter(|s| !is_direction(s) && !handle(s)).collect();
    kept.join(" ")
}

/// Padding that small models add to reach a word count. Two or more in a script = bad Spanish.
const FILLER: &[&str] = &[
    "hoy mismo", "ahora mismo", "ahora ya", "en este momento", "de forma inmediata", "inmediatamente", "sin preocupaciones", "de ningún tipo", "alguna disponible", "alguno disponible", "nunca más",
    "sin esfuerzo alguno", "para siempre jamás", "correctamente ya", "sin duda alguna", "en todo momento", "de manera efectiva", "hoy en día",
];
/// Words that cannot open a complete Spanish sentence: the piece was cut from the previous one.
const BROKEN_START: &[&str] = &["de", "del", "que", "o", "ni", "e", "u", "con", "hacia", "según", "cuyo", "cuya"];

/// Problems of the narration as Spanish prose (broken sentences and filler), ready for the writer.
pub fn prose_problems(voz: &str) -> Vec<String> {
    let mut out = Vec::new();
    let low = voz.to_lowercase();
    let fill: Vec<&str> = FILLER.iter().filter(|f| low.contains(*f)).copied().collect();
    let n: usize = FILLER.iter().map(|f| low.matches(f).count()).sum();
    if n >= 2 {
        out.push(format!("Quita el relleno que no dice nada ({}): cada palabra debe aportar", fill.join(", ")));
    }
    for s in sentences(voz) {
        let ws = words(&s);
        let first = ws.first().map(|w| w.to_lowercase()).unwrap_or_default();
        let last = ws.last().map(|w| w.to_lowercase()).unwrap_or_default();
        let subordinate = matches!(first.as_str(), "si" | "cuando" | "aunque" | "mientras" | "porque") && !s.contains(',') && ws.len() < 14 && s.ends_with('.');
        if (ws.len() > 2 && BROKEN_START.contains(&first.as_str())) || (ws.len() > 2 && TAIL_STOP.contains(&last.as_str()) && s.ends_with('.')) || subordinate {
            out.push(format!("Frase incompleta: «{s}». Únela con la anterior o reescríbela entera"));
        }
    }
    out
}

/// A title or a few words for a thumbnail. An answer that reached the length allowed was cut there,
/// usually in the middle of a word: what is left always ends in a whole one.
pub fn whole_label(raw: &str, max: usize) -> String {
    let mut ws: Vec<&str> = raw.split_whitespace().collect();
    if raw.trim().chars().count() + 1 >= max && ws.len() > 1 && !raw.trim_end().ends_with(['.', '!', '?', '…']) {
        ws.pop();
        while ws.len() > 1 && words(ws[ws.len() - 1]).last().map(|w| TAIL_STOP.contains(&w.to_lowercase().as_str())).unwrap_or(true) {
            ws.pop();
        }
    }
    let mut t = ws.join(" ").trim_end_matches(['.', ',', ';', ':']).to_string();
    for (open, close) in [('¡', '!'), ('¿', '?')] {
        if t.contains(open) && !t.contains(close) {
            t.push(close);
        }
    }
    t
}

/// Small models slip on the article of masculine words that look feminine and the other way round
/// ("la insomnio", "la problema", "el mano"). A closed list, so nothing correct is touched.
pub fn fix_articles(voz: &str) -> String {
    const MASC: [&str; 16] = ["insomnio", "problema", "sistema", "tema", "programa", "día", "mapa", "planeta", "idioma", "clima", "síntoma", "dilema", "truco", "sueño", "cerebro", "descanso"];
    const FEM: [&str; 29] = [
        "mano", "foto", "moto", "noche", "leche", "llave", "clave", "mente", "siesta", "casa", "cosa", "mesa", "persona", "silla", "puerta", "cama", "comida", "pila", "pregunta", "respuesta",
        "vez", "tarde", "gente", "calle", "caída", "llegada", "partida", "despedida", "herida",
    ];
    // "traición", "verdad", "actitud": no masculine word ends like these
    let fem = |w: &str| FEM.contains(&w) || (w.chars().count() > 4 && ["ción", "sión", "dad", "tad", "tud"].iter().any(|e| w.ends_with(e)));
    let core = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let toks: Vec<&str> = voz.split(' ').collect();
    let mut out: Vec<String> = toks.iter().map(|w| w.to_string()).collect();
    for i in 0..toks.len().saturating_sub(1) {
        let next = core(toks[i + 1]);
        let to = match toks[i] {
            "la" if MASC.contains(&next.as_str()) => "el",
            "La" if MASC.contains(&next.as_str()) => "El",
            "una" if MASC.contains(&next.as_str()) => "un",
            "Una" if MASC.contains(&next.as_str()) => "Un",
            "el" if fem(&next) => "la",
            "El" if fem(&next) => "La",
            "un" if fem(&next) => "una",
            "Un" if fem(&next) => "Una",
            _ => continue,
        };
        out[i] = to.into();
    }
    // "de el" / "a el" appear when the article above was corrected
    out.join(" ").replace(" de el insomnio", " del insomnio").replace(" a el insomnio", " al insomnio")
}

/// Drops the tics that add nothing ("…hoy mismo", "permanentemente hoy") when the sentence stays whole.
pub fn remove_tics(voz: &str) -> String {
    const TICS: [&str; 8] = [" hoy mismo", " ahora mismo", " en este momento", " de forma inmediata", " hoy en día", " sin duda alguna", " en todo momento", " ahora ya"];
    // "una sesión de hoy mismo" would be left hanging on "de"
    let hangs = |t: &str| words(t).last().map(|w| TAIL_STOP.contains(&w.to_lowercase().as_str())).unwrap_or(true);
    let mut out: Vec<String> = Vec::new();
    for s in sentences(voz) {
        let mut t = s.clone();
        for tic in TICS {
            // Spanish lower-casing keeps byte lengths for these letters; guard anyway
            let low = t.to_lowercase();
            if low.len() != t.len() {
                break;
            }
            if let Some(i) = low.find(tic) {
                let after = low[i + tic.len()..].chars().next();
                let cut = format!("{}{}", &t[..i], &t[i + tic.len()..]);
                if after.map(|c| !c.is_alphanumeric()).unwrap_or(true) && words(&cut).len() >= 4 && !hangs(&cut) {
                    t = cut;
                }
            }
        }
        for (a, b) in [("mente hoy.", "mente."), ("mente ahora.", "mente."), (" hoy.", ".")] {
            if t.ends_with(a) && (a != " hoy." || words(&t).len() >= 10) {
                let cut = format!("{}{b}", &t[..t.len() - a.len()]);
                if !hangs(&cut) {
                    t = cut;
                }
            }
        }
        out.push(t);
    }
    if out.is_empty() { voz.to_string() } else { out.join(" ") }
}

/// Can this narration teach the writer? Old episodes with read-aloud directions, broken sentences
/// or filler must not be imitated.
pub fn is_clean_prose(voz: &str) -> bool {
    let low = voz.to_lowercase();
    !FILLER.iter().any(|f| low.contains(f))
        && prose_problems(voz).is_empty()
        && !["píldora", "zoom", "subtítulo", "[", "vorti", "fondo azul"].iter().any(|d| low.contains(d))
}

/// "5 gastos hormiga…" promises five things (2–5; None when the title promises no number).
pub fn promised_items(title: &str) -> Option<usize> {
    const W: [&str; 4] = ["dos", "tres", "cuatro", "cinco"];
    let first = title.trim_start_matches(|c: char| !c.is_alphanumeric()).split_whitespace().take(2).map(|w| w.to_lowercase()).collect::<Vec<_>>();
    first.iter().find_map(|w| w.parse::<usize>().ok().or_else(|| W.iter().position(|x| x == w).map(|p| p + 2))).filter(|n| (2..=5).contains(n))
}

pub fn count_items(script: &ParsedScript) -> usize {
    script.blocks.iter().filter(|b| kind_of(&b.name) == "item").count()
}

/// The title promises N things: leaves exactly N item blocks. Extra ones go away; missing ones are
/// added with an empty VOZ for the editor to write (see 'drop_empty_items').
pub fn fit_items(script: &mut ParsedScript, n: usize, targets: &Value) {
    let have = count_items(script);
    if have == n || have < 2 {
        return;
    }
    if have > n {
        let mut seen = 0;
        script.blocks.retain(|b| {
            seen += usize::from(kind_of(&b.name) == "item");
            kind_of(&b.name) != "item" || seen <= n
        });
    } else if let Some(last) = script.blocks.iter().rposition(|b| kind_of(&b.name) == "item") {
        for k in 0..n - have {
            let mut b = Block { name: format!("ÍTEM {}", have + k + 1), kind: "item".into(), ..Default::default() };
            (b.ini, b.fin) = (script.blocks[last].ini, script.blocks[last].fin);
            script.blocks.insert(last + 1 + k, b);
        }
    }
    let timed = parse(&plan_times(&to_text(script), targets));
    if timed.blocks.len() == script.blocks.len() {
        for (b, t) in script.blocks.iter_mut().zip(timed.blocks) {
            (b.ini, b.fin) = (t.ini, t.fin);
        }
    }
}

pub fn drop_empty_items(script: &mut ParsedScript) {
    script.blocks.retain(|b| !b.voz.trim().is_empty());
}

/// Puts a verified sentence in place of a false one. "These crystals do not exist" is no use without
/// the claim it denies: then the false sentence just goes away, if the block can spare it.
pub fn replace_claim(voz: &str, old: &str, new: &str) -> Option<String> {
    let denies = |s: &str| words(&s.to_lowercase()).iter().any(|w| matches!(w.as_str(), "no" | "ni" | "tampoco" | "nunca" | "falso" | "mito"));
    if !voz.contains(old) {
        return None;
    }
    if denies(old) || !denies(new) {
        return Some(voz.replacen(old, new, 1));
    }
    let all = sentences(voz);
    let first = all.first().map(|s| s.as_str() == old).unwrap_or(true);
    (all.len() >= 2 && !first).then(|| all.iter().filter(|s| s.as_str() != old).cloned().collect::<Vec<_>>().join(" "))
}

/// Almost the same sentence twice (a small model that lost its place repeats itself).
pub fn same_sentence(a: &str, b: &str) -> bool {
    let (x, y) = (words(&a.to_lowercase()), words(&b.to_lowercase()));
    let (short, long) = if x.len() <= y.len() { (&x, &y) } else { (&y, &x) };
    let common = short.iter().filter(|w| long.contains(w)).count();
    (short.len() >= 4 && common * 10 >= long.len() * 8) || (short.len() >= 7 && common == short.len())
}

/// How many spoken sentences each block takes (~12 words each) in a 60 s reel of ~175 words.
pub fn sentence_plan(script: &ParsedScript, told: usize) -> Vec<usize> {
    let n = count_items(script).max(1);
    let mut item = 0;
    script
        .blocks
        .iter()
        .map(|b| match kind_of(&b.name) {
            "item" => {
                item += 1;
                (told / n + usize::from(item <= told % n)).clamp(1, 5)
            }
            "giro" => 2,
            _ => 1,
        })
        .collect()
}

/// Joins the sentences of a block; None if one is empty, cut short or not spoken text.
pub fn join_sentences(parts: &[String]) -> Option<String> {
    let mut out = Vec::new();
    for p in parts {
        let t = strip_directions(p.trim());
        let t = t.trim();
        if words(t).len() < 3 || t.chars().count() > 125 || t.contains('@') {
            return None;
        }
        // "Sabías que tu nevera…." is a question and has to sound like one
        if t.to_lowercase().starts_with("sabías que") {
            out.push(format!("¿{}?", t.trim_end_matches(['.', '?', '!'])));
            continue;
        }
        out.push(if t.ends_with(['.', '!', '?', '…']) { t.to_string() } else { format!("{t}.") });
    }
    (!out.is_empty()).then(|| out.join(" "))
}

/// Items are announced with the word of the title: "4 errores…" → "Error uno.", never "Manía uno.".
pub fn align_items(title: &str, script: &mut ParsedScript) {
    const NOUNS: [(&str, &str); 16] = [
        ("errores", "Error"), ("trucos", "Truco"), ("señales", "Señal"), ("hábitos", "Hábito"), ("mentiras", "Mentira"), ("razones", "Razón"),
        ("mitos", "Mito"), ("consejos", "Consejo"), ("manías", "Manía"), ("frases", "Frase"), ("trampas", "Trampa"), ("secretos", "Secreto"),
        ("gastos", "Gasto"), ("pasos", "Paso"), ("ideas", "Idea"), ("herramientas", "Herramienta"),
    ];
    const ORD: [&str; 7] = ["uno", "dos", "tres", "cuatro", "cinco", "seis", "siete"];
    let low = title.to_lowercase();
    // the hook promises as many things as the episode really tells
    let items = count_items(script);
    if (2..=7).contains(&items) {
        if let Some(h) = script.blocks.first_mut() {
            let mut ws: Vec<String> = h.voz.split(' ').map(String::from).collect();
            for i in 1..ws.len() {
                let before = ws[i - 1].to_lowercase();
                let n = ORD.iter().skip(1).position(|o| *o == ws[i].to_lowercase()).map(|p| p + 2).or_else(|| ws[i].parse().ok().filter(|n| (2..=9).contains(n)));
                if matches!(before.as_str(), "estas" | "estos" | "las" | "los" | "hay" | "tus" | "tienes" | "van" | "son" | "con" | "sin") && n.map(|n| n != items).unwrap_or(false) {
                    ws[i] = ORD[items - 1].to_string();
                    break;
                }
            }
            h.voz = ws.join(" ");
        }
    }
    let noun_in = |t: &str| t.split(|c: char| !c.is_alphanumeric()).find_map(|w| NOUNS.iter().find(|(p, _)| *p == w).map(|(_, s)| *s));
    // "Aquí tienes 3 razones…" is followed by "Razón uno", not by "Paso uno"
    let noun = noun_in(&low).or_else(|| script.blocks.first().and_then(|b| noun_in(&b.voz.to_lowercase())));
    // the same word for every item, counted in order ("Paso tres" cannot open item 1)
    let mut same: Option<String> = noun.map(String::from);
    let mut item = 0;
    let numbered = |v: &str| {
        let mut w = v.split_whitespace();
        let known = w.next().map(|a| a == "Número" || NOUNS.iter().any(|(_, s)| *s == a)).unwrap_or(false);
        known && w.next().map(|n| ORD.contains(&n.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().as_str())).unwrap_or(false)
    };
    // when the others are counted aloud, the one without a number sounds like it does not count
    let counted: Vec<String> = script.blocks.iter().filter(|b| kind_of(&b.name) == "item" && numbered(&b.voz)).map(|b| b.voz.clone()).collect();
    if counted.len() >= 2 && counted.len() < items {
        let word = counted[0].split_whitespace().next().unwrap_or("Número").to_string();
        for b in script.blocks.iter_mut().filter(|b| kind_of(&b.name) == "item" && !numbered(&b.voz) && !b.voz.trim().is_empty()) {
            let v = b.voz.trim();
            let open = v.starts_with(|c: char| !c.is_alphanumeric());
            let low: String = if open { v.to_string() } else { v.chars().take(1).flat_map(|c| c.to_lowercase()).chain(v.chars().skip(1)).collect() };
            b.voz = format!("{word} uno: {low}");
        }
    }
    for b in &mut script.blocks {
        item += usize::from(kind_of(&b.name) == "item");
        let mut it = b.voz.splitn(3, ' ');
        let (Some(a), Some(n)) = (it.next(), it.next()) else { continue };
        let rest = it.next().unwrap_or("").to_string();
        let known = NOUNS.iter().any(|(_, s)| *s == a) || a == "Número";
        if !known || !ORD.contains(&n.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().as_str()) {
            continue;
        }
        let word = same.get_or_insert_with(|| if a == "Manía" && !low.contains("manía") { "Número".into() } else { a.to_string() }).clone();
        let mark: String = n.chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
        let n = match kind_of(&b.name) {
            "item" if (1..=ORD.len()).contains(&item) => format!("{}{mark}", ORD[item - 1]),
            _ => n.to_string(),
        };
        b.voz = format!("{word} {n} {rest}").trim().to_string();
    }
}

fn seconds(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    if let Some((m, s)) = t.split_once(':') {
        return Some(m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok()?);
    }
    t.parse().ok()
}

/// "[0:00–0:04] GANCHO" (also "-", "—", "[00.0-04.2]"). Returns (ini, fin, name).
fn timestamp(line: &str) -> Option<(f64, f64, String)> {
    let l = line.replace("**", "");
    let l = l.trim();
    let rest = l.strip_prefix('[')?;
    let close = rest.find(']')?;
    let inside = &rest[..close];
    let sep = inside.find(['–', '-', '—'])?;
    let a = seconds(&inside[..sep])?;
    let b = seconds(inside[sep..].trim_start_matches(['–', '-', '—']))?;
    Some((a, b, rest[close + 1..].trim().trim_start_matches([':', '-', '–']).trim().to_string()))
}

fn field<'a>(line: &'a str, names: &[&str]) -> Option<&'a str> {
    let l = line.trim_start();
    let upper = l.to_uppercase();
    for n in names {
        if upper.starts_with(n) && l.is_char_boundary(n.len()) {
            let rest = &l[n.len()..];
            let rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix(':') {
                return Some(r.trim());
            }
        }
    }
    None
}

/// Parses a script in the skill's format (timestamped blocks with VOZ/VISUAL/TEXTO lines) or
/// plain text (everything is voice). Mirrors `leer()` of the Python validator.
pub fn parse(text: &str) -> ParsedScript {
    let mut out = ParsedScript::default();
    let mut blocks: Vec<Block> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut in_fence = false;
    for raw in text.lines() {
        let line = raw.replace("**", "");
        let t = line.trim();
        if t.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if let Some(v) = field(t, &["TÍTULO", "TITULO"]) {
            // "TÍTULO: x   FORMATO: y   DURACIÓN: 60 s"
            let mut title = v.to_string();
            if let Some(p) = title.to_uppercase().find("FORMATO") {
                let rest = title[p..].to_string();
                title.truncate(p);
                if let Some(f) = field(&rest, &["FORMATO"]) {
                    out.format = f.split("DURACI").next().unwrap_or("").trim().to_string();
                }
            }
            out.title = title.trim().to_string();
            continue;
        }
        if let Some(f) = field(t, &["FORMATO"]) {
            out.format = f.split("DURACI").next().unwrap_or("").trim().to_string();
            continue;
        }
        if let Some((a, b, name)) = timestamp(t) {
            blocks.push(Block { ini: Some(a), fin: Some(b), kind: kind_of(&name).into(), name, ..Default::default() });
            cur = Some(blocks.len() - 1);
            continue;
        }
        if t.to_uppercase().starts_with("CHEQUEO") {
            break;
        }
        if t.is_empty() || t.starts_with(['|', '#', '>']) || t.starts_with("---") {
            continue;
        }
        if let Some(v) = field(t, &["VISUAL"]) {
            if let Some(i) = cur {
                // "VISUAL: …   TEXTO EN PANTALLA: …" on one line (SKILL.md format)
                match v.to_uppercase().find("TEXTO EN PANTALLA") {
                    Some(p) if v.is_char_boundary(p) => {
                        blocks[i].visual = v[..p].trim().to_string();
                        if let Some(tx) = field(&v[p..], &["TEXTO EN PANTALLA"]) {
                            blocks[i].texto = tx.to_string();
                        }
                    }
                    _ => blocks[i].visual = v.to_string(),
                }
            }
            continue;
        }
        if let Some(v) = field(t, &["TEXTO EN PANTALLA", "TEXTO"]) {
            if let Some(i) = cur {
                blocks[i].texto = v.to_string();
            }
            continue;
        }
        if field(t, &["MOVIMIENTO", "DURACIÓN", "DURACION", "NOTA"]).is_some() {
            continue;
        }
        let labelled = field(t, &["VOZ"]);
        let voz = labelled.unwrap_or(t);
        // Loose lines inside a block ("Píldora magenta: \"TASAS\"", "Crash zoom…") are stage directions
        if labelled.is_none() && cur.is_some() && is_direction(t) {
            continue;
        }
        let voz = &strip_directions(voz);
        let i = match cur {
            Some(i) => i,
            None => {
                blocks.push(Block { name: "texto".into(), kind: "otro".into(), ..Default::default() });
                cur = Some(blocks.len() - 1);
                blocks.len() - 1
            }
        };
        if !blocks[i].voz.is_empty() {
            blocks[i].voz.push(' ');
        }
        blocks[i].voz.push_str(voz.trim());
    }
    // loose text before the timestamps (e.g. an audit table) is not voice
    if blocks.iter().any(|b| b.fin.is_some()) {
        blocks.retain(|b| b.fin.is_some());
    }
    blocks.retain(|b| !b.voz.trim().is_empty() || b.fin.is_some());
    let total: usize = blocks.iter().map(|b| b.words()).sum();
    out.timed = blocks.iter().any(|b| b.fin.is_some());
    out.duration = if out.timed {
        blocks.iter().filter_map(|b| b.fin).fold(0.0, f64::max)
    } else {
        (total as f64 / 180.0 * 60.0 * 10.0).round() / 10.0
    };
    out.blocks = blocks;
    out
}

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}

fn range(value: Option<f64>, r: &Value, metric: &str, unit: &str) -> Check {
    let (lo, hi) = (num(r, "min"), num(r, "max"));
    let target = num(r, "objetivo");
    let verdict = match value {
        None => "sin dato",
        Some(v) => {
            let margin = 0.1 * match (lo, hi) {
                (Some(l), Some(h)) => h - l,
                _ => hi.or(lo).unwrap_or(1.0).abs(),
            };
            if lo.map(|l| v >= l).unwrap_or(true) && hi.map(|h| v <= h).unwrap_or(true) {
                if lo.map(|l| v < l + margin).unwrap_or(false) || hi.map(|h| v > h - margin).unwrap_or(false) {
                    "borde"
                } else {
                    "ok"
                }
            } else {
                "fuera"
            }
        }
    };
    Check {
        metric: metric.into(),
        value: value.map(|v| (v * 10.0).round() / 10.0),
        unit: unit.into(),
        target,
        min: lo,
        max: hi,
        verdict: verdict.into(),
    }
}

fn flag(metric: &str, ok: bool) -> Check {
    Check { metric: metric.into(), value: Some(if ok { 1.0 } else { 0.0 }), unit: String::new(), target: None, min: None, max: None, verdict: if ok { "ok" } else { "fuera" }.into() }
}

fn score(checks: &[Check]) -> f64 {
    let rated: Vec<&Check> = checks.iter().filter(|c| c.verdict != "sin dato").collect();
    if rated.is_empty() {
        return 0.0;
    }
    let pts: f64 = rated.iter().map(|c| match c.verdict.as_str() { "ok" => 1.0, "borde" => 0.8, _ => 0.0 }).sum();
    (pts / rated.len() as f64 * 1000.0).round() / 10.0
}

/// Checks a parsed script (or a timeline: blocks with real start/end seconds) against the
/// targets. Same metrics as `validar_guion.py`, plus Orivon's voice-safety checks.
pub fn check(script: &ParsedScript, targets: &Value) -> Report {
    let g = &targets["guion"];
    let dur = script.duration;
    let total: usize = script.blocks.iter().map(|b| b.words()).sum();
    let voz: String = script.blocks.iter().map(|b| b.voz.as_str()).collect::<Vec<_>>().join(" ");
    let sents = sentences(&voz);
    let wps = if sents.is_empty() { 0.0 } else { total as f64 / sents.len() as f64 };
    let low: Vec<String> = words(&voz).into_iter().map(|w| w.to_lowercase()).collect();
    let second = if low.is_empty() { 0.0 } else { low.iter().filter(|w| SEGUNDA.contains(&w.as_str())).count() as f64 / low.len() as f64 * 100.0 };
    let mut checks = vec![
        range((dur > 0.0).then(|| total as f64 / dur * 60.0), &g["ppm_total"], "Palabras por minuto (total)", "ppm"),
        range((dur > 0.0).then(|| total as f64 * 60.0 / dur), &g["palabras_por_60s"], "Palabras escaladas a 60 s", ""),
        range(Some(wps), &g["palabras_por_oracion"], "Palabras por oración", ""),
        range(Some(second), &g["segunda_persona_pct"], "Segunda persona", "%"),
    ];
    if script.timed {
        let hook = script.blocks.iter().find(|b| b.kind == "gancho");
        let items: Vec<&Block> = script.blocks.iter().filter(|b| b.kind == "item").collect();
        let cta = script.blocks.iter().find(|b| b.kind == "cta");
        let giro = script.blocks.iter().find(|b| b.kind == "giro");
        // every template opens with a hook and closes with a CTA; a cut-off script fails here
        checks.push(flag("Estructura completa (gancho y CTA)", hook.is_some() && cta.is_some()));
        checks.push(range(hook.and_then(|b| b.dur()), &g["gancho_s"], "Duración del gancho", "s"));
        checks.push(range(hook.map(|b| b.words() as f64), &g["gancho_palabras"], "Palabras del gancho", ""));
        checks.push(range((!items.is_empty()).then(|| items.len() as f64), &g["items"], "Número de ítems", ""));
        checks.push(range(
            (!items.is_empty()).then(|| items.iter().filter_map(|b| b.dur()).sum::<f64>() / items.len() as f64),
            &g["item_dur_s"],
            "Duración media de ítem",
            "s",
        ));
        checks.push(range(cta.and_then(|b| b.ini).filter(|_| dur > 0.0).map(|i| i / dur * 100.0), &g["cta_inicio_pct"], "Inicio del CTA", "% del video"));
        checks.push(range(cta.and_then(|b| b.dur()), &g["cta_dur_s"], "Duración del CTA", "s"));
        if let Some(gb) = giro {
            checks.push(range(gb.ini.filter(|_| dur > 0.0).map(|i| i / dur * 100.0), &g["regancho_pct"], "Re-gancho", "% del video"));
        }
    } else {
        let lowv = voz.to_lowercase();
        let has_cta = targets["cta_palabras_clave"].as_array().map(|a| a.iter().filter_map(|k| k.as_str()).any(|k| lowv.contains(k))).unwrap_or(false);
        checks.push(flag("CTA presente (texto plano)", has_cta));
    }
    // Shared by both forms. The first 40 words must not greet.
    let first = low.iter().take(1).cloned().collect::<Vec<_>>().join(" ");
    checks.push(flag("Sin saludo al inicio", !matches!(first.as_str(), "hola" | "buenas" | "hey" | "saludos")));
    // Orivon speaks every word of VOZ: placeholders like [DATO: …] must never reach the voice.
    checks.push(flag("Sin marcadores [DATO] en la voz", !voz.contains('[') && !voz.to_uppercase().contains("DATO:")));
    let prose = prose_problems(&voz);
    checks.push(Check { verdict: if prose.is_empty() { "ok" } else { "fuera" }.into(), ..range(Some(prose.len() as f64), &serde_json::json!({ "max": 0 }), "Español natural (frases rotas o relleno)", "") });
    let mut rep = Report { score: score(&checks), words: total, duration: dur, checks, fixes: vec![] };
    rep.fixes = corrections(script, &rep);
    rep
}

/// Port of `correcciones()` from the skill's generar_local.py: tells the writer what to change.
pub fn corrections(script: &ParsedScript, rep: &Report) -> Vec<String> {
    let mut out = Vec::new();
    if !script.timed {
        out.push("El guion no tiene bloques con marcas [m:ss–m:ss]. Reescríbelo entero con la PLANTILLA FIJA y el FORMATO DEL GUION.".into());
        return out;
    }
    let dur = script.duration;
    let target = (dur * PPS).round();
    let fuera_total = rep.checks.iter().any(|c| c.metric.starts_with("Palabras") && c.metric != "Palabras por oración" && c.metric != "Palabras del gancho" && c.verdict == "fuera");
    if fuera_total {
        out.push(format!(
            "Ahora tiene {} palabras de VOZ y necesita unas {target} (rango {}–{}).",
            rep.words,
            (dur * 175.0 / 60.0).round(),
            (dur * 200.0 / 60.0).round()
        ));
    }
    for b in &script.blocks {
        let Some(d) = b.dur() else { continue };
        let meta = if b.kind == "gancho" { 13.0 } else { (d * PPS).round() };
        let diff = b.words() as f64 - meta;
        if diff.abs() >= 7.0 {
            let action = if diff < 0.0 { format!("faltan unas {} palabras: añade UNA frase completa con un ejemplo cotidiano o un paso concreto (sin inventar cifras y sin relleno)", -diff) } else { format!("quita unas {diff} palabras") };
            out.push(format!(
                "Bloque {} ({}–{} s): tiene {} palabras y debe tener ~{meta}: {action}.",
                b.name,
                b.ini.unwrap_or(0.0),
                b.fin.unwrap_or(0.0),
                b.words()
            ));
        }
    }
    for c in rep.checks.iter().filter(|c| c.verdict == "fuera") {
        if c.metric.starts_with("Palabras por minuto") || c.metric.starts_with("Palabras escaladas") {
            continue;
        }
        let rg = match (c.min, c.max) {
            (Some(a), Some(b)) => format!(" (rango {a}–{b})"),
            _ => String::new(),
        };
        out.push(match c.metric.as_str() {
            "Palabras por oración" => format!(
                "Las frases son largas ({:.1} palabras de media; máximo 13). Corta cada frase larga en dos con un punto. Usa punto en vez de coma o \"y\". Mantén el total de palabras.",
                c.value.unwrap_or(0.0)
            ),
            "Sin marcadores [DATO] en la voz" => "Quita los marcadores [DATO: …] y los corchetes de la VOZ: todo lo que está en VOZ se locuta. Si no tienes un dato verificable, no lo uses.".into(),
            "Español natural (frases rotas o relleno)" => {
                let voz: String = script.blocks.iter().map(|b| b.voz.as_str()).collect::<Vec<_>>().join(" ");
                prose_problems(&voz).into_iter().take(5).collect::<Vec<_>>().join(". ")
            }
            "Sin saludo al inicio" => "Empieza en frío: la primera palabra ya es el gancho, sin saludar.".into(),
            "Estructura completa (gancho y CTA)" => "Al guion le faltan bloques: debe empezar con [0:00–0:04] GANCHO y terminar con GIRO, CTA y REMATE como en la plantilla, cada uno con su VOZ. Escribe VISUAL en una sola frase corta para que quepa todo.".into(),
            m => format!("{m}: {}{rg}. Corrígelo.", c.value.map(|v| v.to_string()).unwrap_or_else(|| "falta".into())),
        });
    }
    if !out.is_empty() {
        out.push("Para alargar un ítem, añade una frase con un ejemplo concreto (sin inventar cifras). No repitas ideas. Devuelve el guion completo con el mismo formato y sin explicaciones.".into());
    }
    out
}

const TAIL_STOP: &[&str] = &[
    "de", "del", "la", "el", "los", "las", "lo", "le", "les", "se", "me", "te", "nos", "en", "sin", "para", "que", "y", "o", "a", "al", "con", "por", "un",
    "una", "unos", "unas", "su", "sus", "tu", "tus", "mi", "mis", "e", "u", "ni", "pero", "porque", "como", "cómo", "cuando", "sobre", "desde", "hasta",
    "entre", "hacia", "contra", "según", "tras", "ante", "bajo", "muy", "más", "menos", "este", "esta", "estos", "estas", "ese", "esa", "cada", "solo",
    "qué", "cual", "cuál", "donde", "dónde", "si", "tan", "es", "son", "está", "están", "hay",
];
/// Connectors that start a sentence of its own; anything else would leave a broken piece.
const SPLIT_AT: [&str; 5] = [" pero ", " así que ", " y luego ", " entonces ", " por eso "];

/// Drops connector words left hanging at the end of a short text ("Sesgos ocultos en sus datos de").
/// A stray capital glued to a word by the model ("¿PDónde está…"): two capitals and then small letters.
pub fn stray_capitals(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let at = w.find(|c: char| c.is_alphanumeric()).unwrap_or(0);
            let body: Vec<char> = w[at..].chars().take_while(|c| c.is_alphanumeric()).collect();
            let glued = body.len() >= 5 && body[0].is_uppercase() && body[1].is_uppercase() && body[2..].iter().all(|c| c.is_lowercase());
            if glued { format!("{}{}", &w[..at], &w[at + body[0].len_utf8()..]) } else { w.to_string() }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn dangles(s: &str) -> bool {
    let w: Vec<String> = s.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect();
    w.len() > 1 && w.last().map(|l| TAIL_STOP.contains(&l.as_str())).unwrap_or(false)
}

/// Removes the loose words a cut leaves at the end ("…para que", "…de la").
pub fn trim_dangling(s: &str) -> String {
    let mut ws: Vec<&str> = s.split_whitespace().collect();
    while ws.len() > 2 {
        let last = ws.last().unwrap().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if TAIL_STOP.contains(&last.as_str()) {
            ws.pop();
        } else {
            break;
        }
    }
    ws.join(" ").trim_end_matches([',', ';', ':']).to_string()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Breaks a long sentence only where both halves stand on their own (";", ":" or a connector such
/// as "pero"). A sentence that cannot be split stays whole: chopping it every 13 words put full
/// stops in the middle of ideas and the voice read nonsense.
fn split_long(sentence: &str, max: usize) -> Vec<String> {
    let whole = vec![sentence.trim().to_string()];
    if words(sentence).len() <= max {
        return whole;
    }
    let body = sentence.trim().trim_end_matches(['.', '!', '?', '…']);
    let end = sentence.trim().chars().last().filter(|c| matches!(c, '!' | '?')).unwrap_or('.');
    let first = words(body).first().map(|w| w.to_lowercase()).unwrap_or_default();
    // questions and subordinate openings ("Si usas…") need their second half
    if end != '.' || matches!(first.as_str(), "si" | "cuando" | "aunque" | "mientras" | "porque" | "como" | "para") {
        return whole;
    }
    let lower = body.to_lowercase();
    let mid = body.len() as i64 / 2;
    let mut cands: Vec<(usize, usize)> = body.char_indices().filter(|(_, ch)| *ch == ';').map(|(i, ch)| (i, ch.len_utf8())).collect();
    for k in SPLIT_AT {
        let mut from = 0;
        while let Some(p) = lower[from..].find(k) {
            let at = from + p;
            if body.is_char_boundary(at) && body.is_char_boundary(at + 1) {
                cands.push((at, 1));
            }
            from = at + k.len();
        }
    }
    let valid = |&(pos, skip): &(usize, usize)| words(&body[..pos]).len() >= 4 && words(&body[pos + skip..]).len() >= 4;
    match cands.into_iter().filter(valid).min_by_key(|(p, _)| (*p as i64 - mid).abs()) {
        Some((p, skip)) => {
            let a = format!("{}.", body[..p].trim().trim_end_matches([',', ';', ':']));
            let b = capitalize(body[p + skip..].trim()) + &end.to_string();
            let mut out = split_long(&a, max);
            out.extend(split_long(&b, max));
            out
        }
        None => whole,
    }
}

/// Deterministic safety net for local models that cannot count words: splits long sentences where
/// it is safe and drops whole trailing sentences of a VOZ far beyond its block (3 words per
/// second). It never cuts inside a sentence: the video follows the real voice, so a block a bit
/// longer than planned is harmless and half a sentence is not. Blocks, VISUAL and TEXTO EN PANTALLA are left untouched.
/// Small models put the block times by eye (a CTA at 78 %, an 8 s closing line). For a standard
/// 60 s script (hook, 3–5 items, turn, CTA, closing) the times come from the template, so every
/// VOZ gets the right word budget. Kept only if it fits this skill's ranges at least as well.
pub fn plan_times(text: &str, targets: &Value) -> String {
    let p = parse(text);
    let kinds: Vec<&str> = p.blocks.iter().map(|b| kind_of(&b.name)).collect();
    let n = kinds.iter().filter(|k| **k == "item").count();
    let order = |k: &str| ["gancho", "promesa", "item", "giro", "cta", "remate"].iter().position(|x| *x == k);
    let sorted = kinds.windows(2).all(|w| matches!((order(w[0]), order(w[1])), (Some(a), Some(b)) if a < b || (a == b && w[0] == "item")));
    let end = p.blocks.last().and_then(|b| b.fin).unwrap_or(0.0);
    let timed = p.blocks.iter().all(|b| b.ini.is_some() && b.fin.is_some());
    if !timed || !sorted || !(3..=5).contains(&n) || kinds.first() != Some(&"gancho") || !kinds.contains(&"cta") || !(55.0..=65.0).contains(&end) {
        return text.to_string();
    }
    let has = |k: &str| kinds.contains(&k);
    let first = if has("promesa") { 7.0 } else { 4.0 };
    let cta = if has("remate") { 52.0 } else { 56.0 };
    let items_end = if has("giro") { (first + n as f64 * 12.0).min(if n == 4 { 44.0 } else { 48.0 }).max(40.0) } else { cta };
    let mut item = 0.0;
    let mut spans = Vec::new();
    for k in &kinds {
        spans.push(match *k {
            "gancho" => (0.0, 4.0),
            "promesa" => (4.0, 7.0),
            "item" => {
                let at = |i: f64| (first + (items_end - first) * i / n as f64).round();
                item += 1.0;
                (at(item - 1.0), at(item))
            }
            "giro" => (items_end, cta),
            "cta" => (cta, if has("remate") { 56.0 } else { 60.0 }),
            _ => (56.0, 60.0),
        });
    }
    let ts = |t: f64| format!("{}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32);
    let mut i = 0;
    let planned = text
        .lines()
        .map(|l| match (timestamp(l), spans.get(i)) {
            (Some((_, _, name)), Some((a, z))) => {
                i += 1;
                format!("[{}–{}] {name}", ts(*a), ts(*z))
            }
            _ => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    let after = parse(&planned);
    if i == spans.len() && after.blocks.len() == p.blocks.len() && check(&after, targets).out_of_range() <= check(&p, targets).out_of_range() {
        planned
    } else {
        text.to_string()
    }
}

pub fn tighten(text: &str) -> String {
    const MAX_SENT: usize = 15;
    let mut dur: Option<f64> = None;
    let mut kind = String::new();
    let mut out: Vec<String> = Vec::new();
    for raw in text.lines() {
        let t = raw.replace("**", "");
        let tt = t.trim();
        if let Some((a, b, name)) = timestamp(tt) {
            dur = Some(b - a);
            kind = kind_of(&name).to_string();
            out.push(raw.to_string());
            continue;
        }
        let Some(v) = field(tt, &["VOZ"]) else {
            out.push(raw.to_string());
            continue;
        };
        let Some(d) = dur else {
            out.push(raw.to_string());
            continue;
        };
        let budget = if kind == "gancho" { 18 } else { ((d * PPS) * 1.25).round().max(12.0) as usize };
        let mut sents: Vec<String> = sentences(&strip_directions(v)).iter().flat_map(|s| split_long(s, MAX_SENT)).collect();
        let mut total: usize = sents.iter().map(|s| words(s).len()).sum();
        while total > budget && sents.len() > 1 {
            let last = sents.pop().unwrap();
            total -= words(&last).len();
        }
        out.push(format!("VOZ: {}", sents.join(" ")));
    }
    out.join("\n")
}

/// The script back in the skill's text format.
pub fn to_text(s: &ParsedScript) -> String {
    let ts = |t: f64| format!("{}:{:02}", (t / 60.0) as u32, (t % 60.0).round() as u32);
    let mut out = format!("TÍTULO: {}   FORMATO: {}   DURACIÓN: {:.0} s\n", s.title, s.format, s.duration);
    for b in &s.blocks {
        if let (Some(a), Some(z)) = (b.ini, b.fin) {
            out.push_str(&format!("[{}–{}] {}\n", ts(a), ts(z), b.name));
        }
        out.push_str(&format!("VOZ: {}\nVISUAL: {}\nTEXTO EN PANTALLA: {}\n", b.voz, b.visual, b.texto));
    }
    out
}

/// Re-times the blocks with the real voice track (scene windows grouped by block), so the same
/// checks can be run on the rendered episode. `spans` = (block index, start, end) per scene.
pub fn retime(script: &ParsedScript, spans: &[(usize, f64, f64)], total: f64) -> ParsedScript {
    let mut s = script.clone();
    for (i, b) in s.blocks.iter_mut().enumerate() {
        let mine: Vec<&(usize, f64, f64)> = spans.iter().filter(|(k, _, _)| *k == i).collect();
        if let (Some(f), Some(l)) = (mine.first(), mine.last()) {
            b.ini = Some(f.1);
            b.fin = Some(l.2);
        }
    }
    s.duration = total;
    s.timed = true;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_language_slips_are_repaired() {
        assert_eq!(promised_items("5 gastos hormiga que vacían tu cuenta"), Some(5));
        assert_eq!(promised_items("Los tres errores del café"), Some(3));
        assert_eq!(promised_items("Lo que tu jefe piensa"), None);
        assert_eq!(promised_items("10 trucos"), None);
        assert_eq!(fix_articles("para evitar la insomnio crónico. La noche y la mano"), "para evitar el insomnio crónico. La noche y la mano");
        assert_eq!(fix_articles("Tiene una problema en el mano"), "Tiene un problema en la mano");
        assert_eq!(whole_label("¡Casi compramos un elef", 24), "¡Casi compramos!");
        assert_eq!(whole_label("El control siente", 24), "El control siente");
        assert_eq!(whole_label("¿Fue ella?", 10), "¿Fue ella?");
        assert_eq!(fix_articles("¡O sea que necesita dormir un siesta!"), "¡O sea que necesita dormir una siesta!");
        assert_eq!(remove_tics("¿Y si tu batería durara el doble hoy mismo? Daña las celdas permanentemente hoy. Empieza hoy mismo."), "¿Y si tu batería durara el doble? Daña las celdas permanentemente. Empieza hoy mismo.");
        assert_eq!(remove_tics("Hoy mismito lo dejo hecho."), "Hoy mismito lo dejo hecho.");
        assert!(!is_clean_prose("Píldora magenta: COMISIONES. Tu banco cobra."));
        assert!(is_clean_prose("Tu banco cobra por cada retiro en un cajero ajeno."));
        let block = |v: &str| Block { voz: v.into(), ..Default::default() };
        let mut s = ParsedScript { blocks: vec![block("Manía uno. Usas el móvil en la cama."), block("Manía de siempre.")], ..Default::default() };
        align_items("4 errores que te roban el sueño", &mut s);
        assert_eq!(s.blocks[0].voz, "Error uno. Usas el móvil en la cama.");
        assert_eq!(s.blocks[1].voz, "Manía de siempre.");
        align_items("Lo que tu jefe piensa", &mut s);
        let step = |n: &str, v: &str| Block { name: n.into(), voz: v.into(), ..Default::default() };
        let mut m = ParsedScript { blocks: vec![step("ÍTEM 1", "Paso tres: cierra la puerta."), step("ÍTEM 2", "Número dos: deja enfriar."), step("ÍTEM 3", "Paso tres: limpia la rejilla.")], ..Default::default() };
        align_items("¿Sabías que tu nevera gasta más?", &mut m);
        assert_eq!(m.blocks.iter().map(|b| b.voz.as_str()).collect::<Vec<_>>(), ["Paso uno: cierra la puerta.", "Paso dos: deja enfriar.", "Paso tres: limpia la rejilla."]);
        let mut r = ParsedScript { blocks: vec![step("GANCHO", "Aquí tienes 2 razones para dormir."), step("ÍTEM 1", "Paso uno: descansas."), step("ÍTEM 2", "Paso dos: piensas.")], ..Default::default() };
        align_items("Por qué dormir", &mut r);
        assert_eq!(r.blocks[2].voz, "Razón dos: piensas.");
        let mut q = ParsedScript { blocks: vec![step("GANCHO", "Aquí tienes tres trucos."), step("ÍTEM 1", "Truco uno: lees."), step("ÍTEM 2", "Truco dos: anotas."), step("ÍTEM 3", "Truco tres: repasas."), step("ÍTEM 4", "La clave es practicar.")], ..Default::default() };
        align_items("Por qué se te olvida lo que lees", &mut q);
        assert_eq!(q.blocks[0].voz, "Aquí tienes cuatro trucos.");
        assert_eq!(q.blocks[4].voz, "Truco cuatro: la clave es practicar.");
        assert_eq!(remove_tics("No leas sin un objetivo claro para tu sesión de hoy mismo."), "No leas sin un objetivo claro para tu sesión de hoy mismo.");
        let named = |n: &str, v: &str| Block { name: n.into(), voz: v.into(), ..Default::default() };
        let mut h = ParsedScript { blocks: vec![named("GANCHO", "Nunca pidas vacaciones sin saber estas tres cosas."), named("ÍTEM 1", "a"), named("ÍTEM 2", "b"), named("ÍTEM 3", "c"), named("ÍTEM 4", "d")], ..Default::default() };
        align_items("Lo que tu jefe piensa", &mut h);
        assert_eq!(h.blocks[0].voz, "Nunca pidas vacaciones sin saber estas cuatro cosas.");
        assert_eq!(s.blocks[0].voz, "Error uno. Usas el móvil en la cama.");
    }

    fn targets() -> Value {
        serde_json::from_str(include_str!("../skills/biblia-reels/assets/objetivos.json")).unwrap()
    }

    const EJEMPLO: &str = "TÍTULO: 4 atajos de VS Code   FORMATO: Lista de herramientas   DURACIÓN: 60 s
[0:00–0:04] GANCHO
VOZ: Si todavía usas el ratón en VS Code, estos cuatro atajos te ahorran horas.
VISUAL: titular \"4 ATAJOS DE VS CODE\" (blanco + cian), mascota frente a un monitor, contador 1-2-3-4.
[0:04–0:15] ÍTEM 1
VOZ: Atajo uno. Buscas un archivo entre cien carpetas y te pierdes cada vez. Control más P abre cualquier archivo con solo escribir dos letras de su nombre. Ya no navegas, saltas directo.
VISUAL: árbol de carpetas infinito con X roja → caja de búsqueda que filtra → ✓ verde.
[0:15–0:26] ÍTEM 2
VOZ: Atajo dos. Tienes que cambiar la misma palabra veinte veces, una por una. Control más Shift más L la selecciona en todo el archivo a la vez. Escribes una sola vez y cambian todas.
[0:26–0:36] ÍTEM 3
VOZ: Atajo tres. Copias, borras y pegas una línea solo para moverla dos renglones. Alt más flecha la sube o la baja sin tocar el portapapeles. Limpio y sin romper nada.
[0:36–0:47] ÍTEM 4
VOZ: Atajo cuatro, el que más uso. Renombras una función y se te olvida cambiarla en otros tres archivos. Pones el cursor encima, pulsas F2 y la renombra en todo el proyecto de una sola vez.
[0:47–0:52] GIRO
VOZ: Y lo mejor: no necesitas instalar absolutamente nada, ya vienen dentro de VS Code.
[0:52–0:56] CTA
VOZ: Comenta ATAJOS y te mando la lista con los veinte que uso cada día.
TEXTO EN PANTALLA: ATAJOS
[0:56–1:00] REMATE
VOZ: Con el ratón programas tú. Con atajos, programan tus manos.
CHEQUEO: palabras=…";

    #[test]
    fn parses_the_skill_example() {
        let p = parse(EJEMPLO);
        assert_eq!(p.title, "4 atajos de VS Code");
        assert_eq!(p.format, "Lista de herramientas");
        assert_eq!(p.blocks.len(), 8);
        assert_eq!(p.blocks[0].kind, "gancho");
        assert_eq!(p.blocks[1].kind, "item");
        assert_eq!(p.blocks[6].kind, "cta");
        assert_eq!(p.blocks[6].texto, "ATAJOS");
        assert_eq!(p.duration, 60.0);
        assert!(p.blocks[0].visual.starts_with("titular"));
        assert_eq!(p.blocks[0].words(), 14);
    }

    #[test]
    fn example_is_mostly_in_range() {
        let rep = check(&parse(EJEMPLO), &targets());
        let fuera: Vec<_> = rep.checks.iter().filter(|c| c.verdict == "fuera").map(|c| c.metric.clone()).collect();
        assert!(rep.score >= 75.0, "score {} fuera {:?}", rep.score, fuera);
        assert!(rep.words > 150);
    }

    #[test]
    fn flags_placeholders_greetings_and_long_hooks() {
        let s = "[0:00–0:04] GANCHO\nVOZ: Hola chicos, hoy les traigo un video larguísimo sobre algo que nadie entiende muy bien todavía en esta ciudad enorme.\n\
                 [0:04–0:15] ÍTEM 1\nVOZ: Uno. Esto pasa [DATO: cifra] veces.\n[0:52–0:56] CTA\nVOZ: Comenta YA.";
        let rep = check(&parse(s), &targets());
        let v = |m: &str| rep.checks.iter().find(|c| c.metric == m).unwrap().verdict.clone();
        assert_eq!(v("Sin saludo al inicio"), "fuera");
        assert_eq!(v("Sin marcadores [DATO] en la voz"), "fuera");
        assert_eq!(v("Palabras del gancho"), "fuera");
        assert!(rep.fixes.iter().any(|f| f.contains("GANCHO")));
    }

    #[test]
    fn stage_directions_never_reach_the_voice() {
        let raw = "[0:04–0:15] ÍTEM 1\nVOZ: Manía uno. Las comisiones devoran tu ahorro. Píldora magenta: \"COMISIONES\"\nCrash zoom al billete\nPíldora cian: \"TASAS\"\nVISUAL: un billete\n";
        let p = parse(&tighten(raw));
        assert_eq!(p.blocks[0].voz, "Manía uno. Las comisiones devoran tu ahorro.");
        assert_eq!(strip_directions("El fondo de emergencia te salva (sonríe). Corte a negro: fin."), "El fondo de emergencia te salva .".replace(" .", " ."));
    }

    #[test]
    fn filler_and_broken_sentences_are_reported() {
        assert!(prose_problems("Usa esta app hoy mismo. Ahorra ahora mismo.").len() == 1);
        assert!(!prose_problems("Automatiza tu ahorro cada mes antes. De que el banco te cobre más.").is_empty());
        assert!(!prose_problems("Si usas la línea de crédito para compras pequeñas.").is_empty());
        assert!(prose_problems("Si usas la tarjeta para todo, pagas el doble. Detén la fuga. ¿Y si no?").is_empty());
        let s = "El banco te cobra por mover tu dinero entre cuentas propias pero puedes pedir que te quiten esa comisión.";
        assert_eq!(split_long(s, 13).len(), 2);
        assert!(prose_problems(&split_long(s, 13).join(" ")).is_empty());
    }

    #[test]
    fn words_and_sentences_match_python() {
        assert_eq!(words("Cuesta 1.000 dólares, o 3,5 mil."), vec!["Cuesta", "1.000", "dólares", "o", "3,5", "mil"]);
        assert_eq!(sentences("Manía uno. Esto cuesta 1.000 pesos. ¿Y ahora? Listo"), vec!["Manía uno.", "Esto cuesta 1.000 pesos.", "¿Y ahora?", "Listo"]);
        assert_eq!(kind_of("RE-GANCHO"), "giro");
        assert_eq!(kind_of("ÍTEM 3"), "item");
    }

    #[test]
    fn items_match_the_promise_and_repeats_are_seen() {
        let b = |n: &str, v: &str| Block { name: n.into(), voz: v.into(), ini: Some(0.0), fin: Some(4.0), ..Default::default() };
        let base = ParsedScript { blocks: vec![b("GANCHO", "Hola"), b("ÍTEM 1", "uno"), b("ÍTEM 2", "dos"), b("ÍTEM 3", "tres"), b("CTA", "Comenta")], ..Default::default() };
        let t = serde_json::json!({});
        let mut more = base.clone();
        fit_items(&mut more, 5, &t);
        assert_eq!(more.blocks.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["GANCHO", "ÍTEM 1", "ÍTEM 2", "ÍTEM 3", "ÍTEM 4", "ÍTEM 5", "CTA"]);
        drop_empty_items(&mut more);
        assert_eq!(more.blocks.len(), 5);
        let mut less = base.clone();
        fit_items(&mut less, 2, &t);
        assert_eq!(less.blocks.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["GANCHO", "ÍTEM 1", "ÍTEM 2", "CTA"]);
        let voz = "Error dos: lo dejas al cien. Se forman cristales gigantes. Bájalo al ochenta.";
        assert_eq!(replace_claim(voz, "Se forman cristales gigantes.", "Estos cristales no existen.").unwrap(), "Error dos: lo dejas al cien. Bájalo al ochenta.");
        assert_eq!(replace_claim(voz, "Se forman cristales gigantes.", "La batería se desgasta antes.").unwrap(), "Error dos: lo dejas al cien. La batería se desgasta antes. Bájalo al ochenta.");
        assert_eq!(replace_claim(voz, "Error dos: lo dejas al cien.", "Error dos: esto no daña nada."), None);
        assert!(same_sentence("Te mira al móvil y no a los ojos.", "Te mira al móvil y no a los ojos cuando le hablas."));
        assert!(!same_sentence("Error uno: cargas toda la noche.", "Error dos: usas un cable barato."));
    }
    #[test]
    fn sentences_are_planned_and_joined() {
        assert_eq!(strip_directions("Ser puntual es la clave. @vortica"), "Ser puntual es la clave.");
        let b = |n: &str| Block { name: n.into(), ..Default::default() };
        let mut s = ParsedScript { blocks: vec![b("GANCHO"), b("ÍTEM 1"), b("ÍTEM 2"), b("ÍTEM 3"), b("ÍTEM 4"), b("ÍTEM 5"), b("GIRO"), b("CTA")], ..Default::default() };
        assert_eq!(sentence_plan(&s, 13), [1, 3, 3, 3, 2, 2, 2, 1]);
        s.blocks.drain(4..6);
        assert_eq!(sentence_plan(&s, 13), [1, 5, 4, 4, 2, 1]);
        s.blocks.insert(1, b("ÍTEM 4"));
        assert_eq!(sentence_plan(&s, 13), [1, 4, 3, 3, 3, 2, 1]);
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(join_sentences(&v(&["Error uno: cargas toda la noche.", "Desconéctalo al ochenta"])).unwrap(), "Error uno: cargas toda la noche. Desconéctalo al ochenta.");
        assert!(join_sentences(&v(&["Una frase bien escrita.", ""])).is_none());
        assert_eq!(join_sentences(&v(&["Sabías que tu nevera gasta más."])).unwrap(), "¿Sabías que tu nevera gasta más?");
    }
    #[test]
    fn template_times_replace_guessed_ones() {
        let targets = serde_json::json!({ "guion": {
            "item_dur_s": { "min": 9, "max": 12.3 }, "cta_inicio_pct": { "min": 85, "max": 94 },
            "cta_dur_s": { "min": 2.4, "max": 4.8 }, "regancho_pct": { "min": 64, "max": 80 } } });
        let block = |t: &str, n: &str| format!("[{t}] {n}\nVOZ: Esta es una frase de prueba.\nVISUAL: x\nTEXTO EN PANTALLA: y\n");
        let guessed = [("0:00–0:04", "GANCHO"), ("0:04–0:15", "ÍTEM 1"), ("0:15–0:26", "ÍTEM 2"), ("0:26–0:36", "ÍTEM 3"), ("0:36–0:47", "GIRO"), ("0:47–0:52", "CTA"), ("0:52–1:00", "REMATE")]
            .iter()
            .map(|(t, n)| block(t, n))
            .collect::<String>();
        let p = parse(&plan_times(&guessed, &targets));
        assert_eq!(p.blocks.iter().map(|b| b.ini.unwrap()).collect::<Vec<_>>(), [0.0, 4.0, 16.0, 28.0, 40.0, 52.0, 56.0]);
        assert_eq!(p.blocks[6].fin, Some(60.0));
        // another skill whose structure is not this one keeps its own times
        let other = block("0:00–0:10", "INTRO") + &block("0:10–0:58", "HISTORIA");
        assert_eq!(plan_times(&other, &targets), other);
    }
    #[test]
    fn tighten_splits_and_fits_blocks() {
        let long = "[0:00–0:04] GANCHO\nVOZ: Nunca confíes ciegamente a una IA antes de evitar estos cuatro errores fatales que te cuestan nota en el examen final.\n\
                    [0:04–0:15] ÍTEM 1\nVOZ: Error uno, pedirle resúmenes largos sin verificar la fuente original del documento académico citado por el robot artificial de inteligencia generativa para estudiar bien hoy mismo en este momento exacto ahora ya para tus exámenes del mes.\n\
                    VISUAL: Robot con lupa.\nTEXTO EN PANTALLA: Error uno\n";
        let t = tighten(long);
        let p = parse(&t);
        assert_eq!(p.blocks.len(), 2);
        // nothing is cut in the middle of a sentence any more
        assert!(p.blocks[0].voz.ends_with("examen final."), "{}", p.blocks[0].voz);
        assert_eq!(sentences(&p.blocks[1].voz).len(), 1);
        assert_eq!(p.blocks[1].visual, "Robot con lupa.");
        assert_eq!(p.blocks[1].texto, "Error uno");
        // a script already inside the budget is left as it was (word for word)
        let ok = "[0:00–0:04] GANCHO\nVOZ: Cuatro errores que te bajan la nota sin que lo notes.\n";
        assert_eq!(parse(&tighten(ok)).blocks[0].voz, parse(ok).blocks[0].voz);
    }
}

/// Nobody answers the comments one by one: the call says what is true. The word to write stays.
/// "Comenta PLANTA y te mando la parte dos." -> "Comenta PLANTA si quieres la parte dos."
pub fn honest_call(voz: &str) -> String {
    for v in ["mando", "envío", "envio", "paso", "comparto", "regalo", "cuento", "doy", "dejo"] {
        let promise = format!(" y te {v} ");
        if let (true, Some(i)) = (voz.to_lowercase().contains("comenta"), voz.find(&promise)) {
            return format!("{} si quieres {}", voz[..i].trim_end_matches(','), &voz[i + promise.len()..]);
        }
    }
    voz.to_string()
}

/// Small models leave a word in capitals and go on shouting ("Comenta SUCCIÓN Y TE MANDO EL
/// EXPERIMENTO"), or stop in the middle of a word ("Flota como bur."). Only the first capital word
/// stays in capitals; a cut word is completed with the whole one used elsewhere in the script.
pub fn tidy_words(voz: &str, script_text: &str) -> String {
    let voz = &stray_capitals(voz);
    let core = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let shout = |w: &str| { let c = core(w); c.chars().filter(|x| x.is_alphabetic()).count() >= 2 && c.chars().all(|x| !x.is_lowercase()) };
    let words: Vec<&str> = voz.split_whitespace().collect();
    let first = words.iter().position(|w| shout(w));
    // acronyms (IA, ADN) are short and alone; a shout is a run of capitals
    let run = first.map(|i| words[i + 1..].iter().take_while(|w| shout(w) || core(w).chars().count() <= 1).filter(|w| shout(w)).count()).unwrap_or(0);
    let known: Vec<String> = script_text.split_whitespace().map(|w| core(w).to_lowercase()).filter(|w| w.chars().count() > 4).collect();
    let mut out: Vec<String> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let mut w = w.to_string();
        if run >= 2 && Some(i) != first && first.map(|f| i > f).unwrap_or(false) {
            w = w.to_lowercase();
        }
        let ends = w.ends_with(['.', '!', '?']);
        let c = core(&w).to_lowercase();
        if ends && (3..=5).contains(&c.chars().count()) && !known.contains(&c) {
            let whole: Vec<&String> = known.iter().filter(|k| k.starts_with(&c) && k.chars().count() >= c.chars().count() + 3).collect();
            // a real short word ("luz", "sol") also starts longer ones: complete only consonant-ended cuts
            let cut = c.chars().last().map(|x| "bcdfgjkpqtvrlmn".contains(x)).unwrap_or(false) && !SHORT_WORDS.contains(&c.as_str());
            if let (true, Some(k)) = (cut, whole.first()) {
                let tail: String = w.chars().rev().take_while(|x| !x.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
                w = format!("{k}{tail}");
            }
        }
        out.push(w);
    }
    out.join(" ")
}

const SHORT_WORDS: &[&str] = &[
    "sol", "mar", "sal", "pan", "tren", "color", "calor", "amor", "dolor", "olor", "sabor", "valor", "papel", "nivel", "metal", "final", "total", "real", "igual", "mal", "bien", "gran", "ser", "ver", "ir",
    "dar", "poder", "comer", "hacer", "poner", "tener", "saber", "salir", "abrir", "vivir", "subir", "mejor", "peor", "menor", "mayor", "ayer", "mujer", "joven", "orden", "común", "avión", "jabón", "razón",
    "motor", "actor", "autor", "error", "terror", "señal", "canal", "móvil", "fácil", "árbol", "azul", "miel", "piel", "hotel", "cartel", "reloj", "club", "chef", "robot", "chat", "bot", "web", "red", "edad",
];

#[cfg(test)]
mod tidy_tests {
    use super::*;

    #[test]
    fn shouting_and_cut_words_are_repaired() {
        let all = "El aire te empuja y flotas como una burbuja gigante invisible.";
        assert_eq!(tidy_words("Flota como bur.", all), "Flota como burbuja.");
        assert_eq!(stray_capitals("¡Qué bien! ¿PDónde está el dinero?"), "¡Qué bien! ¿Dónde está el dinero?");
        assert_eq!(stray_capitals("La IA de ChatGPT, YouTube, dos IAs y un PDF"), "La IA de ChatGPT, YouTube, dos IAs y un PDF");
        assert_eq!(tidy_words("Comenta SUCCIÓN Y TE MANDO EL EXPERIMENTO PARA PROBARLO EN CASA.", all), "Comenta SUCCIÓN y te mando el experimento para probarlo en casa.");
        assert_eq!(tidy_words("Comenta ATAJOS y te mando la lista.", all), "Comenta ATAJOS y te mando la lista.");
        assert_eq!(tidy_words("La IA lee tu ADN en segundos.", all), "La IA lee tu ADN en segundos.");
        assert_eq!(tidy_words("Brilla más que el sol.", "La solución está en el solar"), "Brilla más que el sol.");
    }
}

#[cfg(test)]
mod call_tests {
    #[test]
    fn the_call_to_comment_promises_nothing_nobody_will_do() {
        let f = super::honest_call;
        assert_eq!(f("Comenta PLANTA y te mando la parte dos de este dato."), "Comenta PLANTA si quieres la parte dos de este dato.");
        assert_eq!(f("Guárdalo y sígueme para más."), "Guárdalo y sígueme para más.");
    }
}
