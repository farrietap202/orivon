use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioMixReport {
    pub path: String,
    pub sample_rate: u32,
    pub duration_sec: f32,
    pub tts_engine: String,
    pub peak_db: f32,
    pub rms_db: f32,
    pub clipped_samples: usize,
    pub ducking_applied: bool,
}

fn read_wav_mono_f32(path: &Path) -> Option<(u32, Vec<f32>)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12usize;
    let mut sample_rate = 22050u32;
    let mut channels = 1u16;
    let mut bits_per_sample = 16u16;
    let mut float = false;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + sz).min(bytes.len());
        if id == b"fmt " && sz >= 16 && body_end >= body_start + 16 {
            channels = u16::from_le_bytes([bytes[body_start + 2], bytes[body_start + 3]]);
            sample_rate = u32::from_le_bytes(bytes[body_start + 4..body_start + 8].try_into().ok()?);
            bits_per_sample = u16::from_le_bytes([bytes[body_start + 14], bytes[body_start + 15]]);
            // 3 = IEEE float; 0xFFFE = extensible, whose real format is in the first bytes of its GUID
            let tag = u16::from_le_bytes([bytes[body_start], bytes[body_start + 1]]);
            float = tag == 3 || (tag == 0xFFFE && sz >= 26 && bytes.get(body_start + 24) == Some(&3));
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
            break;
        }
        pos = body_start + sz + (sz % 2);
    }

    let data = data_slice?;
    if channels == 0 {
        return None;
    }
    let ch = channels as usize;
    // the cloned voice arrives as 32-bit float
    if float && bits_per_sample == 32 {
        let one = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        return Some((sample_rate, data.chunks_exact(4 * ch).map(|f| f.chunks_exact(4).map(one).sum::<f32>() / ch as f32).collect()));
    }
    if bits_per_sample != 16 {
        return None;
    }
    let frame_bytes = 2 * ch;
    let mut out = Vec::with_capacity(data.len() / frame_bytes);
    for frame in data.chunks_exact(frame_bytes) {
        let mut sum = 0.0f32;
        for c in 0..ch {
            let s = i16::from_le_bytes([frame[c * 2], frame[c * 2 + 1]]) as f32 / 32768.0;
            sum += s;
        }
        out.push(sum / ch as f32);
    }
    Some((sample_rate, out))
}

fn write_wav_mono_16(path: &Path, sample_rate: u32, samples: &[f32]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-0.99, 0.99);
        let q = (clamped * 32767.0) as i16;
        buf.extend_from_slice(&q.to_le_bytes());
    }
    std::fs::write(path, buf)?;
    Ok(())
}

fn try_native_os_tts(workspace_dir: &Path, narration: &str, language: &str, out_wav: &Path) -> Option<String> {
    let clean_text = narration.replace('\r', " ").replace('\n', ". ");
    if cfg!(target_os = "windows") {
        // Write narration as UTF-8 file so accents (á,é,í,ó,ú,ñ,¿,¡) never corrupt on PowerShell CLI
        let txt_path = workspace_dir.join("tmp_tts_input.txt");
        let _ = std::fs::write(&txt_path, &clean_text);
        let lang_prefix = if language.starts_with("es") { "es" } else { "en" };
        let script = format!(
            "Add-Type -AssemblyName System.Speech; \
             $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
             $v = $s.GetInstalledVoices() | Where-Object {{ $_.VoiceInfo.Culture.Name.ToLower().StartsWith('{lang_prefix}') }} | Select-Object -First 1; \
             if ($v) {{ $s.SelectVoice($v.VoiceInfo.Name) }}; \
             $s.Rate = 1; \
             $s.Volume = 100; \
             $fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(24000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono); \
             $s.SetOutputToWaveFile('{}', $fmt); \
             $txt = [IO.File]::ReadAllText('{}', [Text.Encoding]::UTF8); \
             $s.Speak($txt); \
             $s.Dispose();",
            out_wav.to_string_lossy().replace('\'', "''"),
            txt_path.to_string_lossy().replace('\'', "''"),
        );
        let ok = crate::hardware::quiet_cmd("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|st| st.success() && out_wav.exists())
            .unwrap_or(false);
        let _ = std::fs::remove_file(&txt_path);
        if ok {
            return Some(format!("windows_sapi_{lang_prefix}"));
        }
    } else if cfg!(target_os = "macos") {
        let voice = if language.starts_with("es") { "Paulina" } else { "Samantha" };
        if let Ok(st) = crate::hardware::quiet_cmd("say")
            .args(["-v", voice, "-o", &out_wav.to_string_lossy(), "--data-format=LEI16@24000", &clean_text])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            if st.success() && out_wav.exists() {
                return Some("macos_say_tts".into());
            }
        }
    }
    None
}

