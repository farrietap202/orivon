//! "Motion 2D" scene style: the look of short-form explainer reels (dark tech background with
//! bokeh, animated info cards, Top-N lists, comparisons, counters, flows, ✓/✗ stamps and a
//! presenter mascot), rendered locally with tiny-skia — no AI image needed, so it is free, fast
//! and always on-topic. Captions go on top (handled by the ASS captions layer).
//!
//! Each scene is a `CardScene` (written by the art director) rendered to an animated 9:16 clip:
//! elements pop in one after another with an ease-out-back, counters count up, the mascot
//! blinks and talks. Frames are rendered at 15 fps and encoded by FFmpeg.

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

/// Bundled font files (OFL), also used by the burned-in captions.
pub const FONT_FILES: [(&str, &[u8]); 3] = [("Poppins-ExtraBold.ttf", FONT_XB), ("Poppins-Bold.ttf", FONT_B), ("Poppins-Medium.ttf", FONT_M)];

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

pub const LAYOUTS: [&str; 8] = ["title", "list", "compare", "counter", "flow", "stamp", "character", "stat"];

impl CardScene {
    /// Keeps the spec renderable whatever the model wrote.
    pub fn normalized(mut self, fallback_text: &str) -> Self {
        if !LAYOUTS.contains(&self.layout.as_str()) {
            self.layout = "title".into();
        }
        if self.headline.trim().is_empty() {
            self.headline = short_words(fallback_text, 6);
        }
        self.headline = short_chars(&self.headline, 60);
        self.items = self.items.into_iter().filter(|s| !s.trim().is_empty()).map(|s| short_chars(&s, 34)).take(5).collect();
        if self.layout == "list" && self.items.is_empty() {
            self.layout = "title".into();
        }
        if self.layout == "compare" && (self.left.trim().is_empty() || self.right.trim().is_empty()) {
            self.layout = "title".into();
        }
        if matches!(self.layout.as_str(), "counter" | "stat") && self.number == 0.0 {
            self.layout = "title".into();
        }
        self.say = short_chars(&self.say, 70);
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

fn short_chars(s: &str, n: usize) -> String {
    let t: String = s.trim().chars().take(n).collect();
    if s.trim().chars().count() > n {
        format!("{}…", t.trim_end())
    } else {
        t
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
const AMBER: Rgb = Rgb(255, 181, 71);
const MAGENTA: Rgb = Rgb(255, 79, 139);
const VIOLET: Rgb = Rgb(123, 92, 255);
const CYAN: Rgb = Rgb(34, 211, 238);
const GREEN: Rgb = Rgb(34, 197, 94);
const RED: Rgb = Rgb(239, 68, 68);
const WHITE: Rgb = Rgb(248, 250, 252);
const MUTED: Rgb = Rgb(148, 163, 184);
const CARD: Rgb = Rgb(15, 21, 40);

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
        xb: FontRef::try_from_slice(FONT_XB).context("font")?,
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
                ctx.fill(&p, gradient_paint((x, base), (x + pw, base), MAGENTA, VIOLET, 1.0));
            }
            draw_line(ctx, font, size, x, base, &piece, c);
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
    let mut p = Paint::default();
    p.shader = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, H as f32),
        vec![
            GradientStop::new(0.0, Color::from_rgba8(10, 14, 40, 255)),
            GradientStop::new(0.55, Color::from_rgba8(22, 26, 74, 255)),
            GradientStop::new(1.0, Color::from_rgba8(12, 16, 46, 255)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .expect("bg");
    pix.fill_rect(Rect::from_xywh(0.0, 0.0, W as f32, H as f32).unwrap(), &p, Transform::identity(), None);
    // soft bokeh that drifts slowly
    let mut s = seed | 1;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % 10_000) as f32 / 10_000.0
    };
    for i in 0..18 {
        let x = rnd() * W as f32 + (t * 12.0 * (1.0 + i as f32 % 3.0)).sin() * 20.0;
        let y = rnd() * H as f32 - t * 8.0 * (1.0 + (i % 4) as f32);
        let r = 18.0 + rnd() * 70.0;
        let cc = [CYAN, VIOLET, MAGENTA, AMBER][i % 4];
        let mut gp = Paint::default();
        gp.anti_alias = true;
        gp.shader = RadialGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x, y),
            r,
            vec![GradientStop::new(0.0, color(cc, 0.16)), GradientStop::new(1.0, color(cc, 0.0))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap_or(Shader::SolidColor(color(cc, 0.05)));
        pix.fill_path(&circle(x, y, r), &gp, FillRule::Winding, Transform::identity(), None);
    }
    // faint dotted grid
    let dot = paint_solid(WHITE, 0.05);
    for gy in (0..H).step_by(64) {
        for gx in (0..W).step_by(64) {
            pix.fill_path(&circle(gx as f32 + 32.0, gy as f32 + 32.0, 2.0), &dot, FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// A rounded info card with glow border; returns nothing (drawn into ctx).
fn card(ctx: &mut Ctx, x: f32, y: f32, w: f32, h: f32, accent: Rgb) {
    for (i, a) in [(14.0, 0.05), (8.0, 0.09), (3.0, 0.18)] {
        let p = rrect(x - i, y - i, w + 2.0 * i, h + 2.0 * i, 34.0 + i);
        ctx.fill(&p, paint_solid(accent, a));
    }
    ctx.fill(&rrect(x, y, w, h, 34.0), paint_solid(CARD, 0.94));
    ctx.stroke(&rrect(x, y, w, h, 34.0), accent, 0.9, 3.0);
}

fn chip(ctx: &mut Ctx, f: &FontRef, cx: f32, cy: f32, text: &str, bg0: Rgb, bg1: Rgb, fg: Rgb, size: f32) {
    let tw = text_width(f, size, text);
    let w = tw + size * 1.4;
    let h = size * 1.7;
    ctx.fill(&rrect(cx - w / 2.0, cy - h / 2.0, w, h, h / 2.0), gradient_paint((cx - w / 2.0, cy), (cx + w / 2.0, cy), bg0, bg1, 1.0));
    draw_line(ctx, f, size, cx - tw / 2.0, cy + size * 0.36, text, fg);
}

fn badge_circle(ctx: &mut Ctx, f: &FontRef, cx: f32, cy: f32, r: f32, text: &str) {
    ctx.fill(&circle(cx, cy, r), gradient_paint((cx - r, cy - r), (cx + r, cy + r), VIOLET, MAGENTA, 1.0));
    let size = r * if text.chars().count() > 2 { 0.7 } else { 0.9 };
    let tw = text_width(f, size, text);
    draw_line(ctx, f, size, cx - tw / 2.0, cy + size * 0.36, text, WHITE);
}

fn check_mark(ctx: &mut Ctx, cx: f32, cy: f32, r: f32, good: bool) {
    let c = if good { GREEN } else { RED };
    ctx.fill(&circle(cx, cy, r), paint_solid(c, 1.0));
    if good {
        let mut pb = PathBuilder::new();
        pb.move_to(cx - r * 0.45, cy);
        pb.line_to(cx - r * 0.1, cy + r * 0.35);
        pb.line_to(cx + r * 0.5, cy - r * 0.35);
        ctx.stroke(&pb.finish().unwrap(), WHITE, 1.0, r * 0.22);
    } else {
        ctx.stroke(&line(cx - r * 0.4, cy - r * 0.4, cx + r * 0.4, cy + r * 0.4), WHITE, 1.0, r * 0.22);
        ctx.stroke(&line(cx + r * 0.4, cy - r * 0.4, cx - r * 0.4, cy + r * 0.4), WHITE, 1.0, r * 0.22);
    }
}

/// "Vorti", the channel's own presenter: a round character with a golden spiral antenna (the
/// Vórtica mark) and a magenta→violet hoodie. `talk` opens the mouth, `blink` closes the eyes.
fn mascot(ctx: &mut Ctx, cx: f32, cy: f32, s: f32, mood: &str, talk: bool, blink: bool, point_right: bool) {
    // body / hoodie
    ctx.fill(&rrect(cx - 120.0 * s, cy + 60.0 * s, 240.0 * s, 230.0 * s, 90.0 * s), gradient_paint((cx, cy + 60.0 * s), (cx, cy + 290.0 * s), MAGENTA, VIOLET, 1.0));
    ctx.stroke(&line(cx - 30.0 * s, cy + 90.0 * s, cx - 20.0 * s, cy + 150.0 * s), WHITE, 0.7, 6.0 * s);
    ctx.stroke(&line(cx + 30.0 * s, cy + 90.0 * s, cx + 20.0 * s, cy + 150.0 * s), WHITE, 0.7, 6.0 * s);
    // arms
    if point_right {
        ctx.stroke(&line(cx + 100.0 * s, cy + 120.0 * s, cx + 210.0 * s, cy + 40.0 * s), VIOLET, 1.0, 36.0 * s);
        ctx.fill(&circle(cx + 218.0 * s, cy + 34.0 * s, 24.0 * s), paint_solid(Rgb(245, 243, 255), 1.0));
    } else {
        ctx.stroke(&line(cx + 100.0 * s, cy + 120.0 * s, cx + 130.0 * s, cy + 230.0 * s), VIOLET, 1.0, 36.0 * s);
    }
    if mood == "thinking" {
        ctx.stroke(&line(cx - 100.0 * s, cy + 120.0 * s, cx - 40.0 * s, cy + 40.0 * s), MAGENTA, 1.0, 36.0 * s);
        ctx.fill(&circle(cx - 36.0 * s, cy + 34.0 * s, 24.0 * s), paint_solid(Rgb(245, 243, 255), 1.0));
    } else {
        ctx.stroke(&line(cx - 100.0 * s, cy + 120.0 * s, cx - 130.0 * s, cy + 230.0 * s), MAGENTA, 1.0, 36.0 * s);
    }
    // head
    ctx.fill(&circle(cx, cy - 10.0 * s, 120.0 * s), paint_solid(Rgb(245, 243, 255), 1.0));
    ctx.stroke(&circle(cx, cy - 10.0 * s, 120.0 * s), Rgb(30, 27, 75), 1.0, 7.0 * s);
    // spiral antenna (Vórtica mark)
    let mut pb = PathBuilder::new();
    let (ax, ay) = (cx + 10.0 * s, cy - 150.0 * s);
    pb.move_to(ax, ay + 20.0 * s);
    for i in 0..40 {
        let t = i as f32 / 39.0 * 4.2;
        let r = 4.0 * s * (0.22 * t).exp() * 4.0;
        pb.line_to(ax + r * (t * 1.6).cos(), ay - 18.0 * s + r * (t * 1.6).sin());
    }
    if let Some(p) = pb.finish() {
        ctx.stroke(&p, AMBER, 1.0, 8.0 * s);
    }
    // eyes
    let ey = cy - 30.0 * s + if mood == "thinking" { -10.0 * s } else { 0.0 };
    for dx in [-42.0, 42.0] {
        if blink {
            ctx.stroke(&line(cx + dx * s - 18.0 * s, ey, cx + dx * s + 18.0 * s, ey), Rgb(30, 27, 75), 1.0, 7.0 * s);
        } else {
            let ry = if mood == "surprised" { 30.0 } else { 26.0 };
            ctx.fill(&oval(cx + dx * s, ey, 19.0 * s, ry * s), paint_solid(Rgb(30, 27, 75), 1.0));
            ctx.fill(&circle(cx + dx * s + 6.0 * s, ey - 9.0 * s, 6.0 * s), paint_solid(WHITE, 1.0));
        }
    }
    // blush
    for dx in [-74.0, 74.0] {
        ctx.fill(&oval(cx + dx * s, cy + 20.0 * s, 18.0 * s, 9.0 * s), paint_solid(MAGENTA, 0.35));
    }
    // mouth
    let my = cy + 40.0 * s;
    match (mood, talk) {
        ("surprised", _) => ctx.fill(&oval(cx, my, 16.0 * s, 22.0 * s), paint_solid(Rgb(30, 27, 75), 1.0)),
        (_, true) => ctx.fill(&oval(cx, my, 28.0 * s, 18.0 * s), paint_solid(Rgb(30, 27, 75), 1.0)),
        ("worried", false) => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 30.0 * s, my + 8.0 * s);
            pb.quad_to(cx, my - 14.0 * s, cx + 30.0 * s, my + 8.0 * s);
            ctx.stroke(&pb.finish().unwrap(), Rgb(30, 27, 75), 1.0, 7.0 * s);
        }
        ("thinking", false) => ctx.stroke(&line(cx - 22.0 * s, my, cx + 22.0 * s, my - 4.0 * s), Rgb(30, 27, 75), 1.0, 7.0 * s),
        _ => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 34.0 * s, my - 6.0 * s);
            pb.quad_to(cx, my + 26.0 * s, cx + 34.0 * s, my - 6.0 * s);
            ctx.stroke(&pb.finish().unwrap(), Rgb(30, 27, 75), 1.0, 7.0 * s);
        }
    }
}

fn speech_bubble(ctx: &mut Ctx, f: &FontRef, x: f32, y: f32, w: f32, text: &str, tail_left: bool) -> f32 {
    let size = 46.0;
    let lines = wrap(f, size, text, w - 80.0);
    let h = lines.len() as f32 * size * 1.25 + 60.0;
    ctx.fill(&rrect(x, y, w, h, 40.0), paint_solid(WHITE, 0.97));
    let mut pb = PathBuilder::new();
    let tx = if tail_left { x + 90.0 } else { x + w - 90.0 };
    pb.move_to(tx - 26.0, y + h - 2.0);
    pb.line_to(tx + 26.0, y + h - 2.0);
    pb.line_to(tx + if tail_left { -30.0 } else { 30.0 }, y + h + 50.0);
    pb.close();
    ctx.fill(&pb.finish().unwrap(), paint_solid(WHITE, 0.97));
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

/// Full-frame illustration (cover crop) with a slow push-in, darkened at the top for captions
/// and at the bottom for the cards.
fn draw_illustration(pix: &mut Pixmap, img: &Pixmap, t: f32, dur: f32) {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let cover = (W as f32 / iw).max(H as f32 / ih);
    let z = cover * (1.0 + 0.06 * (t / dur.max(0.1)).clamp(0.0, 1.0));
    let tx = (W as f32 - iw * z) / 2.0;
    let ty = (H as f32 - ih * z) / 2.0;
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    pix.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(z, 0.0, 0.0, z, tx, ty), None);
    for (y0, y1, a0, a1) in [(0.0, 520.0, 0.78, 0.0), (980.0, H as f32, 0.0, 0.88)] {
        let mut p = Paint::default();
        p.shader = LinearGradient::new(
            Point::from_xy(0.0, y0),
            Point::from_xy(0.0, y1),
            vec![GradientStop::new(0.0, Color::from_rgba8(8, 10, 28, (a0 * 255.0) as u8)), GradientStop::new(1.0, Color::from_rgba8(8, 10, 28, (a1 * 255.0) as u8))],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .expect("shade");
        pix.fill_rect(Rect::from_xywh(0.0, y0, W as f32, y1 - y0).unwrap(), &p, Transform::identity(), None);
    }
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
    render_frame_with(scene, t, dur, seed, None)
}

/// Same as 'render_frame' with an optional illustration behind the cards.
pub fn render_frame_with(scene: &CardScene, t: f32, dur: f32, seed: u64, illus: Option<&Pixmap>) -> Result<Pixmap> {
    let fonts = fonts()?;
    let mut pix = Pixmap::new(W, H).context("pixmap")?;
    background(&mut pix, t, seed);
    if let Some(img) = illus {
        draw_illustration(&mut pix, img, t, dur);
    }
    // Scene exit: content eases out in the last 0.25 s; a slow push-in keeps the frame alive.
    let fade = ((dur - t) / 0.25).clamp(0.0, 1.0);
    let drift = 1.0 + 0.025 * (t / dur.max(0.1)).clamp(0.0, 1.0);
    let (scale, dy) = if illus.is_some() && scene.layout != "character" { (0.74 * drift, 560.0) } else { (drift, 0.0) };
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
    let step = (dur * 0.75 / steps).clamp(0.35, 1.4);
    let talk = ((t * 7.0) as i32) % 2 == 0;
    let blink = (t % 3.1) > 2.95;
    let mood = if scene.mood.is_empty() { "happy" } else { scene.mood.as_str() };

    match scene.layout.as_str() {
        "list" => {
            let n = scene.items.len();
            let ch = 110.0 + n as f32 * 120.0;
            with_layer(&mut pix, t, 0.0, (cx, top + 60.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, ch, AMBER);
                let title = if scene.headline.is_empty() { "Top".to_string() } else { scene.headline.clone() };
                draw_line(c, &fonts.xb, 58.0, cx - content_w / 2.0 + 50.0, top + 86.0, &short_chars(&title, 22), WHITE);
                chip(c, &fonts.b, cx + content_w / 2.0 - 90.0, top + 66.0, &format!("{}/{}", ((t / step).floor() as usize).clamp(1, n), n), AMBER, AMBER, Rgb(17, 24, 39), 32.0);
            });
            for (i, it) in scene.items.iter().enumerate() {
                let y = top + 130.0 + i as f32 * 120.0;
                with_layer(&mut pix, t, step * (i as f32 + 1.0), (cx, y + 50.0), |c| {
                    c.fill(&rrect(cx - content_w / 2.0 + 30.0, y, content_w - 60.0, 100.0, 26.0), paint_solid(Rgb(30, 41, 59), 1.0));
                    badge_circle(c, &fonts.b, cx - content_w / 2.0 + 90.0, y + 50.0, 32.0, &(i + 1).to_string());
                    draw_line(c, &fonts.b, 44.0, cx - content_w / 2.0 + 150.0, y + 66.0, it, WHITE);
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
                    let lines = wrap(&fonts.b, 50.0, label, content_w - 260.0);
                    for (k, l) in lines.iter().take(2).enumerate() {
                        draw_line(c, &fonts.b, 50.0, cx - content_w / 2.0 + 160.0, y + 100.0 + k as f32 * 60.0 - (lines.len().min(2) as f32 - 1.0) * 30.0 + 18.0, l, WHITE);
                    }
                    let _ = good;
                });
            }
            with_layer(&mut pix, t, step * 2.0, (cx + content_w / 2.0 - 70.0, top + 450.0), |c| {
                check_mark(c, cx + content_w / 2.0 - 70.0, top + 450.0, 56.0, true);
            });
            if !scene.headline.is_empty() {
                with_layer(&mut pix, t, step * 2.0, (cx, top + 700.0), |c| {
                    draw_text_block(c, &fonts.xb, 66.0, cx, top + 660.0, content_w, &scene.headline, WHITE, &scene.highlight);
                });
            }
        }
        "counter" | "stat" => {
            let target = scene.number;
            let k = ((t - 0.2) / (dur * 0.6).max(0.6)).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - k).powi(3);
            let shown = if scene.layout == "stat" { target } else { target * eased as f64 };
            with_layer(&mut pix, t, 0.0, (cx, top + 260.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, 560.0, CYAN);
                let num = format_number(shown);
                let size = if num.chars().count() > 7 { 150.0 } else { 200.0 };
                let tw = text_width(&fonts.xb, size, &num);
                draw_line(c, &fonts.xb, size, cx - tw / 2.0, top + 300.0, &num, AMBER);
                if !scene.unit.is_empty() {
                    let uw = text_width(&fonts.b, 56.0, &scene.unit);
                    draw_line(c, &fonts.b, 56.0, cx - uw / 2.0, top + 390.0, &short_chars(&scene.unit, 26), WHITE);
                }
                // progress bar
                c.fill(&rrect(cx - 360.0, top + 450.0, 720.0, 34.0, 17.0), paint_solid(Rgb(30, 41, 59), 1.0));
                c.fill(&rrect(cx - 360.0, top + 450.0, (720.0 * eased).max(34.0), 34.0, 17.0), gradient_paint((cx - 360.0, 0.0), (cx + 360.0, 0.0), CYAN, VIOLET, 1.0));
            });
            if !scene.headline.is_empty() {
                with_layer(&mut pix, t, step, (cx, top + 700.0), |c| {
                    draw_text_block(c, &fonts.xb, 66.0, cx, top + 620.0, content_w, &scene.headline, WHITE, &scene.highlight);
                });
            }
        }
        "flow" => {
            let a = if scene.left.is_empty() { scene.headline.clone() } else { scene.left.clone() };
            let b = if scene.right.is_empty() { scene.subtitle.clone() } else { scene.right.clone() };
            with_layer(&mut pix, t, 0.0, (cx, top + 100.0), |c| {
                card(c, cx - 360.0, top, 720.0, 200.0, VIOLET);
                if !scene.badge.is_empty() {
                    badge_circle(c, &fonts.b, cx - 360.0 + 90.0, top + 100.0, 50.0, &scene.badge);
                }
                let tx = if scene.badge.is_empty() { cx - 300.0 } else { cx - 210.0 };
                let lines = wrap(&fonts.b, 50.0, &a, 560.0);
                for (k, l) in lines.iter().take(2).enumerate() {
                    draw_line(c, &fonts.b, 50.0, tx, top + 90.0 + k as f32 * 60.0 + if lines.len() == 1 { 28.0 } else { 0.0 }, l, WHITE);
                }
            });
            with_layer(&mut pix, t, step, (cx, top + 290.0), |c| {
                c.stroke(&line(cx, top + 220.0, cx, top + 340.0), CYAN, 1.0, 10.0);
                let mut pb = PathBuilder::new();
                pb.move_to(cx - 30.0, top + 330.0);
                pb.line_to(cx + 30.0, top + 330.0);
                pb.line_to(cx, top + 372.0);
                pb.close();
                c.fill(&pb.finish().unwrap(), paint_solid(CYAN, 1.0));
            });
            with_layer(&mut pix, t, step * 2.0, (cx, top + 500.0), |c| {
                card(c, cx - content_w / 2.0, top + 390.0, content_w, 240.0, CYAN);
                draw_text_block(c, &fonts.xb, 64.0, cx, top + 430.0, content_w - 100.0, &b, WHITE, &scene.highlight);
            });
        }
        "stamp" => {
            let good = scene.verdict == "good";
            with_layer(&mut pix, t, 0.0, (cx, top + 220.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, 440.0, if good { GREEN } else { RED });
                draw_text_block(c, &fonts.xb, 74.0, cx, top + 80.0, content_w - 100.0, &scene.headline, WHITE, &scene.highlight);
                if !scene.subtitle.is_empty() {
                    let sub = short_chars(&scene.subtitle, 40);
                    let sw = text_width(&fonts.m, 40.0, &sub);
                    draw_line(c, &fonts.m, 40.0, cx - sw / 2.0, top + 380.0, &sub, MUTED);
                }
            });
            with_layer(&mut pix, t, step, (cx, top + 220.0), |c| {
                let col = if good { GREEN } else { RED };
                if good {
                    check_mark(c, cx, top + 220.0, 150.0, true);
                } else {
                    c.stroke(&line(cx - 260.0, top + 40.0, cx + 260.0, top + 400.0), col, 0.92, 46.0);
                    c.stroke(&line(cx + 260.0, top + 40.0, cx - 260.0, top + 400.0), col, 0.92, 46.0);
                }
            });
        }
        "character" => {}
        _ => {
            // title
            with_layer(&mut pix, t, 0.0, (cx, top + 200.0), |c| {
                card(c, cx - content_w / 2.0, top, content_w, 400.0, VIOLET);
                if !scene.badge.is_empty() {
                    badge_circle(c, &fonts.b, cx, top + 90.0, 54.0, &scene.badge);
                }
                let ty = if scene.badge.is_empty() { top + 70.0 } else { top + 160.0 };
                draw_text_block(c, &fonts.xb, 70.0, cx, ty, content_w - 100.0, &scene.headline, WHITE, &scene.highlight);
            });
            if !scene.subtitle.is_empty() {
                with_layer(&mut pix, t, step, (cx, top + 470.0), |c| {
                    chip(c, &fonts.b, cx, top + 470.0, &short_chars(&scene.subtitle, 36), AMBER, AMBER, Rgb(17, 24, 39), 40.0);
                });
            }
        }
    }

    // presenter: big in "character" scenes, small bottom-left otherwise
    if scene.layout == "character" {
        let bob = (t * 2.4).sin() * 8.0;
        with_layer(&mut pix, t, 0.0, (cx, 1250.0), |c| mascot(c, cx, 1250.0 + bob, 1.6, mood, !scene.say.is_empty() && talk, blink, false));
        if !scene.say.is_empty() {
            with_layer(&mut pix, t, step * 0.7, (cx, 700.0), |c| {
                speech_bubble(c, &fonts.b, cx - 420.0, 520.0, 840.0, &scene.say, true);
            });
        } else if !scene.headline.is_empty() {
            with_layer(&mut pix, t, step * 0.7, (cx, 700.0), |c| {
                draw_text_block(c, &fonts.xb, 70.0, cx, 560.0, content_w, &scene.headline, WHITE, &scene.highlight);
            });
        }
    } else if illus.is_none() {
        // the presenter stays put between scenes and gently bobs while it talks
        let bob = (t * 2.4).sin() * 6.0;
        let point = (t * 0.8).sin() > -0.3;
        with_abs_layer(&mut pix, (230.0, 1480.0), |c| mascot(c, 230.0, 1480.0 + bob, 0.78, mood, talk, blink, point));
    }
    FX.with(|c| c.set(FrameFx { fade: 1.0, scale: 1.0, dy: 0.0 }));
    Ok(pix)
}

