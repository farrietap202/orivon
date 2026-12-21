//! Where Orivon keeps its data (database, renders, models, voices, caches…), and moving it safely.
//!
//! A tiny pointer file at a fixed place (`%LOCALAPPDATA%\Orivon\location.json` on Windows,
//! `~/.orivon/location.json` elsewhere) says which folder holds the data. Changing the folder from
//! the app only records a *pending move*; the move happens on the next start, before the database
//! is opened: every file is copied, then verified (size + SHA-256), the new database is checked,
//! and only then is the old folder removed. Any failure leaves the old folder in use, untouched.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Pointer {
    /// Data folder in use (empty = default location).
    #[serde(default)]
    pub data_dir: String,
    /// Folder to move to on next start.
    #[serde(default)]
    pub pending_move_to: String,
    /// Outcome of the last move, shown in the app.
    #[serde(default)]
    pub last_move: String,
}

fn home_base() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(l) = std::env::var("LOCALAPPDATA") {
            if !l.trim().is_empty() {
                return PathBuf::from(l.trim()).join("Orivon");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(h) = std::env::var("HOME") {
            if !h.trim().is_empty() {
                return PathBuf::from(h.trim()).join(".orivon");
            }
        }
    }
    PathBuf::from(".")
}

pub fn default_data_dir() -> PathBuf {
    home_base().join("data")
}

pub fn pointer_path() -> PathBuf {
    home_base().join("location.json")
}

pub fn read_pointer() -> Pointer {
    std::fs::read_to_string(pointer_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_pointer(p: &Pointer) -> Result<()> {
    let path = pointer_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(p)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// The data folder to use: `ORIVON_DATA_DIR` (dev/tests) > pointer file > default.
pub fn current_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ORIVON_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom.trim());
        }
    }
    let p = read_pointer();
    if !p.data_dir.trim().is_empty() {
        return PathBuf::from(p.data_dir.trim());
    }
    default_data_dir()
}

// ---------------------------------------------------------------------------------------------
// Progress (shown by the desktop window while a move runs at startup)
// ---------------------------------------------------------------------------------------------

static PROGRESS: Mutex<Option<String>> = Mutex::new(None);

pub fn move_progress() -> Option<String> {
    PROGRESS.lock().unwrap().clone()
}

fn set_progress(s: Option<String>) {
    *PROGRESS.lock().unwrap() = s;
}

// ---------------------------------------------------------------------------------------------
// Sizing helpers
// ---------------------------------------------------------------------------------------------

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let ft = e.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(&p, out)?;
        } else if !p.extension().map(|x| x == "partial").unwrap_or(false) {
            out.push(p);
        }
    }
    Ok(())
}

pub fn dir_size(dir: &Path) -> u64 {
    let mut files = Vec::new();
    if walk(dir, &mut files).is_err() {
        return 0;
    }
    files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum()
}

#[cfg(target_os = "windows")]
pub fn free_space(path: &Path) -> Option<u64> {
    // `fsutil` needs admin; PowerShell's PSDrive does not.
    let root = path.components().next()?.as_os_str().to_string_lossy().trim_end_matches(':').trim_end_matches('\\').to_string();
    let letter = root.chars().next()?.to_string();
    let out = crate::hardware::quiet_cmd("powershell")
        .args(["-NoProfile", "-Command", &format!("(Get-PSDrive -Name {letter}).Free")])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(not(target_os = "windows"))]
pub fn free_space(path: &Path) -> Option<u64> {
    let out = std::process::Command::new("df").arg("-k").arg(path).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let avail_kb: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    Some(avail_kb * 1024)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageInfo {
    pub data_dir: String,
    pub default_dir: String,
    pub pending_move_to: String,
    pub last_move: String,
    pub size_bytes: u64,
    pub free_bytes: Option<u64>,
    pub env_override: bool,
    pub breakdown: Vec<(String, u64)>,
}

pub fn info(data_dir: &Path) -> StorageInfo {
    let p = read_pointer();
    let mut breakdown = Vec::new();
    if let Ok(rd) = std::fs::read_dir(data_dir) {
        for e in rd.flatten() {
            let path = e.path();
            let size = if path.is_dir() { dir_size(&path) } else { std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) };
            breakdown.push((e.file_name().to_string_lossy().to_string(), size));
        }
    }
    breakdown.sort_by(|a, b| b.1.cmp(&a.1));
    breakdown.truncate(12);
    StorageInfo {
        data_dir: data_dir.to_string_lossy().to_string(),
        default_dir: default_data_dir().to_string_lossy().to_string(),
        pending_move_to: p.pending_move_to,
        last_move: p.last_move,
        size_bytes: breakdown.iter().map(|b| b.1).sum(),
        free_bytes: free_space(data_dir),
        env_override: std::env::var("ORIVON_DATA_DIR").map(|v| !v.trim().is_empty()).unwrap_or(false),
        breakdown,
    }
}

