//! "Motion 2D" scene style: the look of short-form explainer reels (dark tech background with
//! bokeh, animated info cards, Top-N lists, comparisons, counters, flows, ✓/✗ stamps and a
//! presenter mascot), rendered locally with tiny-skia — no AI image needed, so it is free, fast
//! and always on-topic. Captions go on top (handled by the ASS captions layer).
//!
//! Each scene is a `CardScene` (written by the art director) rendered to an animated 9:16 clip:
//! elements pop in one after another with an ease-out-back, counters count up, the mascot
//! blinks and talks. Frames are rendered at 30 fps and encoded by FFmpeg. The palette and the motion
//! rules come from a `Theme` (the primary skill can set it: flat colours, crash zooms, no slow zoom).

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LinearGradient, Paint, PathBuilder, Pixmap, Point, PremultipliedColorU8, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, Transform,
};

static FONT_XB: &[u8] = include_bytes!("../assets/fonts/Poppins-ExtraBold.ttf");
static FONT_B: &[u8] = include_bytes!("../assets/fonts/Poppins-Bold.ttf");
static FONT_M: &[u8] = include_bytes!("../assets/fonts/Poppins-Medium.ttf");
static FONT_ANTON: &[u8] = include_bytes!("../assets/fonts/Anton-Regular.ttf");
static FONT_BANGERS: &[u8] = include_bytes!("../assets/fonts/Bangers-Regular.ttf");
static FONT_PATRICK: &[u8] = include_bytes!("../assets/fonts/PatrickHand-Regular.ttf");
static FONT_ARCHIVO: &[u8] = include_bytes!("../assets/fonts/ArchivoBlack-Regular.ttf");
static FONT_TITAN: &[u8] = include_bytes!("../assets/fonts/TitanOne-Regular.ttf");
static FONT_ALFA: &[u8] = include_bytes!("../assets/fonts/AlfaSlabOne-Regular.ttf");

/// Bundled font files (OFL), also used by the burned-in captions.
pub const FONT_FILES: [(&str, &[u8]); 9] = [
    ("Poppins-ExtraBold.ttf", FONT_XB),
    ("Poppins-Bold.ttf", FONT_B),
    ("Poppins-Medium.ttf", FONT_M),
    ("Anton-Regular.ttf", FONT_ANTON),
    ("Bangers-Regular.ttf", FONT_BANGERS),
    ("PatrickHand-Regular.ttf", FONT_PATRICK),
    ("ArchivoBlack-Regular.ttf", FONT_ARCHIVO),
    ("TitanOne-Regular.ttf", FONT_TITAN),
    ("AlfaSlabOne-Regular.ttf", FONT_ALFA),
];

/// Display typeface of a look: (font data, family name for the captions layer, size factor).
fn typeface(id: &str) -> Option<(&'static [u8], &'static str, f32)> {
    Some(match id {
        "" | "poppins" => (FONT_XB, "Poppins ExtraBold", 1.0),
        "anton" => (FONT_ANTON, "Anton", 1.18),
        "bangers" => (FONT_BANGERS, "Bangers", 1.2),
        "patrick" => (FONT_PATRICK, "Patrick Hand", 1.28),
        "archivo" => (FONT_ARCHIVO, "Archivo Black", 0.94),
        "titan" => (FONT_TITAN, "Titan One", 1.0),
        "alfa" => (FONT_ALFA, "Alfa Slab One", 0.92),
        _ => return None,
    })
}

/// Width in pixels of a caption with one of the bundled typefaces.
pub fn caption_width(id: &str, size: f32, text: &str) -> Option<f32> {
    let (bytes, _, _) = typeface(id)?;
    FontRef::try_from_slice(bytes).ok().map(|f| text_width(&f, size, text))
}

/// (family name, size factor) for the burned-in captions.
pub fn font_family(id: &str) -> Option<(&'static str, f32)> {
    typeface(id).map(|(_, n, k)| (n, k))
}

pub const W: u32 = 1080;
pub const H: u32 = 1920;
pub const FPS: u32 = 30;

/// One scene as planned by the art director.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CardScene {
    /// title | list | compare | counter | flow | stamp | character | stat
    pub layout: String,
    pub headline: String,
    pub highlight: String,
    pub subtitle: String,
    pub items: Vec<String>,
    pub left: String,
    pub right: String,
    #[serde(deserialize_with = "lenient_number")]
    pub number: f64,
    pub unit: String,
    /// good | bad (for stamp/compare)
    pub verdict: String,
    /// neutral | happy | surprised | thinking | worried
    pub mood: String,
    /// speech bubble text for the mascot
    pub say: String,
    /// 1–3 letters for an avatar badge (e.g. "IA", "UB")
    pub badge: String,
    /// English prompt for a flat 2D illustration behind the cards (local AI image, optional).
    pub illustration: String,
    /// List progress shown in a corner chip ("2/4"); empty = none.
    pub progress: String,
    /// Crash zoom (4–8 frames punch-in) at the start of the scene, for punchlines.
    pub crash_zoom: bool,
    /// Small shake (2 px) during the first second, for exclamations.
    pub shake: bool,
    /// CTA layout: the word typed into the comment box.
    pub keyword: String,
}

/// Models write numbers as 10, "10", "1.000" or "3%": accept all of them.
fn lenient_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
        serde_json::Value::String(s) => {
            let digits: String = s.chars().filter(|c| c.is_ascii_digit() || *c == ',' || *c == '.').collect();
            // "1.000" (Spanish thousands) -> 1000; "3,5" -> 3.5
            let normalized = if digits.matches('.').count() >= 1 && digits.split('.').last().map(|t| t.len() == 3).unwrap_or(false) && !digits.contains(',') {
                digits.replace('.', "")
            } else {
                digits.replace('.', "").replace(',', ".")
            };
            normalized.parse().unwrap_or(0.0)
        }
        _ => 0.0,
    })
}

pub const MOODS: [&str; 5] = ["neutral", "happy", "surprised", "thinking", "worried"];

pub const LAYOUTS: [&str; 9] = ["title", "list", "compare", "counter", "flow", "stamp", "character", "stat", "cta"];

impl CardScene {
    /// Keeps the spec renderable whatever the model wrote.
    pub fn normalized(mut self, fallback_text: &str) -> Self {
        if !LAYOUTS.contains(&self.layout.as_str()) {
            self.layout = "title".into();
        }
        if self.headline.trim().is_empty() {
            self.headline = short_words(fallback_text, 6);
        }
        self.headline = short_chars(&crate::skill_check::trim_dangling(&self.headline), 60);
        // the badge already carries the number of the item
        if !self.badge.is_empty() {
            let bare = self.headline.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ')' | ':' | '-' | ' ')).to_string();
            if bare.chars().count() > 2 {
                self.headline = bare;
            }
        }
        self.items = self.items.into_iter().filter(|s| !s.trim().is_empty()).map(|s| short_chars(&s, 34)).take(5).collect();
        if self.layout == "list" && self.items.is_empty() {
            self.layout = "title".into();
        }
        if self.layout == "compare" && (self.left.trim().is_empty() || self.right.trim().is_empty()) {
            self.layout = "title".into();
        }
        // causa → efecto needs both boxes: with one of them missing an empty card was drawn
        let blank = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).count() < 2;
        if self.layout == "flow" {
            if blank(&self.left) && !blank(&self.headline) && !blank(&self.right) {
                self.left = self.headline.clone();
            }
            // "Mañana → Día": two loose words are not a cause and its effect
            let thin = |s: &str| s.split_whitespace().count() < 2 && !s.chars().any(|c| c.is_ascii_digit());
            if blank(&self.left) || blank(&self.right) || same_text(&self.left, &self.right) || (thin(&self.left) && thin(&self.right)) {
                self.layout = "title".into();
            }
        }
        if self.layout == "compare" && (blank(&self.left) || blank(&self.right) || same_text(&self.left, &self.right)) {
            self.layout = "title".into();
        }
        // the green tick goes on the right side: never on something that is clearly the bad option
        if self.layout == "compare" {
            let r = format!(" {} ", self.right.to_lowercase());
            if [" caro", " cara", " peor", " mal ", " mala", " malo", " error", " falso", " falsa", " lento", " lenta", " gasto", " pierdes", " nunca", " evita", " sin "].iter().any(|w| r.contains(w)) {
                self.layout = "title".into();
            }
        }
        if self.layout == "list" && self.items.len() < 2 {
            self.layout = "title".into();
        }
        // a counter that counts to one says nothing
        if matches!(self.layout.as_str(), "counter" | "stat") && self.number.abs() < 2.0 {
            self.layout = "title".into();
        }
        self.say = short_chars(&self.say, 70);
        self.keyword = self.keyword.trim().chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(18).collect::<String>().to_uppercase();
        if self.layout == "cta" && self.keyword.is_empty() {
            self.keyword = "COMENTA".into();
        }
        self.progress = short_chars(self.progress.trim(), 7);
        if !MOODS.contains(&self.mood.as_str()) {
            self.mood = match self.mood.to_lowercase().as_str() {
                m if m.contains("sorpr") || m.contains("alert") || m.contains("shock") => "surprised".into(),
                m if m.contains("pens") || m.contains("think") || m.contains("duda") => "thinking".into(),
                m if m.contains("preoc") || m.contains("worr") || m.contains("warn") || m.contains("advert") || m.contains("frust") || m.contains("triste") => "worried".into(),
                _ => "happy".into(),
            };
        }
        self.badge = self.badge.chars().filter(|c| c.is_alphanumeric()).take(3).collect::<String>().to_uppercase();
        self
    }
}

pub(crate) fn short_chars(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    // cut between words, never inside one
    let t: String = s.chars().take(n).collect();
    let whole = match t.rfind(' ') {
        Some(i) if i > t.len() / 2 && !s[t.len()..].starts_with(' ') => &t[..i],
        _ => t.as_str(),
    };
    format!("{}…", whole.trim_end().trim_end_matches([',', ';', ':']))
}

fn same_text(a: &str, b: &str) -> bool {
    let k = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect::<String>();
    k(a) == k(b)
}

/// The words of a text that carry meaning, without accents or endings.
fn key_words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3 || w.chars().any(|c| c.is_ascii_digit()))
        .map(|w| w.chars().take(6).collect::<String>())
        .collect()
}

/// The text says what the narration (already written word by word in the subtitles) says.
pub fn repeats(text: &str, narration: &str) -> bool {
    let (t, n) = (key_words(text), key_words(narration));
    if t.is_empty() {
        return true;
    }
    let shared = t.iter().filter(|w| n.contains(w)).count();
    shared * 2 >= t.len()
}

impl CardScene {
    /// Removes the on-screen text that only repeats the subtitles, which is what made two texts
    /// fight for the eye. `level`: 0 nothing but diagrams, 1 only what adds something, 2 everything.
    pub fn declutter(&mut self, narration: &str, level: f64) {
        // a big number nobody says is made up ("100", "2 datos")
        if matches!(self.layout.as_str(), "counter" | "stat") && !says_number(narration, self.number) {
            self.layout = "title".into();
        }
        if level >= 1.5 {
            return;
        }
        let drop = |s: &mut String| {
            if level < 0.5 || repeats(s, narration) {
                s.clear();
            }
        };
        // cut before its last word ("Costo por")
        if crate::skill_check::dangles(&self.headline) {
            self.headline.clear();
        }
        drop(&mut self.headline);
        drop(&mut self.subtitle);
        drop(&mut self.say);
        if self.headline.is_empty() {
            self.highlight.clear();
        }
        // a diagram whose boxes only repeat the sentence is the same text a third time
        let boxes = format!("{} {}", self.left, self.right);
        if matches!(self.layout.as_str(), "flow" | "compare") && level < 0.5 && repeats(&boxes, narration) {
            self.layout = "title".into();
        }
    }
    /// There is something to draw besides the picture.
    pub fn has_text(&self) -> bool {
        match self.layout.as_str() {
            "list" | "compare" | "flow" | "counter" | "stat" | "cta" => true,
            "character" => !self.say.is_empty(),
            _ => !self.headline.is_empty(),
        }
    }
}

fn short_words(s: &str, n: usize) -> String {
    s.split_whitespace().take(n).collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------------------------------------------
// Palette & drawing context
// ------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);
const GREEN: Rgb = Rgb(34, 197, 94);
const RED: Rgb = Rgb(239, 68, 68);
/// Fixed light and dark inks, whatever the palette.
const PAPER: Rgb = Rgb(250, 248, 243);
const DARK: Rgb = Rgb(17, 24, 39);

/// The animated character of the scenes without an illustration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Presenter {
    /// vorti | robot | cat | blob | person | octopus
    pub kind: String,
    pub accessory: String,
    pub body: [u8; 3],
    pub skin: [u8; 3],
}

impl Default for Presenter {
    fn default() -> Self {
        Self { kind: "vorti".into(), accessory: "none".into(), body: [255, 79, 139], skin: [245, 243, 255] }
    }
}

/// Colours and motion rules of the renderer. The default is Orivon's neon look; the primary
/// skill can replace it (palette from its `color_tech`, no slow zoom, a signature).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub bg: [[u8; 3]; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub cool: [u8; 3],
    pub cool2: [u8; 3],
    pub warm: [u8; 3],
    pub warm2: [u8; 3],
    pub card: [u8; 3],
    /// Ken Burns style drift. Style bibles that forbid slow zooms turn it off.
    pub slow_zoom: bool,
    /// Burned-in signature (e.g. "@canal"), drawn at the bottom by the captions layer.
    pub signature: String,
    /// Caption colours (RGB): words and the highlighted (active) word.
    pub caption_text: [u8; 3],
    pub caption_accent: [u8; 3],
    pub caption_outline: [u8; 3],
    pub from_skill: bool,
    /// Text colour on the cards (a paper card needs dark ink on any background).
    pub ink: [u8; 3],
    /// Card material: neon | flat | paper | sticker | comic | bar | none
    pub surface: String,
    pub font: String,
    /// outline | pill | box | marker
    pub caption_style: String,
    /// full | poster | frame | split
    pub composition: String,
    /// bokeh | rays | grid | dots | waves | stripes | confetti | stars
    pub pattern: String,
    /// boil (hand-made jitter) | still
    pub motion: String,
    pub presenter: Presenter,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: [[10, 14, 40], [22, 26, 74], [12, 16, 46]],
            text: [248, 250, 252],
            muted: [148, 163, 184],
            cool: [34, 211, 238],
            cool2: [123, 92, 255],
            warm: [255, 181, 71],
            warm2: [255, 79, 139],
            card: [15, 21, 40],
            slow_zoom: true,
            signature: String::new(),
            caption_text: [255, 255, 255],
            caption_accent: [255, 229, 0],
            caption_outline: [16, 16, 16],
            from_skill: false,
            ink: [248, 250, 252],
            surface: "neon".into(),
            font: "poppins".into(),
            caption_style: "outline".into(),
            composition: "full".into(),
            pattern: "bokeh".into(),
            motion: "still".into(),
            presenter: Presenter::default(),
        }
    }
}

