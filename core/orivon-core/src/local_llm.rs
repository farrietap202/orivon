use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmResponse {
    pub provider: String,
    pub model: String,
    pub content: String,
    pub live_daemon_used: bool,
}

static LAST_START: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Local model Orivon prefers (better Spanish and structured output); pulled automatically.
pub const PREFERRED_MODEL: &str = "qwen3.5:9b";
/// Writes better Spanish and better jokes than the 9B model in our tests, and understands the owner's
/// comments better; it needs ~8 GB of video memory. The 9B one stays as the "eyes" (it reads frames
/// more accurately) and as the only model on smaller cards.
pub const WRITER_MODEL: &str = "gemma4:12b-it-qat";
/// Older default kept as fallback while the preferred one downloads.
pub const FALLBACK_MODEL: &str = "qwen2.5:7b";

static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Waits for the local AI to be free and leaves room for `model`. Two big models do not fit in one
/// card, and Ollama can stay waiting for ever when both are asked for at once: one at a time, and
/// the other one leaves first. Keep the guard until the answer has been read.
pub(crate) async fn turn(model: &str) -> tokio::sync::MutexGuard<'static, ()> {
    let guard = TURN.lock().await;
    let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(5)).build() else { return guard };
    for wait in 0..20 {
        let Ok(r) = c.get("http://127.0.0.1:11434/api/ps").send().await else { return guard };
        let Ok(j) = r.json::<serde_json::Value>().await else { return guard };
        let others: Vec<String> = j["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str())
            .filter(|n| !shares_memory(model, n))
            .map(String::from)
            .collect();
        if others.is_empty() {
            break;
        }
        if wait == 0 {
            for name in others {
                let _ = c.post("http://127.0.0.1:11434/api/generate").json(&serde_json::json!({ "model": name, "keep_alive": 0 })).send().await;
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    guard
}

/// Two names for the same model.
fn shares_memory(wanted: &str, loaded: &str) -> bool {
    let tagless = |s: &str| s.trim_end_matches(":latest").to_lowercase();
    tagless(wanted) == tagless(loaded)
}

/// The answer got stuck: the same words or the same letters again and again. In a JSON answer each
/// text is looked at by itself.
pub fn is_broken(answer: &str) -> bool {
    fn texts(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
            serde_json::Value::Object(m) => m.values().for_each(|x| texts(x, out)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    match crate::brain::extract_json(answer) {
        Some(j) => texts(&j, &mut all),
        None => all.push(answer.to_string()),
    }
    all.iter().any(|t| stuck(t))
}

fn stuck(text: &str) -> bool {
    // laughter and a cry repeat on purpose
    let laugh = |w: &str| w.chars().all(|c| "jaehiou".contains(c));
    let words: Vec<String> = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty() && !laugh(w)).collect();
    for p in 1..=8usize {
        let mut run = 0;
        for i in p..words.len() {
            run = if words[i] == words[i - p] { run + 1 } else { 0 };
            if run >= (3 * p).max(4) {
                return true;
            }
        }
    }
    words.iter().filter(|w| !w.contains("://")).any(|w| {
        if w.chars().filter(|c| matches!(c, '.' | '_')).count() >= 6 {
            return true;
        }
        let c: Vec<char> = w.chars().collect();
        (1..=5usize).any(|p| {
            let mut run = 0;
            (p..c.len()).any(|i| {
                run = if c[i] == c[i - p] { run + 1 } else { 0 };
                run >= 14
            })
        })
    })
}

/// Models installed in Ollama (names with tags).
pub async fn installed_models() -> Vec<String> {
    let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(5)).build() else { return Vec::new() };
    let Ok(r) = c.get("http://127.0.0.1:11434/api/tags").send().await else { return Vec::new() };
    let Ok(j) = r.json::<serde_json::Value>().await else { return Vec::new() };
    j["models"].as_array().map(|a| a.iter().filter_map(|m| m["name"].as_str().map(String::from)).collect()).unwrap_or_default()
}

/// The writer model is installed and fits in the graphics card (checked at start and before producing).
static WRITER_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn writer_ready() -> bool {
    WRITER_READY.load(std::sync::atomic::Ordering::SeqCst)
}

/// Video memory the writer model needs to run entirely on the card.
pub fn writer_fits() -> bool {
    crate::hardware::detect_hardware(None).map(|h| h.vram_mb >= 11_000).unwrap_or(false)
}

/// Looks for the writer model; with `pull` it is downloaded once if the card can run it (~7 GB).
pub async fn refresh_writer(pull: bool) -> bool {
    let installed = |v: &[String]| v.iter().any(|m| m == WRITER_MODEL);
    let mut ok = installed(&installed_models().await);
    if !ok && pull && writer_fits() {
        tracing::info!("pulling {WRITER_MODEL} into Ollama");
        if let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(6 * 3600)).build() {
            let _ = c.post("http://127.0.0.1:11434/api/pull").json(&serde_json::json!({ "model": WRITER_MODEL, "stream": false })).send().await;
        }
        ok = installed(&installed_models().await);
    }
    let ok = ok && writer_fits();
    WRITER_READY.store(ok, std::sync::atomic::Ordering::SeqCst);
    ok
}

static PULLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Downloads the preferred model once if it is missing (runs in the background, ~6.6 GB).
pub async fn ensure_preferred_model() -> bool {
    if installed_models().await.iter().any(|m| m == PREFERRED_MODEL) {
        return true;
    }
    if PULLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    tracing::info!("pulling {PREFERRED_MODEL} into Ollama");
    let ok = match reqwest::Client::builder().timeout(Duration::from_secs(6 * 3600)).build() {
        Ok(c) => c
            .post("http://127.0.0.1:11434/api/pull")
            .json(&serde_json::json!({ "model": PREFERRED_MODEL, "stream": false }))
            .send()
            .await
            .map(|r| r.status().is_success())
            .unwrap_or(false),
        Err(_) => false,
    };
    PULLING.store(false, std::sync::atomic::Ordering::SeqCst);
    ok
}

/// True when the Ollama server answers on 127.0.0.1:11434.
pub async fn ollama_up() -> bool {
    let Ok(c) = reqwest::Client::builder().timeout(Duration::from_secs(2)).build() else { return false };
    matches!(c.get("http://127.0.0.1:11434/api/version").send().await, Ok(r) if r.status().is_success())
}

/// Starts Ollama when it is installed but not running (e.g. after a reboot it did not launch),
/// then waits up to ~25 s for it. On Windows the tray app is preferred because it applies the
/// owner's Ollama settings (model folder, etc.). Never starts it more than once a minute.
pub async fn ensure_ollama() -> bool {
    if ollama_up().await {
        return true;
    }
    let recently = LAST_START.lock().unwrap().map(|t| t.elapsed() < Duration::from_secs(60)).unwrap_or(false);
    if !recently {
        *LAST_START.lock().unwrap() = Some(std::time::Instant::now());
        let started = start_ollama_process();
        tracing::info!("ollama was down; start attempted: {started}");
        if !started {
            return false;
        }
    }
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if ollama_up().await {
            return true;
        }
    }
    false
}

/// Ollama must outlive Orivon and never hold Orivon's console/pipes open.
fn detached(mut c: std::process::Command) -> std::process::Command {
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c
}

fn start_ollama_process() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Ok(la) = std::env::var("LOCALAPPDATA") {
            let dir = std::path::Path::new(&la).join("Programs").join("Ollama");
            let app = dir.join("ollama app.exe");
            if app.exists() && detached(std::process::Command::new(&app)).spawn().is_ok() {
                return true;
            }
            let exe = dir.join("ollama.exe");
            if exe.exists() {
                return detached(crate::hardware::quiet_cmd(&exe)).arg("serve").spawn().is_ok();
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        if std::process::Command::new("open").args(["-a", "Ollama"]).status().map(|s| s.success()).unwrap_or(false) {
            return true;
        }
        ["/usr/local/bin/ollama", "/opt/homebrew/bin/ollama"]
            .iter()
            .find(|p| std::path::Path::new(p).exists())
            .map(|p| detached(std::process::Command::new(p)).arg("serve").spawn().is_ok())
            .unwrap_or(false)
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        detached(std::process::Command::new("ollama")).arg("serve").spawn().is_ok()
    }
}

/// Probes Ollama (`127.0.0.1:11434`) or llama.cpp (`127.0.0.1:8080`) and falls back transparently
/// to deterministic structured local synthesis when no local inference daemon is running.
pub async fn generate_local_reasoning(
    preferred_provider: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> LocalLlmResponse {
    generate_local_reasoning_opts(preferred_provider, model, system_prompt, user_prompt, false, None).await
}

/// Same as 'generate_local_reasoning'; with 'want_json' Ollama is forced into JSON mode
/// (grammar-constrained), which removes the broken JSON small models otherwise produce.
pub async fn generate_local_reasoning_opts(
    preferred_provider: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    want_json: bool,
    schema: Option<&serde_json::Value>,
) -> LocalLlmResponse {
    let t = if want_json { 0.35 } else { 0.7 };
    generate_local_reasoning_at(preferred_provider, model, system_prompt, user_prompt, want_json, schema, t).await
}

/// Same, choosing how adventurous the answer is (comedy needs more than a fact check).
#[allow(clippy::too_many_arguments)]
pub async fn generate_local_reasoning_at(
    preferred_provider: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    want_json: bool,
    schema: Option<&serde_json::Value>,
    temperature: f64,
) -> LocalLlmResponse {
    let client = reqwest::Client::builder()
        // A cold 7B model load (e.g. right after image generation freed the GPU) can take a while.
        // (a 12B one read from a hard disk, almost two minutes)
        .timeout(Duration::from_secs(420))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    if preferred_provider == "ollama" {
        // Spanish runs ~3 characters per token. Long prompts (skill + playbook + previous draft +
        // corrections) would overflow 8k and cut the answer mid-script, so grow the window then.
        let est = (system_prompt.chars().count() + user_prompt.chars().count()) / 3 + 2500;
        let num_ctx = if est <= 8192 { 8192 } else if est <= 16384 { 16384 } else { 24576 };
        let mut body = serde_json::json!({
            "model": model,
            "stream": false,
            // 8k context fits the playbook + examples; lower temperature for structured answers.
            "options": { "num_gpu": 99, "num_ctx": num_ctx, "temperature": temperature, "top_p": if temperature > 0.8 { 0.95 } else { 0.9 }, "top_k": 40,
                // Qwen ships with presence_penalty 1.5: in long Spanish texts it bans ordinary words and
                // the sentences drift into filler ("hoy mismo", "jamás nunca más"). Off on purpose.
                "presence_penalty": 0.0, "frequency_penalty": 0.0, "repeat_penalty": 1.03 },
            "keep_alive": "10m",
            // thinking models (Qwen 3.x) answer directly; ignored by models without thinking
            "think": false,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ]
        });
        if want_json {
            body["format"] = schema.cloned().unwrap_or_else(|| serde_json::json!("json"));
        }
        let _turn = turn(model).await;
        let mut sent = client.post("http://127.0.0.1:11434/api/chat").json(&body).send().await;
        // Preferred model not downloaded yet: answer with the fallback model meanwhile.
        if matches!(&sent, Ok(r) if r.status() == reqwest::StatusCode::NOT_FOUND) && model != FALLBACK_MODEL {
            body["model"] = serde_json::json!(FALLBACK_MODEL);
            sent = client.post("http://127.0.0.1:11434/api/chat").json(&body).send().await;
        }
        if let Ok(resp) = sent {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(txt) = val.pointer("/message/content").and_then(|v| v.as_str()) {
                        return LocalLlmResponse {
                            provider: "ollama".into(),
                            model: model.into(),
                            content: txt.to_string(),
                            live_daemon_used: true,
                        };
                    }
                }
            }
        }
    }

    if preferred_provider == "llama.cpp" {
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ],
            "temperature": 0.4
        });
        if let Ok(resp) = client
            .post("http://127.0.0.1:8080/v1/chat/completions")
            .json(&body)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(txt) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                        return LocalLlmResponse {
                            provider: "llama.cpp".into(),
                            model: model.into(),
                            content: txt.to_string(),
                            live_daemon_used: true,
                        };
                    }
                }
            }
        }
    }

    LocalLlmResponse {
        provider: "deterministic_local_template".into(),
        model: model.into(),
        content: format!(
            "[Offline Structured Brief | no local Ollama/llama.cpp daemon reachable] Topic: {}",
            user_prompt.chars().take(180).collect::<String>()
        ),
        live_daemon_used: false,
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    #[test]
    fn only_the_same_model_stays_loaded() {
        assert!(shares_memory("a:latest", "a"));
        assert!(shares_memory(PREFERRED_MODEL, PREFERRED_MODEL));
        assert!(!shares_memory(WRITER_MODEL, PREFERRED_MODEL));
    }

    #[test]
    fn stuck_texts_are_told_apart() {
        for bad in [
            r#"{"verdad":"La verdadera dueña es una mermaida. No, espera, perdón, perdón, perdón, perdón, perdón, perdón"}"#,
            r#"{"quiere":"Mantador_Venganza_Venganza_Venganza_Venganza_Venganza_Venganza_Venganza"}"#,
            r#"{"verdad":"las pequeñas empresas de los p.p.p.p.p.p.p.p.p.p.p.p"}"#,
            r#"{"x":"por el rudo y poderoso rudo y poderoso rudo y poderoso rudo y poderoso rudo"}"#,
            r#"{"x":"Que él es reemplazadaadaadaadaadaadaadaada"}"#,
        ] {
            assert!(is_broken(bad), "{bad}");
        }
        for good in [
            r#"{"lineas":[{"cara":"feliz","texto":"¡Jajajajajajajajaja! No, no, no. ¡Que no!"},{"cara":"feliz","texto":"Noooooo, mi amor."},{"cara":"feliz","texto":"Ja ja ja ja ja ja"}]}"#,
            "Un pingüino camina, camina y camina hasta que llega al mar. Y el mar, el mar no lo espera.",
        ] {
            assert!(!is_broken(good), "{good}");
        }
    }
}
