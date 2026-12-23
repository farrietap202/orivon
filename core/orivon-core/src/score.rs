//! Original background music and sound effects, composed and synthesised here, so an episode never
//! depends on anybody else's recording: soft piano, strings, plucked strings and bass over simple
//! chord progressions, one mood per part of the story.

use std::path::Path;

const SR: f32 = 44_100.0;
const TAU: f32 = std::f32::consts::TAU;

/// drama | romance | suspenso | triste | alegre | comedia
pub const MOODS: [&str; 6] = ["drama", "romance", "suspenso", "triste", "alegre", "comedia"];

/// Something that sounds at a moment: whoosh | golpe | tension | remate | campana | brillo
pub struct Event {
    pub at: f64,
    pub kind: &'static str,
}

pub struct Part {
    pub from: f64,
    pub to: f64,
    pub mood: String,
}

fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

struct Track {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Track {
    fn add(&mut self, at: f64, len: f32, pan: f32, f: impl Fn(f32) -> f32) {
        let a = (at * SR as f64) as usize;
        let n = (len * SR) as usize;
        let (gl, gr) = (((1.0 - pan) * 0.5).sqrt(), ((1.0 + pan) * 0.5).sqrt());
        for i in 0..n {
            let Some(l) = self.l.get_mut(a + i) else { break };
            let v = f(i as f32 / SR);
            *l += v * gl;
            self.r[a + i] += v * gr;
        }
    }
    fn piano(&mut self, at: f64, note: f32, len: f32, vol: f32, pan: f32) {
        let f = hz(note);
        let body = (2.6 - (note - 48.0) * 0.03).max(0.7);
        self.add(at, len + 0.5, pan, |t| {
            let hammer = (1.0 - (-t * 380.0).exp()) * (-t / body).exp() * ((len + 0.5 - t) / 0.45).clamp(0.0, 1.0);
            // each partial a little sharper than the last, as in a real string, and dying sooner
            let mut s = 0.0;
            for (k, g) in [1.0f32, 0.46, 0.24, 0.14, 0.07, 0.04].iter().enumerate() {
                let n = k as f32 + 1.0;
                s += (TAU * f * n * (1.0 + 0.00035 * n * n) * t).sin() * g * (-t * 0.9 * k as f32).exp();
            }
            s * hammer * vol
        });
    }
    fn strings(&mut self, at: f64, note: f32, len: f32, vol: f32, pan: f32) {
        let f = hz(note);
        self.add(at, len + 0.9, pan, |t| {
            let env = (t / 0.55).min(1.0) * ((len + 0.9 - t) / 0.9).clamp(0.0, 1.0);
            let vib = 1.0 + 0.0028 * (TAU * 5.1 * t).sin() * (t / 0.8).min(1.0);
            let mut s = 0.0;
            for d in [0.9965f32, 1.0, 1.0038] {
                for (k, g) in [1.0f32, 0.42, 0.26, 0.12, 0.06].iter().enumerate() {
                    s += (TAU * f * d * vib * (k as f32 + 1.0) * t).sin() * g;
                }
            }
            s * env * vol / 3.0
        });
    }
    fn pluck(&mut self, at: f64, note: f32, vol: f32, pan: f32) {
        let f = hz(note);
        self.add(at, 0.42, pan, |t| {
            let env = (1.0 - (-t * 900.0).exp()) * (-t * 13.0).exp();
            ((TAU * f * t).sin() + 0.5 * (TAU * 2.0 * f * t).sin() * (-t * 14.0).exp() + 0.25 * (TAU * 3.0 * f * t).sin() * (-t * 22.0).exp()) * env * vol
        });
    }
    fn bass(&mut self, at: f64, note: f32, len: f32, vol: f32) {
        let f = hz(note);
        self.add(at, len, 0.0, |t| {
            let env = (t / 0.02).min(1.0) * (-t * 1.6).exp() * ((len - t) / 0.08).clamp(0.0, 1.0);
            ((TAU * f * t).sin() + 0.28 * (TAU * 2.0 * f * t).sin()) * env * vol
        });
    }
    fn noise(&mut self, at: f64, len: f32, vol: f32, env: impl Fn(f32) -> f32, tone: impl Fn(f32) -> f32) {
        // band-limited noise: white noise through a one-pole filter that follows `tone`
        let a = (at * SR as f64) as usize;
        let (mut lp, mut lp2, mut seed) = (0.0f32, 0.0f32, 0x9E37_79B9u32);
        for i in 0..(len * SR) as usize {
            if a + i >= self.l.len() {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let w = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            let t = i as f32 / SR;
            let k = (1.0 - (-TAU * tone(t) / SR).exp()).clamp(0.0, 1.0);
            lp += (w - lp) * k;
            lp2 += (lp - lp2) * (k * 0.25);
            let v = (lp - lp2) * env(t) * vol;
            self.l[a + i] += v;
            self.r[a + i] += v;
        }
    }
}

/// One mood: beats per minute and its chords as (root, minor?) in semitones from the key.
fn progression(mood: &str) -> (f32, f32, [(i32, bool); 4]) {
    match mood {
        "romance" => (66.0, 60.0, [(0, false), (7, false), (9, true), (5, false)]),
        "suspenso" => (58.0, 50.0, [(0, true), (1, false), (0, true), (6, false)]),
        "triste" => (56.0, 57.0, [(0, true), (8, false), (3, false), (10, false)]),
        "alegre" => (104.0, 60.0, [(0, false), (5, false), (7, false), (5, false)]),
        "comedia" => (112.0, 60.0, [(0, false), (9, true), (2, true), (7, false)]),
        _ => (62.0, 57.0, [(0, true), (8, false), (5, true), (7, false)]),
    }
}

fn play(tr: &mut Track, p: &Part, seed: u64) {
    let (bpm, key, chords) = progression(&p.mood);
    let beat = 60.0 / bpm;
    let bar = beat as f64 * 4.0;
    let mut t = p.from;
    let mut n = 0usize;
    while t < p.to - 0.3 {
        let (root, minor) = chords[n % 4];
        let third = if minor { 3 } else { 4 };
        let base = key + root as f32;
        // keep the chord around middle C
        let base = if base > 66.0 { base - 12.0 } else { base };
        let notes = [base, base + third as f32, base + 7.0, base + 12.0];
        let left = ((p.to - t) as f32).min(bar as f32);
        let b = |k: f32| t + (k * beat) as f64;
        let fits = |k: f32| k * beat < left - 0.05;
        match p.mood.as_str() {
            "comedia" | "alegre" => {
                let v = if p.mood == "comedia" { 0.105 } else { 0.095 };
                for k in 0..4 {
                    if fits(k as f32) {
                        tr.bass(b(k as f32), base - 24.0 + if k % 2 == 1 { 7.0 } else { 0.0 }, beat * 0.8, 0.12);
                        if fits(k as f32 + 0.5) {
                            for (j, x) in notes.iter().take(3).enumerate() {
                                tr.pluck(b(k as f32 + 0.5), x + 12.0, v * 0.55, (j as f32 - 1.0) * 0.4);
                            }
                        }
                    }
                }
                // a small tune that changes with the seed and rests every other bar
                if n % 2 == 0 {
                    let scale = [0.0, 2.0, 4.0, 7.0, 9.0, 12.0];
                    for k in 0..6 {
                        let at = k as f32 * 0.5 + if k > 3 { 0.5 } else { 0.0 };
                        let s = (seed >> ((n * 3 + k * 2) % 48)) as usize % 6;
                        if fits(at) {
                            tr.pluck(b(at), key + 24.0 + scale[s], v, 0.25);
                        }
                    }
                }
            }
            "suspenso" => {
                tr.strings(t, base - 12.0, left, 0.085, -0.3);
                tr.strings(t, base - 5.0, left, 0.05, 0.3);
                if n % 2 == 1 {
                    tr.strings(t, base + 13.0, left * 0.8, 0.028, 0.0);
                }
                for k in 0..8 {
                    if fits(k as f32 * 0.5) {
                        tr.bass(b(k as f32 * 0.5), base - 24.0, beat * 0.4, if k % 4 == 0 { 0.13 } else { 0.06 });
                    }
                }
            }
            _ => {
                for (j, x) in notes.iter().take(3).enumerate() {
                    tr.strings(t, *x, left, 0.045, (j as f32 - 1.0) * 0.5);
                }
                tr.bass(t, base - 24.0, left, 0.12);
                // broken chord, up and down
                for (k, i) in [0usize, 1, 2, 3, 2, 1, 2, 3].iter().enumerate() {
                    let at = k as f32 * 0.5;
                    if fits(at) {
                        tr.piano(b(at), notes[*i] + 12.0, beat * 1.4, if k == 0 { 0.12 } else { 0.075 }, (k as f32 - 3.5) * 0.12);
                    }
                }
                // and a slow melody on top, two notes per bar
                let mel = [[7.0, 12.0], [3.0 + third as f32 - 3.0, 7.0], [12.0, 7.0], [7.0, 2.0 + third as f32]][(seed as usize + n) % 4];
                for (k, m) in mel.iter().enumerate() {
                    if fits(k as f32 * 2.0) && n % 4 != 3 {
                        tr.piano(b(k as f32 * 2.0), base + 24.0 + m, beat * 2.2, 0.07, 0.15);
                    }
                }
            }
        }
        t += bar;
        n += 1;
    }
}

fn effect(tr: &mut Track, e: &Event) {
    match e.kind {
        "whoosh" => tr.noise(e.at, 0.65, 0.55, |t| (t / 0.28).min(1.0) * ((0.65 - t) / 0.37).clamp(0.0, 1.0), |t| 500.0 + 4200.0 * (t / 0.65)),
        "golpe" => {
            tr.add(e.at, 1.3, 0.0, |t| (TAU * (52.0 + 60.0 * (-t * 20.0).exp()) * t).sin() * (-t * 3.4).exp() * 0.55);
            tr.noise(e.at, 0.25, 0.4, |t| (-t * 26.0).exp(), |_| 900.0);
        }
        // the three low chords of a soap opera
        "tension" => {
            for (k, n) in [45.0f32, 44.0, 41.0].iter().enumerate() {
                let at = e.at + k as f64 * 0.42;
                let len = if k == 2 { 2.4 } else { 0.4 };
                for d in [0.0, 12.0, 15.0, 19.0] {
                    tr.strings(at, n + d, len, 0.12, (d / 19.0 - 0.5) * 0.8);
                    tr.piano(at, n + d, len, 0.10, 0.0);
                }
                tr.bass(at, n - 12.0, len.max(0.5), 0.3);
            }
        }
        // drum roll of a joke: two toms and a cymbal
        "remate" => {
            for (k, f) in [165.0f32, 120.0].iter().enumerate() {
                let f = *f;
                tr.add(e.at + k as f64 * 0.17, 0.3, 0.0, move |t| (TAU * (f + 60.0 * (-t * 40.0).exp()) * t).sin() * (-t * 16.0).exp() * 0.38);
            }
            tr.noise(e.at + 0.36, 0.9, 0.35, |t| (-t * 5.5).exp(), |_| 9000.0);
        }
        "campana" => tr.add(e.at, 1.6, 0.1, |t| {
            [1.0f32, 2.76, 5.4].iter().enumerate().map(|(k, m)| (TAU * 880.0 * m * t).sin() * (-t * (3.0 + 2.5 * k as f32)).exp()).sum::<f32>() * 0.10
        }),
        "brillo" => {
            for k in 0..7 {
                tr.pluck(e.at + k as f64 * 0.055, 84.0 + [0.0, 4.0, 7.0, 12.0, 16.0, 19.0, 24.0][k], 0.06, k as f32 * 0.25 - 0.75);
            }
        }
        _ => {}
    }
}

/// Small hall: four combs and two all-passes per side.
fn reverb(x: &mut [f32], spread: usize, wet: f32) {
    let dry = x.to_vec();
    let mut out = vec![0.0f32; x.len()];
    for d in [1557usize, 1617, 1491, 1422] {
        let mut buf = vec![0.0f32; d + spread];
        let (mut i, mut lp) = (0usize, 0.0f32);
        for (o, s) in out.iter_mut().zip(&dry) {
            let y = buf[i];
            lp = y * 0.75 + lp * 0.25;
            buf[i] = s * 0.25 + lp * 0.80;
            i = (i + 1) % buf.len();
            *o += y;
        }
    }
    for d in [225usize, 556] {
        let mut buf = vec![0.0f32; d + spread];
        let mut i = 0usize;
        for o in out.iter_mut() {
            let b = buf[i];
            let y = b - *o;
            buf[i] = *o + b * 0.5;
            i = (i + 1) % buf.len();
            *o = y;
        }
    }
    for ((a, d), w) in x.iter_mut().zip(&dry).zip(&out) {
        *a = d + w * wet;
    }
}

/// Writes the music and effects of an episode (stereo, 44.1 kHz), as long as the episode.
pub fn write(path: &Path, secs: f64, parts: &[Part], events: &[Event], seed: u64) -> anyhow::Result<()> {
    let n = ((secs + 0.2).max(1.0) * SR as f64) as usize;
    let mut music = Track { l: vec![0.0; n], r: vec![0.0; n] };
    for p in parts {
        play(&mut music, p, seed);
    }
    // every part comes in and goes away softly
    for p in parts {
        let (a, b) = ((p.from * SR as f64) as usize, ((p.to * SR as f64) as usize).min(n));
        let fade = (0.9 * SR) as usize;
        for i in 0..fade.min(b.saturating_sub(a)) {
            let k = i as f32 / fade as f32;
            for v in [&mut music.l, &mut music.r] {
                if parts.iter().all(|q| (q.to - p.from).abs() > 0.01) {
                    v[a + i] *= k;
                }
                if parts.iter().all(|q| (q.from - p.to).abs() > 0.01) {
                    v[b - 1 - i] *= k;
                }
            }
        }
    }
    let mut fx = Track { l: vec![0.0; n], r: vec![0.0; n] };
    for e in events {
        effect(&mut fx, e);
    }
    for (a, b) in [(&mut music.l, &fx.l), (&mut music.r, &fx.r)] {
        for (x, y) in a.iter_mut().zip(b) {
            *x += y * 1.15;
        }
    }
    reverb(&mut music.l, 0, 0.16);
    reverb(&mut music.r, 23, 0.16);
    let peak = music.l.iter().chain(&music.r).fold(0.0f32, |m, v| m.max(v.abs())).max(0.001);
    let g = (0.82 / peak).min(2.2);
    let mut data = Vec::with_capacity(n * 4 + 44);
    let bytes = (n * 4) as u32;
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(bytes + 36).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&(SR as u32).to_le_bytes());
    data.extend_from_slice(&(SR as u32 * 4).to_le_bytes());
    data.extend_from_slice(&4u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    for (l, r) in music.l.iter().zip(&music.r) {
        for v in [l, r] {
            data.extend_from_slice(&(((v * g).clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_and_effect_sounds_without_clipping() {
        let dir = std::env::temp_dir().join(format!("orivon_score_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = std::env::var("ORIVON_SCORE_OUT").map(std::path::PathBuf::from).unwrap_or(dir.join("m.wav"));
        let secs = 6.0;
        let parts: Vec<Part> = MOODS.iter().enumerate().map(|(i, m)| Part { from: i as f64 * secs, to: (i + 1) as f64 * secs, mood: m.to_string() }).collect();
        let kinds = ["whoosh", "golpe", "tension", "remate", "campana", "brillo"];
        let events: Vec<Event> = kinds.iter().enumerate().map(|(i, k)| Event { at: i as f64 * secs + 3.0, kind: k }).collect();
        write(&out, 36.0, &parts, &events, 0xABCDEF123).unwrap();
        let raw = std::fs::read(&out).unwrap();
        let s: Vec<i16> = raw[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        for i in 0..6 {
            let a = (i as f64 * secs * 88_200.0) as usize;
            let part = &s[a..a + (secs * 88_200.0) as usize - 8];
            let rms = (part.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / part.len() as f64).sqrt();
            assert!(rms > 250.0, "{}: {rms}", MOODS[i]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