static THEME: std::sync::RwLock<Option<Theme>> = std::sync::RwLock::new(None);

/// Sets the renderer theme for the next productions (None = Orivon's default look).
pub fn set_theme(t: Option<Theme>) {
    if let Ok(mut g) = THEME.write() {
        *g = t;
    }
}

pub fn theme() -> Theme {
    THEME.read().ok().and_then(|g| g.clone()).unwrap_or_default()
}

fn hex_rgb(v: &serde_json::Value) -> Option<[u8; 3]> {
    let s = v.as_str()?.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// BT.709 luma, 0–255.
pub fn luma(c: [u8; 3]) -> f32 {
    0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32
}

pub fn mix(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 * (1.0 - k) + y as f32 * k).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Theme from a skill's targets (`color_tech` palette and the visual rules). None if the skill
/// has no palette.
pub fn theme_from_targets(t: &serde_json::Value, signature: &str) -> Option<Theme> {
    let c = t.get("color_tech")?;
    let fondos: Vec<[u8; 3]> = c.get("fondos")?.as_array()?.iter().filter_map(hex_rgb).collect();
    if fondos.is_empty() {
        return None;
    }
    let pick = |i: usize| fondos[i.min(fondos.len() - 1)];
    let text = c.get("texto").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(hex_rgb).unwrap_or([234, 230, 229]);
    let acc = c.get("acentos");
    let a = |k: &str, d: [u8; 3]| acc.and_then(|x| x.get(k)).and_then(hex_rgb).unwrap_or(d);
    let base = Theme::default();
    let bg_mid = *fondos.iter().max_by_key(|f| f[0] as u32 + f[1] as u32 + f[2] as u32).unwrap();
    let no_slow = t.get("visual").map(|v| v.get("crash_zooms").is_some()).unwrap_or(false);
    let warm = a("ambar", base.warm);
    Some(Theme {
        bg: [pick(1), bg_mid, pick(2)],
        text,
        muted: mix(text, pick(1), 0.42),
        cool: a("cian", base.cool),
        cool2: a("violeta", base.cool2),
        warm,
        warm2: a("terracota", base.warm2),
        card: mix(bg_mid, [255, 255, 255], 0.06),
        slow_zoom: !no_slow,
        signature: signature.to_string(),
        caption_text: text,
        caption_accent: warm,
        from_skill: true,
        ink: text,
        ..Default::default()
    })
}

#[derive(Clone, Copy)]
struct Pal {
    white: Rgb,
    amber: Rgb,
    magenta: Rgb,
    violet: Rgb,
    cyan: Rgb,
    card: Rgb,
    ink: Rgb,
    /// rows and empty bars inside a card
    row: Rgb,
}

fn pal() -> Pal {
    let t = theme();
    let r = |c: [u8; 3]| Rgb(c[0], c[1], c[2]);
    Pal { white: r(t.text), amber: r(t.warm), magenta: r(t.warm2), violet: r(t.cool2), cyan: r(t.cool), card: r(t.card), ink: r(t.ink), row: r(mix(t.card, t.ink, 0.13)) }
}

/// Readable text colour over `c`.
fn contrast(c: Rgb) -> Rgb {
    if luma([c.0, c.1, c.2]) > 140.0 { DARK } else { PAPER }
}

fn color(c: Rgb, a: f32) -> Color {
    Color::from_rgba8(c.0, c.1, c.2, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn paint_solid(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(c, a));
    p.anti_alias = true;
    p
}

struct Fonts {
    xb: FontRef<'static>,
    b: FontRef<'static>,
    m: FontRef<'static>,
}

fn fonts() -> Result<Fonts> {
    Ok(Fonts {
        xb: FontRef::try_from_slice(typeface(&theme().font).map(|t| t.0).unwrap_or(FONT_XB)).context("font")?,
        b: FontRef::try_from_slice(FONT_B).context("font")?,
        m: FontRef::try_from_slice(FONT_M).context("font")?,
    })
}

/// A drawing layer with an animation transform (scale around a pivot) and opacity.
struct Ctx<'a> {
    pix: &'a mut Pixmap,
    alpha: f32,
    pivot: (f32, f32),
    scale: f32,
    /// frame-wide placement of the content block (scale about BASE_PIVOT, then vertical shift)
    base_scale: f32,
    base_dy: f32,
}

/// Pivot of the frame-wide content transform (top-centre of the card area).
const BASE_PIVOT: (f32, f32) = (540.0, 520.0);

/// Per-frame globals: content fade (scene exit), content scale/offset (drift, illustration mode).
#[derive(Clone, Copy)]
struct FrameFx {
    fade: f32,
    scale: f32,
    dy: f32,
}
thread_local! {
    static FX: std::cell::Cell<FrameFx> = const { std::cell::Cell::new(FrameFx { fade: 1.0, scale: 1.0, dy: 0.0 }) };
}

impl Ctx<'_> {
    fn base_tf(&self) -> Transform {
        Transform::from_translate(BASE_PIVOT.0, BASE_PIVOT.1 + self.base_dy)
            .pre_scale(self.base_scale, self.base_scale)
            .pre_translate(-BASE_PIVOT.0, -BASE_PIVOT.1)
    }
    fn tf(&self) -> Transform {
        let pop = Transform::from_translate(self.pivot.0, self.pivot.1).pre_scale(self.scale, self.scale).pre_translate(-self.pivot.0, -self.pivot.1);
        self.base_tf().pre_concat(pop)
    }
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let (px, py) = (self.pivot.0 + (x - self.pivot.0) * self.scale, self.pivot.1 + (y - self.pivot.1) * self.scale);
        (BASE_PIVOT.0 + (px - BASE_PIVOT.0) * self.base_scale, BASE_PIVOT.1 + (py - BASE_PIVOT.1) * self.base_scale + self.base_dy)
    }
    fn text_scale(&self) -> f32 {
        self.scale * self.base_scale
    }
    fn fill(&mut self, path: &tiny_skia::Path, mut paint: Paint) {
        if self.alpha < 1.0 {
            // multiply the paint's opacity
            if let Shader::SolidColor(mut c) = paint.shader.clone() {
                c.apply_opacity(self.alpha);
                paint.set_color(c);
            } else {
                paint.shader.apply_opacity(self.alpha);
            }
        }
        let tf = self.tf();
        self.pix.fill_path(path, &paint, FillRule::Winding, tf, None);
    }
    fn stroke(&mut self, path: &tiny_skia::Path, c: Rgb, a: f32, width: f32) {
        let paint = paint_solid(c, a * self.alpha);
        let s = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
        let tf = self.tf();
        self.pix.stroke_path(path, &paint, &s, tf, None);
    }
}

fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish().expect("rrect")
}

fn circle(cx: f32, cy: f32, r: f32) -> tiny_skia::Path {
    PathBuilder::from_circle(cx, cy, r.max(0.5)).expect("circle")
}

fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> tiny_skia::Path {
    PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0).expect("oval")).expect("oval")
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> tiny_skia::Path {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    pb.finish().expect("line")
}

// ------------------------------------------------------------------------------------------------
// Text
// ------------------------------------------------------------------------------------------------

fn blend(pix: &mut Pixmap, x: i32, y: i32, c: Rgb, a: f32) {
    if x < 0 || y < 0 || x >= pix.width() as i32 || y >= pix.height() as i32 || a <= 0.0 {
        return;
    }
    let idx = (y as u32 * pix.width() + x as u32) as usize;
    let px = pix.pixels_mut();
    let d = px[idx];
    let sa = a.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    let r = (c.0 as f32 * sa + d.red() as f32 * inv).round() as u8;
    let g = (c.1 as f32 * sa + d.green() as f32 * inv).round() as u8;
    let b = (c.2 as f32 * sa + d.blue() as f32 * inv).round() as u8;
    let al = (255.0 * sa + d.alpha() as f32 * inv).round() as u8;
    if let Some(p) = PremultipliedColorU8::from_rgba(r.min(al), g.min(al), b.min(al), al) {
        px[idx] = p;
    }
}

/// The sentence contains the number, in figures or in words.
fn says_number(narration: &str, n: f64) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let said = format!(" {} ", words(narration));
    let digits: String = narration.chars().filter(|c| !matches!(c, '.' | ',' | ' ')).collect();
    let whole = n.abs().round() as u64;
    said.contains(&format!(" {} ", words(&crate::speech::number_words(whole)))) || (whole >= 2 && digits.contains(&whole.to_string()))
}

fn text_width(font: &FontRef, size: f32, s: &str) -> f32 {
    let sf = font.as_scaled(PxScale::from(size));
    let mut w = 0.0;
    let mut prev = None;
    for ch in s.chars() {
        let id = font.glyph_id(ch);
        if let Some(p) = prev {
            w += sf.kern(p, id);
        }
        w += sf.h_advance(id);
        prev = Some(id);
    }
    w
}

/// Draws one line at baseline (x, y) in logical coordinates, honouring the layer transform.
fn draw_line(ctx: &mut Ctx, font: &FontRef, size: f32, x: f32, y: f32, s: &str, c: Rgb) {
    let (mx, my) = ctx.map(x, y);
    let size = size * ctx.text_scale();
    let sf = font.as_scaled(PxScale::from(size));
    let mut cx = mx;
    let mut prev = None;
    let alpha = ctx.alpha;
    for ch in s.chars() {
        let id = font.glyph_id(ch);
        if id.0 == 0 && !ch.is_whitespace() {
            continue; // no glyph (emoji etc.)
        }
        if let Some(p) = prev {
            cx += sf.kern(p, id);
        }
        let g = id.with_scale_and_position(PxScale::from(size), point(cx, my));
        if let Some(og) = font.outline_glyph(g) {
            let b = og.px_bounds();
            let pix = &mut *ctx.pix;
            og.draw(|gx, gy, cov| blend(pix, b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov * alpha));
        }
        cx += sf.h_advance(id);
        prev = Some(id);
    }
}

