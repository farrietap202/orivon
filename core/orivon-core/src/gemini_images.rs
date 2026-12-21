use crate::db::DbPool;
use crate::learning::{self, LearningTier};
use crate::local_llm;
use crate::security;
use crate::vault;
use crate::vector_store;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_GEMINI_IMAGE_MODEL: &str = "gemini-3.1-flash-lite-image";
pub const DEFAULT_GEMINI_BRAIN_MODEL: &str = "gemini-3.1-flash-lite";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiImageConfig {
    pub enabled: bool,
    pub model: String,
    pub api_key_set: bool,
    #[serde(default)]
    pub brain_enabled: bool,
    #[serde(default = "default_brain_model")]
    pub brain_model: String,
    #[serde(default)]
    pub learned_rules_count: usize,
}

fn default_brain_model() -> String {
    DEFAULT_GEMINI_BRAIN_MODEL.into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiImageOutcome {
    pub used_gemini: bool,
    pub model: String,
    pub output_path: Option<String>,
    pub bytes_written: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeminiBrainOutcome {
    pub used_gemini: bool,
    pub provider: String,
    pub model: String,
    pub content: String,
    pub saved_learning_id: Option<String>,
    pub learned_memories_applied: usize,
    pub reason: String,
}

fn count_gemini_learnings(db: &DbPool) -> usize {
    learning::list_learnings(db)
        .map(|list| {
            list.into_iter()
                .filter(|l| l.origin.to_lowercase().contains("gemini"))
                .count()
        })
        .unwrap_or(0)
}

pub fn get_config(db: &DbPool, workspace_dir: &Path) -> GeminiImageConfig {
    let (enabled, model, brain_enabled, brain_model) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT gemini_image_enabled, gemini_image_model, gemini_brain_enabled, gemini_brain_model FROM company_state WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i32>(0)? != 0,
                    r.get::<_, String>(1)?,
                    r.get::<_, i32>(2)? != 0,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .unwrap_or_else(|_| {
            (
                false,
                DEFAULT_GEMINI_IMAGE_MODEL.into(),
                false,
                DEFAULT_GEMINI_BRAIN_MODEL.into(),
            )
        })
    };
    let api_key_set = vault::has_secret(workspace_dir, "gemini_api_key")
        || std::env::var("GEMINI_API_KEY")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    GeminiImageConfig {
        enabled,
        model,
        api_key_set,
        brain_enabled,
        brain_model,
        learned_rules_count: count_gemini_learnings(db),
    }
}

pub fn set_config(
    db: &DbPool,
    workspace_dir: &Path,
    enabled: bool,
    model: Option<&str>,
    api_key: Option<&str>,
    actor: &str,
) -> Result<GeminiImageConfig> {
    let prev = get_config(db, workspace_dir);
    set_full_config(
        db,
        workspace_dir,
        enabled,
        model.or(Some(prev.model.as_str())),
        Some(prev.brain_enabled),
        Some(prev.brain_model.as_str()),
        api_key,
        actor,
    )
}

pub fn set_full_config(
    db: &DbPool,
    workspace_dir: &Path,
    enabled: bool,
    model: Option<&str>,
    brain_enabled: Option<bool>,
    brain_model: Option<&str>,
    api_key: Option<&str>,
    actor: &str,
) -> Result<GeminiImageConfig> {
    let prev = get_config(db, workspace_dir);
    let clean_model = model
        .map(|m| m.trim())
        .filter(|m| !m.is_empty())
        .unwrap_or(prev.model.as_str())
        .to_string();
    let final_brain_enabled = brain_enabled.unwrap_or(prev.brain_enabled);
    let clean_brain_model = brain_model
        .map(|m| m.trim())
        .filter(|m| !m.is_empty())
        .unwrap_or(prev.brain_model.as_str())
        .to_string();

    if let Some(key) = api_key {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            vault::store_secret(workspace_dir, "gemini_api_key", trimmed)?;
        }
    }

    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state
             SET gemini_image_enabled = ?1,
                 gemini_image_model = ?2,
                 gemini_brain_enabled = ?3,
                 gemini_brain_model = ?4,
                 updated_at = ?5
             WHERE id = 1",
            rusqlite::params![
                enabled as i32,
                &clean_model,
                final_brain_enabled as i32,
                &clean_brain_model,
                Utc::now().to_rfc3339()
            ],
        )?;
    }

    security::record_audit(
        db,
        actor,
        "set_gemini_config",
        &format!("img:{clean_model}|brain:{clean_brain_model}"),
        true,
        &format!(
            "Gemini Images={} | Gemini Brain={}",
            if enabled { "ON" } else { "OFF" },
            if final_brain_enabled { "ON" } else { "OFF" }
        ),
    )?;
    Ok(get_config(db, workspace_dir))
}