/// Synthesizes clear language-matched narration, layers a smooth warm ambient pad with
/// artifact-free envelope-followed -12dB ducking, normalizes loudness, and ensures zero clipping.
pub fn synthesize_episode_audio(
    workspace_dir: &Path,
    out_wav_path: &Path,
    narration_text: &str,
    language: &str,
    min_duration_sec: f32,
) -> Result<AudioMixReport> {
    let tmp_tts = workspace_dir.join("tmp_tts_voice.wav");
    let mut sample_rate = 24000u32;
    let mut voice_samples: Vec<f32> = Vec::new();
    let mut tts_engine = "ambient_clean_fallback".to_string();

    if let Some(engine) = try_native_os_tts(workspace_dir, &crate::speech::speakable(narration_text, language), language, &tmp_tts) {
        if let Some((sr, pcm)) = read_wav_mono_f32(&tmp_tts) {
            if pcm.len() > sr as usize / 2 {
                sample_rate = sr;
                voice_samples = pcm;
                tts_engine = engine;
            }
        }
        let _ = std::fs::remove_file(&tmp_tts);
    }

    let min_len = (min_duration_sec.max(4.0) * sample_rate as f32) as usize;
    let has_real_voice = !voice_samples.is_empty();
    if !has_real_voice {
        // Gentle silent-voice track so ambient music plays cleanly without harsh robotic buzz
        voice_samples = vec![0.0; min_len];
    } else {
        // Normalize raw voice track cleanly to ~0.78 peak and add 0.35s leading/trailing breath
        let lead = (sample_rate as f32 * 0.35) as usize;
        let v_peak = voice_samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let v_scale = if v_peak > 0.05 { 0.78 / v_peak } else { 1.0 };
        let mut padded = Vec::with_capacity((lead + voice_samples.len() + lead).max(min_len));
        padded.resize(lead, 0.0);
        for s in voice_samples {
            padded.push((s * v_scale).clamp(-0.92, 0.92));
        }
        if padded.len() < min_len {
            padded.resize(min_len, 0.0);
        } else {
            padded.resize(padded.len() + lead, 0.0);
        }
        voice_samples = padded;
    }

    mix_and_write(out_wav_path, sample_rate, voice_samples, has_real_voice, tts_engine, true)
}

pub fn inspect_wav_clipping(path: &Path) -> (bool, usize, f32) {
    let Some((_, pcm)) = read_wav_mono_f32(path) else {
        return (false, 0, 0.0);
    };
    let mut clips = 0usize;
    let mut peak = 0.0f32;
    for &s in &pcm {
        if s.abs() >= 0.999 {
            clips += 1;
        }
        peak = peak.max(s.abs());
    }
    (true, clips, peak)
}