/// Word-wraps text into lines that fit `max_w`.
fn wrap(font: &FontRef, size: f32, s: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if text_width(font, size, &cand) > max_w && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Centered multi-line text; returns the block height. Words equal to `highlight` get a pill.
#[allow(clippy::too_many_arguments)]
fn draw_text_block(ctx: &mut Ctx, font: &FontRef, size: f32, cx: f32, top: f32, max_w: f32, s: &str, c: Rgb, highlight: &str) -> f32 {
    let lh = size * 1.22;
    let lines = wrap(font, size, s, max_w);
    let hl: Vec<String> = highlight.split_whitespace().map(|w| norm_word(w)).filter(|w| !w.is_empty()).collect();
    for (i, l) in lines.iter().enumerate() {
        let lw = text_width(font, size, l);
        let mut x = cx - lw / 2.0;
        let base = top + size * 0.95 + i as f32 * lh;
        for (wi, word) in l.split(' ').enumerate() {
            let piece = if wi == 0 { word.to_string() } else { format!(" {word}") };
            let pw = text_width(font, size, &piece);
            let is_hl = !hl.is_empty() && hl.contains(&norm_word(word));
            if is_hl {
                let sw = text_width(font, size, " ");
                let off = if wi == 0 { 0.0 } else { sw };
                let p = rrect(x + off - size * 0.18, base - size * 0.92, pw - off + size * 0.36, size * 1.18, size * 0.28);
                ctx.fill(&p, paint_solid(pal().magenta, 1.0));
            }
            draw_line(ctx, font, size, x, base, &piece, if is_hl { contrast(pal().magenta) } else { c });
            x += pw;
        }
    }
    lines.len() as f32 * lh
}

fn norm_word(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn gradient_paint(a: (f32, f32), b: (f32, f32), c0: Rgb, c1: Rgb, alpha: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.anti_alias = true;
    p.shader = LinearGradient::new(
        Point::from_xy(a.0, a.1),
        Point::from_xy(b.0 + 0.01, b.1 + 0.01),
        vec![GradientStop::new(0.0, color(c0, alpha)), GradientStop::new(1.0, color(c1, alpha))],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap_or(Shader::SolidColor(color(c0, alpha)));
    p
}

// ------------------------------------------------------------------------------------------------
// Background, cards, mascot
// ------------------------------------------------------------------------------------------------

fn background(pix: &mut Pixmap, t: f32, seed: u64) {
    let th = theme();
    let mut p = Paint::default();
    p.shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, H as f32),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(th.bg[0][0], th.bg[0][1], th.bg[0][2], 255)),
            GradientStop::new(0.55, Color::from_rgba8(th.bg[1][0], th.bg[1][1], th.bg[1][2], 255)),
            GradientStop::new(1.0, Color::from_rgba8(th.bg[2][0], th.bg[2][1], th.bg[2][2], 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .expect("bg");
    pix.fill_rect(Rect::from_xywh(0.0, 0.0, W as f32, H as f32).unwrap(), &p, Transform::identity(), None);
    let mut s = seed | 1;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % 10_000) as f32 / 10_000.0
    };
    let (wf, hf) = (W as f32, H as f32);
    let p = pal();
    let id = Transform::identity();
    match th.pattern.as_str() {
        "rays" => {
            // slow sunburst from the presenter area
            let (cx, cy) = (wf / 2.0, hf * 0.55);
            for i in 0..14 {
                let a0 = i as f32 / 14.0 * std::f32::consts::TAU + t * 0.10;
                let a1 = a0 + std::f32::consts::TAU / 28.0;
                let mut pb = PathBuilder::new();
                pb.move_to(cx, cy);
                pb.line_to(cx + a0.cos() * 2200.0, cy + a0.sin() * 2200.0);
                pb.line_to(cx + a1.cos() * 2200.0, cy + a1.sin() * 2200.0);
                pb.close();
                pix.fill_path(&pb.finish().unwrap(), &paint_solid(p.white, 0.07), FillRule::Winding, id, None);
            }
        }
        "grid" => {
            let off = (t * 14.0) % 90.0;
            for i in 0..14 {
                pix.fill_rect(Rect::from_xywh(i as f32 * 90.0, 0.0, 2.0, hf).unwrap(), &paint_solid(p.white, 0.07), id, None);
            }
            for i in 0..23 {
                pix.fill_rect(Rect::from_xywh(0.0, i as f32 * 90.0 + off, wf, 2.0).unwrap(), &paint_solid(p.white, 0.07), id, None);
            }
        }
        "dots" => {
            // halftone: dots grow towards the bottom corner
            for gy in 0..27 {
                for gx in 0..16 {
                    let (x, y) = (gx as f32 * 72.0 + if gy % 2 == 0 { 0.0 } else { 36.0 }, gy as f32 * 72.0);
                    let r = 3.0 + 20.0 * ((x / wf + y / hf) / 2.0).powi(2) + (t * 1.6 + gx as f32 * 0.4).sin() * 1.5;
                    pix.fill_path(&circle(x, y, r), &paint_solid(p.violet, 0.30), FillRule::Winding, id, None);
                }
            }
        }
        "waves" => {
            for i in 0..5 {
                let y0 = hf * (0.52 + i as f32 * 0.11);
                let mut pb = PathBuilder::new();
                pb.move_to(0.0, hf);
                for k in 0..=24 {
                    let x = k as f32 / 24.0 * wf;
                    pb.line_to(x, y0 + (x / 170.0 + t * 0.9 + i as f32 * 1.3).sin() * 34.0);
                }
                pb.line_to(wf, hf);
                pb.close();
                pix.fill_path(&pb.finish().unwrap(), &paint_solid([p.violet, p.cyan][i % 2], 0.16), FillRule::Winding, id, None);
            }
        }
        "stripes" => {
            let off = (t * 30.0) % 160.0;
            for i in -14..14 {
                let x = i as f32 * 160.0 + off;
                let mut pb = PathBuilder::new();
                pb.move_to(x, 0.0);
                pb.line_to(x + 80.0, 0.0);
                pb.line_to(x + 80.0 + 1100.0, hf);
                pb.line_to(x + 1100.0, hf);
                pb.close();
                pix.fill_path(&pb.finish().unwrap(), &paint_solid(p.white, 0.055), FillRule::Winding, id, None);
            }
        }
        "confetti" => {
            for i in 0..46 {
                let x = rnd() * wf + (t * 1.4 + i as f32).sin() * 24.0;
                let y = (rnd() * hf + t * (50.0 + (i % 5) as f32 * 22.0)) % hf;
                let c = [p.cyan, p.magenta, p.amber, p.white][i % 4];
                let tf = Transform::from_rotate_at(t * 70.0 + i as f32 * 40.0, x, y);
                pix.fill_path(&rrect(x - 13.0, y - 7.0, 26.0, 14.0, 3.0), &paint_solid(c, 0.45), FillRule::Winding, tf, None);
            }
        }
        "stars" => {
            for i in 0..80 {
                let (x, y) = (rnd() * wf, rnd() * hf);
                let tw = 0.35 + 0.35 * (t * (1.0 + (i % 5) as f32 * 0.5) + i as f32).sin();
                pix.fill_path(&circle(x, y, 1.5 + rnd() * 4.0), &paint_solid(p.white, tw), FillRule::Winding, id, None);
            }
        }
        _ => {
            for i in 0..18 {
                let x = rnd() * wf + (t * 12.0 * (1.0 + i as f32 % 3.0)).sin() * 20.0;
                let y = rnd() * hf - t * 8.0 * (1.0 + (i % 4) as f32);
                let r = 18.0 + rnd() * 70.0;
                let cc = [p.cyan, p.violet, p.magenta, p.amber][i % 4];
                let mut gp = Paint::default();
                gp.anti_alias = true;
                gp.shader = RadialGradient::new(
                    Point::from_xy(x, y),
                    Point::from_xy(x, y),
                    r,
                    vec![GradientStop::new(0.0, color(cc, 0.16)), GradientStop::new(1.0, color(cc, 0.0))],
                    SpreadMode::Pad,
                    id,
                )
                .unwrap_or(Shader::SolidColor(color(cc, 0.05)));
                pix.fill_path(&circle(x, y, r), &gp, FillRule::Winding, id, None);
            }
        }
    }
}

/// A card in the material of the look (paper, sticker, comic panel, neon glass…).
fn card(ctx: &mut Ctx, x: f32, y: f32, w: f32, h: f32, accent: Rgb) {
    let c = pal().card;
    match theme().surface.as_str() {
        "paper" => {
            ctx.fill(&rrect(x + 10.0, y + 16.0, w, h, 10.0), paint_solid(Rgb(0, 0, 0), 0.28));
            ctx.fill(&rrect(x, y, w, h, 8.0), paint_solid(c, 1.0));
            // strip of tape
            ctx.fill(&rrect(x + w / 2.0 - 90.0, y - 22.0, 180.0, 44.0, 4.0), paint_solid(accent, 0.75));
        }
        "sticker" => {
            ctx.fill(&rrect(x + 4.0, y + 18.0, w, h, 54.0), paint_solid(Rgb(0, 0, 0), 0.25));
            ctx.fill(&rrect(x - 12.0, y - 12.0, w + 24.0, h + 24.0, 60.0), paint_solid(PAPER, 1.0));
            ctx.fill(&rrect(x, y, w, h, 50.0), paint_solid(c, 1.0));
            ctx.stroke(&rrect(x + 10.0, y + 10.0, w - 20.0, h - 20.0, 42.0), accent, 0.9, 6.0);
        }
        "comic" => {
            ctx.fill(&rrect(x + 18.0, y + 18.0, w, h, 6.0), paint_solid(Rgb(16, 16, 16), 1.0));
            ctx.fill(&rrect(x, y, w, h, 6.0), paint_solid(c, 1.0));
            ctx.stroke(&rrect(x, y, w, h, 6.0), Rgb(16, 16, 16), 1.0, 9.0);
        }
        "flat" => ctx.fill(&rrect(x, y, w, h, 44.0), paint_solid(c, 1.0)),
        "bar" => {
            ctx.fill(&rrect(x, y, w, h, 2.0), paint_solid(c, 0.93));
            ctx.fill(&rrect(x, y, 18.0, h, 2.0), paint_solid(accent, 1.0));
        }
        "none" => ctx.fill(&rrect(x, y, w, h, 28.0), paint_solid(c, 0.80)),
        _ => {
            for (i, a) in [(14.0, 0.05), (8.0, 0.09), (3.0, 0.18)] {
                ctx.fill(&rrect(x - i, y - i, w + 2.0 * i, h + 2.0 * i, 34.0 + i), paint_solid(accent, a));
            }
            ctx.fill(&rrect(x, y, w, h, 34.0), paint_solid(c, 0.94));
            ctx.stroke(&rrect(x, y, w, h, 34.0), accent, 0.9, 3.0);
        }
    }
}

fn chip(ctx: &mut Ctx, f: &FontRef, cx: f32, cy: f32, text: &str, bg0: Rgb, bg1: Rgb, fg: Rgb, size: f32) {
    let tw = text_width(f, size, text);
    let w = tw + size * 1.4;
    let h = size * 1.7;
    ctx.fill(&rrect(cx - w / 2.0, cy - h / 2.0, w, h, h / 2.0), gradient_paint((cx - w / 2.0, cy), (cx + w / 2.0, cy), bg0, bg1, 1.0));
    draw_line(ctx, f, size, cx - tw / 2.0, cy + size * 0.36, text, fg);
}

fn badge_circle(ctx: &mut Ctx, f: &FontRef, cx: f32, cy: f32, r: f32, text: &str) {
    ctx.fill(&circle(cx, cy, r), gradient_paint((cx - r, cy - r), (cx + r, cy + r), pal().violet, pal().magenta, 1.0));
    let size = r * if text.chars().count() > 2 { 0.7 } else { 0.9 };
    let tw = text_width(f, size, text);
    draw_line(ctx, f, size, cx - tw / 2.0, cy + size * 0.36, text, contrast(pal().magenta));
}

fn check_mark(ctx: &mut Ctx, cx: f32, cy: f32, r: f32, good: bool) {
    let c = if good { GREEN } else { RED };
    ctx.fill(&circle(cx, cy, r), paint_solid(c, 1.0));
    if good {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - r * 0.45, cy);
        pb.line_to(cx - r * 0.1, cy + r * 0.35);
        pb.line_to(cx + r * 0.5, cy - r * 0.35);
        ctx.stroke(&pb.finish().unwrap(), PAPER, 1.0, r * 0.22);
    } else {
        ctx.stroke(&line(cx - r * 0.4, cy - r * 0.4, cx + r * 0.4, cy + r * 0.4), PAPER, 1.0, r * 0.22);
        ctx.stroke(&line(cx + r * 0.4, cy - r * 0.4, cx - r * 0.4, cy + r * 0.4), PAPER, 1.0, r * 0.22);
    }
}

