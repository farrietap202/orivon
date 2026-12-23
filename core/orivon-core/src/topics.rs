//! Fresh episode titles. The old gate only rejected an identical title, so the channel kept
//! publishing the same idea ("¿A dónde se va tu sueldo?") with other words.

use crate::db::DbPool;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const STOP: &[&str] = &[
    "para", "como", "cómo", "este", "esta", "esto", "estos", "estas", "desde", "hasta", "sobre", "cuando", "cuándo", "donde", "dónde", "porque", "quien", "quién", "cada", "todo", "todos", "toda",
    "todas", "nadie", "nada", "algo", "casi", "solo", "sólo", "siempre", "nunca", "tienes", "puedes", "haces", "hacer", "hace", "hacen", "están", "estás", "eres", "sabías", "cosas", "errores",
    "error", "trucos", "truco", "secreto", "secretos", "razones", "formas", "maneras", "mejor", "mejores", "peor", "peores", "días", "minutos", "segundos", "verdad", "realmente", "parte", "contó",
    "dice", "dicen", "cuenta", "usar", "usas", "evitar", "arruinan", "destruyen", "gratis",
];

/// Content words of a title, cut to a rough stem ("ahorrar", "ahorro" -> "ahorr").
fn stems(title: &str) -> HashSet<String> {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3 && !STOP.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .map(|w| w.chars().take(5).collect())
        .collect()
}

/// Two titles tell the same idea: most of the content words of the shorter one are in the other.
pub fn same_idea(a: &str, b: &str) -> bool {
    let (x, y) = (stems(a), stems(b));
    let small = x.len().min(y.len());
    if small == 0 {
        return a.trim().eq_ignore_ascii_case(b.trim());
    }
    let common = x.intersection(&y).count();
    common as f64 / small as f64 >= 0.6 && (common >= 2 || small == 1)
}

pub fn is_repeated(title: &str, recent: &[String]) -> bool {
    recent.iter().any(|r| same_idea(title, r))
}

/// Two titles about the same thing told another way ("plantas que cazan carne" and "por qué las plantas
/// del Pantanal comen carne"): two content words in common.
pub fn same_subject(a: &str, b: &str) -> bool {
    const COMMON: [&str; 9] = ["perso", "gente", "mundo", "curio", "datos", "histo", "extra", "increí", "casa"];
    stems(a).intersection(&stems(b)).filter(|s| !COMMON.contains(&s.as_str())).count() >= 2
}

/// Subjects that already came up in several of the latest episodes.
pub fn worn_out(recent: &[String]) -> Vec<String> {
    let mut n: HashMap<String, (usize, String)> = HashMap::new();
    for t in recent.iter().take(10) {
        let words: Vec<String> = t.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
        for s in stems(t) {
            let full = words.iter().find(|w| w.starts_with(&s)).cloned().unwrap_or_else(|| s.clone());
            let e = n.entry(s).or_insert((0, full));
            e.0 += 1;
        }
    }
    let mut v: Vec<(usize, String)> = n.into_values().filter(|(c, _)| *c >= 2).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.into_iter().take(8).map(|(_, w)| w).collect()
}

pub fn recent_titles(db: &DbPool, n: usize) -> Vec<String> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT COALESCE(json_extract(script_json, '$.skill.topic'), title) FROM projects ORDER BY created_at DESC LIMIT ?1")
        .and_then(|mut st| st.query_map([n as i64], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
        .unwrap_or_default()
}

/// Asks the strategy director for several titles inside the niche and returns the first one whose
/// idea has not been told yet. None when the brain is unavailable or everything repeats.
pub async fn fresh_title(db: &DbPool, ws: &Path, niche: &str, pillars: &[String], samples: &[String], extra: &str) -> Option<String> {
    let recent = recent_titles(db, 60);
    let mut rejected: Vec<String> = Vec::new();
    for _ in 0..3 {
        let worn = worn_out(&recent);
        let r = crate::brain::think(
            db,
            ws,
            crate::brain::BrainRequest {
                agent_id: "strategy_director".into(),
                task: crate::brain::TaskKind::Strategy,
                system: "Eres el director de estrategia de un canal de reels virales en español. Propones 6 títulos de episodio MUY distintos entre sí \
                         (otro subtema, otra emoción y otra estructura cada uno: lista con número, «¿Sabías que…?», «¿Qué pasaría si…?», humor cotidiano, historia, mito) \
                         con gancho fuerte, concreto y verdadero. Máximo 9 palabras cada uno. Responde SOLO JSON: {\"titles\":[\"...\"]}"
                    .into(),
                prompt: format!(
                    "Nicho: {niche}\nSubtemas: {}\nEjemplos del tono: {}\nYA CONTADOS, prohibido repetir la idea aunque cambies las palabras: {}\n\
                     Temas agotados, no los uses: {}\n{}{extra}",
                    pillars.join(" · "),
                    samples.join(" | "),
                    recent.iter().take(30).cloned().collect::<Vec<_>>().join(" | "),
                    if worn.is_empty() { "ninguno".into() } else { worn.join(", ") },
                    if rejected.is_empty() { String::new() } else { format!("Rechazados por repetidos: {}\n", rejected.join(" | ")) },
                ),
                want_json: true,
                schema: None,
            },
        )
        .await;
        if !r.ok {
            return None;
        }
        let j = crate::brain::extract_json(&r.content).unwrap_or_default();
        let titles: Vec<String> = j["titles"]
            .as_array()
            .map(|a| a.iter().filter_map(|t| t.as_str().or_else(|| t["title"].as_str())).map(|t| t.trim().trim_matches('"').to_string()).collect())
            .unwrap_or_default();
        let tired = |t: &str| {
            let s = stems(t);
            worn.iter().filter(|w| s.contains(&w.chars().take(5).collect::<String>())).count()
        };
        let mut good: Vec<&String> = titles.iter().filter(|t| t.chars().count() > 8 && t.chars().count() < 110 && !is_repeated(t, &recent)).collect();
        good.sort_by_key(|t| tired(t));
        if let Some(t) = good.first() {
            return Some(t.to_string());
        }
        rejected.extend(titles.into_iter().take(6));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_idea_with_other_words_is_a_repeat() {
        assert!(same_idea("3 errores que evaporan tu sueldo cada mes", "Tu sueldo se evapora: el error de cada mes"));
        assert!(!same_idea("5 manías de los jefes en reuniones", "Tu sueldo se evapora cada mes"));
        assert!(!same_idea("¿Sabías que tu nevera te espía?", "¿Sabías que dormir poco engorda?"));
        assert!(is_repeated("El sueldo", &["Sueldo".into()]));
        assert!(same_subject("¿Por qué las plantas del Pantanal comen carne viva?", "El secreto biológico de las plantas que cazan carne"));
        assert!(!same_subject("Por qué las hormigas nunca hacen fila", "Por qué se te olvida lo que acabas de leer"));
    }

    #[test]
    fn worn_out_subjects_are_listed() {
        let r: Vec<String> = ["Tu sueldo se evapora", "Ahorra con este sueldo", "El gato y la luna"].iter().map(|s| s.to_string()).collect();
        assert_eq!(worn_out(&r), vec!["sueldo".to_string()]);
    }
}
