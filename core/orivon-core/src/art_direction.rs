//! Art direction per episode: every video gets its own `Look` (drawing style, protagonist, world,
//! palette, typeface, card material, composition, caption style, background, presenter) so two
//! episodes never look alike.
//!
//! The code owns the variety (what was used in the last episodes is not eligible, and styles the
//! owner and the auditors liked come back more often); the creative director (Claude, Gemini or the
//! local model) owns the idea: who the protagonist is and in which world the story happens. The look
//! is stored in `script.look`, so re-renders, the auditors and the next episodes can read it.

use crate::db::DbPool;
use crate::motion2d::{Presenter, Theme};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// How many recent episodes a style, palette, hero or world must stay away from.
const MEMORY: usize = 8;

pub struct Style {
    pub id: &'static str,
    pub label: &'static str,
    /// English prompt that defines the drawing technique.
    pub prompt: &'static str,
    pub palettes: &'static [&'static str],
    pub fonts: &'static [&'static str],
    pub surfaces: &'static [&'static str],
    pub compositions: &'static [&'static str],
    pub captions: &'static [&'static str],
    /// "boil" = hand-made jitter (stop motion), "still" = steady.
    pub motion: &'static str,
}

pub const STYLES: &[Style] = &[
    Style { id: "paper", label: "Papel recortado", prompt: "Cut-paper illustration, layered textured cardstock, visible paper grain, soft drop shadows between layers, handmade look", palettes: &["noche_violeta", "telon", "celeste", "bosque"], fonts: &["titan", "poppins"], surfaces: &["paper", "sticker"], compositions: &["full", "split"], captions: &["outline", "box"], motion: "boil" },
    Style { id: "flat", label: "Vector plano tecnológico", prompt: "Flat 2D vector illustration, clean geometric shapes, crisp edges, subtle glow accents, modern tech explainer style", palettes: &["azul_noche", "petroleo", "tinta"], fonts: &["poppins", "archivo"], surfaces: &["neon", "flat"], compositions: &["poster", "split"], captions: &["pill", "outline"], motion: "still" },
    Style { id: "doodle", label: "Caricatura a tinta", prompt: "Simple hand-drawn internet comic cartoon, characters with plain white round heads, thick wobbly black ink outlines, flat colours, very expressive funny faces, minimal background", palettes: &["blanco", "crema"], fonts: &["patrick"], surfaces: &["comic", "none"], compositions: &["poster", "frame"], captions: &["marker"], motion: "boil" },
    Style { id: "clay", label: "Plastilina", prompt: "Claymation stop-motion scene, handmade plasticine characters with fingerprints, miniature set, soft studio lighting, shallow depth of field", palettes: &["mandarina", "menta", "telon"], fonts: &["titan"], surfaces: &["sticker", "paper"], compositions: &["full", "frame"], captions: &["outline", "box"], motion: "boil" },
    Style { id: "cartoon3d", label: "Animación 3D", prompt: "Stylised 3D animated film still, big expressive eyes, soft global illumination, rich materials, cinematic colour", palettes: &["azul_noche", "mandarina", "noche_violeta"], fonts: &["poppins", "titan"], surfaces: &["flat", "sticker"], compositions: &["full", "split"], captions: &["outline", "pill"], motion: "still" },
    Style { id: "comic", label: "Cómic retro", prompt: "Vintage comic book illustration, bold black inks, halftone dots, dramatic action angles, saturated primary colours, aged print texture", palettes: &["pop", "tinta"], fonts: &["bangers"], surfaces: &["comic"], compositions: &["frame", "full"], captions: &["outline", "box"], motion: "still" },
    Style { id: "iso", label: "Miniatura isométrica", prompt: "Isometric 3D miniature diorama, tiny detailed objects and people, tilt-shift, soft pastel lighting, plain backdrop", palettes: &["menta", "lavanda", "petroleo"], fonts: &["archivo", "poppins"], surfaces: &["flat", "bar"], compositions: &["frame", "poster"], captions: &["pill", "box"], motion: "still" },
    Style { id: "watercolor", label: "Acuarela", prompt: "Loose watercolour and ink storybook illustration, visible brush strokes, paint blooms on cold-press paper, delicate linework", palettes: &["crema", "celeste"], fonts: &["patrick", "alfa"], surfaces: &["paper", "none"], compositions: &["frame", "poster"], captions: &["marker", "outline"], motion: "boil" },
    Style { id: "anime", label: "Anime clásico", prompt: "1990s hand-painted anime film frame, detailed painted background, cel-shaded characters, dramatic sky and light, emotional mood", palettes: &["atardecer", "noche_violeta", "celeste"], fonts: &["anton"], surfaces: &["none", "bar"], compositions: &["full", "split"], captions: &["outline"], motion: "still" },
    Style { id: "photo", label: "Foto cinematográfica", prompt: "Cinematic realistic photograph, dramatic low-key lighting, 35mm lens, shallow depth of field, tactile detail", palettes: &["tinta", "petroleo", "atardecer"], fonts: &["anton", "poppins"], surfaces: &["none", "bar"], compositions: &["full", "split"], captions: &["outline", "box"], motion: "still" },
    Style { id: "pixel", label: "Videojuego pixel art", prompt: "Detailed 16-bit pixel art game scene, crisp pixels, limited palette, side-scrolling adventure look, glowing lights", palettes: &["arcade", "azul_noche"], fonts: &["archivo"], surfaces: &["bar", "comic"], compositions: &["poster", "frame"], captions: &["box", "pill"], motion: "still" },
    Style { id: "felt", label: "Muñecos de fieltro", prompt: "Needle-felted wool puppets in a handmade fabric set, fuzzy fibres, buttons and stitches, cosy warm lighting, stop-motion look", palettes: &["lavanda", "mandarina", "bosque"], fonts: &["titan", "patrick"], surfaces: &["sticker", "paper"], compositions: &["full", "frame"], captions: &["outline", "box"], motion: "boil" },
    Style { id: "retro", label: "Afiche años 50", prompt: "Mid-century modern 1950s editorial illustration, simplified stylised shapes, limited screen-print colours, slight ink misregistration", palettes: &["mostaza", "crema"], fonts: &["alfa", "archivo"], surfaces: &["flat", "paper"], compositions: &["poster", "frame"], captions: &["box", "outline"], motion: "still" },
    Style { id: "chalk", label: "Tiza en pizarra", prompt: "White and coloured chalk drawing on a dark blackboard, smudged chalk dust, hand-sketched lines, playful classroom doodle", palettes: &["pizarra", "tinta"], fonts: &["patrick"], surfaces: &["none", "bar"], compositions: &["full", "poster"], captions: &["marker", "outline"], motion: "boil" },
];

