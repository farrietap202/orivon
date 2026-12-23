//! Long wide videos for YouTube with the drawn style of "biblia-reels": a promise, six to eight
//! chapters that build on each other and a payoff. Written part by part, because a small model
//! asked for twelve hundred words at once repeats itself; every part knows what was already said.

use crate::brain::TaskKind;
use crate::comedy::{ask, tidy_line};
use crate::db::DbPool;
use crate::production::{ProductionProject, SceneSpec, ScriptDraft};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::Path;

fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
}

/// Sentences of a part, with the very short ones joined to the next so a picture lasts long enough.
pub(crate) fn beats(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in crate::skill_check::sentences(text) {
        let s = s.trim().to_string();
        if words(&s) == 0 {
            continue;
        }
        match out.last_mut() {
            Some(l) if words(l) < 6 && words(l) + words(&s) <= 20 => {
                l.push(' ');
                l.push_str(&s);
            }
            _ => out.push(s),
        }
    }
    out
}

fn scene(index: usize, narration: String, block: &str, block_index: usize, role: &str, item: usize, total: usize) -> SceneSpec {
    SceneSpec {
        index,
        engine: "largo".into(),
        duration_sec: words(&narration) as f64 / 2.5 + 0.4,
        narration,
        camera_motion: "slow_push_in".into(),
        block: block.into(),
        block_index,
        role: role.into(),
        item_no: item,
        items_total: total,
        ..Default::default()
    }
}

