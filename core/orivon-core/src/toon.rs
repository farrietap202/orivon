//! Cartoon actors for the sketches: two-dimensional puppets drawn with thick ink lines. They are
//! rigged (head, eyes, lids, brows, mouth, arms), so they keep the same face in the whole episode,
//! move their lips with the voice and act with their eyes — something generated pictures cannot do.
//!
//! Every episode casts new ones: age, skin, hair, clothes and accessories are combined at random or
//! as the art director asks, so no two sketches share their characters.

use serde::{Deserialize, Serialize};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub type Rgb8 = [u8; 3];
const INK: Rgb8 = [22, 20, 26];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Actor {
    pub name: String,
    /// hombre | mujer | nino | nina | abuelo | abuela | robot
    pub kind: String,
    pub skin: Rgb8,
    /// corto | flequillo | rulos | bob | coleta | mono | cresta | calvo | largo
    pub hair: String,
    pub hair_color: Rgb8,
    pub top: Rgb8,
    pub pants: Rgb8,
    /// camiseta | camisa | sudadera | delantal | traje | vestido
    pub outfit: String,
    /// "" | lentes | barba | bigote | gorra | aretes
    pub extra: String,
    /// width/height character of the head: 0.88 thin – 1.12 wide
    pub head: f32,
}

pub const KINDS: [&str; 7] = ["hombre", "mujer", "nino", "nina", "abuelo", "abuela", "robot"];
pub const HAIRS: [&str; 9] = ["corto", "flequillo", "rulos", "bob", "coleta", "mono", "cresta", "calvo", "largo"];
pub const OUTFITS: [&str; 6] = ["camiseta", "camisa", "sudadera", "delantal", "traje", "vestido"];
pub const EXTRAS: [&str; 6] = ["", "lentes", "barba", "bigote", "gorra", "aretes"];
pub const SKINS: [Rgb8; 7] = [[250, 214, 184], [240, 192, 150], [214, 158, 112], [168, 112, 74], [118, 76, 52], [255, 226, 140], [176, 214, 240]];
pub const HAIR_COLORS: [Rgb8; 7] = [[44, 32, 30], [96, 58, 34], [190, 120, 52], [232, 196, 104], [176, 60, 44], [150, 150, 158], [70, 84, 150]];
pub const TOPS: [Rgb8; 10] = [[232, 90, 70], [64, 146, 206], [250, 182, 60], [98, 178, 116], [146, 104, 196], [240, 126, 160], [60, 170, 168], [236, 232, 222], [88, 96, 118], [226, 136, 60]];
pub const PANTS: [Rgb8; 5] = [[56, 74, 120], [70, 66, 74], [120, 92, 66], [44, 92, 96], [150, 154, 166]];

pub const MOODS: [&str; 9] = ["normal", "feliz", "sospecha", "enojo", "sorpresa", "triste", "risa", "orgullo", "incomodo"];
pub const POSES: [&str; 7] = ["caidos", "cadera", "cruzados", "senala", "telefono", "abiertos", "cara"];

/// What an actor is doing in one frame.
#[derive(Debug, Clone, Copy)]
pub struct Act<'a> {
    pub mood: &'a str,
    pub pose: &'a str,
    /// Mouth while speaking: None = resting expression.
    pub mouth: Option<Mouth>,
    /// Where the pupils point: -1 left … 1 right.
    pub look: f32,
    pub blink: bool,
    /// Voice level 0–1, for the little bounce of the head.
    pub energy: f32,
    pub t: f32,
    /// Shows legs and feet (wide shots).
    pub full: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mouth {
    Closed,
    Small,
    Round,
    Wide,
    Teeth,
}

/// Mouth for the letter being said.
pub fn mouth_for(c: char) -> Mouth {
    match c.to_lowercase().next().unwrap_or(' ') {
        'a' | 'á' => Mouth::Wide,
        'e' | 'é' | 'i' | 'í' | 'y' => Mouth::Small,
        'o' | 'ó' | 'u' | 'ú' | 'ü' => Mouth::Round,
        's' | 'z' | 'c' | 'f' | 'v' | 't' | 'd' | 'n' | 'ñ' | 'l' | 'j' | 'x' => Mouth::Teeth,
        'm' | 'b' | 'p' => Mouth::Closed,
        _ => Mouth::Small,
    }
}

fn mixc(a: Rgb8, b: Rgb8, k: f32) -> Rgb8 {
    crate::motion2d::mix(a, b, k)
}

fn solid(c: Rgb8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c[0], c[1], c[2], 255));
    p.anti_alias = true;
    p
}

/// Drawing helper with a transform: shapes are filled and inked with the same thick line.
struct Pen<'a> {
    pix: &'a mut Pixmap,
    tf: Transform,
    line: f32,
}

impl Pen<'_> {
    fn fill(&mut self, p: &Path, c: Rgb8) {
        self.pix.fill_path(p, &solid(c), FillRule::Winding, self.tf, None);
    }
    fn ink(&mut self, p: &Path, w: f32) {
        self.stroke(p, INK, w);
    }
    fn stroke(&mut self, p: &Path, c: Rgb8, w: f32) {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pix.stroke_path(p, &solid(c), &s, self.tf, None);
    }
    fn shape(&mut self, p: &Path, c: Rgb8) {
        self.fill(p, c);
        let l = self.line;
        self.ink(p, l);
    }
}

fn path(f: impl FnOnce(&mut PathBuilder)) -> Path {
    let mut pb = PathBuilder::new();
    f(&mut pb);
    pb.finish().unwrap_or_else(|| PathBuilder::from_circle(0.0, 0.0, 0.5).unwrap())
}

fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, rx.max(0.5) * 2.0, ry.max(0.5) * 2.0).unwrap()).unwrap()
}

fn line(pts: &[(f32, f32)]) -> Path {
    path(|p| {
        p.move_to(pts[0].0, pts[0].1);
        for (x, y) in &pts[1..] {
            p.line_to(*x, *y);
        }
    })
}