fn read_gemini_key(workspace_dir: &Path) -> Option<String> {
    vault::get_secret(workspace_dir, "gemini_api_key").or_else(|| {
        std::env::var("GEMINI_API_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
    })
}

fn extract_google_error_message(body_text: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body_text).ok()?;
    val.pointer("/error/message")
        .and_then(|v| v.as_str())
        .map(|s| s.chars().take(220).collect())
}

async fn discover_gemini_models(client: &reqwest::Client, api_key: &str, want_image: bool) -> Vec<String> {
    let url = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=100";
    let Ok(resp) = client.get(url).header("x-goog-api-key", api_key).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<serde_json::Value>().await else {
        return Vec::new();
    };
    let Some(models) = json.get("models").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for m in models {
        let Some(name) = m.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let short = name.strip_prefix("models/").unwrap_or(name);
        let low = short.to_lowercase();
        let methods: Vec<&str> = m
            .get("supportedGenerationMethods")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();

        if want_image {
            let is_img = (low.contains("image") && methods.contains(&"generateContent"))
                || (low.contains("imagen") && (methods.contains(&"predict") || methods.contains(&"generateImages")));
            if is_img {
                found.push(short.to_string());
            }
        } else if low.starts_with("gemini-") && !low.contains("image") && !low.contains("tts") && !low.contains("embedding") && methods.contains(&"generateContent") {
            found.push(short.to_string());
        }
    }
    found
}

async fn try_image_model(
    client: &reqwest::Client,
    api_key: &str,
    model: &str,
    prompt: &str,
    aspect_ratio: &str,
) -> std::result::Result<Vec<u8>, (u16, String)> {
    let is_imagen = model.to_lowercase().starts_with("imagen");
    let (url, body) = if is_imagen {
        (
            format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:predict"),
            serde_json::json!({
                "instances": [{"prompt": prompt}],
                "parameters": {"sampleCount": 1, "aspectRatio": aspect_ratio}
            }),
        )
    } else {
        (
            format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"),
            serde_json::json!({
                "contents": [{"parts": [{"text": format!("{prompt}. Aspect ratio: {aspect_ratio}.")}]}],
                "generationConfig": {"responseModalities": ["IMAGE", "TEXT"]}
            }),
        )
    };

    let resp = client
        .post(&url)
        .header("x-goog-api-key", api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| (0u16, format!("Error de red llamando a Gemini ({model}): {e}")))?;

    let status = resp.status();
    let status_u16 = status.as_u16();
    let raw_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = extract_google_error_message(&raw_text).unwrap_or_else(|| status.to_string());
        return Err((status_u16, format!("HTTP {status_u16} ({model}): {detail}")));
    }

    let json: serde_json::Value = serde_json::from_str(&raw_text)
        .map_err(|e| (status_u16, format!("JSON inválido de Gemini ({model}): {e}")))?;

    let b64_opt = if is_imagen {
        json.pointer("/predictions/0/bytesBase64Encoded")
            .and_then(|v| v.as_str())
    } else {
        json.pointer("/candidates/0/content/parts")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find_map(|p| {
                    p.pointer("/inlineData/data")
                        .or_else(|| p.pointer("/inline_data/data"))
                        .and_then(|d| d.as_str())
                })
            })
    };

    let Some(b64) = b64_opt else {
        return Err((status_u16, format!("El modelo {model} no devolvió bytes de imagen")));
    };

    vault::base64_decode(b64)
        .ok_or_else(|| (status_u16, format!("No se pudo decodificar imagen base64 de {model}")))
}

/// Generates an image via official Google Generative Language API ONLY when enabled by the owner.
/// Automatically cascades across active models and falls back cleanly on any failure.
/// Gemini pictures are switched on and there is a key to use them.
pub fn images_enabled(db: &DbPool, ws: &Path) -> bool {
    get_config(db, ws).enabled && read_gemini_key(ws).is_some()
}

