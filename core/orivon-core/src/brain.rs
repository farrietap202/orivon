//! Orivon "brain": one entry point (`think`) that routes each agent task to the best
//! available AI and falls back automatically when a provider is off, missing, over its
//! daily cap, or failing.
//!
//! Providers
//! - `local`       Ollama on this machine (free, always tried last as the safety net).
//! - `claude_cli`  The official Claude Code CLI in headless mode (`claude -p`), signed in with
//!                 the owner's own Claude subscription. Personal use on the owner's machine only:
//!                 Orivon never reads or stores the subscription credentials, it just runs the
//!                 owner's installed CLI. Subscription usage limits apply, so calls are capped per day.
//! - `gemini_api`  Gemini API with the owner's key (vault), optionally grounded with Google Search
//!                 for trend research.
//! - `antigravity_cli` EXPERIMENTAL, off by default. Google's Antigravity CLI (`agy -p`) signed in
//!                 with the owner's Google AI plan. Gemini CLI stopped accepting Google AI Pro logins on
//!                 2026-06-18; agy has open bugs when not run from a terminal and Google has not said
//!                 whether unattended use is allowed on consumer plans.
//! - `claude_api`  Anthropic API key (pay-as-you-go), governed by the existing token budget.
//!
//! Every call is written to `brain_calls`, which feeds the usage panel and the daily caps.
use crate::db::DbPool;
use crate::{local_llm, security, vault};
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------
// Task kinds and routing
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    /// Episode script / storyboard. Quality matters most.
    Script,
    /// Independent review of a script or output with a numeric score.
    Critic,
    /// Hooks, angles, positioning.
    Strategy,
    /// Trend and fact research (benefits from Google Search grounding).
    Research,
    /// Titles, descriptions, tags, summaries: cheap and frequent.
    Light,
}

impl TaskKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskKind::Script => "script",
            TaskKind::Critic => "critic",
            TaskKind::Strategy => "strategy",
            TaskKind::Research => "research",
            TaskKind::Light => "light",
        }
    }
    pub fn all() -> [TaskKind; 5] {
        [TaskKind::Script, TaskKind::Critic, TaskKind::Strategy, TaskKind::Research, TaskKind::Light]
    }
}

pub const PROVIDERS: [&str; 5] = ["claude_cli", "gemini_api", "antigravity_cli", "claude_api", "local"];

/// Default preference order per task. Disabled/unavailable providers are skipped; `local` is
/// always appended as the final fallback.
pub fn default_route(task: TaskKind) -> Vec<String> {
    let v: &[&str] = match task {
        TaskKind::Script => &["claude_cli", "gemini_api", "antigravity_cli", "claude_api", "local"],
        TaskKind::Critic => &["claude_cli", "gemini_api", "antigravity_cli", "claude_api", "local"],
        TaskKind::Strategy => &["claude_cli", "gemini_api", "antigravity_cli", "local"],
        TaskKind::Research => &["gemini_api", "antigravity_cli", "claude_cli", "local"],
        TaskKind::Light => &["local", "gemini_api", "antigravity_cli"],
    };
    v.iter().map(|s| s.to_string()).collect()
}

// ---------------------------------------------------------------------------------------------
// Configuration (stored as JSON in company_state.brain_config_json)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainConfig {
    pub local_model: String,

    pub claude_cli_enabled: bool,
    /// Empty = auto-detect.
    pub claude_cli_path: String,
    /// Alias understood by Claude Code: "sonnet", "opus", "haiku" (or a full model id).
    pub claude_cli_model: String,
    pub claude_cli_daily_cap: u32,

    pub gemini_api_enabled: bool,
    pub gemini_api_model: String,
    pub gemini_api_daily_cap: u32,
    /// Ground Research tasks with Google Search results.
    pub gemini_search_grounding: bool,

    pub antigravity_cli_enabled: bool,
    pub antigravity_cli_path: String,
    pub antigravity_cli_model: String,
    pub antigravity_cli_daily_cap: u32,

    pub claude_api_enabled: bool,
    pub claude_api_model: String,

    /// Optional per-task override of the provider order, e.g. {"script": ["gemini_api","local"]}.
    pub routes: std::collections::BTreeMap<String, Vec<String>>,

    pub timeout_secs: u64,
}

impl Default for BrainConfig {
    fn default() -> Self {
        Self {
            local_model: crate::local_llm::PREFERRED_MODEL.into(),
            claude_cli_enabled: false,
            claude_cli_path: String::new(),
            claude_cli_model: "sonnet".into(),
            claude_cli_daily_cap: 40,
            gemini_api_enabled: false,
            gemini_api_model: "gemini-flash-latest".into(),
            gemini_api_daily_cap: 200,
            gemini_search_grounding: true,
            antigravity_cli_enabled: false,
            antigravity_cli_path: String::new(),
            antigravity_cli_model: String::new(),
            antigravity_cli_daily_cap: 100,
            claude_api_enabled: false,
            claude_api_model: "claude-sonnet-5-5".into(),
            routes: Default::default(),
            timeout_secs: 240,
        }
    }
}

