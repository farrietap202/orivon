//! What the company is doing right now, and a way to stop it.
//!
//! "Operar ahora" starts a production cycle in the background and the UI (desktop and Android)
//! polls `snapshot()` to show "Operando · <etapa>". "Detener todo" requests cancellation (checked
//! between stages and inside long loops such as frame rendering) and activates the global
//! emergency stop, which also halts the autonomous loop, the publisher and the brain.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OperationState {
    pub running: bool,
    pub stage: String,
    pub detail: String,
    pub started_at: String,
    pub title: String,
    pub last_result: String,
    pub last_finished_at: String,
    pub cancelled: bool,
}

static STATE: Mutex<Option<OperationState>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn with<R>(f: impl FnOnce(&mut OperationState) -> R) -> R {
    let mut g = STATE.lock().unwrap();
    f(g.get_or_insert_with(OperationState::default))
}

/// Starts a tracked operation; false if one is already running.
pub fn begin(title: &str) -> bool {
    with(|s| {
        if s.running {
            return false;
        }
        CANCEL.store(false, Ordering::SeqCst);
        s.running = true;
        s.cancelled = false;
        s.stage = "Iniciando".into();
        s.detail.clear();
        s.title = title.to_string();
        s.started_at = chrono::Utc::now().to_rfc3339();
        true
    })
}

pub fn stage(stage: &str, detail: &str) {
    with(|s| {
        s.stage = stage.to_string();
        s.detail = detail.chars().take(200).collect();
    });
}

pub fn set_title(title: &str) {
    with(|s| s.title = title.to_string());
}

pub fn finish(result: &str) {
    with(|s| {
        s.running = false;
        s.stage.clear();
        s.detail.clear();
        s.last_result = result.chars().take(300).collect();
        s.last_finished_at = chrono::Utc::now().to_rfc3339();
        // the order to stop was for this operation: it must not refuse the next one
        CANCEL.store(false, Ordering::SeqCst);
    });
}

/// An operation that ends by itself when it goes out of scope, also on errors.
pub struct Running {
    result: String,
}

impl Running {
    /// None when the team is already busy with another episode.
    pub fn start(title: &str) -> Option<Running> {
        begin(title).then(|| Running { result: "Terminado con error o detenido".into() })
    }

    pub fn done(mut self, result: String) {
        self.result = result;
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        finish(&self.result);
    }
}

/// Ends an operation that did nothing (e.g. a daemon tick skipped by the daily quota)
/// without replacing the last real result.
pub fn release_quietly() {
    with(|s| {
        s.running = false;
        s.stage.clear();
        s.detail.clear();
    });
}

pub fn snapshot() -> OperationState {
    with(|s| s.clone())
}

pub fn is_running() -> bool {
    with(|s| s.running)
}

/// Asks the running operation to stop as soon as possible.
pub fn request_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
    with(|s| {
        if s.running {
            s.cancelled = true;
            s.stage = "Deteniendo…".into();
        }
    });
}

pub fn cancel_requested() -> bool {
    CANCEL.load(Ordering::SeqCst)
}

pub fn clear_cancel() {
    CANCEL.store(false, Ordering::SeqCst);
}

/// Returns an error when the owner pressed "Detener todo" (use with `?` between stages).
pub fn checkpoint() -> anyhow::Result<()> {
    if cancel_requested() {
        anyhow::bail!("Detenido por el dueño");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_and_cancel() {
        assert!(begin("Episodio"));
        assert!(!begin("otro"), "only one operation at a time");
        stage("Guion", "escribiendo");
        assert_eq!(snapshot().stage, "Guion");
        request_cancel();
        assert!(checkpoint().is_err());
        finish("cancelado");
        let s = snapshot();
        assert!(!s.running && s.cancelled);
        assert!(checkpoint().is_ok(), "a stop does not refuse the next episode");
        // one that breaks half way frees the team by itself
        let r = Running::start("Episodio 2").unwrap();
        assert!(Running::start("otro").is_none());
        drop(r);
        assert!(!is_running());
        Running::start("Episodio 3").unwrap().done("listo".into());
        assert_eq!(snapshot().last_result, "listo");
    }
}
