//! The critic of what is written in scenes or parts (sketches, episodes, novels and long videos).
//! A small model gives everything a 95 when asked for a mark, so it is not asked for one: it
//! answers nine concrete questions, reason first, and the mark is counted from the answers.

use crate::brain::TaskKind;
use crate::comedy::{ask, tidy_line};
use crate::db::DbPool;
use serde_json::{json, Map, Value};
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Comedy,
    Novel,
    Long,
}

/// (key, area, question)
fn questions(kind: Kind) -> [(&'static str, &'static str, &'static str); 9] {
    [
        ("arranque", "hook", "¿La primera frase muestra algo concreto que obliga a seguir? Un saludo, una presentación o una generalidad es NO"),
        ("en_juego", "hook", "¿Antes de los primeros 15 segundos (unas 35 palabras) ya se sabe qué está en juego?"),
        ("propio", "hook", "¿Mucha gente reconocería esto como algo suyo o como una duda que siempre tuvo?"),
        ("se_entiende", "clarity", "¿Se entiende quién habla, de qué y por qué, sin haber visto nada antes?"),
        ("logica", "clarity", "¿Cada parte sale de la anterior sin contradecirse ni saltar de tema?"),
        ("natural", "clarity", "¿Suena a gente hablando español latino, sin frases de folleto ni palabras raras?"),
        ("avanza", "retention", "¿Cada parte trae algo nuevo, sin repetir la misma idea con otras palabras?"),
        match kind {
            Kind::Comedy => ("gracia", "retention", "¿Hay al menos tres líneas que dan risa por lo que revelan del personaje, no por gritar o insultar?"),
            Kind::Novel => ("emocion", "retention", "¿Hay al menos un momento que cambia lo que un personaje sabe o siente?"),
            Kind::Long => ("asombro", "retention", "¿Hay al menos tres datos o historias que alguien contaría después a un amigo?"),
        },
        match kind {
            Kind::Comedy => ("final", "retention", "¿La última línea sorprende y sale de algo que se dijo antes?"),
            Kind::Novel => ("final", "retention", "¿Termina en un momento que obliga a ver el siguiente capítulo (o, si es el último, cierra la historia)?"),
            Kind::Long => ("final", "retention", "¿El cierre cumple lo que prometió el comienzo?"),
        },
    ]
}

/// From the answers to the review the rest of the company reads.
fn count(kind: Kind, answers: &Value) -> Option<Value> {
    let q = questions(kind);
    let ok = |k: &str| answers[k]["cumple"].as_bool();
    if q.iter().filter(|(k, _, _)| ok(k).is_some()).count() < 7 {
        return None;
    }
    // three questions per area: 4.5 with none, 9.3 with all
    let area = |a: &str| 4.5 + 1.6 * q.iter().filter(|(k, x, _)| *x == a && ok(k) == Some(true)).count() as f64;
    let (hook, clarity, retention) = (area("hook"), area("clarity"), area("retention"));
    let issues: Vec<String> = q.iter().filter(|(k, _, _)| ok(k) == Some(false)).map(|(k, _, _)| tidy_line(answers[*k]["motivo"].as_str().unwrap_or(""))).filter(|t| t.len() > 8).collect();
    Some(json!({
        "score": ((hook + clarity + retention) / 3.0 * 10.0).round(),
        "hook": hook, "clarity": clarity, "retention": retention,
        "accuracy_risk": if kind == Kind::Long { "medium" } else { "low" }, "issues": issues, "fixes": [], "method": "nueve preguntas"
    }))
}

/// Reviews a text. None when nobody could read it: a review is never made up.
pub(crate) async fn review(db: &DbPool, ws: &Path, kind: Kind, title: &str, text: &str) -> (Option<Value>, Option<String>) {
    crate::operation::stage("Guion", "Crítico: nueve preguntas sobre el guion");
    let q = questions(kind);
    let one = json!({ "type": "object", "required": ["motivo", "cumple"], "properties": { "motivo": { "type": "string", "minLength": 12, "maxLength": 150 }, "cumple": { "type": "boolean" } } });
    let props: Map<String, Value> = q.iter().map(|(k, _, _)| (k.to_string(), one.clone())).collect();
    let keys: Vec<&str> = q.iter().map(|(k, _, _)| *k).collect();
    // a very long text keeps its beginning and its end, which is what is judged the most
    let n = text.chars().count();
    let shown = if n > 11_000 { format!("{}\n[…]\n{}", text.chars().take(6_500).collect::<String>(), text.chars().skip(n - 4_000).collect::<String>()) } else { text.to_string() };
    let r = ask(
        db,
        ws,
        "av_evaluator",
        TaskKind::Critic,
        "Eres el espectador más exigente de un canal animado: si algo aburre, cambias de video. Respondes cada pregunta mirando SOLO el texto: primero motivo (cita o señala la parte exacta), después cumple. \
         Si dudas, cumple es false. Un guion normal falla dos o tres preguntas."
            .into(),
        format!("TÍTULO: {title}\nTEXTO:\n{shown}\n\nPREGUNTAS\n{}", q.iter().map(|(k, _, t)| format!("{k}: {t}.")).collect::<Vec<_>>().join("\n")),
        json!({ "type": "object", "required": keys, "properties": props }),
    )
    .await;
    match r {
        Some((j, by)) => (count(kind, &j), Some(by)),
        None => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_counted_and_never_made_up() {
        let all = |v: bool| Value::Object(questions(Kind::Comedy).iter().map(|(k, _, _)| (k.to_string(), json!({ "motivo": "la segunda línea no aporta", "cumple": v }))).collect());
        assert_eq!(count(Kind::Comedy, &all(true)).unwrap()["score"], 93.0);
        let bad = count(Kind::Comedy, &all(false)).unwrap();
        assert_eq!(bad["score"], 45.0);
        assert_eq!(bad["issues"].as_array().unwrap().len(), 9);
        assert!(count(Kind::Comedy, &json!({ "arranque": { "cumple": true } })).is_none());
    }
}