impl BrainConfig {
    pub fn route_for(&self, task: TaskKind) -> Vec<String> {
        let mut r = self
            .routes
            .get(task.as_str())
            .filter(|v| !v.is_empty())
            .cloned()
            .unwrap_or_else(|| default_route(task));
        r.retain(|p| PROVIDERS.contains(&p.as_str()));
        if !r.iter().any(|p| p == "local") {
            r.push("local".into());
        }
        r
    }

    fn enabled(&self, provider: &str) -> bool {
        match provider {
            "local" => true,
            "claude_cli" => self.claude_cli_enabled,
            "gemini_api" => self.gemini_api_enabled,
            "antigravity_cli" => self.antigravity_cli_enabled,
            "claude_api" => self.claude_api_enabled,
            _ => false,
        }
    }

    fn daily_cap(&self, provider: &str) -> Option<u32> {
        match provider {
            "claude_cli" => Some(self.claude_cli_daily_cap),
            "gemini_api" => Some(self.gemini_api_daily_cap),
            "antigravity_cli" => Some(self.antigravity_cli_daily_cap),
            _ => None,
        }
    }
}

pub fn get_config(db: &DbPool) -> BrainConfig {
    let conn = db.lock().unwrap();
    let raw: String = conn
        .query_row("SELECT brain_config_json FROM company_state WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "{}".into());
    let never_configured = raw.trim() == "{}" || raw.trim().is_empty();
    let mut cfg: BrainConfig = serde_json::from_str(&raw).unwrap_or_default();
    if [crate::local_llm::FALLBACK_MODEL, crate::knowledge::OLD_HOUSE_MODEL].contains(&cfg.local_model.as_str()) {
        cfg.local_model = crate::local_llm::PREFERRED_MODEL.into();
    }
    if never_configured {
        // Carry over the pre-0.2.4 "Gemini Brain" switch and model.
        if let Ok((enabled, model)) = conn.query_row(
            "SELECT gemini_brain_enabled, gemini_brain_model FROM company_state WHERE id = 1",
            [],
            |r| Ok((r.get::<_, i32>(0)?, r.get::<_, String>(1)?)),
        ) {
            cfg.gemini_api_enabled = enabled != 0;
            if !model.trim().is_empty() {
                cfg.gemini_api_model = model;
            }
        }
    }
    if cfg.local_model.trim().is_empty() {
        cfg.local_model = BrainConfig::default().local_model;
    }
    cfg
}

pub fn set_config(db: &DbPool, cfg: &BrainConfig, actor: &str) -> Result<BrainConfig> {
    let mut clean = cfg.clone();
    clean.claude_cli_daily_cap = clean.claude_cli_daily_cap.min(2000);
    clean.gemini_api_daily_cap = clean.gemini_api_daily_cap.min(5000);
    clean.antigravity_cli_daily_cap = clean.antigravity_cli_daily_cap.min(2000);
    clean.timeout_secs = clean.timeout_secs.clamp(30, 900);
    // switching the API key on is the permission: the old "LocalOnly" mode kept blocking it silently
    if clean.claude_api_enabled && !get_config(db).claude_api_enabled && crate::claude::get_claude_mode(db)? == crate::claude::ClaudeMode::LocalOnly {
        crate::claude::set_claude_mode(db, crate::claude::ClaudeMode::HybridMaximum, actor)?;
    }
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET brain_config_json = ?1, updated_at = ?2 WHERE id = 1",
            params![serde_json::to_string(&clean)?, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(
        db,
        actor,
        "set_brain_config",
        "brain",
        true,
        &format!(
            "claude_cli={} gemini_api={} antigravity_cli={} claude_api={}",
            clean.claude_cli_enabled, clean.gemini_api_enabled, clean.antigravity_cli_enabled, clean.claude_api_enabled
        ),
    )?;
    Ok(clean)
}

// ---------------------------------------------------------------------------------------------
// CLI detection
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CliStatus {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    /// Claude Code only: whether a subscription/console session exists (claude auth status).
    #[serde(default)]
    pub logged_in: Option<bool>,
}

/// Runs 'claude auth status' (JSON) to know whether Claude Code is signed in.
async fn claude_logged_in(path: &Path) -> Option<bool> {
    let mut cmd = cli_command(path);
    cmd.args(["auth", "status"]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(8), cmd.output()).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = serde_json::from_str(text[text.find('{')?..].trim()).ok()?;
    v.get("loggedIn").and_then(|b| b.as_bool())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderStatus {
    pub claude_cli: CliStatus,
    pub antigravity_cli: CliStatus,
    pub gemini_api_key_set: bool,
    pub claude_api_key_set: bool,
    pub ollama_running: bool,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Finds a CLI on PATH or in the usual per-user install folders (native installers, npm global).
pub fn find_cli(name: &str, configured: &str) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        return p.exists().then_some(p);
    }
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".claude").join("local"));
        dirs.push(home.join(".npm-global").join("bin"));
        if cfg!(windows) {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                dirs.push(PathBuf::from(appdata).join("npm"));
            }
        } else {
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
            dirs.push(PathBuf::from("/usr/local/bin"));
        }
    }
    for d in dirs {
        for ext in exts {
            let cand = d.join(format!("{name}{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Builds a hidden-window async command. `.cmd`/`.bat` shims (npm installs on Windows) run via cmd.exe.
fn cli_command(path: &Path) -> tokio::process::Command {
    let is_script = path
        .extension()
        .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
        .unwrap_or(false);
    let mut cmd = if is_script {
        let mut c = tokio::process::Command::new("cmd");
        c.arg("/C").arg(path);
        c
    } else {
        tokio::process::Command::new(path)
    };
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.kill_on_drop(true);
    cmd
}

async fn cli_version(path: &Path) -> Option<String> {
    let mut cmd = cli_command(path);
    cmd.arg("--version").stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(20), cmd.output()).await.ok()?.ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then(|| s.lines().next().unwrap_or("").to_string())
}

pub async fn provider_status(db: &DbPool, workspace_dir: &Path) -> ProviderStatus {
    let cfg = get_config(db);
    let claude_path = find_cli("claude", &cfg.claude_cli_path);
    let gemini_path = find_cli("agy", &cfg.antigravity_cli_path);
    let claude_version = match &claude_path {
        Some(p) => cli_version(p).await,
        None => None,
    };
    let claude_logged = match &claude_path {
        Some(p) => claude_logged_in(p).await,
        None => None,
    };
    if claude_logged == Some(true) {
        clear_cooldown("claude_cli");
    }
    let gemini_version = match &gemini_path {
        Some(p) => cli_version(p).await,
        None => None,
    };
    let ollama_running = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()
        .map(|c| c.get("http://127.0.0.1:11434/api/tags").send())
        .map(|f| async { f.await.map(|r| r.status().is_success()).unwrap_or(false) });
    let ollama_running = match ollama_running {
        Some(f) => f.await,
        None => false,
    };
    ProviderStatus {
        claude_cli: CliStatus {
            installed: claude_path.is_some(),
            path: claude_path.map(|p| p.to_string_lossy().to_string()),
            version: claude_version,
            logged_in: claude_logged,
        },
        antigravity_cli: CliStatus {
            installed: gemini_path.is_some(),
            path: gemini_path.map(|p| p.to_string_lossy().to_string()),
            version: gemini_version,
            logged_in: None,
        },
        gemini_api_key_set: vault::has_secret(workspace_dir, "gemini_api_key"),
        claude_api_key_set: vault::has_secret(workspace_dir, "anthropic_api_key"),
        ollama_running,
    }
}

// ---------------------------------------------------------------------------------------------
// Calls
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainRequest {
    pub agent_id: String,
    pub task: TaskKind,
    pub system: String,
    pub prompt: String,
    /// Ask for a bare JSON answer (providers that support it switch to JSON mode).
    pub want_json: bool,
    /// JSON schema the local model is forced to follow (small models obey structure, not counts).
    #[serde(default)]
    pub schema: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainResponse {
    pub ok: bool,
    pub provider: String,
    pub model: String,
    pub content: String,
    pub latency_ms: u64,
    pub cost_usd: Option<f64>,
    /// Providers tried before the one that answered, with the reason each was skipped/failed.
    pub skipped: Vec<String>,
}

struct ProviderAnswer {
    model: String,
    content: String,
    cost_usd: Option<f64>,
}

fn calls_today(db: &DbPool, provider: &str) -> u32 {
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let conn = db.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM brain_calls WHERE provider = ?1 AND ok = 1 AND substr(created_at,1,10) = ?2",
        params![provider, day],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0) as u32
}

fn log_call(db: &DbPool, req: &BrainRequest, provider: &str, model: &str, ok: bool, latency_ms: u64, out_chars: usize, cost: Option<f64>, error: &str) {
    let conn = db.lock().unwrap();
    let _ = conn.execute(
        "INSERT INTO brain_calls (id, created_at, agent_id, task, provider, model, ok, latency_ms, prompt_chars, output_chars, cost_usd, error)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![
            Uuid::new_v4().to_string(),
            Utc::now().to_rfc3339(),
            req.agent_id,
            req.task.as_str(),
            provider,
            model,
            ok as i32,
            latency_ms as i64,
            (req.system.len() + req.prompt.len()) as i64,
            out_chars as i64,
            cost,
            error.chars().take(400).collect::<String>(),
        ],
    );
}

/// Routes a task through the configured providers until one answers.
/// Providers paused after a login/quota failure, so every task does not retry them (and wait)
/// until the owner fixes it. A successful "Probar" clears the pause.
static COOLDOWN: std::sync::Mutex<Vec<(String, Instant)>> = std::sync::Mutex::new(Vec::new());
const COOLDOWN_SECS: u64 = 15 * 60;

fn in_cooldown(provider: &str) -> bool {
    let mut c = COOLDOWN.lock().unwrap();
    c.retain(|(_, t)| t.elapsed().as_secs() < COOLDOWN_SECS);
    c.iter().any(|(p, _)| p == provider)
}

fn set_cooldown(provider: &str, msg: &str) {
    let l = msg.to_lowercase();
    let persistent = l.contains("sesión iniciada") || l.contains("límite de uso") || l.contains("not logged in") || l.contains("api key") || l.contains("401") || l.contains("429") || l.contains("quota");
    if persistent {
        let mut c = COOLDOWN.lock().unwrap();
        c.retain(|(p, _)| p != provider);
        c.push((provider.to_string(), Instant::now()));
    }
}

pub fn clear_cooldown(provider: &str) {
    COOLDOWN.lock().unwrap().retain(|(p, _)| p != provider);
}

pub async fn think(db: &DbPool, workspace_dir: &Path, req: BrainRequest) -> BrainResponse {
    let started = Instant::now();
    if security::is_emergency_stop(db).unwrap_or(false) {
        return BrainResponse {
            ok: false,
            provider: "blocked".into(),
            model: String::new(),
            content: String::new(),
            latency_ms: 0,
            cost_usd: None,
            skipped: vec!["emergency stop active".into()],
        };
    }
    if crate::agents::is_off(db, &req.agent_id) {
        return BrainResponse {
            ok: false,
            provider: "off".into(),
            model: String::new(),
            content: String::new(),
            latency_ms: 0,
            cost_usd: None,
            skipped: vec!["empleado desactivado por el dueño".into()],
        };
    }
    let cfg = get_config(db);
    let mut skipped = Vec::new();
    for provider in cfg.route_for(req.task) {
        if !cfg.enabled(&provider) {
            skipped.push(format!("{provider}: disabled"));
            continue;
        }
        if in_cooldown(&provider) {
            skipped.push(format!("{provider}: en pausa por un error de sesión o límite (se reintenta en 15 min)"));
            continue;
        }
        if let Some(cap) = cfg.daily_cap(&provider) {
            let used = calls_today(db, &provider);
            if used >= cap {
                skipped.push(format!("{provider}: daily cap {used}/{cap}"));
                continue;
            }
        }
        let t0 = Instant::now();
        let res = match provider.as_str() {
            "claude_cli" => call_claude_cli(&cfg, workspace_dir, &req).await,
            "gemini_api" => call_gemini_api(&cfg, workspace_dir, &req).await,
            "antigravity_cli" => call_antigravity_cli(&cfg, workspace_dir, &req).await,
            "claude_api" => call_claude_api(db, workspace_dir, &cfg, &req).await,
            _ => {
                // refreshes which local model writes (it depends on what is installed)
                let _ = crate::knowledge::get_config(db);
                call_local(&cfg, &req).await
            }
        };
        let ms = t0.elapsed().as_millis() as u64;
        match res {
            Ok(ans) if !ans.content.trim().is_empty() => {
                log_call(db, &req, &provider, &ans.model, true, ms, ans.content.len(), ans.cost_usd, "");
                return BrainResponse {
                    ok: true,
                    provider,
                    model: ans.model,
                    content: ans.content,
                    latency_ms: started.elapsed().as_millis() as u64,
                    cost_usd: ans.cost_usd,
                    skipped,
                };
            }
            Ok(ans) => {
                log_call(db, &req, &provider, &ans.model, false, ms, 0, None, "empty answer");
                skipped.push(format!("{provider}: empty answer"));
            }
            Err(e) => {
                let msg = e.to_string();
                set_cooldown(&provider, &msg);
                log_call(db, &req, &provider, "", false, ms, 0, None, &msg);
                skipped.push(format!("{provider}: {}", msg.chars().take(160).collect::<String>()));
            }
        }
    }
    BrainResponse {
        ok: false,
        provider: "none".into(),
        model: String::new(),
        content: String::new(),
        latency_ms: started.elapsed().as_millis() as u64,
        cost_usd: None,
        skipped,
    }
}

/// Extracts the first JSON value (object or array) from a model answer that may include prose
/// or ```json fences.
pub fn extract_json(text: &str) -> Option<serde_json::Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
        return Some(v);
    }
    for (open, close) in [('[', ']'), ('{', '}')] {
        if let (Some(s), Some(e)) = (t.find(open), t.rfind(close)) {
            if e > s {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t[s..=e]) {
                    return Some(v);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------------------------

async fn call_local(cfg: &BrainConfig, req: &BrainRequest) -> Result<ProviderAnswer> {
    local_llm::ensure_ollama().await;
    let temp = match req.agent_id.as_str() {
        "comedy_writer" => 0.95,
        "creative_director" => 0.8,
        _ if req.want_json => 0.35,
        _ => 0.7,
    };
    let ask = |model: String| async move { local_llm::generate_local_reasoning_at("ollama", &model, &req.system, &req.prompt, req.want_json, req.schema.as_ref(), temp).await };
    let base = crate::knowledge::get_config_base_model();
    // the default one leaves the choice to the learning settings; any other was chosen by the owner
    let model = if cfg.local_model == local_llm::PREFERRED_MODEL { base.clone() } else { cfg.local_model.clone() };
    let mut r = ask(model.clone()).await;
    if !r.live_daemon_used && model != base {
        // the owner's model may have been removed from Ollama
        r = ask(base).await;
    }
    // a text that got stuck repeating itself never reaches a script
    for _ in 0..2 {
        if !(r.live_daemon_used && local_llm::is_broken(&r.content)) {
            break;
        }
        tracing::warn!("{} answered a broken text to {}; asking again", r.model, req.agent_id);
        r = ask(r.model.clone()).await;
    }
    anyhow::ensure!(!(r.live_daemon_used && local_llm::is_broken(&r.content)), "la IA local devolvió un texto roto tres veces");
    anyhow::ensure!(r.live_daemon_used, "Ollama not reachable on 127.0.0.1:11434");
    Ok(ProviderAnswer { model: r.model, content: r.content, cost_usd: None })
}

/// Runs a CLI with the prompt on stdin inside an empty sandbox folder, with a timeout.
async fn run_cli(path: &Path, args: &[String], stdin_text: &str, cwd: &Path, timeout: Duration) -> Result<String> {
    use tokio::io::AsyncWriteExt;
    std::fs::create_dir_all(cwd)?;
    let mut cmd = cli_command(path);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(stdin_text.as_bytes()).await?;
        drop(stdin);
    }
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| anyhow::anyhow!("timed out after {}s", timeout.as_secs()))??;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        // CLIs that print a JSON result even when failing (Claude Code does): show its message.
        if let Some(msg) = cli_json_error(&stdout) {
            anyhow::bail!("{msg}");
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = if stderr.trim().is_empty() { stdout.trim().to_string() } else { stderr.trim().to_string() };
        anyhow::bail!("exit {}: {}", out.status.code().unwrap_or(-1), detail.chars().take(300).collect::<String>());
    }
    Ok(stdout)
}

fn sandbox_dir(workspace_dir: &Path) -> PathBuf {
    workspace_dir.join("brain_sandbox")
}

/// Opens a terminal running Claude Code so the owner can sign in with /login (subscription).
pub fn open_claude_login(db: &DbPool) -> Result<String> {
    let cfg = get_config(db);
    let path = find_cli("claude", &cfg.claude_cli_path).ok_or_else(|| anyhow::anyhow!("Claude Code no está instalado. Instálalo con: winget install Anthropic.ClaudeCode"))?;
    let p = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        // "claude auth login --claudeai" opens the browser straight to the subscription sign-in
        // (no interactive prompt to type into); the window shows when it is done.
        std::process::Command::new("cmd")
            .args(["/c", "start", "Claude Code - iniciar sesion", "cmd", "/k"])
            .arg(&p)
            .args(["auth", "login", "--claudeai"])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("osascript")
            .args(["-e", &format!("tell application \"Terminal\" to do script \"'{}' auth login --claudeai\"", p.replace('\'', "'\\''")), "-e", "tell application \"Terminal\" to activate"])
            .spawn()?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("x-terminal-emulator").args(["-e", &p, "auth", "login", "--claudeai"]).spawn()?;
    }
    Ok("Se abrió tu navegador en claude.ai: entra con tu cuenta de Claude (Pro/Max) y pulsa Autorizar. Cuando la ventana negra diga que la sesión quedó iniciada, ciérrala y pulsa Probar.".into())
}

/// Turns a CLI JSON error result into a clear message (e.g. Claude Code not logged in).
pub fn cli_json_error(stdout: &str) -> Option<String> {
    let start = stdout.find('{')?;
    let v: serde_json::Value = serde_json::from_str(stdout[start..].trim())
        .ok()
        .or_else(|| stdout.lines().rev().find_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok()))?;
    if !v.get("is_error").and_then(|b| b.as_bool()).unwrap_or(false) {
        return None;
    }
    let result = v.get("result").and_then(|r| r.as_str()).unwrap_or("");
    let api_error = v.get("api_error").and_then(|r| r.as_str()).unwrap_or("");
    Some(friendly_claude_error(result, api_error))
}