/// The character of the scenes without an illustration. Its kind, colours and accessory come from
/// the look of the episode. `talk` opens the mouth, `blink` closes the eyes.
#[allow(clippy::too_many_arguments)]
fn presenter(ctx: &mut Ctx, cx: f32, cy: f32, s: f32, mood: &str, talk: bool, blink: bool, point: bool, t: f32) {
    let spec = theme().presenter;
    let rg = |c: [u8; 3]| Rgb(c[0], c[1], c[2]);
    let (body, skin) = (rg(spec.body), rg(spec.skin));
    let dark = rg(mix(spec.body, [0, 0, 0], 0.35));
    let line_c = Rgb(30, 27, 60);
    let kind = spec.kind.as_str();
    let limb = |ctx: &mut Ctx, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb| ctx.stroke(&line(cx + x0 * s, cy + y0 * s, cx + x1 * s, cy + y1 * s), c, 1.0, w * s);
    // body
    match kind {
        "octopus" => {
            for i in 0..6 {
                let x = -100.0 + i as f32 * 40.0;
                let sway = (t * 2.2 + i as f32).sin() * 26.0;
                let mut pb = PathBuilder::new();
                pb.move_to(cx + x * 0.7 * s, cy + 60.0 * s);
                pb.quad_to(cx + (x + sway) * s, cy + 170.0 * s, cx + (x * 1.5 + sway) * s, cy + 270.0 * s);
                ctx.stroke(&pb.finish().unwrap(), if i % 2 == 0 { body } else { dark }, 1.0, 34.0 * s);
            }
        }
        "robot" => {
            ctx.fill(&rrect(cx - 105.0 * s, cy + 110.0 * s, 210.0 * s, 170.0 * s, 26.0 * s), paint_solid(body, 1.0));
            ctx.fill(&rrect(cx - 60.0 * s, cy + 150.0 * s, 120.0 * s, 60.0 * s, 12.0 * s), paint_solid(dark, 1.0));
            for i in 0..3 {
                let on = ((t * 3.0) as i32 + i) % 3 == 0;
                ctx.fill(&circle(cx + (-32.0 + i as f32 * 32.0) * s, cy + 180.0 * s, 9.0 * s), paint_solid(if on { pal().amber } else { PAPER }, if on { 1.0 } else { 0.4 }));
            }
            limb(ctx, 0.0, 80.0, 0.0, 115.0, 30.0, dark);
        }
        "blob" => ctx.fill(&oval(cx, cy + 90.0 * s, 190.0 * s, 200.0 * s), paint_solid(body, 1.0)),
        _ => {
            ctx.fill(&rrect(cx - 120.0 * s, cy + 70.0 * s, 240.0 * s, 220.0 * s, 90.0 * s), gradient_paint((cx, cy + 60.0 * s), (cx, cy + 290.0 * s), body, dark, 1.0));
        }
    }
    // arms: one gestures, the other thinks or rests
    if kind != "octopus" {
        let hand = if kind == "robot" { dark } else { skin };
        let wave = (t * 3.0).sin() * 14.0;
        if point {
            limb(ctx, 100.0, 130.0, 205.0, 50.0 + wave, 34.0, body);
            ctx.fill(&circle(cx + 214.0 * s, cy + (42.0 + wave) * s, 25.0 * s), paint_solid(hand, 1.0));
        } else {
            limb(ctx, 100.0, 130.0, 132.0, 235.0, 34.0, body);
        }
        if mood == "thinking" {
            limb(ctx, -100.0, 130.0, -44.0, 76.0, 34.0, dark);
            ctx.fill(&circle(cx - 38.0 * s, cy + 70.0 * s, 25.0 * s), paint_solid(hand, 1.0));
        } else {
            limb(ctx, -100.0, 130.0, -132.0, 235.0, 34.0, dark);
        }
    }
    // head
    let head = match kind {
        "octopus" | "blob" => body,
        _ => skin,
    };
    match kind {
        "robot" => {
            ctx.fill(&rrect(cx - 130.0 * s, cy - 115.0 * s, 260.0 * s, 200.0 * s, 44.0 * s), paint_solid(body, 1.0));
            ctx.fill(&rrect(cx - 104.0 * s, cy - 88.0 * s, 208.0 * s, 146.0 * s, 30.0 * s), paint_solid(skin, 1.0));
            limb(ctx, 0.0, -115.0, 0.0, -165.0, 8.0, dark);
            ctx.fill(&circle(cx, cy - 172.0 * s, 16.0 * s), paint_solid(pal().amber, 1.0));
        }
        "octopus" => ctx.fill(&oval(cx, cy - 20.0 * s, 150.0 * s, 140.0 * s), paint_solid(head, 1.0)),
        "blob" => {}
        _ => {
            if kind == "cat" {
                for d in [-1.0, 1.0] {
                    let mut pb = PathBuilder::new();
                    pb.move_to(cx + d * 108.0 * s, cy - 50.0 * s);
                    pb.line_to(cx + d * 104.0 * s, cy - 168.0 * s);
                    pb.line_to(cx + d * 26.0 * s, cy - 112.0 * s);
                    pb.close();
                    ctx.fill(&pb.finish().unwrap(), paint_solid(head, 1.0));
                }
            }
            ctx.fill(&circle(cx, cy - 10.0 * s, 120.0 * s), paint_solid(head, 1.0));
            if kind == "person" {
                // hair: a cap of the darker body colour
                let mut pb = PathBuilder::new();
                pb.move_to(cx - 122.0 * s, cy - 10.0 * s);
                pb.cubic_to(cx - 140.0 * s, cy - 170.0 * s, cx + 140.0 * s, cy - 170.0 * s, cx + 122.0 * s, cy - 10.0 * s);
                pb.quad_to(cx + 80.0 * s, cy - 90.0 * s, cx - 30.0 * s, cy - 84.0 * s);
                pb.quad_to(cx - 90.0 * s, cy - 80.0 * s, cx - 122.0 * s, cy - 10.0 * s);
                pb.close();
                ctx.fill(&pb.finish().unwrap(), paint_solid(line_c, 1.0));
            }
            if kind == "vorti" {
                let mut pb = PathBuilder::new();
                let (ax, ay) = (cx + 10.0 * s, cy - 150.0 * s);
                pb.move_to(ax, ay + 20.0 * s);
                for i in 0..40 {
                    let k = i as f32 / 39.0 * 4.2;
                    let r = 16.0 * s * (0.22 * k).exp();
                    pb.line_to(ax + r * (k * 1.6).cos(), ay - 18.0 * s + r * (k * 1.6).sin());
                }
                ctx.stroke(&pb.finish().unwrap(), pal().amber, 1.0, 8.0 * s);
            }
        }
    }
    // face
    let ink = if luma([head.0, head.1, head.2]) < 70.0 { PAPER } else { line_c };
    let ey = cy - 30.0 * s + if mood == "thinking" { -10.0 * s } else { 0.0 };
    for d in [-1.0f32, 1.0] {
        let ex = cx + d * 42.0 * s;
        if blink {
            ctx.stroke(&line(ex - 18.0 * s, ey, ex + 18.0 * s, ey), ink, 1.0, 7.0 * s);
            continue;
        }
        if matches!(kind, "octopus" | "blob" | "person") {
            ctx.fill(&oval(ex, ey, 30.0 * s, 36.0 * s), paint_solid(PAPER, 1.0));
        }
        let ry = if mood == "surprised" { 28.0 } else { 23.0 };
        ctx.fill(&oval(ex, ey, 17.0 * s, ry * s), paint_solid(line_c, 1.0));
        ctx.fill(&circle(ex + 6.0 * s, ey - 9.0 * s, 6.0 * s), paint_solid(PAPER, 1.0));
        if mood == "worried" || mood == "surprised" {
            let lift = if mood == "worried" { 12.0 } else { -6.0 };
            ctx.stroke(&line(ex - d * 24.0 * s, ey - (54.0 + lift) * s, ex + d * 22.0 * s, ey - 50.0 * s), ink, 1.0, 7.0 * s);
        }
    }
    if kind == "cat" {
        for d in [-1.0f32, 1.0] {
            for k in [-1.0f32, 0.0, 1.0] {
                ctx.stroke(&line(cx + d * 56.0 * s, cy + (20.0 + k * 8.0) * s, cx + d * 130.0 * s, cy + (14.0 + k * 20.0) * s), ink, 0.6, 4.0 * s);
            }
        }
    }
    let my = cy + 38.0 * s;
    let mut curve = |y0: f32, mid: f32| {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 32.0 * s, my + y0 * s);
        pb.quad_to(cx, my + mid * s, cx + 32.0 * s, my + y0 * s);
        ctx.stroke(&pb.finish().unwrap(), ink, 1.0, 7.0 * s);
    };
    match (mood, talk) {
        ("surprised", _) => ctx.fill(&oval(cx, my, 16.0 * s, 22.0 * s), paint_solid(ink, 1.0)),
        (_, true) => ctx.fill(&oval(cx, my, 27.0 * s, 17.0 * s), paint_solid(ink, 1.0)),
        ("worried", false) => curve(8.0, -14.0),
        ("thinking", false) => curve(0.0, -2.0),
        _ => curve(-6.0, 26.0),
    }
    // accessory
    let acc = pal().amber;
    match spec.accessory.as_str() {
        "glasses" => {
            for d in [-1.0f32, 1.0] {
                ctx.stroke(&circle(cx + d * 44.0 * s, ey, 38.0 * s), ink, 1.0, 7.0 * s);
            }
            ctx.stroke(&line(cx - 8.0 * s, ey, cx + 8.0 * s, ey), ink, 1.0, 7.0 * s);
        }
        "cap" => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 112.0 * s, cy - 78.0 * s);
            pb.cubic_to(cx - 100.0 * s, cy - 180.0 * s, cx + 100.0 * s, cy - 180.0 * s, cx + 112.0 * s, cy - 78.0 * s);
            pb.close();
            ctx.fill(&pb.finish().unwrap(), paint_solid(acc, 1.0));
            ctx.stroke(&line(cx + 40.0 * s, cy - 78.0 * s, cx + 170.0 * s, cy - 72.0 * s), acc, 1.0, 20.0 * s);
        }
        "crown" => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 80.0 * s, cy - 104.0 * s);
            for (x, y) in [(-88.0, -186.0), (-42.0, -146.0), (0.0, -200.0), (42.0, -146.0), (88.0, -186.0), (80.0, -104.0)] {
                pb.line_to(cx + x * s, cy + y * s);
            }
            pb.close();
            ctx.fill(&pb.finish().unwrap(), paint_solid(acc, 1.0));
        }
        "headphones" => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 128.0 * s, cy - 20.0 * s);
            pb.cubic_to(cx - 130.0 * s, cy - 190.0 * s, cx + 130.0 * s, cy - 190.0 * s, cx + 128.0 * s, cy - 20.0 * s);
            ctx.stroke(&pb.finish().unwrap(), dark, 1.0, 18.0 * s);
            for d in [-1.0f32, 1.0] {
                ctx.fill(&rrect(cx + (d * 128.0 - 24.0) * s, cy - 60.0 * s, 48.0 * s, 90.0 * s, 22.0 * s), paint_solid(acc, 1.0));
            }
        }
        "bow" | "tie" => {
            let y = cy + 112.0 * s;
            let pts: &[(f32, f32)] = if spec.accessory == "bow" { &[(0.0, 0.0), (-54.0, -28.0), (-54.0, 28.0), (0.0, 0.0), (54.0, -28.0), (54.0, 28.0)] } else { &[(-16.0, -10.0), (16.0, -10.0), (26.0, 90.0), (0.0, 116.0), (-26.0, 90.0)] };
            let mut pb = PathBuilder::new();
            pb.move_to(cx + pts[0].0 * s, y + pts[0].1 * s);
            for (px, py) in &pts[1..] {
                pb.line_to(cx + px * s, y + py * s);
            }
            pb.close();
            ctx.fill(&pb.finish().unwrap(), paint_solid(acc, 1.0));
        }
        _ => {}
    }
}

fn speech_bubble(ctx: &mut Ctx, f: &FontRef, x: f32, y: f32, w: f32, text: &str, tail_left: bool) -> f32 {
    let size = 46.0;
    let lines = wrap(f, size, text, w - 80.0);
    let h = lines.len() as f32 * size * 1.25 + 60.0;
    ctx.fill(&rrect(x, y, w, h, 40.0), paint_solid(PAPER, 0.97));
    let mut pb = PathBuilder::new();
    let tx = if tail_left { x + 90.0 } else { x + w - 90.0 };
    pb.move_to(tx - 26.0, y + h - 2.0);
    pb.line_to(tx + 26.0, y + h - 2.0);
    pb.line_to(tx + if tail_left { -30.0 } else { 30.0 }, y + h + 50.0);
    pb.close();
    ctx.fill(&pb.finish().unwrap(), paint_solid(PAPER, 0.97));
    for (i, l) in lines.iter().enumerate() {
        let lw = text_width(f, size, l);
        draw_line(ctx, f, size, x + w / 2.0 - lw / 2.0, y + 30.0 + size + i as f32 * size * 1.25, l, Rgb(17, 24, 39));
    }
    h
}

// ------------------------------------------------------------------------------------------------
// Animation
// ------------------------------------------------------------------------------------------------

fn ease_out_back(x: f32) -> f32 {
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)
}

/// (alpha, scale) of an element that appears at `start` seconds.
fn pop(t: f32, start: f32) -> Option<(f32, f32)> {
    if t < start {
        return None;
    }
    let k = ((t - start) / 0.32).clamp(0.0, 1.0);
    Some((k.min(1.0), 0.6 + 0.4 * ease_out_back(k)))
}

fn with_layer(pix: &mut Pixmap, t: f32, start: f32, pivot: (f32, f32), f: impl FnOnce(&mut Ctx)) {
    if let Some((a, s)) = pop(t, start) {
        let fx = FX.with(|c| c.get());
        let mut ctx = Ctx { pix, alpha: a * fx.fade, pivot, scale: s, base_scale: fx.scale, base_dy: fx.dy };
        f(&mut ctx);
    }
}

/// A layer placed in absolute frame coordinates (the presenter): no content transform or fade.
fn with_abs_layer(pix: &mut Pixmap, pivot: (f32, f32), f: impl FnOnce(&mut Ctx)) {
    let mut ctx = Ctx { pix, alpha: 1.0, pivot, scale: 1.0, base_scale: 1.0, base_dy: 0.0 };
    f(&mut ctx);
}

/// Where everything goes in a scene that has an illustration, for each composition.
struct Stage {
    /// picture rectangle (x, y, w, h) and its tilt in degrees
    pic: (f32, f32, f32, f32),
    tilt: f32,
    /// the info widget ends here and may use at most this height
    widget_bottom: f32,
    widget_max_h: f32,
    /// plain headline (no card): top and font size; None = the title goes in a card
    headline: Option<(f32, f32)>,
}

fn stage(comp: &str, surface: &str, seed: u64) -> Stage {
    let (w, h) = (W as f32, H as f32);
    match comp {
        "poster" => Stage { pic: (0.0, 410.0, w, h - 410.0), tilt: 0.0, widget_bottom: 1370.0, widget_max_h: 620.0, headline: Some((170.0, 84.0)) },
        "split" => Stage { pic: (0.0, 0.0, w, 1230.0), tilt: 0.0, widget_bottom: 1680.0, widget_max_h: 410.0, headline: Some((1310.0, 88.0)) },
        "frame" => Stage { pic: (48.0, 400.0, 984.0, 1140.0), tilt: [-1.2, 1.0, -0.8, 1.2][seed as usize % 4], widget_bottom: 1700.0, widget_max_h: 560.0, headline: Some((1585.0, 76.0)) },
        _ => Stage { pic: (0.0, 0.0, w, h), tilt: 0.0, widget_bottom: 1670.0, widget_max_h: 540.0, headline: (surface == "none").then_some((1370.0, 96.0)) },
    }
}

/// Height in logical pixels of the info widget of a scene (before scaling).
/// Height of a headline block inside a card of `max_w`.
fn text_height(font: &FontRef, s: &str, max_w: f32) -> f32 {
    let z = fit(font, 78.0, s, max_w, 3);
    wrap(font, z, s, max_w).len().clamp(1, 3) as f32 * z * 1.25
}

fn stamp_height(f: &FontRef, s: &CardScene) -> f32 {
    150.0 + text_height(f, &s.headline, 780.0) + if s.subtitle.is_empty() { 0.0 } else { 70.0 }
}

fn title_height(f: &FontRef, s: &CardScene) -> f32 {
    if s.badge.is_empty() { 130.0 + text_height(f, &s.headline, 800.0) } else { 220.0 + text_height(f, &s.headline, 800.0) }
}

fn widget_height(f: &FontRef, s: &CardScene) -> f32 {
    match s.layout.as_str() {
        "list" => 140.0 + s.items.len() as f32 * 120.0,
        "compare" => if s.headline.is_empty() { 560.0 } else { 830.0 },
        "counter" | "stat" => if s.headline.is_empty() { 560.0 } else { 790.0 },
        "flow" => 640.0,
        "stamp" => stamp_height(f, s) + 10.0,
        "cta" => 600.0,
        _ => title_height(f, s) + if s.subtitle.is_empty() { 10.0 } else { 120.0 },
    }
}

/// Draws the picture inside its rectangle (cover crop) with its entrance (a 6-frame whip from a
/// side) and, for hand-made styles, the stop-motion jitter. Never a slow zoom.
/// Some styles come with the margin of a printed sheet. When at least three sides show the same
/// plain band, it is cut off (never more than 9 % per side).
fn trim_margin(img: Pixmap) -> Pixmap {
    let full = (img.width(), img.height());
    let img = trim_white_bands(img);
    let (w, h) = (img.width(), img.height());
    if w < full.0 && h < full.1 {
        return img; // the margin is already gone: cutting twice would eat the drawing
    }
    let px = |x: u32, y: u32| img.pixel(x, y).map(|p| [p.red() as i32, p.green() as i32, p.blue() as i32]).unwrap_or([0; 3]);
    let paper = px(2, h / 2);
    let same = |c: [i32; 3]| (0..3).all(|i| (c[i] - paper[i]).abs() < 26);
    let col = |x: u32| (0..h).step_by(6).filter(|y| same(px(x, *y))).count() * 100 >= (h as usize / 6) * 96;
    let row = |y: u32| (0..w).step_by(6).filter(|x| same(px(*x, y))).count() * 100 >= (w as usize / 6) * 96;
    let (mx, my) = (w * 9 / 100, h * 9 / 100);
    let l = (0..mx).take_while(|x| col(*x)).count() as u32;
    let r = (0..mx).take_while(|x| col(w - 1 - x)).count() as u32;
    let t = (0..my).take_while(|y| row(*y)).count() as u32;
    let b = (0..my).take_while(|y| row(h - 1 - y)).count() as u32;
    if [l, r, t, b].iter().filter(|m| **m >= w / 80).count() < 3 {
        return img;
    }
    // a few pixels more: the edge of the print is rough
    let e = w / 100;
    let rect = tiny_skia::IntRect::from_xywh((l + e) as i32, (t + e) as i32, w - l - r - 2 * e, h - t - b - 2 * e);
    rect.and_then(|r| img.clone_rect(r)).unwrap_or(img)
}