fn curve(a: (f32, f32), q: (f32, f32), b: (f32, f32)) -> Path {
    path(|p| {
        p.move_to(a.0, a.1);
        p.quad_to(q.0, q.1, b.0, b.1);
    })
}

/// Draws an actor. (cx, cy) is the centre of the head and `s` = 1 a medium shot; \`flip\` mirrors it.
pub fn draw(pix: &mut Pixmap, a: &Actor, act: &Act, cx: f32, cy: f32, s: f32, flip: bool) {
    let child = a.kind.starts_with("nin");
    let robot = a.kind == "robot";
    let bounce = -act.energy * 9.0;
    let base = Transform::from_translate(cx, cy).pre_scale(if flip { -s } else { s }, s);
    let laugh = act.mood == "risa";
    // laughing shakes the whole body
    let shake = if laugh { (act.t * 22.0).sin() * 7.0 } else { 0.0 };
    let breath = (act.t * 1.7).sin() * 2.5;
    let mut pen = Pen { pix, tf: base.pre_translate(0.0, shake), line: 11.0 };
    let shade = |c: Rgb8| mixc(c, [40, 40, 90], 0.20);
    // ---- legs (wide shot)
    let w = if child { 150.0 } else { 185.0 };
    let bottom = if act.full { if child { 760.0 } else { 900.0 } } else { 1500.0 };
    if act.full {
        let hip = bottom - 90.0;
        let foot = if child { 1090.0 } else { 1330.0 };
        for d in [-1.0f32, 1.0] {
            let leg = path(|p| {
                p.move_to(d * 14.0, hip);
                p.line_to(d * (w - 22.0), hip);
                p.line_to(d * (w - 40.0), foot);
                p.line_to(d * 26.0, foot);
                p.close();
            });
            pen.shape(&leg, if a.outfit == "vestido" { a.skin } else { a.pants });
            let shoe = path(|p| {
                p.move_to(d * 16.0, foot + 46.0);
                p.line_to(d * 16.0, foot - 4.0);
                p.quad_to(d * (w - 10.0), foot - 14.0, d * (w + 34.0), foot + 46.0);
                p.close();
            });
            pen.shape(&shoe, [62, 60, 70]);
        }
    }
    // ---- hair behind the body
    if matches!(a.hair.as_str(), "largo") {
        let h = path(|p| {
            p.move_to(-250.0, -40.0);
            p.cubic_to(-330.0, 200.0, -290.0, 420.0, -210.0, 470.0);
            p.line_to(210.0, 470.0);
            p.cubic_to(290.0, 420.0, 330.0, 200.0, 250.0, -40.0);
            p.close();
        });
        pen.shape(&h, a.hair_color);
    }
    // ---- body
    let top_y = 285.0;
    let torso = path(|p| {
        p.move_to(-70.0, top_y);
        p.cubic_to(-w * 0.9, top_y + 10.0, -w - 26.0, top_y + 70.0, -w - 30.0, top_y + 190.0);
        if a.outfit == "vestido" {
            p.line_to(-w - 70.0, bottom);
            p.line_to(w + 70.0, bottom);
        } else {
            p.line_to(-w - 6.0, bottom);
            p.line_to(w + 6.0, bottom);
        }
        p.line_to(w + 30.0, top_y + 190.0);
        p.cubic_to(w + 26.0, top_y + 70.0, w * 0.9, top_y + 10.0, 70.0, top_y);
        p.close();
    });
    // neck
    pen.shape(&line_box(-52.0, 190.0, 104.0, 130.0), mixc(a.skin, [60, 40, 60], 0.12));
    pen.fill(&torso, a.top);
    // two-tone shade on one side
    let side = path(|p| {
        p.move_to(-w - 24.0, top_y + 190.0);
        p.line_to(-w - 2.0, bottom);
        p.line_to(-w + 34.0, bottom);
        p.quad_to(-w + 8.0, top_y + 260.0, -w * 0.55, top_y + 34.0);
        p.quad_to(-w - 10.0, top_y + 60.0, -w - 24.0, top_y + 190.0);
        p.close();
    });
    pen.fill(&side, shade(a.top));
    pen.ink(&torso, 11.0);
    clothes(&mut pen, a, top_y, w, bottom);
    // ---- arms: the one behind first
    let (l, r) = arm_pose(act.pose, act.t, w, breath);
    let head_tilt = head_tilt(act);
    let over_face = act.pose == "cara" || act.pose == "telefono";
    arm(&mut pen, a, l);
    if !over_face {
        arm(&mut pen, a, r);
    }
    // ---- head
    let head_tf = base.pre_translate(0.0, shake + bounce).pre_concat(Transform::from_rotate_at(head_tilt, 0.0, 210.0));
    pen.tf = head_tf;
    if robot {
        robot_head(&mut pen, a, act);
    } else {
        human_head(&mut pen, a, act, child);
    }
    if over_face {
        pen.tf = base.pre_translate(0.0, shake);
        arm(&mut pen, a, r);
        if act.pose == "telefono" {
            let (hx, hy) = r.2;
            pen.tf = pen.tf.pre_concat(Transform::from_rotate_at(-18.0, hx, hy));
            pen.shape(&rrect(hx - 44.0, hy - 120.0, 78.0, 176.0, 16.0), [58, 62, 74]);
            pen.fill(&oval(hx - 6.0, hy - 92.0, 9.0, 9.0), [150, 160, 180]);
            pen.tf = base.pre_translate(0.0, shake);
            for k in 0..3 {
                let y = hy - 34.0 + k as f32 * 34.0;
                pen.shape(&oval(hx + 20.0, y, 34.0, 17.0), a.skin);
            }
        }
    }
}

fn line_box(x: f32, y: f32, w: f32, h: f32) -> Path {
    PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).unwrap())
}

fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    path(|p| {
        p.move_to(x + r, y);
        p.line_to(x + w - r, y);
        p.quad_to(x + w, y, x + w, y + r);
        p.line_to(x + w, y + h - r);
        p.quad_to(x + w, y + h, x + w - r, y + h);
        p.line_to(x + r, y + h);
        p.quad_to(x, y + h, x, y + h - r);
        p.line_to(x, y + r);
        p.quad_to(x, y, x + r, y);
        p.close();
    })
}

fn head_tilt(act: &Act) -> f32 {
    let idle = (act.t * 0.9).sin() * 1.2;
    idle + match act.mood {
        "sospecha" => 4.0,
        "triste" => -4.0,
        "orgullo" => -5.0,
        "risa" => (act.t * 11.0).sin() * 2.5 - 4.0,
        _ => act.energy * 2.0,
    }
}

fn clothes(pen: &mut Pen, a: &Actor, y: f32, w: f32, bottom: f32) {
    let white: Rgb8 = [246, 244, 240];
    match a.outfit.as_str() {
        "camisa" | "traje" => {
            if a.outfit == "traje" {
                let shirt = line(&[(-62.0, y - 2.0), (0.0, y + 330.0), (62.0, y - 2.0)]);
                pen.fill(&shirt, white);
                pen.ink(&shirt, 9.0);
                let tie = path(|p| {
                    p.move_to(-22.0, y + 8.0);
                    p.line_to(22.0, y + 8.0);
                    p.line_to(12.0, y + 48.0);
                    p.line_to(30.0, y + 220.0);
                    p.line_to(0.0, y + 262.0);
                    p.line_to(-30.0, y + 220.0);
                    p.line_to(-12.0, y + 48.0);
                    p.close();
                });
                pen.shape(&tie, a.pants);
            } else {
                for d in [-1.0f32, 1.0] {
                    let collar = line(&[(d * 6.0, y + 30.0), (d * 74.0, y - 6.0), (d * 88.0, y + 72.0), (d * 6.0, y + 30.0)]);
                    pen.shape(&collar, mixc(a.top, white, 0.55));
                }
                pen.ink(&line(&[(0.0, y + 40.0), (0.0, bottom)]), 7.0);
                for k in 0..4 {
                    pen.fill(&oval(18.0, y + 110.0 + k as f32 * 120.0, 8.0, 8.0), INK);
                }
            }
        }
        "sudadera" => {
            pen.ink(&curve((-96.0, y + 4.0), (0.0, y + 128.0), (96.0, y + 4.0)), 9.0);
            for d in [-1.0f32, 1.0] {
                pen.stroke(&line(&[(d * 30.0, y + 66.0), (d * 34.0, y + 180.0)]), white, 9.0);
            }
            pen.ink(&line(&[(-110.0, y + 520.0), (-80.0, y + 400.0), (80.0, y + 400.0), (110.0, y + 520.0)]), 8.0);
        }
        "delantal" => {
            let ap = path(|p| {
                p.move_to(-w * 0.62, y + 150.0);
                p.line_to(w * 0.62, y + 150.0);
                p.line_to(w * 0.86, bottom);
                p.line_to(-w * 0.86, bottom);
                p.close();
            });
            for d in [-1.0f32, 1.0] {
                pen.stroke(&line(&[(d * w * 0.58, y + 150.0), (d * 62.0, y + 2.0)]), INK, 26.0);
                pen.stroke(&line(&[(d * w * 0.58, y + 150.0), (d * 62.0, y + 2.0)]), mixc(a.pants, white, 0.45), 12.0);
            }
            pen.shape(&ap, mixc(a.pants, white, 0.45));
            pen.ink(&curve((-80.0, y + 330.0), (0.0, y + 420.0), (80.0, y + 330.0)), 8.0);
            pen.ink(&line(&[(-80.0, y + 330.0), (80.0, y + 330.0)]), 8.0);
        }
        "vestido" => {
            pen.ink(&curve((-66.0, y + 2.0), (0.0, y + 96.0), (66.0, y + 2.0)), 9.0);
            for i in 0..3 {
                let dy = y + 230.0 + i as f32 * 150.0;
                for d in [-1.0f32, 0.0, 1.0].into_iter().filter(|_| dy + 30.0 < bottom) {
                    pen.fill(&oval(d * w * 0.62 + if i % 2 == 0 { 0.0 } else { 40.0 }, dy, 14.0, 14.0), mixc(a.top, white, 0.6));
                }
            }
        }
        _ => {
            pen.ink(&curve((-72.0, y + 2.0), (0.0, y + 72.0), (72.0, y + 2.0)), 9.0);
        }
    }
}

type Joints = ((f32, f32), (f32, f32), (f32, f32));

/// Shoulder, elbow and hand of the left and right arms.
fn arm_pose(pose: &str, t: f32, w: f32, breath: f32) -> (Joints, Joints) {
    let sh = |d: f32| (d * (w + 6.0), 420.0);
    let sway = (t * 2.3).sin() * 6.0;
    let down = |d: f32| (sh(d), (d * (w + 74.0), 640.0 + breath), (d * (w + 48.0), 850.0));
    let hip = |d: f32| (sh(d), (d * (w + 142.0), 620.0 + breath), (d * (w - 4.0), 760.0));
    match pose {
        "cadera" => (hip(-1.0), hip(1.0)),
        "cruzados" => ((sh(-1.0), (-(w + 62.0), 640.0 + breath), (96.0, 600.0 + breath)), (sh(1.0), (w + 62.0, 650.0 + breath), (-104.0, 640.0 + breath))),
        "senala" => (hip(-1.0), (sh(1.0), (w + 118.0, 580.0), (w + 176.0, 372.0 + sway))),
        "telefono" => (down(-1.0), (sh(1.0), (w + 128.0, 560.0), (212.0, 120.0))),
        "abiertos" => ((sh(-1.0), (-(w + 130.0), 590.0), (-(w + 232.0), 470.0 + sway)), (sh(1.0), (w + 130.0, 590.0), (w + 232.0, 470.0 - sway))),
        "cara" => (hip(-1.0), (sh(1.0), (w + 104.0, 540.0), (150.0, 118.0))),
        _ => (down(-1.0), down(1.0)),
    }
}