/// Owner-facing explanation for the usual Claude Code failures.
pub fn friendly_claude_error(result: &str, api_error: &str) -> String {
    let l = result.to_lowercase();
    if api_error == "no_credential" || l.contains("not logged in") || l.contains("/login") {
        return "Claude Code no tiene la sesión iniciada. Pulsa «Iniciar sesión en Claude»: se abre tu navegador en claude.ai; entra con tu cuenta de Claude Pro o Max y pulsa Autorizar. Después vuelve a pulsar Probar.".into();
    }
    if l.contains("limit") && (l.contains("usage") || l.contains("reached") || l.contains("reset")) {
        return format!("Llegaste al límite de uso de tu suscripción de Claude por ahora ({result}). Orivon usará el siguiente proveedor hasta que se renueve.");
    }
    if l.contains("model") && (l.contains("not found") || l.contains("invalid") || l.contains("not available") || l.contains("issue with the selected model")) {
        return format!("El modelo de Claude configurado no está disponible para tu cuenta ({result}). Elige otro modelo en Cerebro IA.");
    }
    format!("Claude Code respondió con error: {}", if result.is_empty() { api_error } else { result })
}

/// Parses `claude -p --output-format json` output.
pub fn parse_claude_cli_json(stdout: &str) -> Result<(String, Option<f64>)> {
    let v: serde_json::Value = serde_json::from_str(stdout.trim())
        .or_else(|_| {
            // Some versions print a JSON array of events; take the final "result" event.
            stdout
                .lines()
                .rev()
                .find_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok().filter(|v| v.get("result").is_some()))
                .ok_or(())
        })
        .map_err(|_| anyhow::anyhow!("unexpected Claude CLI output"))?;
    let v = if let Some(arr) = v.as_array() {
        arr.iter().rev().find(|e| e.get("type").and_then(|t| t.as_str()) == Some("result")).cloned().unwrap_or_default()
    } else {
        v
    };
    if v.get("is_error").and_then(|b| b.as_bool()).unwrap_or(false) {
        anyhow::bail!(
            "{}",
            friendly_claude_error(
                v.get("result").and_then(|r| r.as_str()).unwrap_or(""),
                v.get("api_error").and_then(|r| r.as_str()).unwrap_or("")
            )
        );
    }
    let text = v.get("result").and_then(|r| r.as_str()).unwrap_or("").to_string();
    let cost = v.get("total_cost_usd").and_then(|c| c.as_f64());
    Ok((text, cost))
}