/// Draws the picture inside its rectangle (cover crop) at a zoom and opacity. The hand-made styles
/// keep a hint of stop-motion.
fn draw_picture(pix: &mut Pixmap, img: &Pixmap, st: &Stage, t: f32, seed: u64, zoom: f32, alpha: f32) {
    if alpha <= 0.004 {
        return;
    }
    let th = theme();
    let (x, y, w, h) = st.pic;
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let boil = th.motion == "boil";
    let step = (t * 5.0) as u64;
    let j = |n: u64| if boil { ((step * 7919 + n * 104_729 + seed) % 1000) as f32 / 500.0 - 1.0 } else { 0.0 };
    let framed = th.composition == "frame";
    let cover = (w / iw).max(h / ih) * if boil { 1.012 } else { 1.0 } * zoom.max(1.0);
    let quality = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    // a cropped picture keeps the upper part, where the subject is
    let (tx, ty) = ((w - iw * cover) / 2.0 + j(1) * 1.2, (h - ih * cover) * 0.38 + j(2) * 1.2);
    let Some(mut sub) = Pixmap::new(w as u32, h as u32) else { return };
    sub.draw_pixmap(0, 0, img.as_ref(), &quality, Transform::from_row(cover, 0.0, 0.0, cover, tx, ty), None);
    let rot = Transform::from_rotate_at(st.tilt, x + w / 2.0, y + h / 2.0);
    if framed {
        let comic = th.surface == "comic";
        let b = if comic { 12.0 } else { 26.0 };
        pix.fill_path(&rrect(x - b + 16.0, y - b + 22.0, w + 2.0 * b, h + 2.0 * b, 8.0), &paint_solid(Rgb(0, 0, 0), 0.30 * alpha), FillRule::Winding, rot, None);
        pix.fill_path(&rrect(x - b, y - b, w + 2.0 * b, h + 2.0 * b, 8.0), &paint_solid(if comic { Rgb(16, 16, 16) } else { PAPER }, alpha), FillRule::Winding, rot, None);
    }
    let paint = tiny_skia::PixmapPaint { opacity: alpha.min(1.0), ..quality };
    pix.draw_pixmap(0, 0, sub.as_ref(), &paint, rot.pre_translate(x, y), None);
}