pub async fn generate_image_if_enabled(
    db: &DbPool,
    workspace_dir: &Path,
    prompt: &str,
    aspect_ratio: &str,
    out_path: &Path,
) -> GeminiImageOutcome {
    if security::is_emergency_stop(db).unwrap_or(false) {
        return GeminiImageOutcome {
            used_gemini: false,
            model: DEFAULT_GEMINI_IMAGE_MODEL.into(),
            output_path: None,
            bytes_written: 0,
            reason: "Bloqueado: Parada de Emergencia Global activa".into(),
        };
    }

    let cfg = get_config(db, workspace_dir);
    if !cfg.enabled {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "Gemini Image Generation está desactivado por defecto; usando render local".into(),
        };
    }

    let Some(api_key) = read_gemini_key(workspace_dir) else {
        return GeminiImageOutcome {
            used_gemini: false,
            model: cfg.model,
            output_path: None,
            bytes_written: 0,
            reason: "Clave API de Gemini no guardada en Bóveda OS; usando render local".into(),
        };
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut candidates = vec![
        cfg.model.clone(),
        "gemini-3.1-flash-lite-image".into(),
        "gemini-2.5-flash-image".into(),
        "imagen-4.0-generate-001".into(),
    ];
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|m| !m.trim().is_empty() && seen.insert(m.clone()));

    let mut last_err = String::new();
    let mut saw_not_found = false;
    let mut saw_quota = false;

    for cand in &candidates {
        match try_image_model(&client, api_key.trim(), cand, prompt, aspect_ratio).await {
            Ok(bytes) => {
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(out_path, &bytes) {
                    return GeminiImageOutcome {
                        used_gemini: false,
                        model: cand.clone(),
                        output_path: None,
                        bytes_written: 0,
                        reason: format!("Error escribiendo imagen: {e}"),
                    };
                }
                if cand != &cfg.model {
                    let _ = set_full_config(
                        db,
                        workspace_dir,
                        cfg.enabled,
                        Some(cand),
                        Some(cfg.brain_enabled),
                        Some(&cfg.brain_model),
                        None,
                        "gemini_auto_route",
                    );
                }
                let _ = security::record_audit(
                    db,
                    "image_generator",
                    "gemini_image_generate",
                    cand,
                    true,
                    &format!("Generados {} bytes", bytes.len()),
                );
                return GeminiImageOutcome {
                    used_gemini: true,
                    model: cand.clone(),
                    output_path: Some(out_path.to_string_lossy().to_string()),
                    bytes_written: bytes.len(),
                    reason: format!("Imagen generada con éxito vía Google Gemini ({cand})"),
                };
            }
            Err((code, msg)) => {
                last_err = msg;
                if code == 404 {
                    saw_not_found = true;
                    continue;
                }
                if code == 429 {
                    saw_quota = true;
                    continue;
                }
                if code == 401 || code == 403 {
                    break;
                }
            }
        }
    }

    // Dynamic discovery via /v1beta/models if presets returned 404 or 429
    if saw_not_found || saw_quota {
        let discovered = discover_gemini_models(&client, api_key.trim(), true).await;
        for cand in discovered.into_iter().filter(|m| !seen.contains(m)).take(3) {
            if let Ok(bytes) = try_image_model(&client, api_key.trim(), &cand, prompt, aspect_ratio).await {
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::write(out_path, &bytes).is_ok() {
                    let _ = set_full_config(
                        db,
                        workspace_dir,
                        cfg.enabled,
                        Some(&cand),
                        Some(cfg.brain_enabled),
                        Some(&cfg.brain_model),
                        None,
                        "gemini_discovery",
                    );
                    return GeminiImageOutcome {
                        used_gemini: true,
                        model: cand.clone(),
                        output_path: Some(out_path.to_string_lossy().to_string()),
                        bytes_written: bytes.len(),
                        reason: format!("Imagen generada con éxito vía modelo descubierto ({cand})"),
                    };
                }
            }
        }
    }

    // Free-Tier graceful fallback: when native raster image models return 429 quota exceeded,
    // ask Gemini 3.8 Flash (text tier) to craft a crisp 1280x720 SVG scientific illustration.
    if saw_quota || saw_not_found {
        let svg_prompt = format!(
            "Crea una ilustración científica vectorial SVG profesional en formato 16:9 (viewBox=\"0 0 1280 720\") con fondo oscuro cinematográfico (#090D16), gradientes vibrantes cian/violeta/ámbar y detalles geométricos limpios para el canal Vórtica sobre: {prompt}. Devuelve ÚNICAMENTE el código XML empezando por <svg y terminando en </svg>, sin bloques markdown."
        );
        let text_models = ["gemini-3.1-flash-lite", cfg.brain_model.as_str(), "gemini-3.5-flash-lite", "gemini-3.8-flash"];
        for tm in text_models {
            let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{tm}:generateContent");
            let body = serde_json::json!({
                "contents": [{"parts": [{"text": svg_prompt}]}],
                "generationConfig": {"temperature": 0.5, "maxOutputTokens": 2400}
            });
            if let Ok(resp) = client.post(&url).header("x-goog-api-key", api_key.trim()).json(&body).send().await {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        let txt = json
                            .pointer("/candidates/0/content/parts")
                            .and_then(|v| v.as_array())
                            .map(|arr| arr.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(""))
                            .unwrap_or_default();
                        if let (Some(s), Some(e)) = (txt.find("<svg"), txt.rfind("</svg>")) {
                            let svg = &txt[s..e + 6];
                            if let Some(parent) = out_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            if std::fs::write(out_path, svg.as_bytes()).is_ok() {
                                let _ = security::record_audit(
                                    db,
                                    "image_generator",
                                    "gemini_svg_fallback",
                                    tm,
                                    true,
                                    &format!("SVG {} bytes (Free Tier image quota 429)", svg.len()),
                                );
                                return GeminiImageOutcome {
                                    used_gemini: true,
                                    model: format!("{tm} (SVG Vectorial)"),
                                    output_path: Some(out_path.to_string_lossy().to_string()),
                                    bytes_written: svg.len(),
                                    reason: format!("Cuota gratuita (429) en imágenes rasterizadas — Gemini {tm} generó ilustración vectorial SVG real"),
                                };
                            }
                        }
                    }
                }
            }
        }
    }

    GeminiImageOutcome {
        used_gemini: false,
        model: cfg.model,
        output_path: None,
        bytes_written: 0,
        reason: format!("{last_err} — usando renderizador local de respaldo"),
    }
}