fn arm(pen: &mut Pen, a: &Actor, j: Joints) {
    let (s, e, h) = j;
    let bent = path(|p| {
        p.move_to(s.0, s.1);
        p.quad_to(e.0, e.1 - 40.0, e.0, e.1);
        p.quad_to(e.0, e.1 + 24.0, h.0, h.1);
    });
    let long = matches!(a.outfit.as_str(), "camisa" | "traje" | "sudadera");
    pen.ink(&bent, 92.0);
    pen.stroke(&bent, if long { a.top } else if a.kind == "robot" { mixc(a.hair_color, [40, 40, 80], 0.12) } else { a.skin }, 70.0);
    // sleeve
    let mid = (s.0 + (e.0 - s.0) * 0.62, s.1 + (e.1 - s.1) * 0.62);
    if !long && a.kind != "robot" {
        let up = line(&[(s.0, s.1 - 10.0), mid]);
        pen.ink(&up, 108.0);
        pen.stroke(&up, a.top, 86.0);
    }
    // joins the arm to the body without a line across the shoulder
    pen.stroke(&line(&[(s.0 * 0.80, s.1 - 28.0), (s.0 * 0.90, s.1 + 10.0)]), if s.0 < 0.0 { mixc(a.top, [40, 40, 90], 0.20) } else { a.top }, 60.0);
    let hand = if a.kind == "robot" { [150, 156, 170] } else { a.skin };
    pen.shape(&oval(h.0, h.1, 50.0, 47.0), hand);
    // thumb and finger lines
    let d = if h.0 >= 0.0 { -1.0 } else { 1.0 };
    pen.ink(&curve((h.0 + d * 6.0, h.1 - 14.0), (h.0 + d * 26.0, h.1 - 2.0), (h.0 + d * 8.0, h.1 + 14.0)), 7.0);
}

