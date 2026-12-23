//! The stage: animated episodes with several characters, sets and scenes, in vertical or wide.
//!
//! A play is written somewhere else (comedy, novels). Here it is cast, its sets are drawn, the
//! voices are recorded — every one is the owner's voice, transformed for each character — and the
//! puppets of `toon` perform it: who speaks moves the mouth, the camera cuts to whoever matters,
//! music and effects are composed for the story, and the result is assembled as a normal project.

use crate::audio::SpokenLine;
use crate::db::DbPool;
use crate::production::{ProductionProject, SceneSpec, ScriptDraft, VoiceTake};
use crate::toon::{self, Act, Actor, Mouth};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tiny_skia::{Color, FilterQuality, Paint, Pixmap, PixmapPaint, Rect, Transform};

/// `who` of a line said by the narrator.
pub const NARRATOR: usize = 99;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub who: usize,
    pub text: String,
    pub mood: String,
    pub pose: String,
    /// Face of the others while they listen.
    pub react: String,
    /// English description of an object shown alone during the line.
    pub object: String,
    /// The laugh or the blow falls on this line: a beat before it, a reaction after it.
    pub hit: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub set: usize,
    /// Characters on stage, from left to right.
    pub cast: Vec<usize>,
    /// Short caption when the scene opens ("Esa misma noche"); empty = none.
    pub caption: String,
    /// Mood of the music (see `score::MOODS`); empty = silence.
    pub music: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub name: String,
    pub prompt: String,
    /// Picture already drawn in another chapter.
    pub image: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Play {
    /// sketch | episodio | novela
    pub kind: String,
    pub title: String,
    /// Small line over the title ("Capítulo 3").
    pub kicker: String,
    pub cast: Vec<Actor>,
    pub sets: Vec<Set>,
    pub scenes: Vec<Scene>,
    /// Scene after which the title appears (0 = before everything); None = no title.
    pub title_after: Option<usize>,
    /// What the narrator says over the title.
    pub title_voice: String,
    /// Text of the last card ("Continuará…"); empty = none.
    pub closing: String,
    pub closing_voice: String,
    /// Who is left with the awkward face at the end, and who laughs.
    pub victim: Option<usize>,
    pub laughs: Option<usize>,
    /// Two to four words for the thumbnail.
    pub thumb: String,
    pub seed: u64,
}

impl Play {
    /// Everything that is said, with the name of who says it.
    pub(crate) fn text(&self) -> String {
        self.scenes
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let set = self.sets.get(s.set).map(|x| x.name.as_str()).unwrap_or("");
                let lines: String = s.lines.iter().map(|l| format!("{}: {}\n", self.cast.get(l.who).map(|a| a.name.as_str()).unwrap_or("?"), l.text)).collect();
                format!("[Escena {} · {set}]\n{lines}", i + 1)
            })
            .collect()
    }
}

/// What the camera sees during a beat.
#[derive(Debug, Clone, PartialEq)]
enum Shot {
    Title,
    Closing,
    /// Everybody in the scene.
    All(usize),
    One(usize, usize),
    Close(usize, usize),
    Object(usize, usize),
    Stare(usize, usize),
    Laugh(usize, usize),
}

struct Beat {
    shot: Shot,
    /// (scene, line)
    line: Option<(usize, usize)>,
    say: SpokenLine,
    /// Speaker of the beat when it is not a line of the script (a laugh).
    who: Option<usize>,
    caption: String,
    fx: Vec<&'static str>,
}

fn scene_of(s: &Shot) -> usize {
    match s {
        Shot::All(i) | Shot::One(i, _) | Shot::Close(i, _) | Shot::Object(i, _) | Shot::Stare(i, _) | Shot::Laugh(i, _) => *i,
        _ => usize::MAX,
    }
}

/// Voice of each character: the first man is the owner as he is; the rest are him transformed.
pub fn cast_voices(cast: &[Actor]) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    cast.iter()
        .map(|a| {
            let k = a.kind.as_str();
            let n = seen.entry(k.to_string()).or_insert(0);
            *n += 1;
            match (k, *n) {
                ("hombre", 1) => "hombre".into(),
                ("hombre", n) => format!("hombre{}", 2 + n % 2),
                ("mujer", 1) => "mujer".into(),
                ("mujer", n) => format!("mujer{}", 2 + n % 2),
                ("nino", n) | ("nina", n) => if n % 2 == 1 { k.to_string() } else { format!("{k}2") },
                _ => k.to_string(),
            }
        })
        .collect()
}

/// Piper voice and pitch of a character when the owner's voice is switched off.
fn stand_in(voice: &str) -> (&'static str, f64) {
    const MALE: &str = "es_MX-ald-medium";
    const FEMALE: &str = "es_MX-claude-high";
    match voice {
        "hombre2" => (MALE, 0.88),
        "hombre3" => (MALE, 1.14),
        "mujer" => (FEMALE, 1.05),
        "mujer2" => (FEMALE, 1.18),
        "mujer3" => (FEMALE, 0.98),
        "abuela" => (FEMALE, 0.92),
        "abuelo" => (MALE, 0.92),
        "nino" => (MALE, 1.50),
        "nino2" => (MALE, 1.42),
        "nina" => (FEMALE, 1.40),
        "nina2" => (FEMALE, 1.50),
        "robot" => (MALE, 1.24),
        _ => (MALE, 1.0),
    }
}