pub fn style(id: &str) -> Option<&'static Style> {
    STYLES.iter().find(|s| s.id == id)
}

struct Palette {
    id: &'static str,
    /// Colour words for the image prompt.
    words: &'static str,
    bg: [u32; 3],
    text: u32,
    card: u32,
    ink: u32,
    cool: u32,
    cool2: u32,
    warm: u32,
    warm2: u32,
}

const PALETTES: &[Palette] = &[
    Palette { id: "azul_noche", words: "deep navy blue background, cyan and amber accents", bg: [0x0D161F, 0x18224A, 0x0F1330], text: 0xEAE6E5, card: 0x1A2446, ink: 0xEAE6E5, cool: 0x40B1D1, cool2: 0x485FA1, warm: 0xE3A562, warm2: 0xB4613F },
    Palette { id: "petroleo", words: "dark teal and petrol tones, orange highlights", bg: [0x07211F, 0x0E3B3A, 0x082624], text: 0xEEF4EE, card: 0x11403E, ink: 0xEEF4EE, cool: 0x3FD0C0, cool2: 0x1F7A78, warm: 0xF2994A, warm2: 0xD9572B },
    Palette { id: "tinta", words: "near-black charcoal, one electric yellow accent", bg: [0x101012, 0x1D1D22, 0x0B0B0D], text: 0xF2EFE8, card: 0x26262D, ink: 0xF2EFE8, cool: 0x9FB4C7, cool2: 0x5A6472, warm: 0xFFD23F, warm2: 0xE4572E },
    Palette { id: "noche_violeta", words: "violet night, moonlight, warm lamp glow", bg: [0x1B1035, 0x35205E, 0x20133F], text: 0xF3ECF7, card: 0xF6EEDC, ink: 0x2A1B47, cool: 0x7FD1E8, cool2: 0x7C5CD6, warm: 0xFFB454, warm2: 0xEF5D8F },
    Palette { id: "telon", words: "rich theatre red, brick and spotlight gold", bg: [0x3A0A12, 0x7A1420, 0x2B070D], text: 0xFBF0E4, card: 0xFFF3DF, ink: 0x3A0A12, cool: 0x57B8A6, cool2: 0x2E6F73, warm: 0xFFC145, warm2: 0xFF7043 },
    Palette { id: "celeste", words: "fresh sky blue, white and coral", bg: [0x2F86B8, 0x66B9DC, 0x256E9C], text: 0xFFFDF7, card: 0xFFFBF0, ink: 0x173A52, cool: 0x1E6F9F, cool2: 0x2D4F9E, warm: 0xFFD166, warm2: 0xF2694B },
    Palette { id: "bosque", words: "forest greens, moss, warm wood and cream", bg: [0x16301F, 0x2C5A3A, 0x122719], text: 0xF5F0DF, card: 0xF5ECD2, ink: 0x1D3324, cool: 0x7CC08A, cool2: 0x3D7C5A, warm: 0xF0B24A, warm2: 0xD96C3B },
    Palette { id: "blanco", words: "clean white background, black ink, one red accent", bg: [0xF7F6F2, 0xFFFFFF, 0xEDEBE4], text: 0x15151A, card: 0xFFFFFF, ink: 0x15151A, cool: 0x2F7DD1, cool2: 0x1C4E8A, warm: 0xF6C344, warm2: 0xD8342B },
    Palette { id: "crema", words: "cream paper, sepia ink, terracotta and sage", bg: [0xF3E7CF, 0xFAF1DD, 0xE8D8B8], text: 0x3B2A1E, card: 0xFFF9EA, ink: 0x3B2A1E, cool: 0x5F8F83, cool2: 0x3F6B72, warm: 0xE0A03B, warm2: 0xC1553B },
    Palette { id: "mandarina", words: "tangerine orange, peach and deep plum", bg: [0xC2491D, 0xF08A3C, 0xA83A17], text: 0xFFF7EA, card: 0xFFF4E2, ink: 0x4A1730, cool: 0x2FB5A8, cool2: 0x7A2E5D, warm: 0xFFD95A, warm2: 0x9B2350 },
    Palette { id: "menta", words: "mint green, soft white and coral pink", bg: [0x1E8C7A, 0x7ED6BF, 0x1A7566], text: 0xFFFFFF, card: 0xF7FFFB, ink: 0x0F4238, cool: 0x0F7C6B, cool2: 0x255E8C, warm: 0xFFC857, warm2: 0xFF6F61 },
    Palette { id: "lavanda", words: "lavender, lilac and butter yellow pastels", bg: [0x6E5BB8, 0xB7A5EA, 0x5D4AA3], text: 0xFFFFFF, card: 0xFFFDF4, ink: 0x33265E, cool: 0x4B8FE0, cool2: 0x5D3FA0, warm: 0xFFDD67, warm2: 0xF06E9C },
    Palette { id: "pop", words: "primary red, yellow and cyan comic colours", bg: [0x0A6FB5, 0x14A3E4, 0x075C98], text: 0xFFFFFF, card: 0xFFE34D, ink: 0x101010, cool: 0x1BB3E8, cool2: 0x2746A6, warm: 0xFFE34D, warm2: 0xE8262C },
    Palette { id: "atardecer", words: "golden hour sunset, magenta clouds and deep indigo", bg: [0x2A1846, 0x8E3B6E, 0x1D1236], text: 0xFFF3E6, card: 0x3A2158, ink: 0xFFF3E6, cool: 0x6EC6E6, cool2: 0x6A4FC4, warm: 0xFFB347, warm2: 0xFF6B5E },
    Palette { id: "arcade", words: "arcade black and purple with neon green and pink", bg: [0x0B0620, 0x24104F, 0x070314], text: 0xF1F5FF, card: 0x1B0F3D, ink: 0xF1F5FF, cool: 0x35F2A5, cool2: 0x7B3FF2, warm: 0xFFE14D, warm2: 0xFF3FA4 },
    Palette { id: "mostaza", words: "mustard yellow, teal blue and off-white", bg: [0xC98A12, 0xE9B23A, 0xB57A0C], text: 0x1E2F36, card: 0xFBF3DC, ink: 0x1E2F36, cool: 0x1F7A7A, cool2: 0x14505A, warm: 0xF7D774, warm2: 0xC7402D },
    Palette { id: "pizarra", words: "blackboard green, white and pastel chalk", bg: [0x12261F, 0x1F3D33, 0x0E1E18], text: 0xF4F4EC, card: 0x25483C, ink: 0xF4F4EC, cool: 0x8FD3E8, cool2: 0x6FA58F, warm: 0xF9E27D, warm2: 0xF29CB0 },
];