fn human_head(pen: &mut Pen, a: &Actor, act: &Act, child: bool) {
    let rx = 226.0 * a.head.clamp(0.86, 1.14);
    let ry = if child { 214.0 } else { 236.0 };
    let old = a.kind.starts_with("abuel");
    // hair behind the head
    match a.hair.as_str() {
        "coleta" => {
            let sw = (act.t * 1.6).sin() * 8.0;
            let tail = path(|p| {
                p.move_to(-rx + 30.0, -120.0);
                p.cubic_to(-rx - 150.0 + sw, -130.0, -rx - 150.0 + sw, 150.0, -rx - 60.0 + sw, 210.0);
                p.cubic_to(-rx - 40.0, 120.0, -rx - 40.0, 20.0, -rx + 50.0, -20.0);
                p.close();
            });
            pen.shape(&tail, a.hair_color);
        }
        "mono" => pen.shape(&oval(0.0, -ry - 46.0, 92.0, 80.0), a.hair_color),
        "bob" => {
            let b = path(|p| {
                p.move_to(-rx - 26.0, -20.0);
                p.cubic_to(-rx - 60.0, 120.0, -rx - 30.0, 200.0, -rx + 40.0, 214.0);
                p.line_to(rx - 40.0, 214.0);
                p.cubic_to(rx + 30.0, 200.0, rx + 60.0, 120.0, rx + 26.0, -20.0);
                p.close();
            });
            pen.shape(&b, a.hair_color);
        }
        "rulos" => {
            for i in 0..9 {
                let an = std::f32::consts::PI * (1.0 + i as f32 / 8.0);
                pen.shape(&oval(an.cos() * (rx + 6.0), an.sin() * (ry + 8.0) + 14.0, 74.0, 70.0), a.hair_color);
            }
        }
        "cresta" => {
            for i in 0..5 {
                let x = -120.0 + i as f32 * 60.0;
                let h = [70.0, 116.0, 140.0, 116.0, 70.0][i];
                pen.shape(&line(&[(x - 44.0, -ry + 60.0), (x, -ry - h), (x + 44.0, -ry + 60.0), (x - 44.0, -ry + 60.0)]), a.hair_color);
            }
        }
        _ => {}
    }
    // ears
    for d in [-1.0f32, 1.0] {
        pen.shape(&oval(d * (rx + 6.0), 18.0, 40.0, 52.0), a.skin);
        pen.ink(&curve((d * (rx + 18.0), -4.0), (d * (rx - 6.0), 16.0), (d * (rx + 14.0), 38.0)), 6.0);
    }
    // face: slightly wider at the cheeks
    let face = path(|p| {
        p.move_to(0.0, -ry);
        p.cubic_to(rx * 0.72, -ry, rx, -ry * 0.55, rx, 10.0);
        p.cubic_to(rx, ry * 0.72, rx * 0.56, ry, 0.0, ry);
        p.cubic_to(-rx * 0.56, ry, -rx, ry * 0.72, -rx, 10.0);
        p.cubic_to(-rx, -ry * 0.55, -rx * 0.72, -ry, 0.0, -ry);
        p.close();
    });
    pen.fill(&face, a.skin);
    let sh = path(|p| {
        p.move_to(-rx + 4.0, 10.0);
        p.cubic_to(-rx, ry * 0.72, -rx * 0.56, ry, 0.0, ry);
        p.cubic_to(-rx * 0.40, ry * 0.86, -rx * 0.80, ry * 0.56, -rx + 4.0, 10.0);
        p.close();
    });
    pen.fill(&sh, mixc(a.skin, [90, 50, 90], 0.20));
    pen.ink(&face, 11.0);
    if child || matches!(a.kind.as_str(), "mujer" | "nina") {
        for d in [-1.0f32, 1.0] {
            pen.fill(&oval(d * rx * 0.62, 78.0, 34.0, 20.0), mixc(a.skin, [240, 90, 90], 0.34));
        }
    }
    if a.extra == "barba" {
        let beard = path(|p| {
            p.move_to(-rx + 8.0, 40.0);
            p.cubic_to(-rx + 4.0, ry * 0.80, -rx * 0.5, ry + 58.0, 0.0, ry + 62.0);
            p.cubic_to(rx * 0.5, ry + 58.0, rx - 4.0, ry * 0.80, rx - 8.0, 40.0);
            p.cubic_to(rx * 0.72, 92.0, rx * 0.40, 74.0, 0.0, 78.0);
            p.cubic_to(-rx * 0.40, 74.0, -rx * 0.72, 92.0, -rx + 8.0, 40.0);
            p.close();
        });
        pen.shape(&beard, a.hair_color);
    }
    mouth(pen, act, 128.0, a.extra == "barba", matches!(a.kind.as_str(), "mujer" | "abuela").then(|| mixc(a.skin, [196, 44, 66], 0.72)));
    // nose
    pen.ink(&curve((-6.0, 26.0), (34.0, 52.0), (-4.0, 62.0)), 8.0);
    if a.extra == "bigote" {
        let m = path(|p| {
            p.move_to(0.0, 78.0);
            p.cubic_to(40.0, 58.0, 110.0, 74.0, 128.0, 112.0);
            p.cubic_to(84.0, 118.0, 34.0, 112.0, 0.0, 96.0);
            p.cubic_to(-34.0, 112.0, -84.0, 118.0, -128.0, 112.0);
            p.cubic_to(-110.0, 74.0, -40.0, 58.0, 0.0, 78.0);
            p.close();
        });
        pen.shape(&m, a.hair_color);
    }
    eyes(pen, a, act, if child { 70.0 } else { 64.0 }, if matches!(a.kind.as_str(), "mujer" | "nina" | "abuela") { 1.0 } else { 0.0 });
    if old {
        for d in [-1.0f32, 1.0] {
            pen.ink(&curve((d * 150.0, 56.0), (d * 132.0, 84.0), (d * 104.0, 88.0)), 5.0);
            pen.ink(&curve((d * 60.0, -168.0), (d * 90.0, -178.0), (d * 124.0, -166.0)), 5.0);
        }
    }
    hair_front(pen, a, rx, ry);
    match a.extra.as_str() {
        "lentes" => {
            for d in [-1.0f32, 1.0] {
                pen.ink(&oval(d * 88.0, -26.0, 84.0, 88.0), 12.0);
                pen.ink(&line(&[(d * 172.0, -40.0), (d * (rx - 2.0), -52.0)]), 11.0);
            }
            pen.ink(&line(&[(-6.0, -30.0), (6.0, -30.0)]), 11.0);
        }
        "aretes" => {
            for d in [-1.0f32, 1.0] {
                pen.shape(&oval(d * (rx + 10.0), 92.0, 17.0, 17.0), [250, 200, 70]);
            }
        }
        "gorra" => {
            let cap = path(|p| {
                p.move_to(-rx - 8.0, -86.0);
                p.cubic_to(-rx - 6.0, -ry - 60.0, rx + 6.0, -ry - 60.0, rx + 8.0, -86.0);
                p.quad_to(0.0, -132.0, -rx - 8.0, -86.0);
                p.close();
            });
            pen.shape(&cap, a.pants);
            let peak = path(|p| {
                p.move_to(20.0, -112.0);
                p.cubic_to(140.0, -128.0, 290.0, -112.0, 330.0, -76.0);
                p.cubic_to(240.0, -66.0, 130.0, -76.0, 20.0, -84.0);
                p.close();
            });
            pen.shape(&peak, mixc(a.pants, [0, 0, 0], 0.22));
        }
        _ => {}
    }
}

fn hair_front(pen: &mut Pen, a: &Actor, rx: f32, ry: f32) {
    if a.extra == "gorra" || a.hair == "cresta" {
        return;
    }
    let c = a.hair_color;
    let cap = |low: f32, dip: f32| {
        path(|p| {
            p.move_to(-rx - 10.0, low);
            p.cubic_to(-rx - 24.0, -ry * 0.9, -rx * 0.62, -ry - 44.0, 0.0, -ry - 42.0);
            p.cubic_to(rx * 0.62, -ry - 44.0, rx + 24.0, -ry * 0.9, rx + 10.0, low);
            p.cubic_to(rx * 0.86, low - 80.0, rx * 0.42, dip, 0.0, dip);
            p.cubic_to(-rx * 0.42, dip, -rx * 0.86, low - 80.0, -rx - 10.0, low);
            p.close();
        })
    };
    match a.hair.as_str() {
        "calvo" => {
            // two tufts on the sides and a shine
            for d in [-1.0f32, 1.0] {
                pen.shape(&oval(d * (rx - 4.0), -58.0, 34.0, 56.0), c);
            }
            pen.stroke(&curve((60.0, -ry + 34.0), (108.0, -ry + 46.0), (132.0, -ry + 78.0)), mixc(a.skin, [255, 255, 255], 0.75), 12.0);
        }
        "corto" => {
            pen.shape(&cap(-56.0, -142.0), c);
            pen.ink(&curve((-40.0, -ry - 20.0), (30.0, -ry - 6.0), (60.0, -ry + 40.0)), 7.0);
        }
        "flequillo" => {
            let f = path(|p| {
                p.move_to(-rx - 10.0, -40.0);
                p.cubic_to(-rx - 24.0, -ry * 0.9, -rx * 0.62, -ry - 48.0, 10.0, -ry - 44.0);
                p.cubic_to(rx * 0.70, -ry - 40.0, rx + 24.0, -ry * 0.8, rx + 10.0, -40.0);
                p.cubic_to(rx * 0.90, -110.0, rx * 0.74, -128.0, rx * 0.60, -138.0);
                p.cubic_to(rx * 0.20, -92.0, -rx * 0.40, -96.0, -rx * 0.78, -148.0);
                p.cubic_to(-rx * 0.88, -120.0, -rx * 0.96, -90.0, -rx - 10.0, -40.0);
                p.close();
            });
            pen.shape(&f, c);
        }
        "rulos" => {
            for i in 0..5 {
                let x = -140.0 + i as f32 * 70.0;
                pen.shape(&oval(x, -ry + 34.0 - (i as f32 - 2.0).abs() * -14.0, 62.0, 52.0), c);
            }
        }
        _ => {
            // parted to one side: bob, ponytail, bun and long hair
            let f = path(|p| {
                p.move_to(-rx - 12.0, 0.0);
                p.cubic_to(-rx - 26.0, -ry * 0.9, -rx * 0.60, -ry - 46.0, 0.0, -ry - 44.0);
                p.cubic_to(rx * 0.62, -ry - 46.0, rx + 26.0, -ry * 0.9, rx + 12.0, 0.0);
                p.cubic_to(rx * 0.96, -84.0, rx * 0.80, -150.0, rx * 0.30, -186.0);
                p.cubic_to(0.0, -120.0, -rx * 0.60, -100.0, -rx * 0.84, -84.0);
                p.cubic_to(-rx * 0.92, -60.0, -rx * 0.98, -30.0, -rx - 12.0, 0.0);
                p.close();
            });
            pen.shape(&f, c);
            pen.ink(&curve((rx * 0.28, -186.0), (rx * 0.18, -ry - 6.0), (0.0, -ry - 30.0)), 6.0);
        }
    }
}