/// Optional Gemini multi-purpose Brain (scripts, hooks, strategy, QA advice).
/// When enabled: calls Gemini API and saves distilled operational rules/strategies into SQLite + local vector store.
/// When disabled: automatically retrieves past learned rules from SQLite + vector store and combines with local AI!
pub async fn consult_gemini_brain(
    db: &DbPool,
    workspace_dir: &Path,
    agent_id: &str,
    task_kind: &str,
    prompt: &str,
    save_learning: bool,
) -> GeminiBrainOutcome {
    // Always fetch relevant offline memory/rules previously learned (from Gemini or human reviews)
    let mem_hits = vector_store::search_similar(db, None, prompt, 3).unwrap_or_default();
    let learned_snippets: Vec<String> = mem_hits
        .iter()
        .map(|h| format!("[{} | {:.0}%] {}", h.namespace, h.similarity * 100.0, h.text))
        .collect();
    let learned_count = learned_snippets.len();

    if security::is_emergency_stop(db).unwrap_or(false) {
        return GeminiBrainOutcome {
            used_gemini: false,
            provider: "blocked".into(),
            model: DEFAULT_GEMINI_BRAIN_MODEL.into(),
            content: "Operación detenida por Parada de Emergencia Global.".into(),
            saved_learning_id: None,
            learned_memories_applied: 0,
            reason: "Parada de emergencia activa".into(),
        };
    }

    let cfg = get_config(db, workspace_dir);
    let api_key_opt = read_gemini_key(workspace_dir);

    if !cfg.brain_enabled || api_key_opt.is_none() {
        let context_block = if learned_snippets.is_empty() {
            String::new()
        } else {
            format!(
                "\nReglas aprendidas previamente (memoria offline):\n- {}",
                learned_snippets.join("\n- ")
            )
        };
        let local = local_llm::generate_local_reasoning(
            "ollama",
            crate::local_llm::PREFERRED_MODEL,
            &format!("Eres el agente {agent_id} de Orivon/Vórtica. Aplica las reglas aprendidas previamente.{context_block}"),
            prompt,
        )
        .await;
        let combined = if learned_snippets.is_empty() {
            local.content
        } else {
            format!(
                "{}\n\n[Memoria aprendida aplicada en modo offline ({learned_count} reglas)]:\n- {}",
                local.content,
                learned_snippets.join("\n- ")
            )
        };
        return GeminiBrainOutcome {
            used_gemini: false,
            provider: local.provider,
            model: local.model,
            content: combined,
            saved_learning_id: None,
            learned_memories_applied: learned_count,
            reason: if !cfg.brain_enabled {
                format!("Gemini Cerebro apagado — operando 100% local con {learned_count} aprendizajes guardados")
            } else {
                "Falta clave API de Gemini — operando en modo local".into()
            },
        };
    }

    let api_key = api_key_opt.unwrap();
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(35))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut candidates = vec![
        cfg.brain_model.clone(),
        "gemini-3.1-flash-lite".into(),
        "gemini-3.5-flash-lite".into(),
        "gemini-3.8-flash".into(),
        "gemini-3.7-flash".into(),
    ];
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|m| !m.trim().is_empty() && seen.insert(m.clone()));

    let sys_instruction = format!(
        "Eres consultor experto para el agente '{agent_id}' de la empresa audiovisual autónoma Vórtica (Orivon). \
         Tarea: {task_kind}. Responde en español, de forma directa y accionable. \
         Al final incluye una línea empezando por 'REGLA APRENDIBLE:' con 1 principio concreto reutilizable en futuras producciones locales."
    );

    // If initial presets fail with 404, dynamically discover active text models from user's API key
    let mut tried_discovery = false;
    let mut idx = 0usize;
    let mut last_err = String::new();
    while idx < candidates.len() {
        let cand = candidates[idx].clone();
        idx += 1;
        let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{cand}:generateContent");
        let body = serde_json::json!({
            "systemInstruction": {"parts": [{"text": sys_instruction}]},
            "contents": [{"parts": [{"text": prompt}]}],
            "generationConfig": {"temperature": 0.6, "maxOutputTokens": 600}
        });
        let resp = match client
            .post(&url)
            .header("x-goog-api-key", api_key.trim())
            .json(&body)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Error de red ({cand}): {e}");
                continue;
            }
        };
        let code = resp.status().as_u16();
        let text_raw = resp.text().await.unwrap_or_default();
        if code < 200 || code >= 300 {
            let detail = extract_google_error_message(&text_raw).unwrap_or_else(|| format!("HTTP {code}"));
            last_err = format!("HTTP {code} ({cand}): {detail}");
            if code == 401 || code == 403 {
                break;
            }
            if code == 404 && !tried_discovery && idx == candidates.len() {
                tried_discovery = true;
                let discovered = discover_gemini_models(&client, api_key.trim(), false).await;
                for d in discovered {
                    if seen.insert(d.clone()) {
                        candidates.push(d);
                    }
                }
            }
            continue;
        }
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text_raw) else {
            last_err = format!("JSON inválido desde {cand}");
            continue;
        };
        let answer = json
            .pointer("/candidates/0/content/parts")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        if answer.trim().is_empty() {
            last_err = format!("Respuesta vacía desde {cand}");
            continue;
        }

        // Persist working brain model automatically so next calls succeed on first try
        if cand != cfg.brain_model {
            let _ = set_full_config(
                db,
                workspace_dir,
                cfg.enabled,
                Some(&cfg.model),
                Some(cfg.brain_enabled),
                Some(&cand),
                None,
                "gemini_brain_auto_route",
            );
        }

        // Persist distilled operational learning so Orivon stays smarter even when Gemini is OFF
        let mut saved_id = None;
        if save_learning {
            let rule_line = answer
                .lines()
                .find(|l| l.to_uppercase().contains("REGLA APRENDIBLE"))
                .map(|l| l.trim().to_string())
                .unwrap_or_else(|| answer.chars().take(240).collect());
            if let Ok(entry) = learning::record_learning(
                db,
                LearningTier::PromptImprovement,
                task_kind,
                &format!("Lección Gemini ({task_kind})"),
                &rule_line,
                &format!("gemini_advisory:{cand}"),
                &format!("Prompt: {}", prompt.chars().take(120).collect::<String>()),
                0.86,
                &format!("agent:{agent_id}"),
                "Guardado en memoria operativa para uso futuro sin conexión",
            ) {
                let _ = vector_store::index_document(
                    db,
                    "gemini_knowledge",
                    &entry.id,
                    &format!("{task_kind}: {rule_line}"),
                );
                saved_id = Some(entry.id);
            }
        }

        let _ = security::record_audit(
            db,
            agent_id,
            "gemini_brain_consult",
            &cand,
            true,
            &format!("task={task_kind} saved_learning={}", saved_id.is_some()),
        );

        return GeminiBrainOutcome {
            used_gemini: true,
            provider: "google_gemini_official".into(),
            model: cand.clone(),
            content: answer,
            saved_learning_id: saved_id,
            learned_memories_applied: learned_count,
            reason: format!("Respondido vía Google Gemini ({cand}) y guardado en memoria de aprendizaje"),
        };
    }

    // Fallback transparently to local AI + previously learned rules
    let local = local_llm::generate_local_reasoning("ollama", crate::local_llm::PREFERRED_MODEL, &sys_instruction, prompt).await;
    GeminiBrainOutcome {
        used_gemini: false,
        provider: local.provider,
        model: local.model,
        content: local.content,
        saved_learning_id: None,
        learned_memories_applied: learned_count,
        reason: format!("{last_err} — continuando con IA local y {learned_count} aprendizajes previos"),
    }
}