const HEROES: &[(&str, &str)] = &[
    ("una abuela motera", "a cheerful grandmother with a silver braid, red leather jacket and round glasses"),
    ("un robot oxidado", "a small rusty robot with one big round eye, a dented yellow body and a crooked antenna"),
    ("una mapache oficinista", "a raccoon office worker in a loose blue tie and rolled-up sleeves"),
    ("un chef con bigote", "a stout chef with a huge curly moustache, white hat and green neckerchief"),
    ("una niña inventora", "a curious girl with big curly hair, aviator goggles and a tool belt"),
    ("un pulpo multitarea", "a purple octopus with tiny glasses and a coffee mug in every tentacle"),
    ("un caballero despistado", "a clumsy medieval knight with an oversized helmet and a sandwich"),
    ("una detective", "a sharp detective woman in a mustard trench coat with a short black bob"),
    ("un gato emprendedor", "a chubby orange cat wearing a tiny black suit jacket"),
    ("un astronauta perdido", "a lost astronaut with a patched white suit and an orange visor"),
    ("un repartidor", "a skinny delivery guy with a turquoise cap, freckles and a giant backpack"),
    ("una bibliotecaria punk", "a punk librarian with a pink mohawk, cardigan and star earrings"),
    ("un oso contador", "a big brown bear with a calculator, reading glasses and a knitted vest"),
    ("un abuelo gamer", "a bald grandpa with a white beard, neon headphones and slippers"),
    ("una zorra exploradora", "a fox explorer with a khaki scarf, map and lantern"),
    ("un mago principiante", "a young wizard with a crooked purple hat and singed eyebrows"),
    ("una pareja en casa", "a couple at home: a man with a moustache in an orange t-shirt and a woman with brown hair in a teal t-shirt"),
    ("un pirata de oficina", "an office pirate with an eyepatch, striped shirt and a parrot on the monitor"),
    ("una científica", "a scientist woman with dark skin, white coat and wild grey hair"),
    ("un cactus con piernas", "a walking cactus character with tiny arms, sneakers and a flower on its head"),
];