fn eyes(pen: &mut Pen, a: &Actor, act: &Act, size: f32, lashes: f32) {
    let y = -26.0;
    let shocked = matches!(act.mood, "sorpresa" | "incomodo");
    let closed = act.mood == "risa" || act.mood == "orgullo" || act.blink;
    for d in [-1.0f32, 1.0] {
        let x = d * 88.0;
        if closed {
            if act.mood == "risa" {
                pen.ink(&line(&[(x - d * 58.0, y - 26.0), (x + d * 30.0, y), (x - d * 58.0, y + 26.0)]), 12.0);
            } else if act.mood == "orgullo" {
                pen.ink(&curve((x - 58.0, y), (x, y + 38.0), (x + 58.0, y)), 12.0);
            } else {
                pen.ink(&curve((x - 58.0, y + 6.0), (x, y + 26.0), (x + 58.0, y + 6.0)), 11.0);
            }
        } else {
            let (rx, ry) = (size, size * if shocked { 1.24 } else { 1.12 });
            let white = oval(x, y, rx, ry);
            pen.shape(&white, [255, 255, 255]);
            let r = if shocked { 11.0 } else { 23.0 };
            let (px, py) = (x + act.look * (rx - r - 16.0), y + 6.0);
            pen.fill(&oval(px, py, r, r * 1.16), INK);
            if !shocked {
                pen.fill(&oval(px + 7.0, py - 9.0, 6.5, 6.5), [255, 255, 255]);
            }
            // lids: half closed for suspicion, slanted for anger or sadness
            let lid = match act.mood {
                "sospecha" => Some((0.50, 0.50)),
                "enojo" => Some((0.62, 0.18)),
                "triste" => Some((0.12, 0.52)),
                _ => None,
            };
            if let Some((inner, outer)) = lid {
                let (yi, yo) = (y - ry + 2.0 * ry * inner, y - ry + 2.0 * ry * outer);
                let (xi, xo) = (x - d * (rx + 8.0), x + d * (rx + 8.0));
                let cover = path(|p| {
                    p.move_to(xi, yi);
                    p.line_to(xo, yo);
                    p.line_to(xo, y - ry - 14.0);
                    p.quad_to(x, y - ry - 26.0, xi, y - ry - 14.0);
                    p.close();
                });
                // only over the eye, so the lid keeps its shape
                pen.fill(&cover, a.skin);
                pen.ink(&line(&[(xi, yi), (xo, yo)]), 11.0);
            }
            if lashes > 0.0 {
                for k in 0..2 {
                    let (bx, by) = (x + d * (rx - 6.0 - k as f32 * 20.0), y - ry * (0.52 + k as f32 * 0.24));
                    pen.ink(&line(&[(bx, by), (bx + d * 24.0, by - 20.0)]), 8.0);
                }
            }
        }
        // brows
        let up = match act.mood {
            "sorpresa" => -40.0,
            "enojo" => 16.0,
            "risa" => -14.0,
            _ => 0.0,
        };
        let (inn, out) = match act.mood {
            "enojo" => (26.0, -22.0),
            "triste" | "incomodo" => (-26.0, 8.0),
            "sospecha" => if d > 0.0 { (-34.0, -30.0) } else { (12.0, 4.0) },
            _ => (-4.0, 4.0),
        };
        let by = y - size * 1.12 - 34.0 + up;
        let brow = curve((x - d * 54.0, by + inn), (x, by - 16.0 + (inn + out) / 2.0), (x + d * 54.0, by + out));
        pen.stroke(&brow, mixc(a.hair_color, INK, 0.55), if lashes > 0.0 { 11.0 } else { 17.0 });
    }
}