async fn call_claude_cli(cfg: &BrainConfig, workspace_dir: &Path, req: &BrainRequest) -> Result<ProviderAnswer> {
    let path = find_cli("claude", &cfg.claude_cli_path).ok_or_else(|| anyhow::anyhow!("Claude Code CLI not installed"))?;
    let mut system = req.system.clone();
    if req.want_json {
        system.push_str("\nRespond with the JSON only, no markdown fences or commentary.");
    }
    let args: Vec<String> = vec![
        "-p".into(),
        "--output-format".into(),
        "json".into(),
        "--model".into(),
        cfg.claude_cli_model.clone(),
        "--max-turns".into(),
        "1".into(),
        // Pure text generation: no built-in tools, no MCP servers, no saved session history.
        "--tools".into(),
        "".into(),
        "--disallowedTools".into(),
        "mcp__*".into(),
        "--no-session-persistence".into(),
        "--append-system-prompt".into(),
        system,
    ];
    let stdout = run_cli(&path, &args, &req.prompt, &sandbox_dir(workspace_dir), Duration::from_secs(cfg.timeout_secs)).await?;
    let (text, cost) = parse_claude_cli_json(&stdout)?;
    // With a subscription login the reported cost is notional (no money is charged per call).
    Ok(ProviderAnswer { model: format!("claude-code:{}", cfg.claude_cli_model), content: text, cost_usd: cost })
}