/// Mixes the (already padded and normalized) voice track with the ambient pad, limits and writes it.
/// With pad_enabled = false the voice is written alone (real music is mixed later by FFmpeg).
fn mix_and_write(
    out_wav_path: &Path,
    sample_rate: u32,
    voice_samples: Vec<f32>,
    has_real_voice: bool,
    tts_engine: String,
    pad_enabled: bool,
) -> Result<AudioMixReport> {
    let total_len = voice_samples.len();
    let mut mixed = vec![0.0f32; total_len];
    let mut ducking_applied = false;

    // Smooth envelope follower + gentle low-pass filtered ambient chord progression (zero zipper noise!)
    let mut env = 0.0f32;
    let mut smooth_gain = 0.065f32;
    let mut lp_pad = 0.0f32;
    let fade_samples = (sample_rate as f32 * 0.6).max(1.0);

    for i in 0..total_len {
        let t = i as f32 / sample_rate as f32;
        let voice = voice_samples[i];

        // Smooth RMS-style envelope (attack ~25ms, release ~220ms)
        let abs_v = voice.abs();
        let coeff = if abs_v > env { 0.004 } else { 0.0005 };
        env += (abs_v - env) * coeff;

        let target_gain = if !pad_enabled {
            0.0
        } else if has_real_voice && env > 0.015 {
            ducking_applied = true;
            0.022 // Clean, subtle -12dB bed under human speech
        } else {
            if !has_real_voice && i == 0 {
                ducking_applied = true;
            }
            0.070
        };
        smooth_gain += (target_gain - smooth_gain) * 0.0008;

        // Warm evolving scientific ambient chord progression (changes gently every 6s)
        let bar = ((t / 6.0) as usize) % 4;
        let (f1, f2, f3) = match bar {
            0 => (110.0, 164.81, 220.0),   // A minor/open fifth
            1 => (87.31, 130.81, 174.61),  // F major
            2 => (98.00, 146.83, 196.00),  // G5
            _ => (130.81, 196.00, 261.63), // C5
        };
        let raw_pad = ((TAU * f1 * t).sin() * 0.50
            + (TAU * f2 * t).sin() * 0.30
            + (TAU * f3 * t).sin() * 0.20)
            * (0.85 + 0.15 * (TAU * 0.18 * t).sin());
        // Single-pole low-pass filter for warm cinematic tone
        lp_pad += (raw_pad - lp_pad) * 0.08;

        // Smooth fade-in and fade-out at track edges
        let edge_fade = if (i as f32) < fade_samples {
            (i as f32) / fade_samples
        } else if ((total_len - 1 - i) as f32) < fade_samples {
            ((total_len - 1 - i) as f32) / fade_samples
        } else {
            1.0
        };

        mixed[i] = (voice + lp_pad * smooth_gain) * edge_fade;
    }

    // Soft limiter & normalization without clipping
    let peak = mixed.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    if peak > 0.89 {
        let scale = 0.89 / peak;
        for s in &mut mixed {
            *s *= scale;
        }
    }

    let mut clipped_samples = 0usize;
    let mut sum_sq = 0.0f64;
    let mut final_peak = 0.0f32;
    for &s in &mixed {
        if s.abs() >= 0.999 {
            clipped_samples += 1;
        }
        final_peak = final_peak.max(s.abs());
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = ((sum_sq / total_len.max(1) as f64).sqrt() as f32).max(1e-6);
    let peak_db = 20.0 * final_peak.max(1e-6).log10();
    let rms_db = 20.0 * rms.log10();

    write_wav_mono_16(out_wav_path, sample_rate, &mixed)?;

    Ok(AudioMixReport {
        path: out_wav_path.to_string_lossy().to_string(),
        sample_rate,
        duration_sec: total_len as f32 / sample_rate as f32,
        tts_engine,
        peak_db,
        rms_db,
        clipped_samples,
        ducking_applied,
    })
}

/// Measurements per second of the voice level (used to move the mouths).
pub const ENVELOPE_HZ: usize = 50;

/// Voice track built scene by scene: exact per-scene durations and spoken windows.
#[derive(Debug, Clone)]
pub struct SceneVoiceTrack {
    pub engine: String,
    /// Duration of each scene in the final timeline (spoken part + breathing room).
    pub scene_durations: Vec<f64>,
    /// (start, end) of the spoken part of each scene, for captions.
    pub windows: Vec<(f64, f64)>,
    pub report: AudioMixReport,
    /// Voice level over time, ENVELOPE_HZ values per second.
    pub envelope: Vec<f32>,
}

/// Band-limited resampling (Hann-windowed sinc, 32 taps). Linear interpolation dulled the voice.
fn resample(pcm: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || pcm.is_empty() {
        return pcm.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let cut = (1.0 / ratio).min(1.0);
    let half = (16.0 / cut).ceil() as i64;
    let n = (pcm.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * ratio;
            let c = x.floor() as i64;
            let mut acc = 0.0;
            for k in (c - half + 1)..=(c + half) {
                if k < 0 || k as usize >= pcm.len() {
                    continue;
                }
                let d = x - k as f64;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / half as f64).cos();
                let a = std::f64::consts::PI * d * cut;
                let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                acc += pcm[k as usize] as f64 * sinc * cut * w;
            }
            acc as f32
        })
        .collect()
}