fn mouth(pen: &mut Pen, act: &Act, y: f32, beard: bool, lips: Option<Rgb8>) {
    // painted lips go under the outline
    let edge = |pen: &mut Pen, m: &Path, w: f32| {
        if let Some(c) = lips {
            pen.stroke(m, c, w + 17.0);
        }
        pen.ink(m, w);
    };
    let red: Rgb8 = [214, 58, 62];
    let dark: Rgb8 = [58, 16, 26];
    let white: Rgb8 = [255, 255, 255];
    let y = if beard { y + 14.0 } else { y };
    if act.mood == "risa" {
        let m = path(|p| {
            p.move_to(-104.0, y - 24.0);
            p.quad_to(0.0, y - 6.0, 104.0, y - 24.0);
            p.cubic_to(96.0, y + 78.0, -96.0, y + 78.0, -104.0, y - 24.0);
            p.close();
        });
        pen.fill(&m, dark);
        pen.fill(&oval(0.0, y + 34.0, 52.0, 22.0), red);
        pen.stroke(&curve((-92.0, y - 12.0), (0.0, y + 8.0), (92.0, y - 12.0)), white, 18.0);
        edge(pen, &m, 10.0);
        return;
    }
    match act.mouth {
        Some(Mouth::Wide) => {
            let m = path(|p| {
                p.move_to(-78.0, y - 26.0);
                p.quad_to(0.0, y - 38.0, 78.0, y - 26.0);
                p.cubic_to(74.0, y + 58.0, -74.0, y + 58.0, -78.0, y - 26.0);
                p.close();
            });
            pen.fill(&m, dark);
            pen.fill(&oval(4.0, y + 24.0, 38.0, 17.0), red);
            pen.stroke(&curve((-62.0, y - 20.0), (0.0, y - 28.0), (62.0, y - 20.0)), white, 14.0);
            edge(pen, &m, 10.0);
        }
        Some(Mouth::Round) => {
            let m = oval(0.0, y + 4.0, 30.0, 40.0);
            pen.fill(&m, dark);
            pen.fill(&oval(0.0, y + 24.0, 18.0, 13.0), red);
            edge(pen, &m, 10.0);
        }
        Some(Mouth::Teeth) => {
            let m = path(|p| {
                p.move_to(-66.0, y - 14.0);
                p.quad_to(0.0, y - 24.0, 66.0, y - 14.0);
                p.quad_to(60.0, y + 28.0, 0.0, y + 28.0);
                p.quad_to(-60.0, y + 28.0, -66.0, y - 14.0);
                p.close();
            });
            pen.fill(&m, white);
            pen.ink(&line(&[(-58.0, y + 5.0), (58.0, y + 5.0)]), 6.0);
            edge(pen, &m, 10.0);
        }
        Some(Mouth::Small) => {
            let m = path(|p| {
                p.move_to(-54.0, y - 12.0);
                p.quad_to(0.0, y - 20.0, 54.0, y - 12.0);
                p.quad_to(0.0, y + 48.0, -54.0, y - 12.0);
                p.close();
            });
            pen.fill(&m, dark);
            pen.fill(&oval(0.0, y + 14.0, 22.0, 9.0), red);
            edge(pen, &m, 10.0);
        }
        // resting expression, or lips together between syllables
        r => {
            let talking = r.is_some();
            let p = match act.mood {
                "feliz" | "orgullo" => curve((-62.0, y - 8.0), (0.0, y + 40.0), (62.0, y - 8.0)),
                "enojo" | "triste" => curve((-52.0, y + 20.0), (0.0, y - 22.0), (52.0, y + 20.0)),
                "sorpresa" if !talking => {
                    let m = oval(0.0, y + 6.0, 22.0, 28.0);
                    pen.fill(&m, dark);
                    edge(pen, &m, 10.0);
                    return;
                }
                "incomodo" => path(|p| {
                    p.move_to(-58.0, y + 4.0);
                    p.cubic_to(-30.0, y - 14.0, -14.0, y + 20.0, 8.0, y + 4.0);
                    p.cubic_to(24.0, y - 8.0, 40.0, y + 14.0, 58.0, y + 2.0);
                }),
                "sospecha" => curve((-44.0, y + 8.0), (10.0, y + 2.0), (54.0, y - 10.0)),
                _ => curve((-48.0, y), (0.0, y + 12.0), (48.0, y)),
            };
            edge(pen, &p, 11.0);
        }
    }
}

fn robot_head(pen: &mut Pen, a: &Actor, act: &Act) {
    let metal = a.hair_color;
    pen.ink(&line(&[(0.0, -230.0), (0.0, -318.0)]), 16.0);
    pen.shape(&oval(0.0, -330.0, 28.0, 28.0), a.top);
    for d in [-1.0f32, 1.0] {
        pen.shape(&rrect(d * 246.0 - 26.0, -60.0, 52.0, 120.0, 14.0), a.pants);
    }
    let head = rrect(-232.0, -232.0, 464.0, 450.0, 74.0);
    pen.fill(&head, metal);
    pen.fill(&rrect(-232.0, 130.0, 464.0, 88.0, 60.0), mixc(metal, [40, 40, 80], 0.22));
    pen.ink(&head, 11.0);
    pen.shape(&rrect(-186.0, -150.0, 372.0, 320.0, 46.0), [34, 40, 58]);
    let glow: Rgb8 = [126, 236, 232];
    let shut = act.blink || matches!(act.mood, "risa" | "orgullo");
    for d in [-1.0f32, 1.0] {
        let x = d * 82.0 + act.look * 18.0;
        if shut {
            pen.stroke(&curve((x - 42.0, -20.0), (x, if act.mood == "risa" { -62.0 } else { 6.0 }), (x + 42.0, -20.0)), glow, 16.0);
        } else {
            let r = if matches!(act.mood, "sorpresa" | "incomodo") { 24.0 } else { 40.0 };
            pen.fill(&oval(x, -26.0, r, r * 1.2), glow);
        }
        let (i, o) = match act.mood {
            "enojo" => (24.0, -18.0),
            "triste" | "incomodo" => (-22.0, 12.0),
            _ => (0.0, 0.0),
        };
        if i != 0.0 {
            pen.stroke(&line(&[(x - d * 46.0, -96.0 + i), (x + d * 46.0, -96.0 + o)]), glow, 12.0);
        }
    }
    // the mouth is a little equaliser that moves with the voice
    if act.mouth.is_some() {
        for k in 0..7 {
            let h = 10.0 + act.energy * 58.0 * (0.5 + 0.5 * ((act.t * 19.0 + k as f32 * 1.7).sin()).abs());
            pen.stroke(&line(&[(-84.0 + k as f32 * 28.0, 98.0 - h / 2.0), (-84.0 + k as f32 * 28.0, 98.0 + h / 2.0)]), glow, 13.0);
        }
    } else {
        let bend = match act.mood {
            "feliz" | "risa" | "orgullo" => 44.0,
            "enojo" | "triste" | "incomodo" => -34.0,
            _ => 0.0,
        };
        pen.stroke(&curve((-78.0, 96.0), (0.0, 96.0 + bend), (78.0, 96.0)), glow, 13.0);
    }
}