const WORLDS: &[&str] = &[
    "a messy home kitchen at night", "a tiny office drowned in paper", "a theatre stage with curtains", "a busy street market", "an old submarine control room",
    "a rooftop overlooking the city at dusk", "a cluttered garage workshop", "a small-town supermarket", "a library with endless shelves", "a train carriage at rush hour",
    "a desert road with a lonely gas station", "a space station corridor", "a school classroom", "a rainy bus stop", "a mountain cabin", "an amusement park after closing",
    "a retro arcade", "a greenhouse full of giant plants", "a hospital waiting room", "a medieval castle kitchen",
];

const SHOTS: &[&str] = &[
    "Wide establishing shot", "Close-up on the face with a strong expression", "Over-the-shoulder view", "Extreme close-up of the key object", "Low-angle heroic view",
    "Top-down view of the table", "Medium shot with exaggerated gesture", "Dynamic diagonal composition",
];

/// Everything that makes one episode look different from the others.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Look {
    pub style: String,
    pub style_label: String,
    pub palette: String,
    pub composition: String,
    pub font: String,
    pub surface: String,
    /// Short description in Spanish (shown to the owner and used to avoid repeating it).
    pub hero: String,
    /// English description injected in every image prompt that shows the protagonist.
    pub hero_prompt: String,
    pub world: String,
    /// One-line visual idea of the episode.
    pub concept: String,
    pub seed: u64,
    /// The palette is the skill's own ("color_tech"): its colour ranges apply.
    pub skill_palette: bool,
    pub theme: Theme,
}

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// Small deterministic generator (xorshift): the same seed gives the same look.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn f(&mut self) -> f64 {
        (self.next() % 100_000) as f64 / 100_000.0
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[(self.next() % v.len() as u64) as usize]
    }
    /// Prefers options that are not in `avoid`.
    fn fresh<'a>(&mut self, v: &[&'a str], avoid: &[String]) -> &'a str {
        let free: Vec<&str> = v.iter().copied().filter(|x| !avoid.iter().any(|a| a == x)).collect();
        if free.is_empty() { self.pick(v) } else { free[(self.next() % free.len() as u64) as usize] }
    }
}