pub async fn produce(db: &DbPool, ws: &Path, skill: &crate::skills::ActiveSkill, title: &str, pillar: &str, notes: Option<&str>) -> Result<ProductionProject> {
    let hw = crate::hardware::detect_hardware(Some(db))?;
    if crate::visuals::get_config(db).local_ai_enabled {
        crate::visuals::ensure_image_engine(ws).await;
    }
    crate::operation::stage("Dirección de arte", "El director creativo inventa un mundo nuevo para este video");
    let has_images = crate::visuals::can_illustrate(db, ws);
    let mut look = crate::art_direction::design(db, ws, title, &format!("@{}", crate::brand::handle()), has_images).await;
    look.composition = "full".into();
    look.theme.composition = "full".into();
    crate::motion2d::set_theme(Some(look.theme.clone()));
    crate::operation::checkpoint()?;

    let minutes = crate::calendar::get_config(db).youtube_minutes;
    // a little over a minute each with the hook and the closing: half a minute more, to be sure the
    // eight that allow ads in the middle are passed
    let n = (minutes - 0.3).round().clamp(3.0, 11.0) as usize;
    let charter = crate::trends::charter_text(db);
    let sys = format!(
        "Eres el guionista de los videos largos de un canal animado en español latino con millones de vistas. Explicas como quien le cuenta algo increíble a un amigo: preguntas, comparaciones con cosas de la casa, humor ligero y sorpresa. \
         Frases de 6 a 18 palabras. Una idea por frase. Cada parte abre una pregunta que solo se responde después. \
         Prohibido: relleno («en este video», «como todos sabemos», «es importante»), repetir una idea con otras palabras, inventar cifras, estudios o citas. Si no estás seguro de un número, dilo sin número.\n{charter}\n{}{}",
        crate::radar::patterns_for(db, "info"),
        crate::knowledge::owner_rules(db)
    );
    crate::sources::read_about(db, ws, title).await;
    crate::operation::checkpoint()?;
    let facts = crate::sources::text(7_000);
    crate::operation::stage("Guion", "Planeando un video largo para YouTube");
    let mut plan: Option<(Value, String)> = None;
    for _ in 0..3 {
        crate::operation::checkpoint()?;
        let r = ask(
            db,
            ws,
            "scriptwriter",
            TaskKind::Script,
            sys.clone(),
            format!(
                "{facts}\nPlanea un video de unos {minutes:.0} minutos sobre: «{title}».\n{}\
                 gancho: 2 o 3 frases que muestran lo más sorprendente y prometen algo que se cumplirá al final. \
                 partes: {n} capítulos que se construyen uno sobre otro (no una lista de datos sueltos). Cada uno: titulo de 2 a 6 palabras; de_que_trata con el dato, ejemplo o historia CONCRETA que contará, distinto de los demás, y con al menos un nombre propio, una especie, un lugar, una fecha o una medida real que lo haga único; pregunta que deja abierta para el siguiente. \
                 cierre: la respuesta a la promesa del gancho, con una idea que haga pensar. \
                 titulo: de 5 a 11 palabras, intrigante y honesto. miniatura: de 1 a 4 palabras.",
                notes.filter(|x| !x.trim().is_empty()).map(|x| format!("Notas del equipo: {}\n", x.chars().take(700).collect::<String>())).unwrap_or_default()
            ),
            json!({ "type": "object", "required": ["gancho", "partes", "cierre", "titulo", "miniatura"], "properties": {
                "gancho": { "type": "string", "minLength": 80, "maxLength": 420 },
                "partes": { "type": "array", "minItems": n, "maxItems": n, "items": { "type": "object", "required": ["titulo", "de_que_trata", "pregunta"], "properties": {
                    "titulo": { "type": "string", "maxLength": 46 }, "de_que_trata": { "type": "string", "minLength": 50, "maxLength": 320 }, "pregunta": { "type": "string", "maxLength": 140 } } } },
                "cierre": { "type": "string", "minLength": 60, "maxLength": 420 }, "titulo": { "type": "string", "maxLength": 86 }, "miniatura": { "type": "string", "maxLength": 34 } } }),
        )
        .await;
        if let Some((j, by)) = r {
            if j["partes"].as_array().map(|a| a.len() + 1 >= n).unwrap_or(false) {
                plan = Some((j, by));
                break;
            }
        }
    }
    let (mut plan, writer) = plan.ok_or_else(|| anyhow::anyhow!("no se pudo planear el video largo"))?;
    check_plan(db, ws, title, &mut plan).await;
    let s = |v: &Value| tidy_line(v.as_str().unwrap_or(""));
    let parts = plan["partes"].as_array().cloned().unwrap_or_default();
    let outline: String = parts.iter().enumerate().map(|(i, p)| format!("{}. {}: {}\n", i + 1, s(&p["titulo"]), s(&p["de_que_trata"]))).collect();
    let mut scenes: Vec<SceneSpec> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    for b in beats(&s(&plan["gancho"])) {
        scenes.push(scene(scenes.len() + 1, b.clone(), "GANCHO", 0, "hook", 0, 0));
        said.push(b);
    }
    for (i, p) in parts.iter().enumerate() {
        crate::operation::checkpoint()?;
        crate::operation::stage("Guion", &format!("Escribiendo la parte {} de {}: {}", i + 1, parts.len(), s(&p["titulo"])));
        let mut best: Vec<String> = Vec::new();
        let mut fix = String::new();
        for _ in 0..3 {
            let r = ask(
                db,
                ws,
                "scriptwriter",
                TaskKind::Script,
                sys.clone(),
                format!(
                    "{facts}\nVIDEO: {title}\nCAPÍTULOS:\n{outline}\nLO ÚLTIMO QUE SE DIJO:\n{}\n\nEscribe SOLO la narración del capítulo {}: {}. Trata de: {}\nTermina dejando esta pregunta en el aire, con tus palabras: {}\n{fix}\
                     De 10 a 14 frases, entre 130 y 165 palabras. Incluye una comparación con algo cotidiano y un detalle que sorprenda (cuéntalo directo, sin anunciarlo con «casi nadie sabe» ni «imagina que»). No pidas comentarios ni anuncies otra parte. No repitas nada de los otros capítulos ni anuncies el número de capítulo. Di nombres, lugares y medidas de verdad en vez de «algunas plantas» o «este lugar».{}",
                    crate::comedy::tail(&said.join("\n"), 900),
                    i + 1,
                    s(&p["titulo"]),
                    s(&p["de_que_trata"]),
                    s(&p["pregunta"]),
                    worn_out(&said)
                ),
                json!({ "type": "object", "required": ["frases"], "properties": { "frases": { "type": "array", "minItems": 9, "maxItems": 15, "items": { "type": "string", "minLength": 12, "maxLength": 170 } } } }),
            )
            .await;
            let Some((j, _)) = r else { continue };
            let text: String = j["frases"].as_array().map(|a| a.iter().map(s).filter(|x| !x.is_empty()).map(|x| if x.ends_with(['.', '!', '?', '…']) { x } else { format!("{x}.") }).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            let text = clean_part(&text, said.iter().any(|x| crate::comedy::plain(x).contains("casi nadie")));
            // sentences already said in another part are taken out
            let text = without_tics(&text, &said);
            let b: Vec<String> = beats(&text).into_iter().filter(|b| !said.iter().any(|o| crate::skill_check::same_sentence(o, b)) && !crate::comedy::unfit(b)).collect();
            let total: usize = b.iter().map(|x| words(x)).sum();
            if total > best.iter().map(|x| words(x)).sum::<usize>() {
                best = b;
            }
            if total >= 105 {
                break;
            }
            fix = format!("Tu versión anterior quedó corta o repetía ideas ({total} palabras nuevas): cuenta más detalles concretos.\n");
        }
        anyhow::ensure!(best.len() >= 3, "la parte {} no se pudo escribir", i + 1);
        let name = s(&p["titulo"]).trim_end_matches('.').to_string();
        scenes.push(SceneSpec { on_screen: name.clone(), ..scene(scenes.len() + 1, format!("{name}."), &name, i + 1, "capitulo", i + 1, parts.len()) });
        for b in best {
            scenes.push(scene(scenes.len() + 1, b.clone(), &name, i + 1, "other", i + 1, parts.len()));
            said.push(b);
        }
    }
    let end = parts.len() + 1;
    for b in beats(&s(&plan["cierre"])) {
        scenes.push(scene(scenes.len() + 1, b, "CIERRE", end, "remate", 0, 0));
    }
    scenes.push(scene(scenes.len() + 1, "¿Tú qué opinas? Te leo en los comentarios.".into(), "CIERRE", end, "remate", 0, 0));
    fact_check(db, ws, title, &mut scenes).await;
    // about 128 words are said in a minute: never below the length asked for
    drop_echoes(&mut scenes, (minutes * 131.0) as usize);
    crate::operation::checkpoint()?;

    let final_title = { let t = crate::skill_check::whole_label(&s(&plan["titulo"]), 86); if words(&t) < 3 { title.to_string() } else { t.trim_end_matches('.').to_string() } };
    crate::operation::set_title(&final_title);
    let whole = scenes.iter().map(|s| if s.role == "capitulo" { format!("\n[{}]", s.on_screen) } else { s.narration.clone() }).collect::<Vec<_>>().join(" ");
    let (critic, critic_provider) = crate::critic::review(db, ws, crate::critic::Kind::Long, &final_title, &whole).await;
    let project_id = crate::production::new_project_id();
    let mut media = crate::production::media_for_episode(db);
    crate::operation::stage("Voz", &format!("Narrando {} frases{}", scenes.len(), if media.tts_engine == "clone" { " con tu voz" } else { "" }));
    crate::visuals::unload_ollama().await;
    let voice = {
        let (ws2, id2, t2, sc2, mc2) = (ws.to_path_buf(), project_id.clone(), final_title.clone(), scenes.clone(), media.clone());
        tokio::task::spawn_blocking(move || crate::production::record_voice(&ws2, &id2, &t2, &sc2, "es", &mc2)).await??
    };
    for (sc, d) in scenes.iter_mut().zip(&voice.durations) {
        sc.duration_sec = *d;
    }
    crate::operation::checkpoint()?;
    // music composed for the video: calm under the story, brighter at the end
    if media.music_enabled && crate::media::pick_music(ws, 1).is_none() {
        let file = ws.join("renders").join(&project_id).join("musica.wav");
        let starts: Vec<f64> = voice.durations.iter().scan(0.0, |t, d| { let s = *t; *t += d; Some(s) }).collect();
        let total: f64 = voice.durations.iter().sum();
        let moods = ["suspenso", "alegre", "romance", "comedia"];
        let mut parts_m: Vec<crate::score::Part> = Vec::new();
        for (i, sc) in scenes.iter().enumerate() {
            let mood = if sc.block_index == end { "alegre" } else { moods[sc.block_index % moods.len()] };
            match parts_m.last_mut() {
                Some(p) if p.mood == mood => p.to = starts[i] + voice.durations[i],
                _ => parts_m.push(crate::score::Part { from: starts[i], to: starts[i] + voice.durations[i], mood: mood.into() }),
            }
        }
        let events: Vec<crate::score::Event> = scenes.iter().enumerate().filter(|(_, s)| s.role == "capitulo").flat_map(|(i, _)| [crate::score::Event { at: starts[i], kind: "whoosh" }, crate::score::Event { at: starts[i] + 0.35, kind: "campana" }]).collect();
        let f2 = file.clone();
        if tokio::task::spawn_blocking(move || crate::score::write(&f2, total, &parts_m, &events, 77)).await?.is_ok() {
            media.music_file = Some(file);
        }
    }
    crate::operation::stage("Escenas", "Director de arte y animación de escenas");
    let mut clip_notes = crate::visuals::fetch_scene_images(db, ws, &final_title, &mut scenes, &look).await;
    if media.tts_engine == "clone" && !voice.report.tts_engine.starts_with("clone") {
        clip_notes.push(format!("voz: tu voz no se pudo usar ({}); se narró con la voz local", crate::voiceclone::last_error().unwrap_or_default()));
    }
    crate::operation::checkpoint()?;
    crate::operation::stage("Voz y montaje", "Subtítulos, música y render final");
    look.theme = crate::motion2d::theme();
    let look_json = serde_json::to_value(&look)?;
    clip_notes.extend(crate::sources::titles().into_iter().map(|t| format!("source: {t}")));
    let text = scenes.iter().map(|s| s.narration.as_str()).collect::<Vec<_>>().join(" ");
    let picture = scenes.iter().find(|s| !s.shots.is_empty()).and_then(|s| s.shots.first().cloned());
    let draft = ScriptDraft {
        scenes: scenes.clone(),
        critic,
        writer,
        critic_provider,
        rewrites: 0,
        skill: Some(json!({ "id": skill.id, "name": skill.name, "version": skill.version_label, "rev": skill.rev, "candidate": skill.candidate, "format": "Video largo", "text": text, "topic": title })),
    };
    let (db2, ws2, t2, p2, id2) = (db.clone(), ws.to_path_buf(), final_title.clone(), pillar.to_string(), project_id.clone());
    let proj = tokio::task::spawn_blocking(move || {
        crate::production::produce_episode_recorded(&db2, &hw, &ws2, &t2, &p2, "es", Some(scenes), Some(&draft), &clip_notes, Some(&look_json), &id2, Some(voice), &media)
    })
    .await??;
    if let (Some(img), Some(out)) = (picture, proj.thumbnail_path.as_ref()) {
        let w = crate::skill_check::whole_label(&s(&plan["miniatura"]), 34);
        if let Err(e) = crate::motion2d::picture_thumbnail(Path::new(&img), if w.is_empty() { &final_title } else { w.trim_end_matches('.') }, Path::new(out)) {
            tracing::warn!("miniatura: {e}");
        }
    }
    Ok(proj)
}

/// Crutches of a small model: fine once, tiresome in every chapter. (words, times they may be used)
const TICS: [(&str, usize); 9] = [
    ("es como si", 2), ("como es posible que", 1), ("alguna vez", 1), ("sabias que", 1), ("una vez que", 2),
    ("la naturaleza siempre", 1), ("parece sacad", 1), ("obra maestra", 1), ("pero la realidad", 1),
];

fn times(said: &[String], tic: &str) -> usize {
    said.iter().map(|x| crate::comedy::plain(x).matches(tic).count()).sum()
}

/// Runs of four words with something to say ("actúan como una entidad única").
fn runs(s: &str) -> Vec<String> {
    let w: Vec<String> = crate::comedy::plain(s).split_whitespace().map(String::from).collect();
    w.windows(4).filter(|x| x.iter().filter(|y| y.chars().count() >= 5).count() >= 2).map(|x| x.join(" ")).collect()
}

/// The same words again and again tire more than a short chapter: a sentence built with a run of
/// words already heard goes out, while its chapter keeps enough to tell and the video its length.
fn drop_echoes(scenes: &mut Vec<SceneSpec>, floor: usize) {
    let mut total: usize = scenes.iter().map(|s| words(&s.narration)).sum();
    let mut heard: std::collections::HashSet<String> = Default::default();
    let mut left: std::collections::HashMap<usize, usize> = Default::default();
    for s in scenes.iter().filter(|s| s.role == "other") {
        *left.entry(s.block_index).or_default() += words(&s.narration);
    }
    scenes.retain(|s| {
        let r = runs(&s.narration);
        let n = left.get(&s.block_index).copied().unwrap_or(0);
        let w = words(&s.narration);
        if s.role == "other" && r.iter().any(|x| heard.contains(x)) && n >= w + 95 && total >= w + floor {
            total -= w;
            left.insert(s.block_index, n - w);
            return false;
        }
        heard.extend(r);
        true
    });
    for (i, s) in scenes.iter_mut().enumerate() {
        s.index = i + 1;
    }
}

/// Tells the writer which phrases were already used up.
fn worn_out(said: &[String]) -> String {
    let v: Vec<&str> = TICS.iter().filter(|(t, n)| times(said, t) >= *n).map(|t| t.0).collect();
    if v.is_empty() { String::new() } else { format!(" Muletillas ya gastadas, prohibidas en este capítulo: «{}».", v.join("», «")) }
}

/// Takes out the sentences with a worn-out phrase, as long as enough is left to tell.
fn without_tics(text: &str, said: &[String]) -> String {
    let all = crate::skill_check::sentences(text);
    let mut left: usize = all.iter().map(|x| words(x)).sum();
    let mut kept: Vec<String> = said.to_vec();
    let mut out: Vec<String> = Vec::new();
    for x in all {
        let p = crate::comedy::plain(&x);
        let worn = TICS.iter().any(|(t, n)| p.contains(t) && times(&kept, t) >= *n);
        if worn && left - words(&x) >= 105 {
            left -= words(&x);
            continue;
        }
        kept.push(x.clone());
        out.push(x);
    }
    out.join(" ")
}

/// A chapter built on something false cannot be saved sentence by sentence: the plan is looked at first.
async fn check_plan(db: &DbPool, ws: &Path, title: &str, plan: &mut Value) {
    crate::operation::stage("Guion", "Verificador de datos: revisa el plan antes de escribir");
    let parts = plan["partes"].as_array().cloned().unwrap_or_default();
    let one = json!({ "type": "object", "required": ["motivo", "cierto", "corregido"], "properties": {
        "motivo": { "type": "string", "maxLength": 160 }, "cierto": { "type": "boolean" }, "corregido": { "type": "string", "maxLength": 320 } } });
    let r = ask(
        db,
        ws,
        "fact_checker",
        TaskKind::Critic,
        "Eres verificador de datos de un canal en español. Revisas de qué trata cada capítulo ANTES de escribirlo. En orden: motivo = qué se sabe de verdad sobre eso (¿pasa en ese lugar?, ¿esa especie o persona existe?, ¿la medida es posible?); cierto = false SOLO si algo es falso, exagerado o le pasa a otra especie o lugar; que el material no lo mencione no lo hace falso: usa también lo que sabes; \
         corregido = si es false, el mismo capítulo contado con lo que sí es verdad, concreto y sorprendente; si es true, vacío."
            .into(),
        format!("{}\nVideo: {title}\n{}", crate::sources::text(6_000), parts.iter().enumerate().map(|(i, p)| format!("{}. {}: {}", i + 1, p["titulo"].as_str().unwrap_or(""), p["de_que_trata"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n")),
        json!({ "type": "object", "required": ["capitulos"], "properties": { "capitulos": { "type": "array", "minItems": parts.len(), "maxItems": parts.len(), "items": one } } }),
    )
    .await;
    let Some((j, _)) = r else { return };
    for (i, c) in j["capitulos"].as_array().into_iter().flatten().enumerate().take(parts.len()) {
        let new = tidy_line(c["corregido"].as_str().unwrap_or(""));
        if c["cierto"] == false && words(&new) >= 8 {
            tracing::info!("plan, capítulo {}: {}", i + 1, c["motivo"].as_str().unwrap_or(""));
            plan["partes"][i]["de_que_trata"] = json!(new);
        }
    }
}

/// Every claim is looked at again; the doubtful ones are said without the doubt or taken out.
/// What does not belong in the middle of a long video: asking for comments, announcing a second
/// part, or opening every fact with the same words.
fn clean_part(text: &str, already_said: bool) -> String {
    let mut used = already_said;
    let mut out: Vec<String> = Vec::new();
    for s in crate::skill_check::sentences(text) {
        let p = crate::comedy::plain(&s);
        let p = p.trim_start_matches(|c: char| !c.is_alphanumeric());
        if ["comenta ", "comentame", "suscribete", "siguenos", "sigueme", "dale like"].iter().any(|x| p.starts_with(x)) || p.starts_with("palabra clave") || p.contains("parte 2") || p.contains("segunda parte") {
            continue;
        }
        let tic = ["Casi nadie sabe que ", "Lo que casi nadie sabe es que ", "Pocos saben que "].iter().find_map(|t| s.strip_prefix(t));
        match tic {
            Some(rest) if used => {
                let mut c = rest.chars();
                out.push(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default());
            }
            _ => {
                used |= tic.is_some();
                out.push(s);
            }
        }
    }
    out.join(" ")
}

async fn fact_check(db: &DbPool, ws: &Path, title: &str, scenes: &mut Vec<SceneSpec>) {
    crate::operation::stage("Guion", "Verificador de datos: revisa cada afirmación");
    let idx: Vec<usize> = scenes.iter().enumerate().filter(|(_, s)| s.role == "other").map(|(i, _)| i).collect();
    let mut drop: Vec<usize> = Vec::new();
    for group in idx.chunks(16) {
        if crate::operation::cancel_requested() {
            return;
        }
        let r = ask(
            db,
            ws,
            "fact_checker",
            TaskKind::Light,
            "Eres verificador de datos de un canal en español. De cada frase decide si lo que afirma es correcto según el conocimiento general. Las preguntas, bromas, comparaciones y opiniones son correctas. \
             Devuelve SOLO las que sean falsas, dudosas o traigan una cifra inventada: n = número de la frase, motivo = qué está mal, corregida = una frase verdadera que ocupe su lugar, de largo parecido. Si no se puede arreglar, corregida vacía. \
             También es mala toda frase que diga que un alimento, un producto o una costumbre enferma, cura, altera las hormonas o cambia las emociones, si no es algo que cualquier médico confirmaría: corrígela con lo que sí se sabe, sin alarma. \
             Y la que contradiga los datos comprobados, o diga de un lugar lo que pasa en otro. Que un dato correcto no salga en ese material no lo hace falso."
                .into(),
            format!("{}\nTema: {title}\n{}", crate::sources::text(6_000), group.iter().enumerate().map(|(k, i)| format!("{}. {}", k + 1, scenes[*i].narration)).collect::<Vec<_>>().join("\n")),
            json!({ "type": "object", "required": ["malas"], "properties": { "malas": { "type": "array", "maxItems": 6, "items": { "type": "object", "required": ["n", "motivo", "corregida"], "properties": {
                "n": { "type": "integer" }, "motivo": { "type": "string", "maxLength": 140 }, "corregida": { "type": "string", "maxLength": 170 } } } } } }),
        )
        .await;
        let Some((j, _)) = r else { continue };
        for m in j["malas"].as_array().cloned().unwrap_or_default() {
            let Some(i) = m["n"].as_u64().and_then(|n| group.get((n as usize).wrapping_sub(1))) else { continue };
            let new = tidy_line(m["corregida"].as_str().unwrap_or(""));
            if words(&new) >= 5 && new.ends_with(['.', '!', '?']) {
                scenes[*i].narration = new;
            } else if words(&new) == 0 {
                drop.push(*i);
            }
        }
    }
    drop.sort_unstable();
    for i in drop.into_iter().rev().take(8) {
        scenes.remove(i);
    }
    for (i, s) in scenes.iter_mut().enumerate() {
        s.index = i + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_video_does_not_ask_for_comments_halfway() {
        let t = "Casi nadie sabe que el pulpo tiene tres corazones. Comenta pulpo y te cuento más en la parte 2. Casi nadie sabe que su sangre es azul.";
        assert_eq!(clean_part(t, false), "Casi nadie sabe que el pulpo tiene tres corazones. Su sangre es azul.");
        assert!(clean_part(t, true).starts_with("El pulpo tiene"));
    }

    #[test]
    fn a_crutch_is_not_used_in_every_chapter() {
        let said: Vec<String> = ["¿Cómo es posible que una planta cace?", "Es como si la tierra fuera una despensa.", "Es como si pusieran pegamento."].map(String::from).into();
        assert!(worn_out(&said).contains("es como si") && !worn_out(&said).contains("alguna vez"));
        let filler = "La drosera cierra sus hojas despacio y las gotas brillan con el sol de la mañana. ".repeat(8);
        let t = format!("¿Cómo es posible que se mueva? Es como si fuera una caja. {filler}");
        let out = without_tics(&t, &said);
        assert!(!out.contains("posible") && !out.contains("caja") && out.contains("drosera"), "{out}");
        // with little to tell nothing is taken out
        assert!(without_tics("¿Cómo es posible que se mueva?", &said).contains("posible"));
    }

    #[test]
    fn the_same_words_are_not_heard_again_and_again() {
        let long = "Los machos salen de noche y buscan un punto de encuentro entre los árboles más altos del jardín. ".repeat(1);
        let mut v = vec![scene(1, "En la colonia todas actúan como una entidad única.".into(), "A", 1, "other", 1, 2)];
        for i in 0..7 {
            v.push(scene(i + 2, format!("{} {long}", ["Primero", "Segundo", "Tercero", "Cuarto", "Quinto", "Sexto", "Séptimo"][i]).replace("machos", ["machos", "gatos", "loros", "peces", "sapos", "monos", "zorros"][i]).replace("jardín", ["jardín", "bosque", "patio", "campo", "monte", "valle", "parque"][i]), "B", 2, "other", 2, 2));
        }
        v.push(scene(9, "Las hormigas actúan como una entidad única siempre.".into(), "B", 2, "other", 2, 2));
        let mut same = v.clone();
        drop_echoes(&mut same, 1_000);
        assert_eq!(same.len(), v.len());
        drop_echoes(&mut v, 0);
        let all = v.iter().map(|s| s.narration.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(all.matches("entidad única").count(), 1);
        assert_eq!(v.last().unwrap().index, v.len());
        // a chapter never ends up almost empty
        assert!(v.iter().filter(|s| s.block_index == 2).map(|s| words(&s.narration)).sum::<usize>() >= 95);
    }

    #[test]
    fn short_sentences_share_a_picture() {
        let b = beats("Mira esto. Es el animal más ruidoso del planeta y cabe en tu mano. ¿Cómo lo hace? Con una pinza que se cierra tan rápido que el agua hierve.");
        assert_eq!(b.len(), 2, "{b:?}");
        assert!(b[0].starts_with("Mira esto. Es el animal"));
    }
}