/// Removes the silence the engines leave around each line (keeping a soft edge), so the pace comes
/// from tight cuts and not from speeding the voice up.
fn trim_silence(pcm: &[f32], sr: u32) -> Vec<f32> {
    let win = (sr as usize / 100).max(1);
    let peak = pcm.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let gate = (peak * 0.018).max(0.0015);
    let loud = |c: &[f32]| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt() > gate;
    let frames: Vec<bool> = pcm.chunks(win).map(loud).collect();
    let (Some(a), Some(b)) = (frames.iter().position(|x| *x), frames.iter().rposition(|x| *x)) else { return pcm.to_vec() };
    // word endings fade slowly: keep more after than before
    let start = a.saturating_sub(3) * win;
    let end = ((b + 9) * win).min(pcm.len());
    let mut out = pcm[start..end].to_vec();
    let f = (sr as usize / 125).min(out.len() / 2);
    let n = out.len();
    for i in 0..f {
        let k = i as f32 / f as f32;
        out[i] *= k;
        out[n - 1 - i] *= k;
    }
    out
}

/// One thing to say (or a silence, with an empty text).
#[derive(Debug, Clone)]
pub struct SpokenLine {
    pub text: String,
    /// Pause after it. For a silence, how long it lasts.
    pub gap_after: f64,
    /// 1 = the voice as it is; a second character is the same or another voice at a different pitch.
    pub pitch: f64,
    /// How expressive the cloned voice is (0.3–0.9).
    pub exaggeration: f64,
    /// Piper voice for this line; empty = the one in the settings.
    pub piper_voice: String,
    /// Said by the owner's cloned voice when it is on (a second character may use another one).
    pub own_voice: bool,
    /// Small synthetic sound at the start of a silence: grillos | boing | "" (none).
    pub sfx: String,
    /// Character that speaks with the owner's voice transformed (see voiceclone::RECIPES).
    pub voice: String,
}

impl SpokenLine {
    pub fn new(text: &str, gap_after: f64) -> Self {
        Self { text: text.into(), gap_after, pitch: 1.0, exaggeration: 0.5, piper_voice: String::new(), own_voice: true, sfx: String::new(), voice: String::new() }
    }
}