/// Behind a framed picture, the same picture large, soft and darker: no half screen left in black.
/// Shrinking it to a handful of pixels and stretching them back is a blur that costs nothing.
fn backdrop(pix: &mut Pixmap, img: &Pixmap, alpha: f32) {
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let (sw, sh) = (18u32, 32u32);
    let Some(mut tiny) = Pixmap::new(sw, sh) else { return };
    let (iw, ih) = (img.width(), img.height());
    if iw < sw || ih < sh || alpha <= 0.004 {
        return;
    }
    let src = img.pixels();
    for y in 0..sh {
        for x in 0..sw {
            let (x0, y0, bw, bh) = (x * iw / sw, y * ih / sh, (iw / sw).max(1), (ih / sh).max(1));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for yy in (y0..(y0 + bh).min(ih)).step_by(5) {
                for xx in (x0..(x0 + bw).min(iw)).step_by(5) {
                    let p = src[(yy * iw + xx) as usize];
                    r += p.red() as u32;
                    g += p.green() as u32;
                    b += p.blue() as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            // 45 % darker, so captions and frame stand out
            let d = |v: u32| (v / n * 55 / 100) as u8;
            if let Some(c) = tiny_skia::PremultipliedColorU8::from_rgba(d(r), d(g), d(b), 255) {
                tiny.pixels_mut()[(y * sw + x) as usize] = c;
            }
        }
    }
    let k = (w / (sw as f32 - 2.0)).max(h / (sh as f32 - 2.0));
    let paint = tiny_skia::PixmapPaint { opacity: alpha.min(1.0), quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    pix.draw_pixmap(0, 0, tiny.as_ref(), &paint, Transform::from_row(k, 0.0, 0.0, k, (w - sw as f32 * k) / 2.0, (h - sh as f32 * k) / 2.0), None);
}

/// 0 → 1 with a soft start and end.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Zoom of the shot `n` of a scene after `t` seconds of its `each`: a slow push in on one shot and
/// out on the next, never a jump.
fn shot_zoom(n: usize, t: f32, each: f32, motion: f32) -> f32 {
    let k = smooth((t / each.max(0.5)).clamp(0.0, 1.0));
    let far = 1.0 + 0.16 * motion;
    if n % 2 == 0 { 1.0 + (far - 1.0) * k } else { far - (far - 1.0) * k }
}

/// The picture a scene starts from: the last one of the scene before, as it was left on screen.
pub struct Before<'a> {
    pub img: &'a Pixmap,
    pub zoom: f32,
}

/// Vertical shade in the background colour, so captions and headlines stay readable on the picture.
fn shade(pix: &mut Pixmap, y0: f32, y1: f32, a0: f32, a1: f32) {
    let b = theme().bg[0];
    let c = |a: f32| Color::from_rgba8(b[0], b[1], b[2], (a * 255.0) as u8);
    let mut p = Paint::default();
    p.shader = LinearGradient::new(Point::from_xy(0.0, y0), Point::from_xy(0.0, y1), vec![GradientStop::new(0.0, c(a0)), GradientStop::new(1.0, c(a1))], SpreadMode::Pad, Transform::identity())
        .expect("shade");
    pix.fill_rect(Rect::from_xywh(0.0, y0, W as f32, y1 - y0).unwrap(), &p, Transform::identity(), None);
}

/// Biggest size (up to `size`) at which the text fits in `max_lines` lines of `max_w`.
fn fit(font: &FontRef, size: f32, s: &str, max_w: f32, max_lines: usize) -> f32 {
    let mut z = size;
    while z > size * 0.45 {
        let l = wrap(font, z, s, max_w);
        if l.len() <= max_lines && l.iter().all(|x| text_width(font, z, x) <= max_w) {
            break;
        }
        z -= 2.0;
    }
    z
}

/// Headline without a card: heavy type with an outline that reads on any picture.
#[allow(clippy::too_many_arguments)]
fn poster_text(ctx: &mut Ctx, font: &FontRef, size: f32, cx: f32, top: f32, max_w: f32, s: &str, highlight: &str, outline: bool) {
    let z = fit(font, size, s, max_w, 2);
    if outline {
        // always the opposite of the letters, whatever the palette
        let t = pal().white;
        let o = if luma([t.0, t.1, t.2]) > 140.0 { [0x12, 0x12, 0x16] } else { [0xFF, 0xFF, 0xFF] };
        let d = z * 0.055;
        for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (-d, -d), (d, d), (-d, d), (d, -d), (0.0, d * 2.0)] {
            draw_text_block(ctx, font, z, cx + dx, top + dy, max_w, s, Rgb(o[0], o[1], o[2]), "");
        }
    }
    draw_text_block(ctx, font, z, cx, top, max_w, s, pal().white, highlight);
}

fn format_number(n: f64) -> String {
    if n.fract().abs() > 0.001 && n.abs() < 100.0 {
        return format!("{n:.1}");
    }
    let s = format!("{}", n.round() as i64);
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 && ch != '-' {
            out.push('.');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Renders one frame of a scene at time `t` (seconds) of a scene lasting `dur`.
pub fn render_frame(scene: &CardScene, t: f32, dur: f32, seed: u64) -> Result<Pixmap> {
    render_frame_with(scene, t, dur, seed, &[])
}

/// Shots of a scene and seconds of each one: one picture is one long shot; two dissolve into each other.
fn shot_plan(dur: f32, pictures: usize) -> (usize, f32) {
    let want = (dur / crate::tuning::current().shot_seconds as f32).round().max(1.0) as usize;
    let n = want.clamp(1, pictures.max(1));
    (n, dur / n as f32)
}

/// How the last picture of a scene is left, so the next scene can start from it.
pub fn last_zoom(dur: f32, pictures: usize) -> f32 {
    let (n, each) = shot_plan(dur, pictures);
    shot_zoom(n - 1, each, each, crate::tuning::current().motion as f32)
}

/// Same as 'render_frame' over illustrations: two pictures split the scene in two shots.
pub fn render_frame_with(scene: &CardScene, t: f32, dur: f32, seed: u64, shots: &[Pixmap]) -> Result<Pixmap> {
    render_frame_after(scene, t, dur, seed, shots, None)
}

/// Same, dissolving from the picture the scene before left on screen.
pub fn render_frame_after(scene: &CardScene, t: f32, dur: f32, seed: u64, shots: &[Pixmap], before: Option<&Before>) -> Result<Pixmap> {
    let fonts = fonts()?;
    let th = theme();
    let mut pix = Pixmap::new(W, H).context("pixmap")?;
    // the wide video asks for the card alone, on nothing
    let card_only = CARD_ONLY.with(|c| c.get());
    // one background per episode (same pattern in every scene), so scenes feel like one place
    if !card_only {
        background(&mut pix, t, 7);
    }
    // the panel keeps its place and tilt during the whole episode
    let st = stage(&th.composition, &th.surface, th.bg[0][0] as u64 + th.card[1] as u64);
    let has_pic = card_only || !shots.is_empty();
    // the poster composition writes the headline in its own band on top: the card must not repeat it
    let mut poster_scene = scene.clone();
    let banner = has_pic && th.composition == "poster" && !scene.headline.is_empty();
    let is_title = scene.layout == "title" || (scene.layout == "character" && has_pic) || (banner && scene.layout == "stamp");
    let full_scene = scene;
    let scene = if banner && !is_title && scene.layout != "flow" {
        poster_scene.headline.clear();
        &poster_scene
    } else {
        full_scene
    };
    if has_pic && !card_only {
        let tune = crate::tuning::current();
        let (motion, soft) = (tune.motion as f32, tune.transition as f32);
        let (cuts, each) = shot_plan(dur, shots.len());
        let n = ((t / each) as usize).min(cuts - 1);
        let inside = t - n as f32 * each;
        // the punchline pushes in a little more, in a quarter of a second and without a jolt
        let punch = if scene.crash_zoom { 1.0 + 0.07 * smooth(t / 0.28) } else { 1.0 };
        let k = if soft > 0.02 { smooth(inside / soft.min(each * 0.6)) } else { 1.0 };
        if th.composition == "frame" {
            let old = if k >= 1.0 { None } else if n > 0 { Some(&shots[n - 1]) } else { before.map(|b| b.img) };
            if let Some(o) = old {
                backdrop(&mut pix, o, 1.0);
            }
            backdrop(&mut pix, &shots[n], if old.is_some() { k } else { 1.0 });
        }
        if k < 1.0 {
            if n > 0 {
                draw_picture(&mut pix, &shots[n - 1], &st, t, seed, shot_zoom(n - 1, each, each, motion) * punch, 1.0);
            } else if let Some(b) = before {
                draw_picture(&mut pix, b.img, &st, t, seed, b.zoom, 1.0);
            }
        }
        let first = n == 0 && before.is_none();
        draw_picture(&mut pix, &shots[n], &st, t, seed, shot_zoom(n, inside, each, motion) * punch, if first { 1.0 } else { k });
        if th.composition == "full" {
            shade(&mut pix, 0.0, 500.0, 0.62, 0.0);
            shade(&mut pix, 1180.0, H as f32, 0.0, 0.72);
        } else if th.composition == "poster" {
            shade(&mut pix, 1330.0, H as f32, 0.0, 0.80);
        } else if th.composition == "split" {
            shade(&mut pix, 980.0, 1230.0, 0.0, 0.55);
        }
        if matches!(scene.layout.as_str(), "list" | "compare" | "counter" | "stat" | "flow") && th.composition != "split" {
            shade(&mut pix, 700.0, H as f32, 0.0, 0.34);
        }
    }
    // Scene exit: content eases out in the last 0.25 s.
    let fade = ((dur - t) / 0.18).clamp(0.0, 1.0);
    let mut drift = if th.slow_zoom { 1.0 + 0.025 * (t / dur.max(0.1)).clamp(0.0, 1.0) } else { 1.0 };
    // crash zoom: punch in over 6 frames (0.2 s) and hold — never a slow zoom
    if scene.crash_zoom {
        let k = (t / 0.2).clamp(0.0, 1.0);
        drift *= 1.0 + 0.12 * (1.0 - (1.0 - k).powi(3));
    }
    let (scale, mut dy) = if has_pic {
        let h = widget_height(&fonts.xb, scene);
        let k = (st.widget_max_h / h).min(0.96);
        (k * drift, st.widget_bottom - h * k * drift - BASE_PIVOT.1)
    } else {
        (drift, 0.0)
    };
    if scene.shake && t < 1.0 {
        dy += (t * 55.0).sin() * 2.2;
    }
    FX.with(|c| c.set(FrameFx { fade: fade.powf(0.7), scale, dy }));
    let cx = W as f32 / 2.0;
    // the top ~450 px are reserved for the burned-in captions
    let top = 520.0;
    let content_w = 900.0;
    let steps = match scene.layout.as_str() {
        "list" => scene.items.len() as f32 + 1.0,
        "compare" => 3.0,
        "flow" => 3.0,
        _ => 2.0,
    };
    let step = (dur * 0.6 / steps).clamp(0.3, 1.2);
    let talk = ((t * 7.0) as i32) % 2 == 0;
    let blink = (t % 3.1) > 2.95;
    let mood = if scene.mood.is_empty() { "happy" } else { scene.mood.as_str() };

    // only the picture, the subtitles and, for a verdict or a numbered item, its badge
    if has_pic && !scene.has_text() && !banner {
        FX.with(|c| c.set(FrameFx { fade: fade.powf(0.7), scale: 1.0, dy: 0.0 }));
        let (bx, by) = (st.pic.0 + 150.0, st.pic.1.max(300.0) + 170.0);
        if scene.layout == "stamp" {
            with_layer(&mut pix, t, (dur * 0.35).min(1.0), (bx, by), |c| {
                c.fill(&circle(bx, by + 8.0, 104.0), paint_solid(Rgb(0, 0, 0), 0.25));
                check_mark(c, bx, by, 96.0, scene.verdict == "good");
            });
        } else if !scene.badge.is_empty() {
            with_layer(&mut pix, t, 0.15, (bx, by), |c| {
                c.fill(&circle(bx, by, 96.0), paint_solid(PAPER, 1.0));
                badge_circle(c, &fonts.xb, bx, by, 84.0, &scene.badge);
            });
        }
        progress_chip(&mut pix, &fonts, scene);
        FX.with(|c| c.set(FrameFx { fade: 1.0, scale: 1.0, dy: 0.0 }));
        return Ok(pix);
    }

    // plain headline of the composition (its own zone of the frame, no card)
    let plain_title = is_title && has_pic && st.headline.is_some();
    if let (true, Some((y, size))) = (has_pic && (is_title || th.composition == "poster"), st.headline) {
        let text = if scene.layout == "character" && !scene.say.is_empty() { &scene.say } else { &full_scene.headline };
        let own_band = matches!(th.composition.as_str(), "poster" | "split" | "frame");
        // split: the lower band belongs to the headline, so it fills it instead of leaving it empty
        let (y, size) = if th.composition == "split" {
            let z = fit(&fonts.xb, 132.0, text, 960.0, 2);
            let lines = wrap(&fonts.xb, z, text, 960.0).len().clamp(1, 2) as f32;
            (1250.0 + ((400.0 - lines * z * 1.2) / 2.0).max(10.0), z)
        } else {
            (y, size)
        };
        FX.with(|c| c.set(FrameFx { fade: fade.powf(0.7), scale: 1.0, dy: 0.0 }));
        with_layer(&mut pix, t, 0.0, (cx, y + size), |c| poster_text(c, &fonts.xb, size, cx, y, 960.0, text, &scene.highlight, !own_band));
        if scene.layout == "stamp" {
            // on the left: the 2/4 chip lives on the right
            let (bx, by) = (170.0, st.pic.1.max(300.0) + 170.0);
            with_layer(&mut pix, t, step, (bx, by), |c| {
                c.fill(&circle(bx, by + 8.0, 112.0), paint_solid(Rgb(0, 0, 0), 0.25));
                check_mark(c, bx, by, 104.0, scene.verdict == "good");
            });
        }
        if !scene.badge.is_empty() && is_title {
            let (bx, by) = (st.pic.0 + 130.0, if th.composition == "full" { 590.0 } else { st.pic.1.max(140.0) + 120.0 });
            with_layer(&mut pix, t, 0.12, (bx, by), |c| {
                c.fill(&circle(bx, by, 86.0), paint_solid(PAPER, 1.0));
                badge_circle(c, &fonts.xb, bx, by, 74.0, &scene.badge);
            });
        }
        FX.with(|c| c.set(FrameFx { fade: fade.powf(0.7), scale, dy }));
    }

    match if plain_title { "none" } else { scene.layout.as_str() } {
        "none" => {}
        "list" => {
            let n = scene.items.len();
            let ch = 140.0 + n as f32 * 120.0;
            with_layer(&mut pix, t, 0.0, (cx, top + 60.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, ch, pal().amber);
                if scene.headline.is_empty() {
                    // no title of its own: how far the list has got
                    let full = content_w - 240.0;
                    let done = ((t / step).floor() / n.max(1) as f32).clamp(0.06, 1.0);
                    c.fill(&rrect(cx - content_w / 2.0 + 50.0, top + 50.0, full, 28.0, 14.0), paint_solid(pal().row, 1.0));
                    c.fill(&rrect(cx - content_w / 2.0 + 50.0, top + 50.0, full * done, 28.0, 14.0), paint_solid(pal().amber, 1.0));
                } else {
                    let z = fit(&fonts.xb, 58.0, &scene.headline, content_w - 240.0, 1);
                    draw_line(c, &fonts.xb, z, cx - content_w / 2.0 + 50.0, top + 86.0, &scene.headline, pal().ink);
                }
                chip(c, &fonts.b, cx + content_w / 2.0 - 90.0, top + 66.0, &format!("{}/{}", ((t / step).floor() as usize).clamp(1, n), n), pal().amber, pal().amber, contrast(pal().amber), 32.0);
            });
            for (i, it) in scene.items.iter().enumerate() {
                let y = top + 130.0 + i as f32 * 120.0;
                with_layer(&mut pix, t, step * (i as f32 + 1.0), (cx, y + 50.0), |c| {
                    c.fill(&rrect(cx - content_w / 2.0 + 30.0, y, content_w - 60.0, 100.0, 26.0), paint_solid(pal().row, 1.0));
                    badge_circle(c, &fonts.b, cx - content_w / 2.0 + 90.0, y + 50.0, 32.0, &(i + 1).to_string());
                    draw_line(c, &fonts.b, fit(&fonts.b, 44.0, it, content_w - 290.0, 1), cx - content_w / 2.0 + 150.0, y + 66.0, it, pal().ink);
                    if t > step * (i as f32 + 1.0) + 0.35 {
                        check_mark(c, cx + content_w / 2.0 - 80.0, y + 50.0, 26.0, true);
                    }
                });
            }
        }
        "compare" => {
            let rows = [(&scene.left, RED, false), (&scene.right, GREEN, true)];
            for (i, (label, col, good)) in rows.iter().enumerate() {
                let y = top + 40.0 + i as f32 * 300.0;
                with_layer(&mut pix, t, step * i as f32, (cx, y + 110.0), |c| {
                    card(c, cx - content_w / 2.0, y, content_w, 220.0, *col);
                    c.fill(&circle(cx - content_w / 2.0 + 90.0, y + 110.0, 34.0), paint_solid(*col, 1.0));
                    let z = fit(&fonts.b, 78.0, label, content_w - 260.0, 2);
                    let lines = wrap(&fonts.b, z, label, content_w - 260.0);
                    for (k, l) in lines.iter().take(2).enumerate() {
                        draw_line(c, &fonts.b, z, cx - content_w / 2.0 + 160.0, y + 110.0 + z * 0.36 + k as f32 * z * 1.18 - (lines.len().min(2) as f32 - 1.0) * z * 0.59, l, pal().ink);
                    }
                    let _ = good;
                });
            }
            with_layer(&mut pix, t, step * 2.0, (cx + content_w / 2.0 - 70.0, top + 450.0), |c| {
                check_mark(c, cx + content_w / 2.0 - 70.0, top + 450.0, 56.0, true);
            });
            if !scene.headline.is_empty() {
                with_layer(&mut pix, t, step * 2.0, (cx, top + 700.0), |c| {
                    poster_text(c, &fonts.xb, 70.0, cx, top + 660.0, content_w, &scene.headline, &scene.highlight, has_pic);
                });
            }
        }
        "counter" | "stat" => {
            let target = scene.number;
            let k = ((t - 0.2) / (dur * 0.6).max(0.6)).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - k).powi(3);
            let shown = if scene.layout == "stat" { target } else { target * eased as f64 };
            with_layer(&mut pix, t, 0.0, (cx, top + 260.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, 560.0, pal().cyan);
                let num = format_number(if target.fract().abs() < 0.001 { shown.round() } else { shown });
                let size = if num.chars().count() > 7 { 150.0 } else { 200.0 };
                let tw = text_width(&fonts.xb, size, &num);
                draw_line(c, &fonts.xb, size, cx - tw / 2.0, top + 300.0, &num, if luma(theme().card) > 140.0 { pal().magenta } else { pal().amber });
                if !scene.unit.is_empty() {
                    let uw = text_width(&fonts.b, 56.0, &scene.unit);
                    draw_line(c, &fonts.b, 56.0, cx - uw / 2.0, top + 390.0, &short_chars(&scene.unit, 26), pal().ink);
                }
                // progress bar
                c.fill(&rrect(cx - 360.0, top + 450.0, 720.0, 34.0, 17.0), paint_solid(pal().row, 1.0));
                c.fill(&rrect(cx - 360.0, top + 450.0, (720.0 * eased).max(34.0), 34.0, 17.0), gradient_paint((cx - 360.0, 0.0), (cx + 360.0, 0.0), pal().cyan, pal().violet, 1.0));
            });
            if !scene.headline.is_empty() {
                with_layer(&mut pix, t, step, (cx, top + 700.0), |c| {
                    poster_text(c, &fonts.xb, 70.0, cx, top + 610.0, content_w, &scene.headline, &scene.highlight, has_pic);
                });
            }
        }
        "flow" => {
            let a = if scene.left.is_empty() { scene.headline.clone() } else { scene.left.clone() };
            let b = if scene.right.is_empty() { scene.subtitle.clone() } else { scene.right.clone() };
            with_layer(&mut pix, t, 0.0, (cx, top + 100.0), |c| {
                card(c, cx - 360.0, top, 720.0, 200.0, pal().violet);
                if !scene.badge.is_empty() {
                    badge_circle(c, &fonts.b, cx - 360.0 + 90.0, top + 100.0, 50.0, &scene.badge);
                }
                let tx = if scene.badge.is_empty() { cx - 300.0 } else { cx - 210.0 };
                let z = fit(&fonts.b, 70.0, &a, 560.0, 2);
                let lines = wrap(&fonts.b, z, &a, 560.0);
                for (k, l) in lines.iter().take(2).enumerate() {
                    draw_line(c, &fonts.b, z, tx, top + 100.0 + z * 0.36 + k as f32 * z * 1.18 - (lines.len().min(2) as f32 - 1.0) * z * 0.59, l, pal().ink);
                }
            });
            with_layer(&mut pix, t, step, (cx, top + 290.0), |c| {
                c.stroke(&line(cx, top + 220.0, cx, top + 340.0), pal().cyan, 1.0, 10.0);
                let mut pb = PathBuilder::new();
                pb.move_to(cx - 30.0, top + 330.0);
                pb.line_to(cx + 30.0, top + 330.0);
                pb.line_to(cx, top + 372.0);
                pb.close();
                c.fill(&pb.finish().unwrap(), paint_solid(pal().cyan, 1.0));
            });
            with_layer(&mut pix, t, step * 2.0, (cx, top + 500.0), |c| {
                card(c, cx - content_w / 2.0, top + 390.0, content_w, 240.0, pal().cyan);
                {
                    let z = fit(&fonts.xb, 76.0, &b, content_w - 100.0, 2);
                    let n = wrap(&fonts.xb, z, &b, content_w - 100.0).len().clamp(1, 2) as f32;
                    draw_text_block(c, &fonts.xb, z, cx, top + 510.0 - n * z * 0.61, content_w - 100.0, &b, pal().ink, &scene.highlight);
                }
            });
        }
        "stamp" => {
            let good = scene.verdict == "good";
            with_layer(&mut pix, t, 0.0, (cx, top + 220.0), |c| {
                let ch = stamp_height(&fonts.xb, scene);
                card(c, cx - content_w / 2.0, top, content_w, ch, if good { GREEN } else { RED });
                draw_text_block(c, &fonts.xb, fit(&fonts.xb, 78.0, &scene.headline, content_w - 120.0, 3), cx, top + 80.0, content_w - 120.0, &scene.headline, pal().ink, &scene.highlight);
                if !scene.subtitle.is_empty() {
                    let sub = short_chars(&scene.subtitle, 40);
                    let sw = text_width(&fonts.m, 40.0, &sub);
                    draw_line(c, &fonts.m, 40.0, cx - sw / 2.0, top + ch - 50.0, &sub, pal().ink);
                }
            });
            // the verdict sits on the top edge of the card, centred: it covers neither the words nor
            // the 2/4 chip of the corner
            let (bx, by) = (cx, top - 34.0);
            with_layer(&mut pix, t, step, (bx, by), |c| {
                c.fill(&circle(bx, by + 8.0, 100.0), paint_solid(Rgb(0, 0, 0), 0.25));
                check_mark(c, bx, by, 92.0, good);
            });
        }
        "cta" => {
            // comment box where the keyword is typed letter by letter, then a heart pops
            if !scene.headline.is_empty() {
                with_layer(&mut pix, t, 0.0, (cx, top + 80.0), |c| {
                    poster_text(c, &fonts.xb, 74.0, cx, top + 20.0, content_w, &scene.headline, &scene.highlight, has_pic);
                });
            }
            let by = top + 260.0;
            with_layer(&mut pix, t, step * 0.5, (cx, by + 90.0), |c| {
                card(c, cx - content_w / 2.0, by, content_w, 200.0, pal().cyan);
                c.fill(&circle(cx - content_w / 2.0 + 80.0, by + 100.0, 42.0), gradient_paint((cx - 480.0, by), (cx - 360.0, by + 200.0), pal().violet, pal().cyan, 1.0));
                c.fill(&rrect(cx - content_w / 2.0 + 150.0, by + 55.0, content_w - 200.0, 90.0, 45.0), paint_solid(pal().row, 1.0));
                let typed_n = (((t - step * 0.5 - 0.3).max(0.0)) * 9.0) as usize;
                let typed: String = scene.keyword.chars().take(typed_n).collect();
                let caret = if (t * 2.5) as i32 % 2 == 0 { "|" } else { "" };
                let shown = if typed.is_empty() { format!("Añade un comentario…{caret}") } else { format!("{typed}{caret}") };
                draw_line(c, if typed.is_empty() { &fonts.m } else { &fonts.xb }, if typed.is_empty() { 46.0 } else { 68.0 }, cx - content_w / 2.0 + 185.0, by + if typed.is_empty() { 116.0 } else { 124.0 }, &shown, pal().ink);
            });
            let done_at = step * 0.5 + 0.3 + scene.keyword.chars().count() as f32 / 9.0 + 0.15;
            with_layer(&mut pix, t, done_at, (cx + content_w / 2.0 - 90.0, by + 300.0), |c| {
                // heart
                let (hx, hy, r) = (cx + content_w / 2.0 - 90.0, by + 300.0, 34.0);
                c.fill(&circle(hx - r * 0.5, hy - r * 0.2, r * 0.62), paint_solid(RED, 1.0));
                c.fill(&circle(hx + r * 0.5, hy - r * 0.2, r * 0.62), paint_solid(RED, 1.0));
                let mut pb = PathBuilder::new();
                pb.move_to(hx - r * 1.08, hy);
                pb.line_to(hx, hy + r * 1.1);
                pb.line_to(hx + r * 1.08, hy);
                pb.close();
                c.fill(&pb.finish().unwrap(), paint_solid(RED, 1.0));
            });
        }
        "character" => {}
        _ => {
            // title
            with_layer(&mut pix, t, 0.0, (cx, top + 200.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, title_height(&fonts.xb, scene), pal().violet);
                if !scene.badge.is_empty() {
                    badge_circle(c, &fonts.b, cx, top + 90.0, 54.0, &scene.badge);
                }
                let ty = if scene.badge.is_empty() { top + 70.0 } else { top + 160.0 };
                draw_text_block(c, &fonts.xb, fit(&fonts.xb, 78.0, &scene.headline, content_w - 100.0, 3), cx, ty, content_w - 100.0, &scene.headline, pal().ink, &scene.highlight);
            });
            if !scene.subtitle.is_empty() {
                let y = top + title_height(&fonts.xb, scene) + 70.0;
                with_layer(&mut pix, t, step, (cx, y), |c| {
                    chip(c, &fonts.b, cx, y, &short_chars(&scene.subtitle, 36), pal().amber, pal().amber, contrast(pal().amber), 40.0);
                });
            }
        }
    }

    // presenter: only when there is no illustration; big in "character" scenes, smaller and on
    // changing sides otherwise
    if !has_pic {
        if scene.layout == "character" {
            let bob = (t * 2.4).sin() * 8.0;
            with_layer(&mut pix, t, 0.0, (cx, 1250.0), |c| presenter(c, cx, 1250.0 + bob, 1.6, mood, !scene.say.is_empty() && talk, blink, false, t));
            if !scene.say.is_empty() {
                with_layer(&mut pix, t, step * 0.7, (cx, 700.0), |c| {
                    speech_bubble(c, &fonts.b, cx - 420.0, 520.0, 840.0, &scene.say, true);
                });
            } else if !scene.headline.is_empty() {
                with_layer(&mut pix, t, step * 0.7, (cx, 700.0), |c| poster_text(c, &fonts.xb, 78.0, cx, 560.0, content_w, &scene.headline, &scene.highlight, false));
            }
        } else {
            let bob = (t * 2.4).sin() * 6.0;
            let (px, size) = [(230.0, 0.8), (540.0, 0.95), (840.0, 0.8)][(seed / 2) as usize % 3];
            with_abs_layer(&mut pix, (px, 1470.0), |c| presenter(c, px, 1470.0 + bob, size, mood, talk, blink, px < 600.0 && (t * 0.8).sin() > -0.3, t));
        }
    }
    progress_chip(&mut pix, &fonts, scene);
    FX.with(|c| c.set(FrameFx { fade: 1.0, scale: 1.0, dy: 0.0 }));
    Ok(pix)
}

