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
    let client = reqwest::Client::builder()
        // A cold 7B model load (e.g. right after image generation freed the GPU) can take a while.
        .timeout(Duration::from_secs(180))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    if preferred_provider == "ollama" {
        let body = serde_json::json!({
            "model": model,
            "stream": false,
            "options": { "num_gpu": 99 },
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ]
        });
        if let Ok(resp) = client.post("http://127.0.0.1:11434/api/chat").json(&body).send().await {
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