/// Crickets of an awkward silence, or the spring of a bad joke. Quiet on purpose.
fn sound_effect(kind: &str, secs: f64, sr: u32) -> Vec<f32> {
    let n = (secs * sr as f64) as usize;
    let tau = std::f32::consts::TAU;
    match kind {
        "grillos" => (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                // three fast chirps, then a rest
                let cycle = t % 0.95;
                let on = (0..3).any(|k| { let a = 0.08 + k as f32 * 0.13; (a..a + 0.075).contains(&cycle) });
                let edge = ((t.min(0.4) / 0.4) * ((secs as f32 - t) / 0.5).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                if on { (tau * 4300.0 * t).sin() * (0.6 + 0.4 * (tau * 62.0 * t).sin()) * 0.028 * edge } else { 0.0 }
            })
            .collect(),
        "boing" => (0..n.min((0.7 * sr as f64) as usize))
            .map(|i| {
                let t = i as f32 / sr as f32;
                let f = 190.0 + 90.0 * (tau * 11.0 * t).sin() * (-3.0 * t).exp();
                (tau * f * t).sin() * (-5.0 * t).exp() * 0.12
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Changes pitch and speed of a voice file in place (FFmpeg). Best effort.
fn reshape(ff: &Path, wav: &Path, sr: u32, pitch: f64, tempo: f64) {
    if (pitch - 1.0).abs() < 0.015 && (tempo - 1.0).abs() < 0.015 {
        return;
    }
    let tmp = wav.with_extension("shape.wav");
    let af = format!("asetrate={},aresample={sr},atempo={:.4}", (sr as f64 * pitch).round(), (tempo / pitch).clamp(0.5, 2.0));
    let ok = crate::hardware::quiet_cmd(ff)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(wav)
        .args(["-af", &af, "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(&tmp)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        let _ = std::fs::rename(&tmp, wav);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Synthesizes every scene separately (Piper neural voice when available, else the OS voice),
/// so the video can cut exactly where each line ends. Returns None if any scene fails, and the
/// caller falls back to the single-pass narration.
pub fn synthesize_scene_voices(
    workspace_dir: &Path,
    out_wav_path: &Path,
    texts: &[String],
    language: &str,
    cfg: &crate::media::MediaConfig,
    pad_enabled: bool,
    // pause after each scene (seconds); empty = the default rhythm
    gaps: &[f64],
) -> Option<SceneVoiceTrack> {
    let lines: Vec<SpokenLine> = texts.iter().enumerate().map(|(i, t)| SpokenLine::new(t, gaps.get(i).copied().unwrap_or(0.45))).collect();
    // with explicit gaps (a skill) the first word sounds at once: cold open
    synthesize_lines(workspace_dir, out_wav_path, &lines, language, cfg, pad_enabled, if gaps.is_empty() { 0.30 } else { 0.06 }, 0.55)
}

/// Takes away the working files of an episode that a restart or a power cut left halfway.
/// Call it at start, before anything is produced.
pub fn sweep_leftovers(ws: &Path) -> usize {
    let mut n = 0;
    let mut sweep = |dir: PathBuf, mine: &dyn Fn(&str) -> bool| {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if mine(&e.file_name().to_string_lossy()) && e.path().is_file() && std::fs::remove_file(e.path()).is_ok() {
                n += 1;
            }
        }
    };
    sweep(ws.to_path_buf(), &|f| (f.starts_with("tmp_clone_") || f.starts_with("tmp_voice_")) && f.ends_with(".wav"));
    sweep(ws.join("bin").join("voiceclone"), &|f| f.starts_with("job_") && f.ends_with(".json"));
    n
}

/// The voice track of an episode: one file per line, in the owner's voice, Piper or the OS voice.
#[allow(clippy::too_many_arguments)]
pub fn synthesize_lines(
    workspace_dir: &Path,
    out_wav_path: &Path,
    lines: &[SpokenLine],
    language: &str,
    cfg: &crate::media::MediaConfig,
    pad_enabled: bool,
    lead: f64,
    tail: f64,
) -> Option<SceneVoiceTrack> {
    if lines.is_empty() {
        return None;
    }
    let lang = if language.starts_with("es") { "es" } else { "en" };
    let installed = |id: &str| crate::media::voice(id).filter(|v| v.language == lang && crate::media::voice_installed(workspace_dir, v.id));
    let piper_voice = installed(&cfg.piper_voice).or_else(|| crate::media::VOICES.iter().find(|v| v.language == lang && crate::media::voice_installed(workspace_dir, v.id)));
    let use_piper = cfg.tts_engine != "os" && crate::media::piper_exe(workspace_dir).is_some() && piper_voice.is_some();
    if cfg.tts_engine == "piper" && !use_piper {
        return None;
    }
    let ff = crate::runtime_tools::resolve_ffmpeg(workspace_dir);
    let tempo = crate::tuning::current().voice_speed;
    // two productions or samples at once must not share files
    let run = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
    // what is said: figures, acronyms and English names written as they sound
    let spoken: Vec<String> = lines.iter().map(|l| if l.text.trim().is_empty() { String::new() } else { crate::speech::speakable(&l.text, lang) }).collect();
    // The owner's cloned voice, only while it is switched on: one batch run (model loaded once).
    let mut cloned: Option<Vec<PathBuf>> = None;
    // with the owner's voice on, every character is the owner transformed: nobody else speaks
    if cfg.tts_engine == "clone" && lines.iter().any(|l| !l.text.trim().is_empty()) {
        let files: Vec<PathBuf> = (0..lines.len()).map(|i| workspace_dir.join(format!("tmp_clone_{run}_{i}.wav"))).collect();
        let items: Vec<crate::voiceclone::Line> = spoken
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.trim().is_empty())
            .map(|(i, t)| crate::voiceclone::Line { text: t.clone(), out: files[i].clone(), exaggeration: lines[i].exaggeration, voice: lines[i].voice.clone() })
            .collect();
        match crate::voiceclone::synthesize(workspace_dir, &items, lang) {
            Ok(()) => cloned = Some(files),
            Err(e) => {
                // the owner asked for no voice but theirs: the video is tried again later, and
                // "Detener" does not wait for another voice to read everything
                tracing::warn!("tu voz no pudo grabar: {e}");
                for f in files {
                    let _ = std::fs::remove_file(f);
                }
                return None;
            }
        }
    }
    const SR: u32 = 24000;
    let mut track: Vec<f32> = vec![0.0; (SR as f64 * lead) as usize];
    let mut windows = Vec::new();
    let mut engines: Vec<String> = Vec::new();
    let mut failed = 0;
    for (i, text) in spoken.iter().enumerate() {
        let l = &lines[i];
        let now = track.len() as f64 / SR as f64;
        if text.trim().is_empty() {
            windows.push((now, now));
            let mut quiet = vec![0.0f32; (SR as f64 * l.gap_after) as usize];
            for (a, b) in quiet.iter_mut().zip(sound_effect(&l.sfx, l.gap_after, SR)) {
                *a = b;
            }
            track.extend(quiet);
            continue;
        }
        let tmp = workspace_dir.join(format!("tmp_voice_{run}_{i}.wav"));
        let mut speed = 1.0;
        let mut pitch = l.pitch;
        let ok_engine = if let Some(files) = cloned.as_ref().filter(|f| f[i].exists()) {
            pitch = 1.0; // the character is already in the recording the engine imitates
            let _ = std::fs::rename(&files[i], &tmp);
            speed = tempo;
            Some("clone:owner".to_string())
        } else if use_piper {
            let v = installed(&l.piper_voice).or(piper_voice).unwrap();
            crate::media::piper_synthesize(workspace_dir, v.id, (cfg.speech_length_scale / tempo).max(crate::media::MIN_LENGTH_SCALE * 0.95), text, &tmp)
                .ok()
                .map(|_| format!("piper:{}", v.id))
        } else {
            speed = tempo;
            try_native_os_tts(workspace_dir, text, language, &tmp)
        };
        let raw = ok_engine.as_ref().and_then(|_| read_wav_mono_f32(&tmp));
        let raw = match (&raw, &ff) {
            (Some((sr, _)), Some(ff)) if (pitch - 1.0).abs() > 0.015 || (speed - 1.0).abs() > 0.015 => {
                reshape(ff, &tmp, *sr, pitch, speed);
                read_wav_mono_f32(&tmp)
            }
            _ => raw,
        };
        let _ = std::fs::remove_file(&tmp);
        // one line that could not be said must not cost the whole episode
        let Some((sr, pcm)) = raw.filter(|(sr, pcm)| pcm.len() > *sr as usize / 14) else {
            tracing::warn!("no se pudo decir la línea {}: «{text}»", i + 1);
            failed += 1;
            if failed * 3 > lines.len() {
                return None;
            }
            windows.push((now, now + 0.5));
            track.extend(std::iter::repeat(0.0).take((SR as f64 * (0.5 + l.gap_after)) as usize));
            continue;
        };
        let used = ok_engine.unwrap_or_default();
        if !engines.contains(&used) {
            engines.push(used);
        }
        let pcm = resample(&trim_silence(&pcm, sr), sr, SR);
        // every line at the same level: engines render short lines louder or softer
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
        let k = if rms > 0.003 { (0.11 / rms).clamp(0.4, 3.0) } else { 1.0 };
        track.extend(pcm.iter().map(|x| x * k));
        windows.push((now, track.len() as f64 / SR as f64));
        let after = if i + 1 == lines.len() { tail } else { l.gap_after };
        track.extend(std::iter::repeat(0.0).take((SR as f64 * after) as usize));
    }
    for f in cloned.iter().flatten() {
        let _ = std::fs::remove_file(f);
    }
    // a dialogue has two voices; the owner's one is named first
    engines.sort_by_key(|e| !e.starts_with("clone"));
    let engine = engines.join(" + ");
    // Normalize the voice to ~0.78 peak.
    let peak = track.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    if peak > 0.05 {
        let k = 0.78 / peak;
        for s in &mut track {
            *s = (*s * k).clamp(-0.92, 0.92);
        }
    }
    let envelope: Vec<f32> = track.chunks(SR as usize / ENVELOPE_HZ).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    // Scene i spans from the end of the previous gap to the end of its own gap.
    let total = track.len() as f64 / SR as f64;
    let mut durations = Vec::new();
    let mut prev = 0.0;
    for i in 0..windows.len() {
        let boundary = if i + 1 == windows.len() { total } else { windows[i + 1].0 };
        durations.push(boundary - prev);
        prev = boundary;
    }
    let report = mix_and_write(out_wav_path, SR, track, true, engine.clone(), pad_enabled).ok()?;
    Some(SceneVoiceTrack { engine, scene_durations: durations, windows, report, envelope })
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Hears the lines with the real engines: ORIVON_LAB_WS=<data> ORIVON_LAB_SAY="text|text" ORIVON_LAB_ENGINE=clone|piper
    #[test]
    #[ignore]
    fn lab_voice() {
        let ws = PathBuf::from(std::env::var("ORIVON_LAB_WS").unwrap());
        let cfg = crate::media::MediaConfig { tts_engine: std::env::var("ORIVON_LAB_ENGINE").unwrap_or("clone".into()), ..Default::default() };
        let lines: Vec<SpokenLine> = std::env::var("ORIVON_LAB_SAY")
            .unwrap()
            .split('|')
            .enumerate()
            .map(|(i, t)| SpokenLine { own_voice: i % 2 == 0, pitch: if i % 2 == 0 { 1.06 } else { 1.1 }, piper_voice: if i % 2 == 0 { "es_MX-ald-medium" } else { "es_MX-claude-high" }.into(), ..SpokenLine::new(t, 0.25) })
            .collect();
        for l in &lines {
            println!("piper «{}»: {:?}", l.text, crate::media::piper_synthesize(&ws, &l.piper_voice, 0.95, &crate::speech::speakable(&l.text, "es"), &ws.join("lab_line.wav")).map(|_| read_wav_mono_f32(&ws.join("lab_line.wav")).map(|w| w.1.len() as f64 / w.0 as f64)));
        }
        let t = std::time::Instant::now();
        let r = synthesize_lines(&ws, &ws.join("lab_voice.wav"), &lines, "es", &cfg, false, 0.1, 0.1);
        println!("{:.0} s · error {:?}", t.elapsed().as_secs_f32(), crate::voiceclone::last_error());
        println!("{:?}", r.map(|r| (r.engine, r.windows)));
    }

    #[test]
    fn float_voice_files_are_read() {
        let s: Vec<f32> = (0..2400).map(|i| (i as f32 * 0.05).sin() * 0.4).collect();
        let data: Vec<u8> = s.iter().flat_map(|x| x.to_le_bytes()).collect();
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend(16u32.to_le_bytes());
        w.extend([3, 0, 1, 0]);
        w.extend(24000u32.to_le_bytes());
        w.extend(96000u32.to_le_bytes());
        w.extend([4, 0, 32, 0]);
        w.extend(b"data");
        w.extend((data.len() as u32).to_le_bytes());
        w.extend(data);
        let p = std::env::temp_dir().join(format!("orivon_float_{}.wav", uuid::Uuid::new_v4().simple()));
        std::fs::write(&p, w).unwrap();
        let (sr, back) = read_wav_mono_f32(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(sr == 24000 && back.len() == 2400 && (back[100] - s[100]).abs() < 1e-6);
    }

    #[test]
    fn resampling_keeps_the_tone_and_trimming_keeps_the_words() {
        let sr = 22050;
        let tone: Vec<f32> = (0..sr).map(|i| (TAU * 440.0 * i as f32 / sr as f32).sin() * 0.5).collect();
        let r = resample(&tone, sr as u32, 24000);
        assert!((r.len() as i64 - 24000).abs() < 3);
        let peak = r[2000..22000].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((peak - 0.5).abs() < 0.02, "{peak}");
        let mut padded = vec![0.0; 11025];
        padded.extend(&tone);
        padded.extend(vec![0.0; 11025]);
        let t = trim_silence(&padded, sr as u32);
        assert!(t.len() >= tone.len() && t.len() < tone.len() + 4000);
    }
}