/// Big title of an episode with its small line on top, centred at `y` (part of the height).
pub(crate) fn title_text(pix: &mut Pixmap, kicker: &str, title: &str, y: f32, k: f32, novel: bool) -> Result<()> {
    let bytes = typeface(if novel { "alfa" } else { "titan" }).map(|t| t.0).context("letra")?;
    let f = FontRef::try_from_slice(bytes)?;
    let small = fonts()?;
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let max = w * 0.86;
    let base = if w > h { 150.0 } else { 128.0 } * (0.86 + 0.14 * k);
    let size = fit(&f, base, title, max, 3);
    let lines = wrap(&f, size, title, max);
    let top = h * y - lines.len().min(3) as f32 * size * 0.55;
    with_abs_layer(pix, (w / 2.0, h * y), |c| {
        c.alpha = k;
        let d = size * 0.06;
        for (n, l) in lines.iter().take(3).enumerate() {
            let x = w / 2.0 - text_width(&f, size, l) / 2.0;
            let yy = top + (n as f32 + 0.8) * size * 1.08;
            for (dx, dy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (-d, -d), (d, -d), (-d, d), (d, d), (0.0, d * 1.6), (0.0, d * 2.6)] {
                draw_line(c, &f, size, x + dx, yy + dy, l, Rgb(18, 16, 34));
            }
            draw_line(c, &f, size, x, yy, l, if novel { Rgb(255, 226, 150) } else { Rgb(255, 255, 255) });
        }
        if !kicker.is_empty() {
            let z = size.min(110.0) * 0.44;
            let kw = text_width(&small.xb, z, kicker);
            let yy = top - z * 0.75;
            c.fill(&rrect(w / 2.0 - kw / 2.0 - z * 0.7, yy - z * 1.05, kw + z * 1.4, z * 1.55, z * 0.78), paint_solid(if novel { Rgb(170, 32, 66) } else { Rgb(255, 180, 0) }, 1.0));
            draw_line(c, &small.xb, z, w / 2.0 - kw / 2.0, yy, kicker, if novel { Rgb(255, 255, 255) } else { Rgb(23, 26, 61) });
        }
    });
    Ok(())
}

/// Place or moment of a scene, bottom left, for a couple of seconds.
pub(crate) fn corner_text(pix: &mut Pixmap, text: &str, k: f32) -> Result<()> {
    let f = fonts()?;
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let z = 44.0;
    let (x, y) = (w * 0.05, if w > h { h * 0.12 } else { h * 0.22 });
    with_abs_layer(pix, (x, y), |c| {
        c.alpha = k;
        let tw = text_width(&f.xb, z, text);
        c.fill(&rrect(x - 26.0 - (1.0 - k) * 60.0, y - z, tw + 52.0, z * 1.5, 14.0), paint_solid(Rgb(23, 26, 61), 0.86));
        c.fill(&rrect(x - 26.0 - (1.0 - k) * 60.0, y - z, 10.0, z * 1.5, 5.0), paint_solid(Rgb(255, 180, 0), 1.0));
        draw_line(c, &f.xb, z, x - (1.0 - k) * 60.0, y, text, Rgb(255, 255, 255));
    });
    Ok(())
}

/// Thumbnail (1280×720) from a picture of the video: cropped, darkened on the left, huge words.
pub fn picture_thumbnail(img: &Path, words: &str, out: &Path) -> Result<()> {
    let pic = trim_margin(Pixmap::load_png(img)?);
    let mut pix = Pixmap::new(1280, 720).context("pixmap")?;
    let k = (1280.0 / pic.width() as f32).max(720.0 / pic.height() as f32) * 1.06;
    let q = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    pix.draw_pixmap(0, 0, pic.as_ref(), &q, Transform::from_row(k, 0.0, 0.0, k, (1280.0 - pic.width() as f32 * k) * 0.5, (720.0 - pic.height() as f32 * k) * 0.4), None);
    let mut p = Paint::default();
    let c = |a: u8| Color::from_rgba8(12, 12, 34, a);
    if let (Some(g), Some(r)) = (LinearGradient::new(Point::from_xy(0.0, 0.0), Point::from_xy(860.0, 0.0), vec![GradientStop::new(0.0, c(200)), GradientStop::new(1.0, c(0))], SpreadMode::Pad, Transform::identity()), Rect::from_xywh(0.0, 0.0, 1280.0, 720.0)) {
        p.shader = g;
        pix.fill_rect(r, &p, Transform::identity(), None);
    }
    thumb_text(&mut pix, words, "")?;
    pix.save_png(out)?;
    Ok(())
}

/// Text of a thumbnail (1280×720): huge words on the left, chapter tag on top.
pub(crate) fn thumb_text(pix: &mut Pixmap, words: &str, tag: &str) -> Result<()> {
    let f = FontRef::try_from_slice(typeface("titan").context("letra")?.0)?;
    let small = fonts()?;
    let text = words.to_uppercase();
    let size = fit(&f, 176.0, &text, 640.0, 3);
    let lines = wrap(&f, size, &text, 640.0);
    let n = lines.len().min(3) as f32;
    let top = 380.0 - n * size * 0.52;
    with_abs_layer(pix, (360.0, 360.0), |c| {
        let d = size * 0.075;
        for (i, l) in lines.iter().take(3).enumerate() {
            let y = top + (i as f32 + 0.82) * size * 1.02;
            for a in 0..12 {
                let r = a as f32 * std::f32::consts::TAU / 12.0;
                draw_line(c, &f, size, 44.0 + d * r.cos(), y + d * r.sin(), l, Rgb(18, 16, 34));
            }
            draw_line(c, &f, size, 44.0, y + d * 1.5, l, Rgb(18, 16, 34));
            draw_line(c, &f, size, 44.0, y, l, if i % 2 == 0 { Rgb(255, 255, 255) } else { Rgb(255, 206, 40) });
        }
        if !tag.is_empty() {
            let tw = text_width(&small.xb, 46.0, tag);
            c.fill(&rrect(40.0, 34.0, tw + 48.0, 72.0, 18.0), paint_solid(Rgb(255, 90, 95), 1.0));
            draw_line(c, &small.xb, 46.0, 64.0, 86.0, tag, Rgb(255, 255, 255));
        }
    });
    Ok(())
}