/// Renders a scene as an animated 9:16 MP4 at 30 fps.
pub fn render_scene_clip(ffmpeg: &Path, scene: &CardScene, dur: f32, seed: u64, work_dir: &Path, out: &Path) -> Result<PathBuf> {
    render_scene_clip_with(ffmpeg, scene, dur, seed, work_dir, out, None)
}

/// Renders a scene clip, optionally over a PNG illustration.
pub fn render_scene_clip_with(ffmpeg: &Path, scene: &CardScene, dur: f32, seed: u64, work_dir: &Path, out: &Path, illustration: Option<&Path>) -> Result<PathBuf> {
    let illus = illustration.and_then(|p| Pixmap::load_png(p).ok());
    let frames_dir = work_dir.join(format!("frames_{seed}"));
    let _ = std::fs::remove_dir_all(&frames_dir);
    std::fs::create_dir_all(&frames_dir)?;
    let n = ((dur.max(1.0)) * FPS as f32).ceil() as u32;
    for i in 0..n {
        if crate::operation::cancel_requested() {
            let _ = std::fs::remove_dir_all(&frames_dir);
            anyhow::bail!("Detenido por el dueño");
        }
        let t = i as f32 / FPS as f32;
        let pix = render_frame_with(scene, t, dur, seed, illus.as_ref())?;
        pix.save_png(frames_dir.join(format!("f_{i:04}.png"))).context("png")?;
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let ok = crate::hardware::quiet_cmd(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-framerate", &FPS.to_string(), "-i"])
        .arg(frames_dir.join("f_%04d.png"))
        .args(["-vf", "fps=30,format=yuv420p", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-movflags", "+faststart"])
        .arg(out)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_dir_all(&frames_dir);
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
        ];
        for s in scenes {
            let s = s.normalized("x");
            let p = render_frame(&s, 2.0, 4.0, 7).unwrap();
            assert_eq!((p.width(), p.height()), (W, H));
        }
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