/// The looks of the latest episodes, newest first.
pub fn recent_looks(db: &DbPool, n: usize) -> Vec<Look> {
    let conn = db.lock().unwrap();
    conn.prepare("SELECT json_extract(script_json, '$.look') FROM projects WHERE json_extract(script_json, '$.look') IS NOT NULL ORDER BY created_at DESC LIMIT ?1")
        .and_then(|mut st| st.query_map([n as i64], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .iter()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect()
}

/// Share (0–100) of the visual choices of `a` that differ from `b`; technique and protagonist weigh most.
fn difference(a: &Look, b: &Look) -> f64 {
    let parts = [
        (3.0, a.style != b.style),
        (3.0, a.hero_prompt != b.hero_prompt),
        (2.0, a.palette != b.palette),
        (1.0, a.composition != b.composition),
        (1.0, a.font != b.font),
        (1.0, a.world != b.world),
        (1.0, a.theme.caption_style != b.theme.caption_style),
    ];
    parts.iter().filter(|p| p.1).map(|p| p.0).sum::<f64>() / parts.iter().map(|p| p.0).sum::<f64>() * 100.0
}

/// Compares the episode's look with the latest ones and checks that its scenes really carry
/// pictures. Measured, not opinion: this is what stops the channel from looking always the same.
pub fn variety_audit(db: &DbPool, project: &crate::production::ProductionProject) -> Option<crate::auditors::AuditResult> {
    let look: Look = serde_json::from_value(project.script.get("look")?.clone()).ok()?;
    let previous: Vec<(String, Look)> = {
        let conn = db.lock().unwrap();
        conn.prepare(
            "SELECT title, json_extract(script_json, '$.look') FROM projects WHERE id <> ?1 AND created_at < ?2 AND json_extract(script_json, '$.look') IS NOT NULL ORDER BY created_at DESC LIMIT 6",
        )
        .and_then(|mut st| st.query_map([&project.id, &project.created_at], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|it| it.flatten().collect::<Vec<_>>()))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(t, s)| serde_json::from_str(&s).ok().map(|l| (t, l)))
        .collect()
    };
    let closest = previous.iter().map(|(t, l)| (difference(&look, l), t)).min_by(|a, b| a.0.total_cmp(&b.0));
    let diff = closest.map(|c| c.0).unwrap_or(100.0);
    // "look: técnica · protagonista · 12/14 escenas con imagen"
    let pictures = project.script.get("kling").and_then(|k| k.as_array()).and_then(|a| {
        a.iter().filter_map(|n| n.as_str()).find_map(|n| {
            let (d, t) = n.strip_prefix("look:")?.rsplit('·').next()?.trim().split_whitespace().next()?.split_once('/')?;
            Some((d.parse::<f64>().ok()?, t.parse::<f64>().ok()?))
        })
    });
    // a long video shows each drawing during two sentences on purpose
    let per_scene = if crate::production::is_wide_project(project) { 0.62 } else { 1.0 };
    let drawn = pictures.map(|(d, t)| if t > 0.0 { (d / (t * per_scene) * 100.0).min(100.0) } else { 100.0 }).unwrap_or(0.0);
    let mut findings = vec![format!("Dirección de arte: {} · {} · {}", look.style_label, look.hero, look.concept)];
    if let Some((d, t)) = closest {
        findings.push(format!("{d:.0} % distinto del más parecido de los últimos 6 («{t}»)"));
    }
    if drawn < 80.0 {
        findings.push(format!("Solo {drawn:.0} % de las escenas tienen imagen propia: revisa el generador de imágenes en Calidad de video"));
    }
    Some(crate::auditors::AuditResult {
        auditor: crate::auditors::VARIETY_AUDITOR.0.into(),
        name: crate::auditors::VARIETY_AUDITOR.1.into(),
        // half for being different (70 % or more is full marks), half for having pictures
        score: ((diff / 70.0).min(1.0) * 50.0 + drawn.min(100.0) * 0.5).round(),
        findings,
        fixes: vec![],
        metrics: serde_json::json!({ "difference_pct": diff.round(), "scenes_with_picture_pct": drawn.round() }),
    })
}

/// Average result (0–100) of each style already used: the owner's stars weigh double.
fn style_scores(db: &DbPool) -> std::collections::HashMap<String, f64> {
    let conn = db.lock().unwrap();
    let rows: Vec<(String, Option<f64>, Option<i64>)> = conn
        .prepare(
            "SELECT json_extract(p.script_json, '$.look.style'), (SELECT AVG(score) FROM audits a WHERE a.project_id = p.id),
                    (SELECT owner_stars FROM script_examples e WHERE e.project_id = p.id)
             FROM projects p WHERE json_extract(p.script_json, '$.look.style') IS NOT NULL ORDER BY p.created_at DESC LIMIT 120",
        )
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    let mut acc: std::collections::HashMap<String, (f64, f64)> = Default::default();
    for (id, audit, stars) in rows {
        let e = acc.entry(id).or_insert((0.0, 0.0));
        if let Some(a) = audit {
            *e = (e.0 + a, e.1 + 1.0);
        }
        if let Some(s) = stars {
            *e = (e.0 + 2.0 * s as f64 * 20.0, e.1 + 2.0);
        }
    }
    acc.into_iter().filter(|(_, (_, w))| *w > 0.0).map(|(k, (s, w))| (k, s / w)).collect()
}

/// Styles that may be used now, best first: never one of the most recent ones; the score mixes what
/// worked before with chance, so new styles keep being explored.
fn eligible_styles(recent: &[Look], scores: &std::collections::HashMap<String, f64>, rng: &mut Rng) -> Vec<&'static Style> {
    let used: Vec<&str> = recent.iter().take(MEMORY).map(|l| l.style.as_str()).collect();
    let mut v: Vec<(f64, &Style)> = STYLES.iter().filter(|s| !used.contains(&s.id)).map(|s| (scores.get(s.id).copied().unwrap_or(78.0) + rng.f() * 30.0, s)).collect();
    v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().map(|(_, s)| s).collect()
}