thread_local! {
    static CARD_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One frame of a wide (1920×1080) scene: the picture fills the screen and the card, when it says
/// something, stands on the right. The "chapter" layout is a title over the picture.
pub fn render_wide(scene: &CardScene, t: f32, dur: f32, seed: u64, shots: &[Pixmap], before: Option<&Before>) -> Result<Pixmap> {
    let (w, h) = (1920u32, 1080u32);
    let mut pix = Pixmap::new(w, h).context("pixmap")?;
    let ink = theme().bg[0];
    pix.fill(Color::from_rgba8(ink[0], ink[1], ink[2], 255));
    let st = Stage { pic: (0.0, 0.0, w as f32, h as f32), tilt: 0.0, widget_bottom: 0.0, widget_max_h: 0.0, headline: None };
    if !shots.is_empty() {
        let tune = crate::tuning::current();
        let (motion, soft) = ((tune.motion as f32).max(0.35), tune.transition as f32);
        let (cuts, each) = shot_plan(dur, shots.len());
        let n = ((t / each) as usize).min(cuts - 1);
        let inside = t - n as f32 * each;
        let k = if soft > 0.02 { smooth(inside / soft.min(each * 0.6)) } else { 1.0 };
        if k < 1.0 {
            if n > 0 {
                draw_picture(&mut pix, &shots[n - 1], &st, t, seed, shot_zoom(n - 1, each, each, motion), 1.0);
            } else if let Some(b) = before {
                draw_picture(&mut pix, b.img, &st, t, seed, b.zoom, 1.0);
            }
        }
        let first = n == 0 && before.is_none();
        draw_picture(&mut pix, &shots[n], &st, t, seed, shot_zoom(n, inside, each, motion), if first { 1.0 } else { k });
    }
    let dim = |pix: &mut Pixmap, x: f32, y: f32, ww: f32, hh: f32, a: f32, b: f32, side: bool| {
        let c = |a: f32| Color::from_rgba8(ink[0] / 2, ink[1] / 2, ink[2] / 2, (a.clamp(0.0, 1.0) * 255.0) as u8);
        let end = if side { Point::from_xy(x + ww, y) } else { Point::from_xy(x, y + hh) };
        let mut p = Paint::default();
        if let (Some(g), Some(r)) = (LinearGradient::new(Point::from_xy(x, y), end, vec![GradientStop::new(0.0, c(a)), GradientStop::new(1.0, c(b))], SpreadMode::Pad, Transform::identity()), Rect::from_xywh(x, y, ww, hh)) {
            p.shader = g;
            pix.fill_rect(r, &p, Transform::identity(), None);
        }
    };
    if scene.layout == "chapter" {
        // number and title of a part, over its own picture
        let f = fonts()?;
        let k = smooth(t / 0.35);
        dim(&mut pix, 0.0, 0.0, w as f32, h as f32, 0.62 * k, 0.62 * k, false);
        let size = fit(&f.xb, 118.0, &scene.headline, 1500.0, 2);
        let lines = wrap(&f.xb, size, &scene.headline, 1500.0);
        let top = 540.0 - lines.len().min(2) as f32 * size * 0.6 + if scene.badge.is_empty() { 0.0 } else { 70.0 };
        with_abs_layer(&mut pix, (960.0, 540.0), |c| {
            c.alpha = k;
            if !scene.badge.is_empty() {
                badge_circle(c, &f.xb, 960.0, top - 120.0, 92.0, &scene.badge);
            }
            poster_text(c, &f.xb, size, 960.0, top + (1.0 - k) * 40.0, 1500.0, &scene.headline, &scene.highlight, true);
        });
        return Ok(pix);
    }
    // the subtitles live at the bottom
    dim(&mut pix, 0.0, 780.0, w as f32, 300.0, 0.0, 0.58, false);
    let says = scene.has_text() || (scene.layout == "stamp" && !scene.headline.is_empty());
    if says && scene.layout != "character" {
        let mut card = scene.clone();
        card.progress.clear();
        dim(&mut pix, 1080.0, 0.0, 840.0, h as f32, 0.0, 0.50 * smooth(t / 0.4), true);
        CARD_ONLY.with(|c| c.set(true));
        let layer = render_frame_after(&card, t, dur, seed, &[], None);
        CARD_ONLY.with(|c| c.set(false));
        let z = 0.60f32;
        let q = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
        // the widget of the vertical card ends at y = 1670: here it ends above the subtitles
        pix.draw_pixmap(0, 0, layer?.as_ref(), &q, Transform::from_row(z, 0.0, 0.0, z, w as f32 - 1080.0 * z - 40.0, 800.0 - 1670.0 * z), None);
    }
    Ok(pix)
}

/// List progress (1/4…) in the top-right corner, under the captions.
fn progress_chip(pix: &mut Pixmap, fonts: &Fonts, scene: &CardScene) {
    if scene.progress.is_empty() || scene.layout == "list" {
        return;
    }
    with_abs_layer(pix, (W as f32 - 140.0, 470.0), |c| {
        chip(c, &fonts.xb, W as f32 - 140.0, 470.0, &scene.progress, pal().amber, pal().amber, contrast(pal().amber), 50.0);
    });
}

/// Renders a scene as an animated 9:16 MP4 at 30 fps.
pub fn render_scene_clip(ffmpeg: &Path, scene: &CardScene, dur: f32, seed: u64, work_dir: &Path, out: &Path) -> Result<PathBuf> {
    render_scene_clip_with(ffmpeg, scene, dur, seed, work_dir, out, &[])
}

/// Renders a scene clip, optionally over one or two PNG illustrations (shots).
pub fn render_scene_clip_with(ffmpeg: &Path, scene: &CardScene, dur: f32, seed: u64, work_dir: &Path, out: &Path, illustrations: &[PathBuf]) -> Result<PathBuf> {
    render_scene_clip_after(ffmpeg, scene, dur, seed, work_dir, out, illustrations, None)
}

/// Same, dissolving from the last picture of the scene before: (picture, its scene's length, how many pictures it had).
#[allow(clippy::too_many_arguments)]
pub fn render_scene_clip_after(ffmpeg: &Path, scene: &CardScene, dur: f32, seed: u64, _work_dir: &Path, out: &Path, illustrations: &[PathBuf], before: Option<(PathBuf, f32, usize)>) -> Result<PathBuf> {
    let load = |p: &PathBuf| Pixmap::load_png(p).ok().map(trim_margin);
    let shots: Vec<Pixmap> = illustrations.iter().filter_map(load).collect();
    let previous = before.and_then(|(p, d, n)| load(&p).map(|i| (i, last_zoom(d, n))));
    let before = previous.as_ref().map(|(img, zoom)| Before { img, zoom: *zoom });
    if crate::canvas::is_wide() {
        return encode_frames(ffmpeg, dur, out, |t| render_wide(scene, t, dur, seed, &shots, before.as_ref()));
    }
    encode_frames(ffmpeg, dur, out, |t| render_frame_after(scene, t, dur, seed, &shots, before.as_ref()))
}

/// Encodes `dur` seconds of frames drawn by `frame` into an MP4 (straight into FFmpeg, no files).
pub fn encode_frames(ffmpeg: &Path, dur: f32, out: &Path, mut frame: impl FnMut(f32) -> Result<Pixmap>) -> Result<PathBuf> {
    use std::io::Write;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut child = crate::hardware::quiet_cmd(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &{ let (w, h) = crate::canvas::dims(); format!("{w}x{h}") }, "-framerate", &FPS.to_string(), "-i", "-"])
        .args(["-vf", "format=yuv420p", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-movflags", "+faststart"])
        .arg(out)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("FFmpeg")?;
    let mut pipe = child.stdin.take().context("FFmpeg")?;
    let n = (dur.max(0.2) * FPS as f32).round().max(1.0) as u32;
    let mut res = Ok(());
    for i in 0..n {
        if crate::operation::cancel_requested() {
            res = Err(anyhow::anyhow!("Detenido por el dueño"));
            break;
        }
        match frame(i as f32 / FPS as f32) {
            Ok(p) => {
                if let Err(e) = pipe.write_all(p.data()) {
                    res = Err(anyhow::anyhow!("FFmpeg: {e}"));
                    break;
                }
            }
            Err(e) => {
                res = Err(e);
                break;
            }
        }
    }
    drop(pipe);
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    res?;
    anyhow::ensure!(ok && out.exists(), "FFmpeg no pudo codificar la escena animada");
    Ok(out.to_path_buf())
}

/// Heuristic scene when the art director gives nothing usable.
pub fn fallback_scene(narration: &str, index: usize) -> CardScene {
    let digits: String = narration.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Ok(n) = digits.parse::<f64>() {
        if n > 1.0 && digits.len() <= 9 {
            return CardScene { layout: "counter".into(), number: n, headline: short_words(narration, 7), ..Default::default() }.normalized(narration);
        }
    }
    let layout = if narration.trim_end().ends_with('?') { "character" } else if index % 3 == 2 { "stamp" } else { "title" };
    CardScene {
        layout: layout.into(),
        headline: short_words(narration, 7),
        say: if layout == "character" { short_chars(narration, 70) } else { String::new() },
        mood: if layout == "character" { "surprised".into() } else { "happy".into() },
        verdict: "good".into(),
        ..Default::default()
    }
    .normalized(narration)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_renders_a_frame() {
        let scenes = vec![
            CardScene { layout: "title".into(), headline: "La IA que programa sola".into(), highlight: "sola".into(), subtitle: "Nuevo modelo".into(), badge: "IA".into(), ..Default::default() },
            CardScene { layout: "list".into(), headline: "Top 3".into(), items: vec!["Playwright".into(), "Context7".into(), "Supabase".into()], ..Default::default() },
            CardScene { layout: "compare".into(), left: "Modelo actual".into(), right: "Otro modelo".into(), headline: "Cambia de modelo".into(), ..Default::default() },
            CardScene { layout: "counter".into(), number: 1000.0, unit: "líneas de código".into(), headline: "Donde bastaban 100".into(), ..Default::default() },
            CardScene { layout: "flow".into(), left: "Clean Code".into(), right: "ub-mode".into(), badge: "UB".into(), ..Default::default() },
            CardScene { layout: "stamp".into(), headline: "Tirar código a lo loco".into(), verdict: "bad".into(), ..Default::default() },
            CardScene { layout: "character".into(), say: "¿Qué quieres construir?".into(), mood: "surprised".into(), ..Default::default() },
            CardScene { layout: "cta".into(), headline: "Comenta la palabra".into(), keyword: "ATAJOS".into(), progress: "4/4".into(), crash_zoom: true, shake: true, ..Default::default() },
        ];
        for s in scenes {
            let s = s.normalized("x");
            let p = render_frame(&s, 2.0, 4.0, 7).unwrap();
            assert_eq!((p.width(), p.height()), (W, H));
        }
        let t: serde_json::Value = serde_json::from_str(include_str!("../skills/biblia-reels/assets/objetivos.json")).unwrap();
        let th = theme_from_targets(&t, "@vortica").unwrap();
        assert_eq!(th.text, [0xEA, 0xE6, 0xE5]);
        assert_eq!(th.cool, [0x40, 0xB1, 0xD1]);
        assert!(!th.slow_zoom);
    }

    #[test]
    fn normalization_and_fallbacks() {
        let s = CardScene { layout: "weird".into(), ..Default::default() }.normalized("Hola mundo de prueba");
        assert_eq!(s.layout, "title");
        assert_eq!(s.headline, "Hola mundo de prueba");
        let c = fallback_scene("Escribe 1000 líneas de código", 0);
        assert_eq!(c.layout, "counter");
        assert_eq!(fallback_scene("¿Por qué pasa esto?", 0).layout, "character");
        assert_eq!(format_number(1234567.0), "1.234.567");
        let j = serde_json::json!({"layout":"stat","number":"10","unit":"horas","mood":"frustrado"});
        let s: CardScene = serde_json::from_value(j).unwrap();
        let s = s.normalized("x");
        assert_eq!(s.number, 10.0);
        assert_eq!(s.mood, "worried");
        let k: CardScene = serde_json::from_value(serde_json::json!({"layout":"counter","number":"1.000"})).unwrap();
        assert_eq!(k.number, 1000.0);
    }
}

/// The model sometimes leaves a blank white strip on one side of a dark picture. A strip counts only
/// when it ends abruptly: white backgrounds go on into the picture and are left alone.
fn trim_white_bands(img: Pixmap) -> Pixmap {
    let (w, h) = (img.width(), img.height());
    // white or cream paper
    let white = |x: u32, y: u32| {
        img.pixel(x, y).map(|p| { let (a, b, c) = (p.red(), p.green(), p.blue()); a.min(b).min(c) > 205 && a.max(b).max(c) - a.min(b).min(c) < 36 }).unwrap_or(false)
    };
    let col = |x: u32| (0..h).step_by(6).filter(|y| white(x, *y)).count() * 600 / h as usize;
    let row = |y: u32| (0..w).step_by(6).filter(|x| white(*x, y)).count() * 600 / w as usize;
    let band = |len: u32, share: &dyn Fn(u32) -> usize| -> u32 {
        // skips a thin dark line printed before the strip
        let max = len * 16 / 100;
        let Some(start) = (0..len / 50).find(|i| share(*i) >= 60) else { return 0 };
        let end = (start..max).find(|i| share(*i) < 60).unwrap_or(max);
        let thick = end - start >= len / 100;
        let after = (end + len / 100..end + len / 25).map(share).max().unwrap_or(100);
        if thick && end < max && after < 30 { end + len / 150 } else { 0 }
    };
    let l = band(w, &|i| col(i));
    let r = band(w, &|i| col(w - 1 - i));
    let t = band(h, &|i| row(i));
    let b = band(h, &|i| row(h - 1 - i));
    if l + r + t + b == 0 {
        return img;
    }
    tiny_skia::IntRect::from_xywh(l as i32, t as i32, w - l - r, h - t - b).and_then(|r| img.clone_rect(r)).unwrap_or(img)
}

#[cfg(test)]
mod margin_tests {
    use super::*;

    #[test]
    fn printed_margins_are_cut_and_full_pictures_are_not() {
        let mut p = Pixmap::new(768, 1344).unwrap();
        p.fill(Color::from_rgba8(250, 240, 215, 255));
        assert_eq!(trim_margin(p.clone()).width(), 768 - 2 * 69 - 14, "plain sheet: at most 9 % per side");
        // art with a 40 px margin
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(30, 80, 120, 255));
        p.fill_rect(tiny_skia::Rect::from_xywh(40.0, 40.0, 688.0, 1264.0).unwrap(), &paint, Transform::identity(), None);
        let t = trim_margin(p);
        assert!(t.width() <= 688 && t.width() > 660 && t.height() <= 1264, "{}x{}", t.width(), t.height());
        // no margin: untouched
        let mut q = Pixmap::new(768, 1344).unwrap();
        for i in 0..20 {
            paint.set_color(Color::from_rgba8(10 * i as u8, 90, 200 - 9 * i as u8, 255));
            q.fill_rect(tiny_skia::Rect::from_xywh(i as f32 * 39.0, 0.0, 39.0, 1344.0).unwrap(), &paint, Transform::identity(), None);
        }
        assert_eq!(trim_margin(q).width(), 768);
        // a white strip on top of a dark picture goes away; a white background stays
        let mut d = Pixmap::new(768, 1344).unwrap();
        d.fill(Color::from_rgba8(12, 8, 30, 255));
        paint.set_color(Color::WHITE);
        d.fill_rect(tiny_skia::Rect::from_xywh(90.0, 0.0, 600.0, 110.0).unwrap(), &paint, Transform::identity(), None);
        let d = trim_white_bands(d);
        assert!(d.width() == 768 && (1215..=1234).contains(&d.height()), "{}x{}", d.width(), d.height());
        let mut s = Pixmap::new(768, 1344).unwrap();
        s.fill(Color::WHITE);
        paint.set_color(Color::from_rgba8(200, 40, 60, 255));
        s.fill_rect(tiny_skia::Rect::from_xywh(200.0, 500.0, 300.0, 844.0).unwrap(), &paint, Transform::identity(), None);
        assert_eq!(trim_white_bands(s).height(), 1344);
    }

    /// Prints what would be cut from real pictures: ORIVON_TRIM_DIR=<folder with png>.
    #[test]
    fn trim_real_pictures() {
        let Ok(dir) = std::env::var("ORIVON_TRIM_DIR") else { return };
        for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().map(|e| e == "png").unwrap_or(false)) {
            let p = Pixmap::load_png(f.path()).unwrap();
            let (w, h) = (p.width(), p.height());
            let t = trim_margin(p);
            println!("{} {w}x{h} -> {}x{}", f.file_name().to_string_lossy(), t.width(), t.height());
        }
    }
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;

    /// A framed scene over a real drawing: ORIVON_PIC=<png> ORIVON_OUT=<png>.
    #[test]
    #[ignore]
    fn framed_sample() {
        let img = Pixmap::load_png(std::env::var("ORIVON_PIC").unwrap()).unwrap();
        set_theme(Some(Theme { composition: "frame".into(), ..theme() }));
        let sc = CardScene { layout: "stamp".into(), headline: "Cuatro secretos".into(), verdict: "good".into(), ..Default::default() };
        render_frame_with(&sc, 1.5, 4.0, 3, &[img]).unwrap().save_png(std::env::var("ORIVON_OUT").unwrap()).unwrap();
        set_theme(None);
    }

    #[test]
    fn a_framed_picture_leaves_no_black_screen() {
        let mut img = Pixmap::new(360, 640).unwrap();
        img.fill(Color::from_rgba8(220, 180, 90, 255));
        let mut pix = Pixmap::new(W, H).unwrap();
        pix.fill(Color::BLACK);
        backdrop(&mut pix, &img, 1.0);
        for (x, y) in [(2, 2), (W - 3, 3), (W / 2, H - 3), (3, H / 2)] {
            let p = pix.pixel(x, y).unwrap();
            assert!(p.red() > 90 && p.red() < 150 && p.alpha() == 255, "{x},{y}: {p:?}");
        }
    }
}