/// Parses `agy -p --output-format json` output
/// (`{"status":"SUCCESS","response":"...","error":null,...}`).
pub fn parse_antigravity_cli_json(stdout: &str) -> Result<String> {
    let start = stdout
        .find('{')
        .ok_or_else(|| anyhow::anyhow!("no JSON from Antigravity CLI (empty output is a known issue when it is not run in a terminal)"))?;
    let v: serde_json::Value = serde_json::from_str(stdout[start..].trim())?;
    let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("SUCCESS");
    if status != "SUCCESS" {
        anyhow::bail!("Antigravity CLI {status}: {}", v.get("error").map(|e| e.to_string()).unwrap_or_default());
    }
    Ok(v.get("response").and_then(|r| r.as_str()).unwrap_or("").to_string())
}

async fn call_antigravity_cli(cfg: &BrainConfig, workspace_dir: &Path, req: &BrainRequest) -> Result<ProviderAnswer> {
    let path = find_cli("agy", &cfg.antigravity_cli_path).ok_or_else(|| anyhow::anyhow!("Antigravity CLI (agy) not installed"))?;
    let json_hint = if req.want_json { "\nRespond with the JSON only, no markdown fences or commentary." } else { "" };
    // agy reads stdin only in stream-json mode, so the whole brief goes in the -p argument.
    let full = format!("{}{}\n\n---\n\n{}", req.system, json_hint, req.prompt);
    let mut args: Vec<String> = vec!["-p".into(), full, "--output-format".into(), "json".into()];
    if !cfg.antigravity_cli_model.trim().is_empty() {
        args.push("--model".into());
        args.push(cfg.antigravity_cli_model.trim().into());
    }
    let stdout = run_cli(&path, &args, "", &sandbox_dir(workspace_dir), Duration::from_secs(cfg.timeout_secs)).await?;
    let text = parse_antigravity_cli_json(&stdout)?;
    let model = if cfg.antigravity_cli_model.is_empty() { "antigravity:auto".to_string() } else { format!("antigravity:{}", cfg.antigravity_cli_model) };
    Ok(ProviderAnswer { model, content: text, cost_usd: None })
}