fn beats(p: &Play, voices: &[String], tune: &crate::tuning::Tuning) -> Vec<Beat> {
    let novel = p.kind == "novela";
    let pace = tune.pauses.clamp(0.6, 1.6);
    let mut out: Vec<Beat> = Vec::new();
    let say = |who: usize, text: &str, mood: &str, gap: f64| -> SpokenLine {
        let v = if who == NARRATOR { "hombre" } else { voices.get(who).map(String::as_str).unwrap_or("hombre") };
        let (piper, pitch) = stand_in(v);
        SpokenLine {
            voice: v.into(),
            piper_voice: piper.into(),
            pitch,
            exaggeration: match mood { "enojo" | "sorpresa" => 0.75, "triste" => 0.6, "orgullo" | "feliz" | "risa" => 0.65, _ => 0.52 },
            ..SpokenLine::new(text, gap)
        }
    };
    let title = |out: &mut Vec<Beat>| {
        let spoken = !p.title_voice.trim().is_empty();
        out.push(Beat {
            shot: Shot::Title,
            line: None,
            say: if spoken { say(NARRATOR, &p.title_voice, "normal", 0.7) } else { SpokenLine::new("", if novel { 3.4 } else { 2.2 }) },
            who: None,
            caption: String::new(),
            fx: vec!["whoosh", if novel { "golpe" } else { "brillo" }],
        });
    };
    if p.title_after == Some(0) {
        title(&mut out);
    }
    let last_scene = p.scenes.len().saturating_sub(1);
    for (si, sc) in p.scenes.iter().enumerate() {
        let n = sc.lines.len();
        let mut since_all = 0usize;
        let mut prev: Option<usize> = None;
        // in a drama a silent face weighs only when it is not every third line
        let mut since_stare = usize::MAX / 2;
        for (li, l) in sc.lines.iter().enumerate() {
            since_stare += 1;
            let strong = matches!(l.mood.as_str(), "enojo" | "sorpresa" | "triste");
            let shot = if !l.object.is_empty() {
                Shot::Object(si, li)
            } else if l.who == NARRATOR || li == 0 || (since_all >= 5 && !l.hit && sc.cast.len() > 1) {
                Shot::All(si)
            } else if l.hit || (novel && strong) {
                Shot::Close(si, l.who)
            } else {
                Shot::One(si, l.who)
            };
            since_all = if matches!(shot, Shot::All(_)) { 0 } else { since_all + 1 };
            // a beat before the blow, a breath when somebody else answers
            let next_hits = sc.lines.get(li + 1).map(|x| x.hit).unwrap_or(false);
            let gap = if next_hits { 0.42 } else if li + 1 == n { 0.45 } else if novel { 0.34 } else { 0.18 } * pace;
            out.push(Beat {
                shot,
                line: Some((si, li)),
                say: say(l.who, &l.text, &l.mood, gap),
                who: None,
                caption: if li == 0 { sc.caption.clone() } else { String::new() },
                fx: if li == 0 && si > 0 { vec!["whoosh"] } else { vec![] },
            });
            prev = Some(l.who).filter(|w| *w != NARRATOR).or(prev);
            let ends = si == last_scene && li + 1 == n;
            if l.hit && !ends && (!novel || since_stare >= 5) {
                since_stare = 0;
                // whoever receives the blow
                let to = sc.cast.iter().copied().find(|c| *c != l.who).unwrap_or(l.who);
                let secs = if novel { 1.5 } else { 1.05 };
                out.push(Beat { shot: Shot::Stare(si, to), line: None, say: SpokenLine::new("", secs), who: None, caption: String::new(), fx: vec![if novel { "golpe" } else { "" }] });
            }
        }
        if p.title_after == Some(si + 1) {
            title(&mut out);
        }
    }
    if let Some(v) = p.victim {
        let mut s = SpokenLine::new("", if p.laughs.is_some() { tune.reaction * 0.55 } else { tune.reaction });
        s.sfx = if novel { String::new() } else { "grillos".into() };
        out.push(Beat { shot: Shot::Stare(last_scene, v), line: None, say: s, who: None, caption: String::new(), fx: vec![if novel { "tension" } else { "" }] });
        if let Some(l) = p.laughs.filter(|_| !novel) {
            let laugh = ["¡Ja, ja, ja, ja!", "¡Ja, ja, ja! ¡Ay, no!", "¡Ja, ja, ja, ja, ja!"][p.seed as usize % 3];
            out.push(Beat { shot: Shot::Laugh(last_scene, l), line: None, say: say(l, laugh, "risa", 0.5), who: Some(l), caption: String::new(), fx: vec!["remate"] });
        }
    }
    if !p.closing.is_empty() {
        let spoken = !p.closing_voice.trim().is_empty();
        out.push(Beat {
            shot: Shot::Closing,
            line: None,
            say: if spoken { say(NARRATOR, &p.closing_voice, "normal", 1.2) } else { SpokenLine::new("", 3.2) },
            who: None,
            caption: String::new(),
            fx: vec!["whoosh"],
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Sets
// ---------------------------------------------------------------------------------------------

struct Art {
    sets: Vec<Option<PathBuf>>,
    objects: std::collections::HashMap<(usize, usize), PathBuf>,
}

async fn draw_art(db: &DbPool, ws: &Path, p: &Play, dir: &Path, notes: &mut Vec<String>) -> Art {
    let mut art = Art { sets: vec![None; p.sets.len()], objects: Default::default() };
    let cfg = crate::visuals::get_config(db);
    let can = cfg.local_ai_enabled && crate::visuals::local_ai_ready(ws);
    let vram = crate::hardware::detect_hardware(None).map(|h| h.vram_mb).unwrap_or(0);
    const LOOK: &str = "2D animated TV comedy style, thick clean dark outlines, flat colours with simple two-tone shading, bright friendly palette, simple shapes";
    const NOVEL: &str = "2D animated TV drama style, clean dark outlines, flat colours with soft two-tone shading, warm dramatic light, rich palette, elegant simple shapes";
    let look = if p.kind == "novela" { NOVEL } else { LOOK };
    if can {
        crate::visuals::unload_ollama().await;
    }
    for (k, s) in p.sets.iter().enumerate() {
        let kept = PathBuf::from(&s.image);
        if !s.image.is_empty() && kept.exists() {
            art.sets[k] = Some(kept);
            continue;
        }
        if !can || crate::operation::cancel_requested() {
            continue;
        }
        crate::operation::stage("Escenas", &format!("Dibujando el decorado {}/{}: {}", k + 1, p.sets.len(), s.name));
        let out = dir.join(format!("lugar_{}.png", k + 1));
        if !out.exists() {
            let prompt = format!(
                "{} view of {}, eye level, wide angle, furniture along the back, floor in the foreground, an empty quiet place. {look}.",
                if crate::sketch::outside(&s.prompt) { "Street" } else { "Interior" },
                s.prompt
            );
            if let Err(e) = crate::visuals::run_sd(ws, &prompt, &out, p.seed % 900_000 + k as u64 * 17, cfg.ai_steps, vram).await {
                notes.push(format!("escena: el decorado {} falló ({e})", k + 1));
                continue;
            }
        }
        art.sets[k] = Some(out);
    }
    for (si, sc) in p.scenes.iter().enumerate() {
        for (li, l) in sc.lines.iter().enumerate().filter(|(_, l)| !l.object.is_empty()) {
            if !can || crate::operation::cancel_requested() {
                break;
            }
            crate::operation::stage("Escenas", "Dibujando un objeto de la historia");
            let out = dir.join(format!("objeto_{}_{}.png", si + 1, li + 1));
            let prompt = format!("Flat 2D cartoon illustration of {}, single object, thick clean black outlines, flat bright colours with two-tone shading, centred with generous empty margin on a plain pure white background. Its surfaces are blank.", l.object);
            if out.exists() || crate::visuals::run_sd(ws, &prompt, &out, p.seed % 900_000 + 300 + (si * 40 + li) as u64, cfg.ai_steps, vram).await.is_ok() {
                art.objects.insert((si, li), out);
            }
        }
    }
    art
}

// ---------------------------------------------------------------------------------------------
// Camera
// ---------------------------------------------------------------------------------------------

struct Camera<'a> {
    p: &'a Play,
    w: f32,
    h: f32,
    sets: Vec<Option<Pixmap>>,
    objects: std::collections::HashMap<(usize, usize), Pixmap>,
}

const SMOOTH: PixmapPaint = PixmapPaint { opacity: 1.0, blend_mode: tiny_skia::BlendMode::SourceOver, quality: FilterQuality::Bilinear };

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Camera<'_> {
    fn wide(&self) -> bool {
        self.w > self.h
    }

    /// The set seen from closer and to one side (`focus` 0 left … 1 right).
    fn set(&self, pix: &mut Pixmap, k: usize, zoom: f32, focus: f32) {
        match self.sets.get(k).and_then(|s| s.as_ref()) {
            Some(img) => {
                let (iw, ih) = (img.width() as f32, img.height() as f32);
                let s = (self.w / iw).max(self.h / ih) * zoom;
                let tf = Transform::from_row(s, 0.0, 0.0, s, (self.w - iw * s) * focus, (self.h - ih * s) * 0.60);
                pix.draw_pixmap(0, 0, img.as_ref(), &SMOOTH, tf, None);
            }
            None => toon::plain_room(pix, self.p.seed + k as u64),
        }
    }

    fn kid(&self, who: usize) -> bool {
        self.p.cast.get(who).map(|a| a.kind.starts_with("nin")).unwrap_or(false)
    }

    /// Where everybody stands in the wide shot of a scene: (x, scale).
    fn places(&self, n: usize) -> (Vec<f32>, f32) {
        let (xs, s): (&[f32], f32) = if self.wide() {
            match n {
                0 | 1 => (&[0.50], 0.60),
                2 => (&[0.32, 0.68], 0.60),
                3 => (&[0.22, 0.50, 0.78], 0.57),
                _ => (&[0.15, 0.38, 0.62, 0.85], 0.53),
            }
        } else {
            match n {
                0 | 1 => (&[0.50], 0.76),
                2 => (&[0.27, 0.73], 0.70),
                3 => (&[0.18, 0.50, 0.82], 0.52),
                _ => (&[0.14, 0.38, 0.62, 0.86], 0.42),
            }
        };
        (xs.iter().map(|x| x * self.w).collect(), s)
    }

    fn all(&self, pix: &mut Pixmap, sc: &Scene, talking: Option<usize>, line: Option<&Line>, mouth: Option<Mouth>, energy: f32, clock: f32) {
        let cast: Vec<usize> = sc.cast.iter().copied().filter(|c| *c < self.p.cast.len()).take(4).collect();
        let (xs, s) = self.places(cast.len());
        let floor = self.h * if self.wide() { 0.985 } else { 0.92 };
        let at = |who: usize| cast.iter().position(|c| *c == who).map(|i| xs[i]);
        let looked = talking.and_then(at);
        for (i, who) in cast.iter().enumerate() {
            let kid = self.kid(*who);
            let speaks = talking == Some(*who);
            let s = if kid { s * 0.86 } else { s };
            let y = floor - if kid { 1136.0 } else { 1376.0 } * s;
            // the speaker looks at the others; the others, at the speaker
            let target = if speaks || looked.is_none() { let o: Vec<f32> = xs.iter().copied().take(cast.len()).filter(|x| (x - xs[i]).abs() > 1.0).collect(); if o.is_empty() { self.w / 2.0 + 1.0 } else { o.iter().sum::<f32>() / o.len() as f32 } } else { looked.unwrap() };
            let flip = xs[i] > self.w / 2.0;
            let dir = if target >= xs[i] { 0.62 } else { -0.62 };
            let a = Act {
                mood: if speaks { line.map(|l| l.mood.as_str()).unwrap_or("normal") } else { line.map(|l| l.react.as_str()).filter(|r| !r.is_empty()).unwrap_or("normal") },
                pose: if speaks { line.map(|l| l.pose.as_str()).unwrap_or("cadera") } else { "caidos" },
                mouth: if speaks { mouth } else { None },
                look: if flip { -dir } else { dir },
                blink: (clock + *who as f32 * 1.3) % 3.4 > 3.27,
                energy: if speaks { energy } else { 0.0 },
                t: clock + *who as f32 * 0.7,
                full: true,
            };
            toon::draw(pix, &self.p.cast[*who], &a, xs[i], y, s, flip);
        }
    }

    /// One character from the waist up, on his side of the frame.
    #[allow(clippy::too_many_arguments)]
    fn one(&self, pix: &mut Pixmap, sc: &Scene, who: usize, zoom: f32, act: Act, t: f32, dur: f32) {
        let i = sc.cast.iter().position(|c| *c == who).unwrap_or(0);
        let right = sc.cast.len() > 1 && i * 2 >= sc.cast.len();
        let push = if self.p.kind == "novela" { 1.0 + 0.05 * ease(t / dur.max(1.0)) } else { 1.0 };
        let alone = sc.cast.len() < 2;
        let (x, y, s) = if self.wide() {
            (self.w * if alone { 0.5 } else if right { 0.60 } else { 0.40 }, 400.0 + (zoom - 1.0) * 150.0, 0.80 * zoom)
        } else {
            (self.w * 0.5 + if alone { 0.0 } else if right { 30.0 } else { -30.0 }, 800.0 + (zoom - 1.0) * 170.0, 1.10 * zoom)
        };
        self.set(pix, sc.set, (1.24 + (zoom - 1.0) * 0.8) * push, if alone { 0.5 } else if right { 0.78 } else { 0.22 });
        let y = y + if self.kid(who) { 75.0 } else { 0.0 };
        toon::draw(pix, &self.p.cast[who], &Act { look: if right { -act.look } else { act.look }, ..act }, x, y, s * push, right);
    }

    fn overlay(&self, pix: &mut Pixmap, a: f32) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(12, 12, 30, (a.clamp(0.0, 1.0) * 255.0) as u8));
        if let Some(r) = Rect::from_xywh(0.0, 0.0, self.w, self.h) {
            pix.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn frame(&self, b: &Beat, t: f32, dur: f32, clock: f32, mouth: Option<Mouth>, energy: f32) -> Result<Pixmap> {
        let mut pix = Pixmap::new(self.w as u32, self.h as u32).ok_or_else(|| anyhow::anyhow!("pixmap"))?;
        let line = b.line.map(|(s, l)| &self.p.scenes[s].lines[l]);
        let blink = (clock * 0.97) % 3.4 > 3.27;
        let act = |mood: &'static str, pose: &'static str, look: f32| Act { mood, pose, mouth: None, look, blink, energy: 0.0, t: clock, full: false };
        match &b.shot {
            Shot::All(si) => {
                let sc = &self.p.scenes[*si];
                self.set(&mut pix, sc.set, 1.0 + 0.03 * ease(t / dur.max(1.0)), 0.5);
                self.all(&mut pix, sc, line.map(|l| l.who).filter(|w| *w != NARRATOR), line, mouth, energy, clock);
            }
            Shot::One(si, who) | Shot::Close(si, who) => {
                let zoom = if matches!(b.shot, Shot::Close(..)) { 1.32 } else { 1.0 };
                let a = Act {
                    mood: line.map(|l| l.mood.as_str()).unwrap_or("normal"),
                    pose: line.map(|l| l.pose.as_str()).unwrap_or("cadera"),
                    mouth,
                    look: 0.62,
                    blink,
                    energy,
                    t: clock + *who as f32 * 0.7,
                    full: false,
                };
                self.one(&mut pix, &self.p.scenes[*si], *who, zoom, a, t, dur);
            }
            Shot::Stare(si, who) => {
                // straight cuts closer and closer when there is time for them
                let steps = if dur > 1.7 { 3.0 } else { 1.0 };
                let k = (t / dur.max(0.1) * steps).min(steps - 0.01) as usize;
                let zoom = if steps > 1.0 { [1.0f32, 1.32, 1.72][k] } else { 1.32 };
                let mood = if self.p.kind == "novela" { "sorpresa" } else { "incomodo" };
                self.one(&mut pix, &self.p.scenes[*si], *who, zoom, act(mood, "caidos", if k == 1 { 0.0 } else { 0.62 }), t, dur);
            }
            Shot::Laugh(si, who) => {
                let a = Act { mouth, energy, ..act("risa", "cadera", 0.0) };
                self.one(&mut pix, &self.p.scenes[*si], *who, 1.0, a, t, dur);
            }
            Shot::Object(si, li) => {
                pix.fill(Color::from_rgba8(253, 253, 251, 255));
                match self.objects.get(&(*si, *li)) {
                    Some(img) => {
                        let (bw, bh) = if self.wide() { (900.0, 720.0) } else { (900.0, 1080.0) };
                        let (cx, cy) = (self.w / 2.0, self.h * if self.wide() { 0.46 } else { 0.52 });
                        let k = (bw / img.width() as f32).min(bh / img.height() as f32) * (1.0 + 0.05 * (1.0 - (t / 0.22).min(1.0)));
                        let tilt = if (clock * 5.0) as i32 % 2 == 0 { -1.2 } else { 1.2 };
                        let tf = Transform::from_rotate_at(tilt, cx, cy).pre_translate(cx, cy).pre_scale(k, k).pre_translate(-(img.width() as f32) / 2.0, -(img.height() as f32) / 2.0);
                        pix.draw_pixmap(0, 0, img.as_ref(), &SMOOTH, tf, None);
                    }
                    None => {
                        // it could not be drawn: whoever speaks
                        let who = line.map(|l| l.who).filter(|w| *w < self.p.cast.len()).unwrap_or(0);
                        let a = Act { mood: line.map(|l| l.mood.as_str()).unwrap_or("normal"), pose: line.map(|l| l.pose.as_str()).unwrap_or("cadera"), mouth, look: 0.62, blink, energy, t: clock, full: false };
                        self.one(&mut pix, &self.p.scenes[*si], who, 1.0, a, t, dur);
                    }
                }
            }
            Shot::Title | Shot::Closing => {
                let closing = b.shot == Shot::Closing;
                let sc = if closing { self.p.scenes.last() } else { self.p.scenes.first() };
                self.set(&mut pix, sc.map(|s| s.set).unwrap_or(0), 1.12 + 0.05 * (t / dur.max(0.5)), 0.5);
                self.overlay(&mut pix, if closing { 0.72 } else { 0.46 });
                let k = ease(t / 0.45);
                if !closing {
                    let stars: Vec<usize> = (0..self.p.cast.len()).take(if self.wide() { 4 } else { 3 }).collect();
                    let troupe = Scene { cast: stars, ..Default::default() };
                    let mut layer = Pixmap::new(self.w as u32, self.h as u32).ok_or_else(|| anyhow::anyhow!("pixmap"))?;
                    self.all(&mut layer, &troupe, None, None, None, 0.0, clock);
                    pix.draw_pixmap(0, 0, layer.as_ref(), &SMOOTH, Transform::from_translate(0.0, (1.0 - k) * 260.0 + self.h * 0.16), None);
                }
                let (kicker, title) = if closing { ("", self.p.closing.as_str()) } else { (self.p.kicker.as_str(), self.p.title.as_str()) };
                crate::motion2d::title_text(&mut pix, kicker, title, if closing { 0.5 } else if self.wide() { 0.20 } else { 0.24 }, k, self.p.kind == "novela")?;
            }
        }
        if !b.caption.is_empty() && t < 2.6 {
            let a = ease(t / 0.25) * ease((2.6 - t) / 0.35);
            crate::motion2d::corner_text(&mut pix, &b.caption, a)?;
        }
        Ok(pix)
    }
}

// ---------------------------------------------------------------------------------------------
// Production
// ---------------------------------------------------------------------------------------------

/// Everything recorded and drawn of a play.
pub struct Performance {
    pub scenes: Vec<SceneSpec>,
    pub take: VoiceTake,
    pub music: Option<PathBuf>,
    pub notes: Vec<String>,
    /// Pictures of the sets, so later chapters use the same places.
    pub sets: Vec<Option<PathBuf>>,
}

pub async fn perform(db: &DbPool, ws: &Path, p: &Play, project_id: &str, media: &crate::media::MediaConfig) -> Result<Performance> {
    anyhow::ensure!(!p.cast.is_empty() && !p.scenes.is_empty() && !p.sets.is_empty(), "la obra está incompleta");
    let tune = crate::tuning::current();
    let voices = cast_voices(&p.cast);
    let plan = beats(p, &voices, &tune);
    let total = plan.iter().filter(|b| !b.say.text.is_empty()).count();
    crate::operation::stage("Voz", &if media.tts_engine == "clone" { format!("Tu voz interpreta a {} personajes ({total} líneas)", p.cast.len()) } else { format!("Grabando {total} líneas") });
    crate::visuals::unload_ollama().await;
    let out_dir = ws.join("renders").join(project_id);
    std::fs::create_dir_all(&out_dir)?;
    let lines: Vec<SpokenLine> = plan.iter().map(|b| b.say.clone()).collect();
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
    let mut notes = Vec::new();
    let art = draw_art(db, ws, p, &dir, &mut notes).await;
    crate::operation::checkpoint()?;

    // music and effects follow the story: one mood per scene, blows where they fall
    let starts: Vec<f64> = take.durations.iter().scan(0.0, |t, d| { let s = *t; *t += d; Some(s) }).collect();
    let end: f64 = take.durations.iter().sum();
    let mut parts: Vec<crate::score::Part> = Vec::new();
    let mut events: Vec<crate::score::Event> = Vec::new();
    for (i, b) in plan.iter().enumerate() {
        for f in b.fx.iter().filter(|f| !f.is_empty()) {
            events.push(crate::score::Event { at: starts[i], kind: f });
        }
        let mood = match &b.shot {
            Shot::Title => p.scenes.first().map(|s| s.music.clone()).unwrap_or_default(),
            Shot::Closing => p.scenes.last().map(|s| s.music.clone()).unwrap_or_default(),
            s => p.scenes.get(scene_of(s)).map(|s| s.music.clone()).unwrap_or_default(),
        };
        // the silence of the punchline is silence
        let quiet = mood.is_empty() || (p.kind != "novela" && matches!(b.shot, Shot::Stare(..) | Shot::Laugh(..)));
        match parts.last_mut() {
            Some(q) if !quiet && q.mood == mood && (q.to - starts[i]).abs() < 0.01 => q.to = starts[i] + take.durations[i],
            _ if !quiet => parts.push(crate::score::Part { from: starts[i], to: starts[i] + take.durations[i], mood }),
            _ => {}
        }
    }
    let music = if (parts.is_empty() && events.is_empty()) || !media.music_enabled {
        None
    } else {
        let file = out_dir.join("musica.wav");
        let (f2, seed) = (file.clone(), p.seed);
        tokio::task::spawn_blocking(move || crate::score::write(&f2, end, &parts, &events, seed)).await?.ok().map(|_| file)
    };

    // animation
    crate::operation::stage("Escenas", "Animando a los personajes");
    let ff = crate::runtime_tools::resolve_ffmpeg(ws).ok_or_else(|| anyhow::anyhow!("FFmpeg no está instalado"))?;
    let (w, h) = crate::canvas::dims();
    let load = |f: &PathBuf| Pixmap::load_png(f).ok();
    let sets: Vec<Option<Pixmap>> = art.sets.iter().map(|s| s.as_ref().and_then(load).map(crate::sketch::unframed)).collect();
    let objects = art.objects.iter().filter_map(|(k, f)| Some((*k, crate::sketch::trimmed(load(f)?)))).collect();
    let (p2, take2, dir2) = (p.clone(), take.clone(), dir.clone());
    let (plan, clips) = tokio::task::spawn_blocking(move || {
        let cam = Camera { p: &p2, w: w as f32, h: h as f32, sets, objects };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out = std::sync::Mutex::new(Vec::new());
        let workers = std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(4).clamp(2, 10);
        std::thread::scope(|sc| {
            for _ in 0..workers {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(b) = plan.get(i) else { break };
                    let (a, z) = take2.windows[i];
                    let dur = take2.durations[i] as f32;
                    let speaks = b.who.is_some() || b.line.map(|(s, l)| p2.scenes[s].lines[l].who != NARRATOR).unwrap_or(false);
                    let r = crate::motion2d::encode_frames(&ff, dur, &dir2.join(format!("scene_{}.mp4", i + 1)), |t| {
                        let now = starts[i] + t as f64;
                        let e = crate::sketch::level(&take2.envelope, now);
                        let mouth = if speaks && !b.say.text.is_empty() { crate::sketch::mouth_at(&b.say.text, now, a, z, e) } else { None };
                        cam.frame(b, t, dur, now as f32, mouth, if speaks { e } else { 0.0 })
                    });
                    out.lock().unwrap().push((i, r));
                });
            }
        });
        let mut v = out.into_inner().unwrap();
        v.sort_by_key(|x| x.0);
        (plan, v)
    })
    .await?;
    crate::operation::checkpoint()?;
    let mut scenes: Vec<SceneSpec> = Vec::new();
    for ((i, clip), b) in clips.into_iter().zip(&plan) {
        let l = b.line.map(|(s, l)| &p.scenes[s].lines[l]);
        let name = |w: usize| if w == NARRATOR { "NARRADOR".to_string() } else { p.cast.get(w).map(|a| a.name.clone()).unwrap_or_default() };
        scenes.push(SceneSpec {
            index: i + 1,
            engine: "escena".into(),
            duration_sec: take.durations[i],
            narration: if b.who.is_some() { String::new() } else { b.say.text.clone() },
            visual_prompt: l.map(|l| l.object.clone()).unwrap_or_default(),
            camera_motion: "static".into(),
            clip_path: Some(clip?.to_string_lossy().to_string()),
            block: l.map(|l| name(l.who)).unwrap_or_else(|| match b.shot { Shot::Title => "TÍTULO".into(), Shot::Closing => "CIERRE".into(), _ => "SILENCIO".into() }),
            block_index: i,
            role: if l.is_some() { "dialogo".into() } else { "reaccion".into() },
            ..Default::default()
        });
    }
    let n = scenes.len();
    notes.push(format!("look: {} · {} · {n}/{n} escenas con imagen", label(p), p.cast.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")));
    Ok(Performance { scenes, take, music, notes, sets: art.sets })
}

pub fn label(p: &Play) -> &'static str {
    match p.kind.as_str() {
        "novela" => "Novela animada",
        "episodio" => "Episodio animado",
        _ => "Sketch animado",
    }
}

/// Performs and assembles the play as a project of the company.
#[allow(clippy::too_many_arguments)]
pub async fn finish(db: &DbPool, ws: &Path, p: &Play, pillar: &str, topic: &str, mut draft: ScriptDraft, extra: Value) -> Result<(ProductionProject, Vec<Option<PathBuf>>)> {
    let hw = crate::hardware::detect_hardware(Some(db))?;
    crate::operation::checkpoint()?;
    let mut media = crate::production::media_for_episode(db);
    media.karaoke_captions = true;
    let project_id = crate::production::new_project_id();
    let mut perf = perform(db, ws, p, &project_id, &media).await?;
    if media.tts_engine == "clone" && !perf.take.report.tts_engine.contains("clone") {
        perf.notes.push(format!("voz: tu voz no se pudo usar ({})", crate::voiceclone::last_error().unwrap_or_default()));
    }
    media.music_enabled = perf.music.is_some();
    media.music_file = perf.music.clone();
    let th = crate::sketch::theme(p.seed);
    crate::motion2d::set_theme(Some(th.clone()));
    let describe = |a: &Actor| format!("{} ({}, {}, {})", a.name, a.kind, a.hair, a.outfit);
    let look = crate::art_direction::Look {
        style: "sketch".into(),
        style_label: label(p).into(),
        palette: p.cast.first().map(|a| format!("{:02X}{:02X}{:02X}", a.top[0], a.top[1], a.top[2])).unwrap_or_default(),
        composition: "full".into(),
        font: th.font.clone(),
        surface: "none".into(),
        hero: p.cast.iter().take(3).map(|a| a.name.as_str()).collect::<Vec<_>>().join(" y "),
        hero_prompt: p.cast.iter().map(describe).collect::<Vec<_>>().join("; "),
        world: p.sets.first().map(|s| s.prompt.clone()).unwrap_or_default(),
        concept: p.title.clone(),
        seed: p.seed,
        skill_palette: false,
        theme: th,
    };
    let text = p
        .scenes
        .iter()
        .flat_map(|s| s.lines.iter())
        .map(|l| format!("{}: {}", if l.who == NARRATOR { "NARRADOR" } else { p.cast.get(l.who).map(|a| a.name.as_str()).unwrap_or("") }, l.text))
        .collect::<Vec<_>>()
        .join("\n");
    draft.scenes = perf.scenes.clone();
    let mut skill = draft.skill.take().unwrap_or_else(|| json!({}));
    if let (Some(o), Some(e)) = (skill.as_object_mut(), extra.as_object()) {
        o.insert("text".into(), json!(text));
        o.insert("topic".into(), json!(topic));
        o.insert("play".into(), serde_json::to_value(p)?);
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    draft.skill = Some(skill);
    crate::operation::stage("Voz y montaje", "Subtítulos, música y render final");
    let look_json = serde_json::to_value(&look)?;
    let (db2, ws2, t2, p2, id2) = (db.clone(), ws.to_path_buf(), p.title.clone(), pillar.to_string(), project_id.clone());
    let (scenes, take, notes) = (perf.scenes, perf.take, perf.notes);
    let proj = tokio::task::spawn_blocking(move || {
        crate::production::produce_episode_recorded(&db2, &hw, &ws2, &t2, &p2, "es", Some(scenes), Some(&draft), &notes, Some(&look_json), &id2, Some(take), &media)
    })
    .await??;
    // a thumbnail made for it: big face, few words
    if let Some(out) = proj.thumbnail_path.as_ref().map(PathBuf::from) {
        if let Err(e) = thumbnail(p, &perf.sets, &out) {
            tracing::warn!("miniatura: {e}");
        }
    }
    Ok((proj, perf.sets))
}

/// 1280×720: the set, one or two big faces with a strong expression and up to four huge words.
pub fn thumbnail(p: &Play, sets: &[Option<PathBuf>], out: &Path) -> Result<()> {
    let sc = p.scenes.iter().max_by_key(|s| s.lines.iter().filter(|l| l.hit).count()).or(p.scenes.first()).ok_or_else(|| anyhow::anyhow!("sin escenas"))?;
    let imgs = sets.iter().map(|s| s.as_ref().and_then(|f| Pixmap::load_png(f).ok()).map(crate::sketch::unframed)).collect();
    let cam = Camera { p, w: 1280.0, h: 720.0, sets: imgs, objects: Default::default() };
    let mut pix = Pixmap::new(1280, 720).ok_or_else(|| anyhow::anyhow!("pixmap"))?;
    cam.set(&mut pix, sc.set, 1.25, 0.5);
    cam.overlay(&mut pix, 0.22);
    let two: Vec<usize> = sc.cast.iter().copied().filter(|c| *c < p.cast.len()).take(2).collect();
    let moods = if p.kind == "novela" { ["sorpresa", "enojo"] } else { ["sorpresa", "sospecha"] };
    for (i, who) in two.iter().enumerate() {
        let act = Act { mood: moods[i], pose: if i == 0 { "cara" } else { "cruzados" }, mouth: None, look: 0.3, blink: false, energy: 0.0, t: 0.4, full: false };
        let (x, s) = if i == 0 { (930.0, 0.98) } else { (1160.0, 0.66) };
        // the second one stands behind
        if i == 1 {
            toon::draw(&mut pix, &p.cast[*who], &act, x, 300.0, s, true);
        }
    }
    if let Some(who) = two.first() {
        let act = Act { mood: moods[0], pose: "caidos", mouth: Some(if p.kind == "novela" { Mouth::Round } else { Mouth::Wide }), look: 0.0, blink: false, energy: 0.0, t: 0.4, full: false };
        toon::draw(&mut pix, &p.cast[*who], &act, 850.0, 330.0, 0.98, true);
    }
    let words = if p.thumb.trim().is_empty() { p.title.as_str() } else { p.thumb.trim() };
    crate::motion2d::thumb_text(&mut pix, words, &p.kicker)?;
    pix.save_png(out)?;
    Ok(())
}

/// The owner edited the dialogue: the same cast performs it again on the same sets.
pub async fn rerender(db: &DbPool, ws: &Path, project: &ProductionProject, edited: &[SceneSpec]) -> Result<ProductionProject> {
    let mut p: Play = serde_json::from_value(project.script.pointer("/skill/play").cloned().ok_or_else(|| anyhow::anyhow!("no es una obra"))?)?;
    let mut texts = edited.iter().filter(|s| s.role == "dialogo").map(|s| s.narration.trim().to_string());
    for l in p.scenes.iter_mut().flat_map(|s| s.lines.iter_mut()) {
        if let Some(t) = texts.next().filter(|t| !t.is_empty()) {
            l.text = t;
        }
    }
    let _shape = crate::canvas::Wide::start(crate::production::is_wide_project(project));
    crate::tuning::load(db);
    let media = crate::production::media_for_episode(db);
    let perf = perform(db, ws, &p, &project.id, &media).await?;
    crate::motion2d::set_theme(Some(crate::sketch::theme(p.seed)));
    let (db2, ws2, id) = (db.clone(), ws.to_path_buf(), project.id.clone());
    let (scenes, take, music) = (perf.scenes, perf.take, perf.music);
    tokio::task::spawn_blocking(move || crate::production::rerender_with(&db2, &ws2, &id, scenes, Some(take), music)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kind: &str) -> Play {
        let mut n = 5u64;
        let mut r = move || { n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); n >> 8 };
        let cast: Vec<Actor> = [("hombre", "Beto"), ("mujer", "Karla"), ("nino", "Leo"), ("abuela", "Doña Flor")].iter().map(|(k, name)| Actor { name: name.to_string(), ..crate::sketch::random_actor(k, &mut r) }).collect();
        let l = |who: usize, t: &str, hit: bool| Line { who, text: t.into(), mood: if hit { "sorpresa".into() } else { "normal".into() }, pose: "cadera".into(), hit, ..Default::default() };
        Play {
            kind: kind.into(),
            title: "El secreto de la abuela".into(),
            kicker: "Capítulo 1".into(),
            cast,
            sets: vec![Set { name: "Sala".into(), prompt: "a living room".into(), ..Default::default() }],
            scenes: vec![Scene { cast: vec![0, 1, 2], caption: "Domingo, 6 a. m.".into(), music: "drama".into(), lines: vec![l(0, "¿Quién se comió el pan?", false), l(1, "Yo no fui.", false), l(2, "Fue la abuela.", true), l(0, "¿Cuál abuela?", false)], ..Default::default() }],
            title_after: Some(0),
            closing: "Continuará…".into(),
            victim: Some(0),
            laughs: Some(2),
            thumb: "¿FUE ELLA?".into(),
            seed: 11,
            ..Default::default()
        }
    }

    #[test]
    fn every_character_gets_its_own_voice_from_the_owner() {
        let k = |s: &str| Actor { kind: s.into(), ..Default::default() };
        let v = cast_voices(&[k("hombre"), k("mujer"), k("hombre"), k("mujer"), k("nino"), k("nina"), k("abuela")]);
        assert_eq!(v[0], "hombre");
        let set: std::collections::HashSet<&String> = v.iter().collect();
        assert_eq!(set.len(), v.len(), "{v:?}");
    }

    #[test]
    fn the_blow_is_followed_by_a_reaction_and_the_end_by_a_laugh() {
        let p = sample("sketch");
        let b = beats(&p, &cast_voices(&p.cast), &crate::tuning::Tuning::default());
        assert_eq!(b[0].shot, Shot::Title);
        assert_eq!(b[1].shot, Shot::All(0));
        let hit = b.iter().position(|x| x.shot == Shot::Close(0, 2)).unwrap();
        assert!(matches!(b[hit + 1].shot, Shot::Stare(0, _)));
        assert!(b.iter().any(|x| x.shot == Shot::Laugh(0, 2) && x.say.text.contains("ja")));
        assert_eq!(b.last().unwrap().shot, Shot::Closing);
    }

    #[test]
    fn silent_faces_in_a_drama_are_spaced() {
        let mut p = sample("novela");
        let l = p.scenes[0].lines[0].clone();
        p.scenes[0].lines = (0..24).map(|i| Line { hit: i % 2 == 0, object: String::new(), ..l.clone() }).collect();
        let b = beats(&p, &cast_voices(&p.cast), &crate::tuning::Tuning::default());
        let at: Vec<usize> = b.iter().enumerate().filter(|(_, x)| matches!(x.shot, Shot::Stare(0, _)) && x.line.is_none()).map(|(i, _)| i).collect();
        // the last one is the end of the chapter, which always has its own
        assert!(at.len() >= 4 && at[..at.len() - 1].windows(2).all(|w| w[1] - w[0] >= 6), "{at:?}");
    }

    /// Every kind of shot in both shapes: ORIVON_PLAY_OUT=<folder> keeps the pictures.
    #[test]
    fn every_shot_draws_in_both_shapes() {
        let p = sample("novela");
        let b = beats(&p, &cast_voices(&p.cast), &crate::tuning::Tuning::default());
        let keep = std::env::var("ORIVON_PLAY_OUT").ok().map(PathBuf::from);
        for (w, h) in [(1920.0, 1080.0), (1080.0, 1920.0)] {
            let cam = Camera { p: &p, w, h, sets: vec![None], objects: Default::default() };
            for (i, beat) in b.iter().enumerate() {
                let f = cam.frame(beat, 0.8, 2.0, 1.0, Some(Mouth::Wide), 0.6).unwrap();
                assert_eq!((f.width(), f.height()), (w as u32, h as u32));
                if let Some(d) = &keep {
                    f.save_png(d.join(format!("{}_{i}.png", if w > h { "h" } else { "v" }))).unwrap();
                }
            }
        }
        if let Some(d) = &keep {
            thumbnail(&p, &[], &d.join("mini.png")).unwrap();
        }
    }
}
