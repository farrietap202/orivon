use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmResponse {
    pub provider: String,
    pub model: String,
    pub content: String,
    pub live_daemon_used: bool,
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
        .timeout(Duration::from_secs(30))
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