fn build(style: &'static Style, recent: &[Look], signature: &str, has_images: bool, rng: &mut Rng) -> Look {
    let last = |f: fn(&Look) -> &String, n: usize| recent.iter().take(n).map(|l| f(l).clone()).collect::<Vec<_>>();
    let palette_id = rng.fresh(style.palettes, &last(|l| &l.palette, 4));
    let p = PALETTES.iter().find(|p| p.id == palette_id).unwrap_or(&PALETTES[0]);
    let font = rng.fresh(style.fonts, &last(|l| &l.font, 2));
    let surface = rng.fresh(style.surfaces, &last(|l| &l.surface, 2));
    // without illustrations the cards are the whole picture: keep the captions on top
    let composition = if has_images { rng.fresh(style.compositions, &last(|l| &l.composition, 1)) } else { "full" };
    let caption = *rng.pick(style.captions);
    let text = rgb(p.text);
    let light = crate::motion2d::luma(rgb(p.bg[1])) > 150.0;
    // without images a bare headline looks empty: give it a material
    let surface = if !has_images && surface == "none" { "flat" } else { surface };
    let theme = Theme {
        bg: [rgb(p.bg[0]), rgb(p.bg[1]), rgb(p.bg[2])],
        text,
        muted: crate::motion2d::mix(text, rgb(p.bg[1]), 0.42),
        cool: rgb(p.cool),
        cool2: rgb(p.cool2),
        warm: rgb(p.warm),
        warm2: rgb(p.warm2),
        card: rgb(p.card),
        ink: rgb(p.ink),
        slow_zoom: false,
        signature: signature.to_string(),
        caption_text: if light { [0x15, 0x15, 0x1A] } else { [0xF6, 0xF2, 0xEC] },
        caption_accent: if light { rgb(p.warm2) } else { rgb(p.warm) },
        caption_outline: if light { [0xFF, 0xFF, 0xFF] } else { [0x10, 0x10, 0x10] },
        from_skill: true,
        surface: surface.into(),
        font: font.into(),
        caption_style: caption.into(),
        composition: composition.into(),
        pattern: rng.fresh(&["bokeh", "rays", "grid", "dots", "waves", "stripes", "confetti", "stars"], &recent.iter().take(4).map(|l| l.theme.pattern.clone()).collect::<Vec<_>>()).into(),
        motion: style.motion.into(),
        presenter: Presenter {
            kind: rng.fresh(&["robot", "cat", "blob", "person", "octopus", "vorti"], &recent.iter().take(4).map(|l| l.theme.presenter.kind.clone()).collect::<Vec<_>>()).into(),
            accessory: rng.pick(&["none", "glasses", "cap", "crown", "headphones", "bow", "tie"]).to_string(),
            body: rgb(*rng.pick(&[p.warm2, p.cool, p.cool2, p.warm])),
            skin: rgb(*rng.pick(&[0xF5F3FF, 0xF2C9A0, 0xC98A5B, 0x8A5A3C, 0xBFE3F2, 0xF7D679])),
        },
    };
    Look {
        style: style.id.into(),
        style_label: style.label.into(),
        palette: p.id.into(),
        composition: composition.into(),
        font: font.into(),
        surface: surface.into(),
        skill_palette: p.id == "azul_noche",
        theme,
        ..Default::default()
    }
}

/// Decides the look of the next episode.
pub async fn design(db: &DbPool, ws: &Path, title: &str, signature: &str, has_images: bool) -> Look {
    let recent = recent_looks(db, 12);
    let seed = uuid::Uuid::new_v4().as_u128() as u64 | 1;
    let mut rng = Rng(seed);
    let scores = style_scores(db);
    let eligible = eligible_styles(&recent, &scores, &mut rng);
    let menu: Vec<&Style> = eligible.iter().copied().take(4).collect();
    let used_heroes: Vec<String> = recent.iter().take(MEMORY).map(|l| l.hero.clone()).filter(|h| !h.is_empty()).collect();
    let used_worlds: Vec<String> = recent.iter().take(MEMORY).map(|l| l.world.clone()).filter(|h| !h.is_empty()).collect();

    let mut chosen = menu[0];
    let (mut hero, mut hero_prompt, mut world, mut concept) = (String::new(), String::new(), String::new(), String::new());
    if has_images {
        let options: String = menu.iter().map(|s| format!("- {}: {}\n", s.id, s.label)).collect();
        let resp = crate::brain::think(
            db,
            ws,
            crate::brain::BrainRequest {
                agent_id: "creative_director".into(),
                task: crate::brain::TaskKind::Light,
                system: "Eres el director creativo de un canal de reels virales. Para cada video inventas un mundo visual NUEVO: un protagonista \
                         memorable y un escenario inesperado que cuenten el tema con humor o sorpresa. Nada genérico (prohibido «persona frente a una computadora» \
                         o «mascota de la marca»). El protagonista debe poder actuar todas las escenas. Responde SOLO JSON: \
                         {\"style\":\"id de la lista\",\"hero_es\":\"protagonista en español, máx 6 palabras\",\
                         \"hero_who\":\"IN ENGLISH: species or person, age and body shape\",\"hero_head\":\"IN ENGLISH: hair or head shape and its colour, plus one odd accessory\",\"hero_top\":\"IN ENGLISH: garment on the upper body with its exact colour\",\"hero_bottom\":\"IN ENGLISH: garment on the legs or lower body with its exact colour\",\
                         \"world_en\":\"main setting in English, max 15 words\",\"concept_es\":\"la idea visual en una frase\"}"
                    .into(),
                prompt: format!(
                    "Video: «{title}»\nEstilos disponibles hoy (elige el que mejor cuente el tema):\n{options}\nYa usados, NO los repitas ni te parezcas:\n- protagonistas: {}\n- escenarios: {}",
                    if used_heroes.is_empty() { "ninguno".into() } else { used_heroes.join("; ") },
                    if used_worlds.is_empty() { "ninguno".into() } else { used_worlds.join("; ") }
                ),
                want_json: true,
                // the wardrobe is asked piece by piece: a vague protagonist was dressed differently in every picture
                schema: Some(serde_json::json!({ "type": "object", "required": ["style", "hero_es", "hero_who", "hero_head", "hero_top", "hero_bottom", "world_en", "concept_es"], "properties": {
                    "style": { "type": "string" }, "hero_es": { "type": "string", "maxLength": 60 }, "hero_who": { "type": "string", "maxLength": 80 }, "hero_head": { "type": "string", "maxLength": 90 },
                    "hero_top": { "type": "string", "maxLength": 70 }, "hero_bottom": { "type": "string", "maxLength": 70 }, "world_en": { "type": "string", "maxLength": 130 }, "concept_es": { "type": "string", "maxLength": 190 } } })),
            },
        )
        .await;
        if let Some(j) = resp.ok.then(|| crate::brain::extract_json(&resp.content)).flatten() {
            let s = |k: &str| j[k].as_str().unwrap_or("").trim().to_string();
            if let Some(st) = menu.iter().find(|m| s("style").to_lowercase().contains(m.id)) {
                chosen = st;
            }
            let who = if s("hero_who").is_empty() { s("hero_en") } else { s("hero_who") };
            if who.len() > 5 && !used_heroes.iter().any(|h| similar(h, &s("hero_es"))) {
                hero = s("hero_es").chars().take(60).collect();
                let parts: Vec<String> = [("hero_head", "with"), ("hero_top", "wearing"), ("hero_bottom", "and")].iter().filter(|(k, _)| s(k).len() > 3).map(|(k, w)| format!("{w} {}", s(k).trim_end_matches('.'))).collect();
                hero_prompt = format!("{} {}", who.trim_end_matches('.'), parts.join(", ")).chars().take(330).collect();
            }
            if s("world_en").len() > 5 && !used_worlds.iter().any(|w| similar(w, &s("world_en"))) {
                world = s("world_en").chars().take(140).collect();
            }
            concept = s("concept_es").chars().take(200).collect();
        }
    }
    if hero_prompt.is_empty() {
        let free: Vec<&(&str, &str)> = HEROES.iter().filter(|(es, _)| !used_heroes.iter().any(|h| h == es)).collect();
        let (es, en) = **rng.pick(&free);
        hero = es.into();
        hero_prompt = en.into();
    }
    if world.is_empty() {
        world = rng.fresh(WORLDS, &used_worlds).into();
    }
    let mut look = build(chosen, &recent, signature, has_images, &mut rng);
    look.hero = hero;
    look.hero_prompt = hero_prompt;
    look.world = world;
    look.concept = concept;
    look.seed = seed;
    look
}