/// Room drawn with shapes, for computers without an image engine.
pub fn plain_room(pix: &mut Pixmap, seed: u64) {
    let (w, h) = (pix.width() as f32, pix.height() as f32);
    let sets: [(Rgb8, Rgb8, Rgb8); 5] = [
        ([236, 216, 184], [176, 120, 82], [84, 128, 176]),
        ([196, 214, 222], [138, 112, 96], [70, 108, 146]),
        ([240, 206, 170], [150, 92, 66], [98, 150, 120]),
        ([222, 208, 230], [128, 104, 130], [226, 150, 90]),
        ([206, 224, 198], [140, 110, 80], [200, 110, 90]),
    ];
    let (wall, floor, deco) = sets[seed as usize % sets.len()];
    let mut pen = Pen { pix, tf: Transform::identity(), line: 9.0 };
    pen.fill(&line_box(0.0, 0.0, w, h), wall);
    pen.fill(&line_box(0.0, h * 0.72, w, h * 0.28), floor);
    pen.fill(&line_box(0.0, h * 0.70, w, h * 0.022), mixc(wall, [255, 255, 255], 0.55));
    pen.ink(&line(&[(0.0, h * 0.70), (w, h * 0.70)]), 7.0);
    pen.ink(&line(&[(0.0, h * 0.722), (w, h * 0.722)]), 7.0);
    // window with sky
    let (x, y) = if seed % 2 == 0 { (60.0, 330.0) } else { (w - 380.0, 330.0) };
    pen.shape(&line_box(x, y, 320.0, 400.0), [246, 244, 238]);
    pen.shape(&line_box(x + 26.0, y + 26.0, 268.0, 348.0), [150, 204, 240]);
    pen.fill(&oval(x + 110.0, y + 130.0, 60.0, 26.0), [255, 255, 255]);
    pen.fill(&oval(x + 156.0, y + 116.0, 48.0, 30.0), [255, 255, 255]);
    pen.ink(&line(&[(x + 160.0, y + 26.0), (x + 160.0, y + 374.0)]), 9.0);
    // picture on the other side
    let px = if seed % 2 == 0 { w - 330.0 } else { 80.0 };
    pen.shape(&line_box(px, 420.0, 240.0, 190.0), [150, 104, 70]);
    pen.shape(&line_box(px + 24.0, 444.0, 192.0, 142.0), mixc(deco, [255, 255, 255], 0.5));
    pen.fill(&oval(px + 160.0, 486.0, 18.0, 18.0), [250, 214, 90]);
    // sofa or counter behind the actors
    let sofa = rrect(-60.0, h * 0.575, w + 120.0, h * 0.20, 60.0);
    pen.shape(&sofa, deco);
    pen.fill(&line_box(0.0, h * 0.68, w, 16.0), mixc(deco, [20, 20, 50], 0.25));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouths_follow_the_letters() {
        assert_eq!(mouth_for('A'), Mouth::Wide);
        assert_eq!(mouth_for('ó'), Mouth::Round);
        assert_eq!(mouth_for('m'), Mouth::Closed);
    }

    /// Sheet with every kind, hair, outfit and mood: ORIVON_TOON_OUT=<file.png>
    #[test]
    fn cast_sheet() {
        let Ok(out) = std::env::var("ORIVON_TOON_OUT") else { return };
        let (cols, rows) = (6u32, 3u32);
        let mut sheet = Pixmap::new(cols * 360, rows * 640).unwrap();
        for i in 0..(cols * rows) as usize {
            let mut p = Pixmap::new(1080, 1920).unwrap();
            plain_room(&mut p, i as u64);
            let kind = KINDS[i % 7];
            let a = Actor {
                name: String::new(), kind: kind.into(), skin: SKINS[i % 7], hair: HAIRS[i % 9].into(), hair_color: HAIR_COLORS[(i * 3) % 7], top: TOPS[(i * 7) % 10], pants: PANTS[i % 5],
                outfit: OUTFITS[i % 6].into(), extra: EXTRAS[(i * 5 + 1) % 6].into(), head: 0.92 + (i % 4) as f32 * 0.06,
            };
            let mouths = [None, Some(Mouth::Wide), Some(Mouth::Round), Some(Mouth::Teeth), Some(Mouth::Small)];
            let act = Act { mood: MOODS[i % 9], pose: POSES[i % 7], mouth: mouths[(i / 2) % 5], look: if i % 2 == 0 { 0.6 } else { -0.4 }, blink: false, energy: 0.4, t: 1.3 + i as f32, full: i >= 12 };
            if i >= 12 {
                draw(&mut p, &a, &act, 540.0, 560.0, 0.86, i % 2 == 1);
            } else {
                draw(&mut p, &a, &act, 540.0, 800.0, 1.12, i % 2 == 1);
            }
            let tf = Transform::from_translate((i as u32 % cols * 360) as f32, (i as u32 / cols * 640) as f32).pre_scale(1.0 / 3.0, 1.0 / 3.0);
            sheet.draw_pixmap(0, 0, p.as_ref(), &tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() }, tf, None);
        }
        sheet.save_png(out).unwrap();
    }
}
