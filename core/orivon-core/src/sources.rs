//! Real information for the scripts: before writing, the documentalist reads the encyclopedia
//! articles about the subject. A small model remembers little and fills the gaps by repeating
//! itself or inventing; with the facts in front of it, it tells names, places and numbers that
//! exist. Only the subject of the video leaves the computer, and without internet it is skipped.

use crate::brain::TaskKind;
use crate::comedy::{ask, plain};
use crate::db::DbPool;
use serde_json::json;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct Article {
    pub title: String,
    pub text: String,
}

/// What was read for the episode being made (only one is made at a time).
static READ: Mutex<Vec<Article>> = Mutex::new(Vec::new());

pub fn clear() {
    READ.lock().unwrap().clear();
}

/// The facts for a prompt, up to `max` characters shared by the articles. Empty when there are none.
pub fn text(max: usize) -> String {
    let a = READ.lock().unwrap();
    if a.is_empty() {
        return String::new();
    }
    let each = max / a.len();
    format!(
        "DATOS COMPROBADOS (material de consulta; cuéntalos con tus propias palabras, no copies frases, y no los contradigas):\n{}\n",
        a.iter().map(|x| format!("[{}] {}", x.title, cut(&x.text, each))).collect::<Vec<_>>().join("\n")
    )
}

/// Names of the articles, for the description of the video.
pub fn titles() -> Vec<String> {
    READ.lock().unwrap().iter().map(|a| a.title.clone()).collect()
}

/// Whole sentences up to `max` characters.
fn cut(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        return t.to_string();
    }
    let s: String = t.chars().take(max).collect();
    match s.rfind(". ") {
        Some(i) if i > max / 3 => s[..=i].to_string(),
        _ => s,
    }
}

fn stems(s: &str) -> Vec<String> {
    plain(s).split_whitespace().filter(|w| w.chars().count() >= 5).map(|w| w.chars().take(5).collect()).collect()
}

/// The search always returns something: it only counts when the article is about what was asked.
fn about(term: &str, title: &str) -> bool {
    let t = stems(title);
    let q = stems(term);
    if q.is_empty() || t.is_empty() { plain(title).contains(&plain(term)) } else { q.iter().any(|w| t.contains(w)) }
}

/// The introduction and the paragraphs that speak most about the subject.
fn digest(extract: &str, subject: &str, max: usize) -> String {
    let clean: String = extract.chars().filter(|c| !matches!(c, '\u{200b}' | '\u{ad}' | '\u{feff}')).collect();
    let stop = ["== referencias", "== vease tambien", "== véase también", "== enlaces externos", "== bibliografia", "== bibliografía", "== notas"];
    let mut paras: Vec<&str> = Vec::new();
    for l in clean.lines().map(str::trim) {
        if stop.iter().any(|s| l.to_lowercase().starts_with(s)) {
            break;
        }
        if !l.starts_with("==") && l.chars().count() > 60 {
            paras.push(l);
        }
    }
    let subject = stems(subject);
    let mut order: Vec<usize> = (1..paras.len()).collect();
    let hits = |i: usize| { let p = stems(paras[i]); subject.iter().filter(|w| p.contains(w)).count() };
    order.sort_by_key(|i| std::cmp::Reverse(hits(*i)));
    let mut keep: Vec<usize> = if paras.is_empty() { vec![] } else { vec![0] };
    let mut n = paras.first().map(|p| p.chars().count()).unwrap_or(0);
    for i in order {
        let c = paras[i].chars().count();
        if n + c <= max {
            keep.push(i);
            n += c;
        }
    }
    keep.sort_unstable();
    cut(&keep.into_iter().map(|i| paras[i]).collect::<Vec<_>>().join(" "), max)
}