/// Two descriptions are "the same" when most of their long words match.
fn similar(a: &str, b: &str) -> bool {
    let w = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|x| x.chars().count() > 3).map(String::from).collect::<std::collections::HashSet<_>>();
    let (x, y) = (w(a), w(b));
    let min = x.len().min(y.len());
    min > 0 && x.intersection(&y).count() * 2 > min
}

/// Full prompt of one illustration. The art director writes HERO where the protagonist appears.
pub fn illustration_prompt(look: &Look, scene: &str, index: usize, second_shot: bool) -> String {
    let st = style(&look.style).unwrap_or(&STYLES[0]);
    let colours = PALETTES.iter().find(|p| p.id == look.palette).map(|p| p.words).unwrap_or("");
    let mut what = crate::visuals::clean_ai_prompt(scene);
    let has_hero = what.contains("HERO");
    if has_hero {
        what = what.replacen("HERO", &look.hero_prompt, 1).replace("HERO", "the character");
    }
    let shot = if second_shot { SHOTS[(index * 3 + 3) % SHOTS.len()] } else { SHOTS[(look.seed as usize % SHOTS.len() + index * 5) % SHOTS.len()] };
    let near = shot.to_lowercase().contains("close");
    let (alone, who, seen) = match (has_hero, near) {
        (true, true) => (", one lone character", "The character", "with its whole head visible"),
        (true, false) => (", one lone character", "The character", "with its whole body visible"),
        _ => ("", "The subject", "clearly visible"),
    };
    let place = match look.composition.as_str() {
        "split" => format!("{who} is in the upper two thirds, {seen}"),
        "poster" => format!("{who} is in the middle, {seen}, and the background continues above"),
        _ => format!("{who} is in the lower half, {seen}, and the background continues high above"),
    };
    // The generator runs without guidance: it draws every word it reads, also after a "no". "No panels"
    // came out as comic panels, "no frame", "picture" and "edge to edge" as a black frame, and "the same
    // in every picture" as three copies. Compared on 30 drawings: only this wording was clean in all.
    format!("{}. {shot}{alone}: {what}. Setting: {}. Colours of the scenery: {colours}. {place}.", st.prompt, look.world)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_reference_existing_palettes_fonts_and_compositions() {
        for s in STYLES {
            for p in s.palettes {
                assert!(PALETTES.iter().any(|x| x.id == *p), "{} -> {p}", s.id);
            }
            for f in s.fonts {
                assert!(crate::motion2d::font_family(f).is_some(), "{} -> {f}", s.id);
            }
        }
    }

    #[test]
    fn consecutive_episodes_never_share_the_style_and_change_the_rest() {
        let mut recent: Vec<Look> = Vec::new();
        let mut rng = Rng(12345);
        for _ in 0..30 {
            let st = eligible_styles(&recent, &Default::default(), &mut rng)[0];
            let l = build(st, &recent, "@vortica", true, &mut rng);
            assert!(!recent.iter().take(MEMORY).any(|r| r.style == l.style));
            if let Some(prev) = recent.first() {
                assert_ne!(prev.palette, l.palette);
                assert_ne!(prev.theme.pattern, l.theme.pattern);
                assert_ne!(prev.theme.presenter.kind, l.theme.presenter.kind);
            }
            recent.insert(0, l);
        }
        assert!(similar("un robot oxidado con antena", "robot oxidado y viejo"));
        assert!(!similar("un robot oxidado", "una abuela motera"));
    }

    /// Visual lab, run by hand: draws sample frames of every style with the local image engine.
    /// ORIVON_LAB_WS=data folder, ORIVON_LAB_OUT=output folder, ORIVON_LAB_STYLES=paper,clay (optional)
    #[tokio::test]
    #[ignore]
    async fn lab() {
        use crate::motion2d::{render_frame_with, set_theme, CardScene};
        let ws = std::path::PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let out = std::path::PathBuf::from(std::env::var("ORIVON_LAB_OUT").unwrap());
        let only = std::env::var("ORIVON_LAB_STYLES").unwrap_or_default();
        std::fs::create_dir_all(&out).unwrap();
        let ff = crate::runtime_tools::resolve_ffmpeg(&ws).unwrap();
        crate::media::install_fonts(&out.join("fonts")).unwrap();
        let mut rng = Rng(987_654_321);
        let mut recent = Vec::new();
        for (si, st) in STYLES.iter().enumerate() {
            if !only.is_empty() && !only.split(',').any(|x| x == st.id) {
                continue;
            }
            let mut l = build(st, &recent, "@vortica", true, &mut rng);
            l.hero_prompt = HEROES[si % HEROES.len()].1.into();
            l.world = WORLDS[si % WORLDS.len()].into();
            l.seed = 1000 + si as u64;
            let shots = ["HERO drowning in a tsunami of unpaid bills holding a tiny umbrella", "HERO smashing a giant piggy bank with a hammer, coins flying everywhere"];
            let mut pics = Vec::new();
            for (i, s) in shots.iter().enumerate() {
                let p = out.join(format!("{}_{i}.png", st.id));
                if !p.exists() {
                    crate::visuals::generate_illustration(&ws, &l, s, i, false, &p, 8, 12_000).await.unwrap();
                }
                pics.push(tiny_skia::Pixmap::load_png(&p).unwrap());
            }
            set_theme(Some(l.theme.clone()));
            let scenes = [
                (CardScene { layout: "title".into(), headline: "Tu sueldo se evapora".into(), highlight: "evapora".into(), badge: "2".into(), progress: "2/4".into(), ..Default::default() }, true),
                (CardScene { layout: "list".into(), headline: "Gastos hormiga".into(), items: vec!["Café diario".into(), "Suscripciones".into(), "Envíos a casa".into()], ..Default::default() }, true),
                (CardScene { layout: "stamp".into(), headline: "Pagar solo el mínimo".into(), highlight: "mínimo".into(), verdict: "bad".into(), ..Default::default() }, true),
                (CardScene { layout: "counter".into(), number: 1200.0, unit: "euros al año".into(), headline: "Se van sin darte cuenta".into(), ..Default::default() }, false),
            ];
            for (i, (sc, with_pic)) in scenes.iter().enumerate() {
                let f = render_frame_with(sc, 2.4, 4.0, si as u64 + i as u64, if *with_pic { &pics[i % 2..i % 2 + 1] } else { &[] }).unwrap();
                let raw = out.join("raw.png");
                f.save_png(&raw).unwrap();
                let ass = out.join("c.ass");
                crate::media::write_karaoke_ass_at(&ass, &[(0.0, 2.0, "Y tú ni cuenta te das".into())], 1080, 1920, true).unwrap();
                crate::media::append_signature(&ass, "@vortica", 1080, 1920).unwrap();
                let vf = format!("subtitles='{}':fontsdir='{}'", crate::media::ffmpeg_filter_path(&ass), crate::media::ffmpeg_filter_path(&out.join("fonts")));
                let ok = crate::hardware::quiet_cmd(&ff).args(["-loglevel", "error", "-y", "-loop", "1", "-i"]).arg(&raw).args(["-vf", &vf, "-ss", "0.4", "-frames:v", "1"]).arg(out.join(format!("frame_{si:02}_{i}.png"))).status().unwrap().success();
                assert!(ok);
            }
            recent.insert(0, l);
        }
    }

    #[test]
    fn prompts_carry_the_hero_and_the_style() {
        let mut rng = Rng(7);
        let mut l = build(style("clay").unwrap(), &[], "", true, &mut rng);
        l.hero_prompt = "a rusty robot".into();
        l.world = "a kitchen".into();
        let p = illustration_prompt(&l, "HERO drops a stack of bills while HERO screams", 2, false);
        assert!(p.contains("a rusty robot drops") && p.contains("the character screams") && p.contains("Claymation") && !p.contains("HERO"));
        // the generator draws whatever it reads, also after a "no"
        assert!(![" no ", " not ", "never", "panel", "series", "without", "frame", "edge", "border"].iter().any(|w| p.to_lowercase().contains(w)), "{p}");
    }
}