// ---------------------------------------------------------------------------------------------
// Requesting and applying a move
// ---------------------------------------------------------------------------------------------

fn same_or_inside(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    let (a, b) = (norm(a), norm(b));
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

/// Validates the destination and records the move for the next start.
pub fn request_move(current: &Path, target: &str) -> Result<String> {
    anyhow::ensure!(
        std::env::var("ORIVON_DATA_DIR").map(|v| v.trim().is_empty()).unwrap_or(true),
        "La carpeta está fijada por la variable ORIVON_DATA_DIR; quítala para poder cambiarla aquí"
    );
    let target = target.trim().trim_matches('"');
    anyhow::ensure!(!target.is_empty(), "Escribe una carpeta");
    let dest = PathBuf::from(target);
    anyhow::ensure!(dest.is_absolute(), "Usa una ruta completa, por ejemplo H:\\Orivon\\data");
    anyhow::ensure!(!same_or_inside(&dest, current), "La carpeta nueva no puede ser la actual ni estar dentro de ella");
    std::fs::create_dir_all(&dest).with_context(|| format!("No se pudo crear {}", dest.display()))?;
    let probe = dest.join(".orivon_write_test");
    std::fs::write(&probe, b"ok").with_context(|| format!("No se puede escribir en {}", dest.display()))?;
    let _ = std::fs::remove_file(&probe);
    anyhow::ensure!(
        !dest.join("orivon.db").exists(),
        "Esa carpeta ya tiene una base de datos de Orivon; elige otra vacía para no mezclar datos"
    );
    let need = dir_size(current) + 512 * 1024 * 1024;
    if let Some(free) = free_space(&dest) {
        anyhow::ensure!(free > need, "No hay espacio suficiente: se necesitan {} MB", need / 1_048_576);
    }
    let mut p = read_pointer();
    p.data_dir = current.to_string_lossy().to_string();
    p.pending_move_to = dest.to_string_lossy().to_string();
    write_pointer(&p)?;
    Ok(format!("Listo: al reiniciar Orivon, los datos ({} MB) se moverán a {}", dir_size(current) / 1_048_576, dest.display()))
}

pub fn cancel_move() -> Result<()> {
    let mut p = read_pointer();
    p.pending_move_to.clear();
    write_pointer(&p)
}

fn sha256_file(path: &Path) -> Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Copies `src` into `dest` (merging; a file already present with the same size and hash is
/// kept) and verifies every file. Returns the number of files.
pub fn copy_verified(src: &Path, dest: &Path) -> Result<usize> {
    let mut files = Vec::new();
    walk(src, &mut files)?;
    let total: u64 = files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum();
    let mut done: u64 = 0;
    for f in &files {
        let rel = f.strip_prefix(src)?;
        let to = dest.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let len = std::fs::metadata(f)?.len();
        let src_hash = sha256_file(f)?;
        let already = std::fs::metadata(&to).map(|m| m.len() == len).unwrap_or(false) && sha256_file(&to).ok().as_deref() == Some(src_hash.as_str());
        if !already {
            std::fs::copy(f, &to).with_context(|| format!("copiando {}", rel.display()))?;
            let got = sha256_file(&to)?;
            anyhow::ensure!(got == src_hash, "verificación fallida en {}", rel.display());
        }
        done += len;
        if total > 0 {
            set_progress(Some(format!("Moviendo datos a {}: {}%", dest.display(), done * 100 / total)));
        }
    }
    Ok(files.len())
}

/// The database stores full paths (videos, narrations, scenes, drafts…). After a move they must
/// point to the new folder, or every earlier episode would look deleted. All or nothing.
pub fn rewrite_paths(conn: &mut rusqlite::Connection, old: &Path, new: &Path) -> Result<usize> {
    let (old, new) = (old.to_string_lossy().to_string(), new.to_string_lossy().to_string());
    let (old, new) = (old.trim_end_matches(['/', '\\']), new.trim_end_matches(['/', '\\']));
    // as written by the system, inside JSON (escaped backslashes) and with forward slashes
    let mut pairs = vec![(format!("{old}\\"), format!("{new}\\")), (format!("{old}/"), format!("{new}/"))];
    let esc = |s: &str| s.replace('\\', "\\\\");
    pairs.push((format!("{}\\\\", esc(old)), format!("{}\\\\", esc(new))));
    pairs.push((format!("{}/", old.replace('\\', "/")), format!("{}/", new.replace('\\', "/"))));
    pairs.dedup();
    let tx = conn.transaction()?;
    let mut changed = 0;
    let tables: Vec<String> = tx
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'audit%'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for t in tables {
        let cols: Vec<String> = tx
            .prepare(&format!("PRAGMA table_info(\"{t}\")"))?
            .query_map([], |r| r.get(1))?
            .collect::<rusqlite::Result<_>>()?;
        for c in cols {
            for (a, b) in &pairs {
                changed += tx.execute(
                    &format!("UPDATE \"{t}\" SET \"{c}\" = replace(\"{c}\", ?1, ?2) WHERE typeof(\"{c}\") = 'text' AND instr(\"{c}\", ?1) > 0"),
                    [a, b],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(changed)
}

/// Runs at startup, before the database is opened. Returns the data folder to use.
/// On any failure the old folder stays in use and the reason is recorded for the app.
pub fn apply_pending_move() -> PathBuf {
    let current = current_data_dir();
    let mut p = read_pointer();
    if p.pending_move_to.trim().is_empty() || std::env::var("ORIVON_DATA_DIR").map(|v| !v.trim().is_empty()).unwrap_or(false) {
        return current;
    }
    let dest = PathBuf::from(p.pending_move_to.trim());
    let stamp = chrono::Utc::now().format("%Y-%m-%d %H:%M").to_string();
    let result = (|| -> Result<usize> {
        anyhow::ensure!(!same_or_inside(&dest, &current), "destino inválido");
        anyhow::ensure!(!dest.join("orivon.db").exists() || !current.join("orivon.db").exists(), "el destino ya tiene una base de datos");
        std::fs::create_dir_all(&dest)?;
        let n = if current.exists() { copy_verified(&current, &dest)? } else { 0 };
        // The copied database must open and pass SQLite's own check.
        if dest.join("orivon.db").exists() {
            let mut conn = rusqlite::Connection::open(dest.join("orivon.db"))?;
            let ok: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
            anyhow::ensure!(ok == "ok", "la base de datos copiada no pasó la verificación: {ok}");
            rewrite_paths(&mut conn, &current, &dest)?;
        }
        Ok(n)
    })();
    set_progress(None);
    match result {
        Ok(n) => {
            p.data_dir = dest.to_string_lossy().to_string();
            p.pending_move_to.clear();
            p.last_move = format!("{stamp}: {n} archivos movidos de {} a {}", current.display(), dest.display());
            if write_pointer(&p).is_ok() {
                // Only now, with the pointer switched, is the old copy removed.
                if current.exists() && !same_or_inside(&current, &dest) {
                    let _ = std::fs::remove_dir_all(&current);
                }
                return dest;
            }
            current
        }
        Err(e) => {
            p.pending_move_to.clear();
            p.last_move = format!("{stamp}: no se movieron los datos ({e:#}); se sigue usando {}", current.display());
            let _ = write_pointer(&p);
            current
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_verified_merges_and_checks() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(a.path().join("renders/p1")).unwrap();
        std::fs::write(a.path().join("orivon.db"), b"db").unwrap();
        std::fs::write(a.path().join("renders/p1/v.mp4"), vec![7u8; 300_000]).unwrap();
        std::fs::write(a.path().join("models.partial"), b"skip").unwrap();
        // Destination already holds a big model (e.g. downloaded there earlier).
        std::fs::create_dir_all(b.path().join("models")).unwrap();
        std::fs::write(b.path().join("models/m.gguf"), b"model").unwrap();
        let n = copy_verified(a.path(), b.path()).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read(b.path().join("renders/p1/v.mp4")).unwrap().len(), 300_000);
        assert!(b.path().join("models/m.gguf").exists(), "existing files in the destination are kept");
        assert!(!b.path().join("models.partial").exists());
        // Running again is a no-op that still verifies.
        assert_eq!(copy_verified(a.path(), b.path()).unwrap(), 2);
    }

    #[test]
    fn nested_destinations_are_rejected() {
        assert!(same_or_inside(Path::new("C:\\A\\data"), Path::new("c:/a/data/")));
        assert!(same_or_inside(Path::new("C:/A/data/sub"), Path::new("C:/A/data")));
        assert!(!same_or_inside(Path::new("H:/Orivon/data"), Path::new("C:/Users/x/AppData/Local/Orivon/data")));
    }
}