async fn call_gemini_api(cfg: &BrainConfig, workspace_dir: &Path, req: &BrainRequest) -> Result<ProviderAnswer> {
    let key = vault::get_secret(workspace_dir, "gemini_api_key").ok_or_else(|| anyhow::anyhow!("Gemini API key not set"))?;
    let model = if cfg.gemini_api_model.trim().is_empty() { "gemini-flash-latest".to_string() } else { cfg.gemini_api_model.trim().to_string() };
    let ground = req.task == TaskKind::Research && cfg.gemini_search_grounding;
    let mut body = serde_json::json!({
        "systemInstruction": {"parts": [{"text": req.system}]},
        "contents": [{"role": "user", "parts": [{"text": req.prompt}]}],
        "generationConfig": {"temperature": 0.7}
    });
    if ground {
        // Search grounding cannot be combined with JSON response mode.
        body["tools"] = serde_json::json!([{"google_search": {}}]);
    } else if req.want_json {
        body["generationConfig"]["responseMimeType"] = serde_json::json!("application/json");
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(cfg.timeout_secs.min(180))).build()?;
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let resp = client.post(&url).header("x-goog-api-key", key.trim()).json(&body).send().await?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    if !status.is_success() {
        let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("request failed");
        anyhow::bail!("HTTP {} ({model}): {msg}", status.as_u16());
    }
    let text: String = v
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
        .map(|parts| parts.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    let mut content = text;
    if ground {
        let sources: Vec<String> = v
            .pointer("/candidates/0/groundingMetadata/groundingChunks")
            .and_then(|c| c.as_array())
            .map(|chunks| {
                chunks
                    .iter()
                    .filter_map(|c| {
                        let title = c.pointer("/web/title").and_then(|t| t.as_str())?;
                        let uri = c.pointer("/web/uri").and_then(|t| t.as_str()).unwrap_or("");
                        Some(format!("- {title} {uri}"))
                    })
                    .take(8)
                    .collect()
            })
            .unwrap_or_default();
        if !sources.is_empty() {
            content.push_str("\n\nFuentes (Google Search):\n");
            content.push_str(&sources.join("\n"));
        }
    }
    Ok(ProviderAnswer { model, content, cost_usd: None })
}

async fn call_claude_api(db: &DbPool, workspace_dir: &Path, cfg: &BrainConfig, req: &BrainRequest) -> Result<ProviderAnswer> {
    let key = vault::get_secret(workspace_dir, "anthropic_api_key").ok_or_else(|| anyhow::anyhow!("Anthropic API key not set"))?;
    // Respect the weekly pay-as-you-go budget governor.
    let est_in = ((req.system.len() + req.prompt.len()) / 4) as i64;
    let auth = crate::claude::authorize_claude_consultation(db, &req.agent_id, &current_day_label(), est_in, 1500, false)?;
    anyhow::ensure!(auth.allowed_external, "{}", auth.reason);
    let body = serde_json::json!({
        "model": cfg.claude_api_model,
        "max_tokens": 4000,
        "system": req.system,
        "messages": [{"role": "user", "content": req.prompt}]
    });
    let client = reqwest::Client::builder().timeout(Duration::from_secs(cfg.timeout_secs.min(300))).build()?;
    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key.trim())
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    if !status.is_success() {
        let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("request failed");
        anyhow::bail!("HTTP {}: {msg}", status.as_u16());
    }
    let text: String = v
        .get("content")
        .and_then(|c| c.as_array())
        .map(|blocks| blocks.iter().filter_map(|b| b.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    let in_tok = v.pointer("/usage/input_tokens").and_then(|x| x.as_i64()).unwrap_or(est_in);
    let out_tok = v.pointer("/usage/output_tokens").and_then(|x| x.as_i64()).unwrap_or(0);
    let cost = crate::claude::estimate_request_cost_usd(in_tok, out_tok, false);
    {
        let conn = db.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO token_ledger (id, provider, agent_id, input_tokens, output_tokens, cost_usd, day_of_week, created_at, is_estimated)
             VALUES (?1,'claude',?2,?3,?4,?5,?6,?7,0)",
            params![Uuid::new_v4().to_string(), req.agent_id, in_tok, out_tok, cost, current_day_label(), Utc::now().to_rfc3339()],
        );
    }
    Ok(ProviderAnswer { model: cfg.claude_api_model.clone(), content: text, cost_usd: Some(cost) })
}

fn current_day_label() -> String {
    use chrono::{Datelike, Weekday};
    match Utc::now().with_timezone(&chrono_tz::America::Costa_Rica).weekday() {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        _ => "Thu..Sun",
    }
    .into()
}

// ---------------------------------------------------------------------------------------------
// Usage summary
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderUsage {
    pub provider: String,
    pub calls_today: u32,
    pub failures_today: u32,
    pub calls_7d: u32,
    pub avg_latency_ms: u64,
    pub notional_cost_7d_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainCallRecord {
    pub created_at: String,
    pub agent_id: String,
    pub task: String,
    pub provider: String,
    pub model: String,
    pub ok: bool,
    pub latency_ms: i64,
    pub error: String,
}

pub fn usage_summary(db: &DbPool) -> Result<(Vec<ProviderUsage>, Vec<BrainCallRecord>)> {
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let week_ago = (Utc::now() - chrono::Duration::days(7)).to_rfc3339();
    let conn = db.lock().unwrap();
    let mut usage = Vec::new();
    for p in PROVIDERS {
        let row = conn.query_row(
            "SELECT
               COALESCE(SUM(CASE WHEN ok=1 AND substr(created_at,1,10)=?2 THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN ok=0 AND substr(created_at,1,10)=?2 THEN 1 ELSE 0 END),0),
               COALESCE(SUM(CASE WHEN ok=1 AND created_at>=?3 THEN 1 ELSE 0 END),0),
               COALESCE(AVG(CASE WHEN ok=1 AND created_at>=?3 THEN latency_ms END),0),
               COALESCE(SUM(CASE WHEN created_at>=?3 THEN cost_usd END),0)
             FROM brain_calls WHERE provider=?1",
            params![p, day, week_ago],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, f64>(3)?, r.get::<_, f64>(4)?)),
        )?;
        usage.push(ProviderUsage {
            provider: p.into(),
            calls_today: row.0 as u32,
            failures_today: row.1 as u32,
            calls_7d: row.2 as u32,
            avg_latency_ms: row.3 as u64,
            notional_cost_7d_usd: row.4,
        });
    }
    let mut stmt = conn.prepare(
        "SELECT created_at, agent_id, task, provider, model, ok, latency_ms, error FROM brain_calls ORDER BY created_at DESC LIMIT 30",
    )?;
    let recent = stmt
        .query_map([], |r| {
            Ok(BrainCallRecord {
                created_at: r.get(0)?,
                agent_id: r.get(1)?,
                task: r.get(2)?,
                provider: r.get(3)?,
                model: r.get(4)?,
                ok: r.get::<_, i32>(5)? != 0,
                latency_ms: r.get(6)?,
                error: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok((usage, recent))
}

/// Runs one request on a specific provider (used by the "Probar" buttons), even if it is not
/// enabled yet, so the owner can check it before switching it on. Daily caps still apply.
pub async fn test_provider(db: &DbPool, workspace_dir: &Path, provider: &str, prompt: &str) -> BrainResponse {
    let cfg = get_config(db);
    let req = BrainRequest {
        agent_id: "owner_test".into(),
        task: TaskKind::Light,
        system: "Responde en una sola frase corta, en español.".into(),
        prompt: if prompt.trim().is_empty() { "Di hola y qué modelo eres.".into() } else { prompt.to_string() },
        want_json: false,
        schema: None,
    };
    let mut skipped = Vec::new();
    if let Some(cap) = cfg.daily_cap(provider) {
        let used = calls_today(db, provider);
        if used >= cap {
            skipped.push(format!("{provider}: daily cap {used}/{cap}"));
            return BrainResponse { ok: false, provider: provider.into(), model: String::new(), content: String::new(), latency_ms: 0, cost_usd: None, skipped };
        }
    }
    let t0 = Instant::now();
    let res = match provider {
        "claude_cli" => call_claude_cli(&cfg, workspace_dir, &req).await,
        "gemini_api" => call_gemini_api(&cfg, workspace_dir, &req).await,
        "antigravity_cli" => call_antigravity_cli(&cfg, workspace_dir, &req).await,
        "claude_api" => call_claude_api(db, workspace_dir, &cfg, &req).await,
        "local" => call_local(&cfg, &req).await,
        other => Err(anyhow::anyhow!("unknown provider {other}")),
    };
    let ms = t0.elapsed().as_millis() as u64;
    match res {
        Ok(a) => {
            if !a.content.trim().is_empty() {
                clear_cooldown(provider);
            }
            log_call(db, &req, provider, &a.model, !a.content.trim().is_empty(), ms, a.content.len(), a.cost_usd, "");
            BrainResponse { ok: !a.content.trim().is_empty(), provider: provider.into(), model: a.model, content: a.content, latency_ms: ms, cost_usd: a.cost_usd, skipped }
        }
        Err(e) => {
            log_call(db, &req, provider, "", false, ms, 0, None, &e.to_string());
            skipped.push(e.to_string());
            BrainResponse { ok: false, provider: provider.into(), model: String::new(), content: String::new(), latency_ms: ms, cost_usd: None, skipped }
        }
    }
}

/// Recovers every well-formed JSON object inside a possibly broken model answer (local models
/// sometimes mix quote styles or glue several JSON fragments). Objects are returned outermost
/// first; nested ones are included too, so callers filter by the keys they need.
pub fn extract_objects(text: &str) -> Vec<serde_json::Value> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for start in 0..bytes.len() {
        if bytes[start] != b'{' {
            continue;
        }
        let (mut depth, mut in_str, mut esc) = (0i32, false, false);
        for (i, &b) in bytes.iter().enumerate().skip(start) {
            if in_str {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == b'"' {
                    in_str = false;
                }
                continue;
            }
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text[start..=i]) {
                            out.push(v);
                        }
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    out
}