async fn fetch(term: &str, subject: &str) -> anyhow::Result<Option<Article>> {
    let c = reqwest::Client::builder().timeout(Duration::from_secs(15)).user_agent("Orivon/0.5 (desktop app; script research)").build()?;
    let v: serde_json::Value = c
        .get("https://es.wikipedia.org/w/api.php")
        .query(&[
            ("action", "query"), ("generator", "search"), ("gsrsearch", term), ("gsrlimit", "1"), ("prop", "extracts"),
            ("explaintext", "1"), ("exlimit", "1"), ("redirects", "1"), ("format", "json"), ("formatversion", "2"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let p = &v["query"]["pages"][0];
    let title = p["title"].as_str().unwrap_or("").to_string();
    let text = digest(p["extract"].as_str().unwrap_or(""), subject, 4200);
    // "hormigas" leads to «Formicidae», which says so in its first line
    let first: String = text.chars().take(260).collect();
    let said = { let f = stems(&first); let q = stems(term); !q.is_empty() && q.iter().all(|w| f.contains(w)) };
    Ok(((about(term, &title) || said) && text.chars().count() > 200).then_some(Article { title, text }))
}

/// Reads up to three articles about the subject of the video.
pub async fn read_about(db: &DbPool, ws: &Path, subject: &str) {
    clear();
    crate::operation::stage("Guion", "Documentalista: buscando datos comprobados del tema");
    let r = ask(
        db,
        ws,
        "fact_checker",
        TaskKind::Light,
        "Eres documentalista. Dices en qué artículos de una enciclopedia en español están los datos para un video.".into(),
        format!("Video: {subject}\narticulos: de 2 a 4 títulos de artículos de enciclopedia, de 1 a 4 palabras cada uno, del más directo al más general. Nombres de cosas (animales, lugares, inventos, conceptos, personas), no preguntas ni ciencias enteras como «Biología» o «Historia»."),
        json!({ "type": "object", "required": ["articulos"], "properties": { "articulos": { "type": "array", "minItems": 2, "maxItems": 4, "items": { "type": "string", "minLength": 3, "maxLength": 50 } } } }),
    )
    .await;
    let Some((j, _)) = r else { return };
    let mut found: Vec<Article> = Vec::new();
    for t in j["articulos"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
        if found.len() >= 3 || crate::operation::cancel_requested() {
            break;
        }
        match fetch(t, subject).await {
            Ok(Some(a)) if !found.iter().any(|x| x.title == a.title) => found.push(a),
            Ok(_) => {}
            Err(e) => {
                tracing::warn!("fuentes: {e}");
                break;
            }
        }
    }
    tracing::info!("fuentes para «{subject}»: {}", found.iter().map(|a| a.title.as_str()).collect::<Vec<_>>().join(", "));
    *READ.lock().unwrap() = found;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_articles_about_what_was_asked_count() {
        assert!(about("plantas carnívoras", "Planta carnívora"));
        assert!(about("Pantanal", "Gran Pantanal"));
        assert!(about("Luna", "Luna"));
        assert!(!about("plantas carnívoras Pantanal", "Evento de extinción del Cuaternario"));
    }

    #[test]
    fn the_digest_keeps_the_introduction_and_what_speaks_of_the_subject() {
        let long = |s: &str| format!("{s} {}", "y sigue una explicación bastante larga del asunto que ocupa lugar".repeat(2));
        let x = format!("{}\n\n== Historia ==\n{}\n{}\n== Referencias ==\n{}", long("La drosera es una planta."), long("Un rey la dibujó."), long("Sus hojas pegajosas atrapan insectos."), long("Libro de insectos y hojas."));
        let d = digest(&x, "hojas que atrapan insectos", 330);
        assert!(d.starts_with("La drosera") && d.contains("pegajosas") && !d.contains("rey") && !d.contains("Libro"), "{d}");
    }

    /// Reads the real articles of a subject (needs internet): ORIVON_SUBJECT="plantas carnívoras".
    #[tokio::test]
    #[ignore]
    async fn real_articles() {
        let s = std::env::var("ORIVON_SUBJECT").unwrap_or("plantas carnívoras".into());
        println!("{:#?}", fetch(&s, &s).await.unwrap());
    }
}
