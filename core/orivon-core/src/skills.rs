//! Skills: packaged know-how (Markdown + JSON) that the whole team follows.
//!
//! A skill is the same folder format Claude uses (`SKILL.md` with a YAML header, optional
//! `PROMPT_SISTEMA.md` condensed for small models, `references/*.md`, `assets/objetivos.json`).
//! Orivon reads the text and the targets; it never runs the scripts inside a package.
//!
//! * The **primary** skill drives the video format: the script is written in its format, checked
//!   with its measured targets (see `skill_check`) and the renderer takes its palette and rules.
//! * Other **enabled** skills are added as extra guidance to the agents.
//! * The test mode improves the primary skill without changing its line: it proposes a
//!   *candidate revision* (a few extra rules + targets moved only inside the measured ranges),
//!   evaluates it on the next demo rounds and promotes it only if it scores at least as well as the
//!   current *champion*. Normal productions always use the champion. The original files are
//!   never edited, so the owner can always go back to the original.

use crate::brain::TaskKind;
use crate::db::DbPool;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const BUILTIN_ID: &str = "biblia-reels";
pub const SKETCH_ID: &str = "biblia-sketches";

/// The owner's style bibles, bundled so they are installed on every platform from the first run.
fn builtins() -> [(&'static str, &'static [(&'static str, &'static str)]); 2] {
    [(BUILTIN_ID, &BUILTIN_FILES), (SKETCH_ID, &SKETCH_FILES)]
}

const SKETCH_FILES: [(&str, &str); 9] = [
    ("SKILL.md", include_str!("../skills/biblia-sketches/SKILL.md")),
    ("PROMPT_SISTEMA.md", include_str!("../skills/biblia-sketches/PROMPT_SISTEMA.md")),
    ("README.md", include_str!("../skills/biblia-sketches/README.md")),
    ("assets/objetivos.json", include_str!("../skills/biblia-sketches/assets/objetivos.json")),
    ("references/biblia.md", include_str!("../skills/biblia-sketches/references/biblia.md")),
    ("references/plantillas.md", include_str!("../skills/biblia-sketches/references/plantillas.md")),
    ("scripts/metricas_sketch.py", include_str!("../skills/biblia-sketches/scripts/metricas_sketch.py")),
    ("scripts/guion_turnos.json", include_str!("../skills/biblia-sketches/scripts/guion_turnos.json")),
    ("assets/banco.json", include_str!("../skills/biblia-sketches/assets/banco.json")),
];

/// The tech/explainer bible.
const BUILTIN_FILES: [(&str, &str); 16] = [
    ("SKILL.md", include_str!("../skills/biblia-reels/SKILL.md")),
    ("PROMPT_SISTEMA.md", include_str!("../skills/biblia-reels/PROMPT_SISTEMA.md")),
    ("README.md", include_str!("../skills/biblia-reels/README.md")),
    ("Modelfile", include_str!("../skills/biblia-reels/Modelfile")),
    ("assets/objetivos.json", include_str!("../skills/biblia-reels/assets/objetivos.json")),
    ("references/biblia.md", include_str!("../skills/biblia-reels/references/biblia.md")),
    ("references/plantillas.md", include_str!("../skills/biblia-reels/references/plantillas.md")),
    ("scripts/validar_guion.py", include_str!("../skills/biblia-reels/scripts/validar_guion.py")),
    ("scripts/generar_local.py", include_str!("../skills/biblia-reels/scripts/generar_local.py")),
    ("scripts/analisis/README.md", include_str!("../skills/biblia-reels/scripts/analisis/README.md")),
    ("scripts/analisis/analizar.py", include_str!("../skills/biblia-reels/scripts/analisis/analizar.py")),
    ("scripts/analisis/beats.py", include_str!("../skills/biblia-reels/scripts/analisis/beats.py")),
    ("scripts/analisis/estructura_ejemplo.json", include_str!("../skills/biblia-reels/scripts/analisis/estructura_ejemplo.json")),
    ("scripts/analisis/guion_metricas.py", include_str!("../skills/biblia-reels/scripts/analisis/guion_metricas.py")),
    ("scripts/analisis/requirements.txt", include_str!("../skills/biblia-reels/scripts/analisis/requirements.txt")),
    ("scripts/analisis/transcribir.py", include_str!("../skills/biblia-reels/scripts/analisis/transcribir.py")),
];

/// Demo rounds a candidate revision is evaluated on before it is promoted or retired.
pub const EVAL_ROUNDS: usize = 3;
/// Champion rounds between two proposals.
pub const PROPOSE_EVERY: usize = 3;
const MAX_RULES: usize = 8;
const MAX_PACKAGE_BYTES: u64 = 25 * 1024 * 1024;
const MAX_PACKAGE_FILES: usize = 300;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Revision {
    pub skill_id: String,
    pub rev: i64,
    /// champion | candidate | retired
    pub status: String,
    pub rules: Vec<String>,
    /// {"guion.ppm_total": 186, ...}: new "objetivo" values, always inside the measured range.
    pub targets: Value,
    pub rationale: String,
    pub created_at: String,
    pub decided_at: Option<String>,
    pub runs: usize,
    pub avg_score: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub enabled: bool,
    pub primary: bool,
    /// Takes turns with the others when the skills alternate.
    pub in_rotation: bool,
    /// Drives a whole video format (has measured script targets): only these can alternate.
    pub drives_format: bool,
    pub kind: String,
    pub episodes: i64,
    pub builtin: bool,
    pub has_targets: bool,
    pub has_compact_prompt: bool,
    pub files: Vec<String>,
    pub installed_at: String,
    pub updated_at: String,
    pub champion: Option<Revision>,
    pub candidate: Option<Revision>,
    /// "1.0-r2"
    pub version_label: String,
}

/// What the agents use for one production.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActiveSkill {
    pub id: String,
    pub name: String,
    pub version_label: String,
    pub rev: i64,
    pub candidate: bool,
    /// Condensed instructions (PROMPT_SISTEMA.md or the SKILL.md body).
    pub prompt: String,
    pub templates: String,
    /// Effective targets (the skill's objetivos.json with the revision's adjustments).
    pub targets: Value,
    pub rules: Vec<String>,
}

impl ActiveSkill {
    /// The skill has measured targets for scripts: Orivon writes and checks in its format.
    pub fn has_script_targets(&self) -> bool {
        self.targets.get("guion").map(|g| g.is_object()).unwrap_or(false)
    }
    /// Comedy sketches of two characters (own writer, animation and checks).
    pub fn is_sketch(&self) -> bool {
        is_sketch(&self.targets)
    }
}

fn is_sketch(targets: &Value) -> bool {
    targets.pointer("/formato/tipo").and_then(|t| t.as_str()) == Some("sketch")
}

pub fn skills_dir(ws: &Path) -> PathBuf {
    ws.join("skills")
}

fn hash(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    hex::encode(&h.finalize()[..12])
}

/// Minimal YAML front-matter reader: name, description (plain or folded), metadata.version.
pub fn front_matter(md: &str) -> (String, String, String, String) {
    let text = md.trim_start_matches('\u{feff}');
    let mut name = String::new();
    let mut desc = String::new();
    let mut version = String::new();
    let mut body = text.to_string();
    if let Some(rest) = text.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            let head = &rest[..end];
            body = rest[end + 4..].trim_start_matches(['\r', '\n']).to_string();
            let lines: Vec<&str> = head.lines().collect();
            let mut i = 0;
            while i < lines.len() {
                let l = lines[i];
                let t = l.trim();
                let unq = |v: &str| v.trim().trim_matches('"').trim_matches('\'').to_string();
                if let Some(v) = l.strip_prefix("name:") {
                    name = unq(v);
                } else if let Some(v) = l.strip_prefix("description:") {
                    let v = v.trim();
                    if v.starts_with('>') || v.starts_with('|') || v.is_empty() {
                        let mut parts = Vec::new();
                        while i + 1 < lines.len() && (lines[i + 1].starts_with(' ') || lines[i + 1].starts_with('\t')) {
                            i += 1;
                            parts.push(lines[i].trim());
                        }
                        desc = parts.join(" ");
                    } else {
                        desc = unq(v);
                    }
                } else if let Some(v) = t.strip_prefix("version:") {
                    version = unq(v);
                }
                i += 1;
            }
        }
    }
    (name, desc, if version.is_empty() { "1.0".into() } else { version }, body)
}

fn sanitize_id(s: &str) -> String {
    let mut out: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out.trim_matches('-').chars().take(48).collect()
}

/// Reads a skill folder on disk into the DB row texts.
struct Loaded {
    name: String,
    description: String,
    version: String,
    prompt: String,
    skill_md: String,
    templates: String,
    targets: Value,
    files: Vec<String>,
}

fn list_files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else if let Ok(rel) = p.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn load_dir(dir: &Path) -> Result<Loaded> {
    let skill_md = std::fs::read_to_string(dir.join("SKILL.md")).context("la skill no tiene SKILL.md")?;
    let (name, description, version, body) = front_matter(&skill_md);
    let prompt = std::fs::read_to_string(dir.join("PROMPT_SISTEMA.md")).unwrap_or(body);
    let templates = std::fs::read_to_string(dir.join("references").join("plantillas.md")).unwrap_or_default();
    let targets = std::fs::read_to_string(dir.join("assets").join("objetivos.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    let name = if name.is_empty() { dir.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default() } else { name };
    Ok(Loaded { name, description, version, prompt, skill_md, templates, targets, files: list_files(dir) })
}

fn upsert(db: &DbPool, id: &str, l: &Loaded, builtin: bool, make_primary: bool) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let h = hash(&[&l.skill_md, &l.prompt, &l.templates, &l.targets.to_string()]);
    let conn = db.lock().unwrap();
    let exists: bool = conn.query_row("SELECT COUNT(*) FROM skills WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).map(|n| n > 0)?;
    if exists {
        conn.execute(
            "UPDATE skills SET name=?2, description=?3, version=?4, prompt=?5, skill_md=?6, templates=?7, targets_json=?8, files_json=?9,
             content_hash=?10, builtin=?11, updated_at=?12 WHERE id=?1",
            params![id, l.name, l.description, l.version, l.prompt, l.skill_md, l.templates, l.targets.to_string(), serde_json::to_string(&l.files)?, h, builtin as i64, now],
        )?;
    } else {
        conn.execute(
            "INSERT INTO skills (id, name, description, version, enabled, is_primary, builtin, prompt, skill_md, templates, targets_json, files_json, content_hash, installed_at, updated_at)
             VALUES (?1,?2,?3,?4,1,0,?5,?6,?7,?8,?9,?10,?11,?12,?12)",
            params![id, l.name, l.description, l.version, builtin as i64, l.prompt, l.skill_md, l.templates, l.targets.to_string(), serde_json::to_string(&l.files)?, h, now],
        )?;
    }
    let has_primary: i64 = conn.query_row("SELECT COUNT(*) FROM skills WHERE is_primary = 1 AND enabled = 1", [], |r| r.get(0))?;
    if make_primary || has_primary == 0 {
        conn.execute("UPDATE skills SET is_primary = (id = ?1)", [id])?;
    }
    let has_rev: i64 = conn.query_row("SELECT COUNT(*) FROM skill_revisions WHERE skill_id = ?1", [id], |r| r.get(0))?;
    if has_rev == 0 {
        conn.execute(
            "INSERT INTO skill_revisions (skill_id, rev, status, rules_json, targets_json, rationale, created_at) VALUES (?1, 0, 'champion', '[]', '{}', 'Versión original', ?2)",
            params![id, now],
        )?;
    }
    Ok(())
}

/// Installs (or refreshes) the bundled style bibles. Called at startup; keeps the owner's
/// enabled/primary choices and the learned revisions.
pub fn ensure_builtin(db: &DbPool, ws: &Path) -> Result<()> {
    for (id, bundle) in builtins() {
        ensure_bundle(db, ws, id, bundle)?;
    }
    Ok(())
}

fn ensure_bundle(db: &DbPool, ws: &Path, id: &str, bundle: &[(&str, &str)]) -> Result<()> {
    let dir = skills_dir(ws).join(id);
    let bundled = hash(&bundle.iter().map(|(_, c)| *c).collect::<Vec<_>>());
    let marker = dir.join(".orivon-bundle");
    let fresh = std::fs::read_to_string(&marker).map(|m| m.trim() == bundled).unwrap_or(false);
    if !fresh {
        for (rel, content) in bundle {
            let p = dir.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&p, content)?;
        }
        std::fs::write(&marker, &bundled)?;
    }
    let first_time = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM skills WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).unwrap_or(0) == 0
    };
    if first_time || !fresh {
        let mut l = load_dir(&dir)?;
        l.files.retain(|f| f != ".orivon-bundle");
        upsert(db, id, &l, true, first_time && id == BUILTIN_ID)?;
    }
    Ok(())
}

/// Installs a `.skill` / `.zip` package uploaded by the owner. The archive is extracted with path
/// checks (no absolute paths or `..`), size and file-count limits; nothing in it is executed.
pub fn install_package(db: &DbPool, ws: &Path, file_name: &str, bytes: &[u8]) -> Result<SkillInfo> {
    anyhow::ensure!(bytes.len() > 22, "el archivo está vacío");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).context("no es un paquete .skill/.zip válido")?;
    anyhow::ensure!(zip.len() <= MAX_PACKAGE_FILES, "el paquete tiene demasiados archivos");
    // Find SKILL.md: at the root or inside one top folder.
    let mut root: Option<String> = None;
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        total += f.size();
        let Some(p) = f.enclosed_name() else { anyhow::bail!("el paquete contiene rutas no permitidas") };
        let s = p.to_string_lossy().replace('\\', "/");
        if s.ends_with("SKILL.md") {
            let prefix = s.trim_end_matches("SKILL.md").to_string();
            if prefix.matches('/').count() <= 1 && root.as_ref().map(|r| prefix.len() < r.len()).unwrap_or(true) {
                root = Some(prefix);
            }
        }
    }
    anyhow::ensure!(total <= MAX_PACKAGE_BYTES, "el paquete pesa más de 25 MB descomprimido");
    let root = root.ok_or_else(|| anyhow::anyhow!("el paquete no tiene SKILL.md"))?;
    // Read SKILL.md first for the id.
    let skill_md = {
        let mut f = zip.by_name(&format!("{root}SKILL.md"))?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut f, &mut s).context("SKILL.md no es texto UTF-8")?;
        s
    };
    let (name, _, _, _) = front_matter(&skill_md);
    let base = if !name.is_empty() {
        name
    } else if !root.is_empty() {
        root.trim_end_matches('/').to_string()
    } else {
        file_name.rsplit(['/', '\\']).next().unwrap_or("skill").trim_end_matches(".skill").trim_end_matches(".zip").to_string()
    };
    let id = sanitize_id(&base);
    anyhow::ensure!(!id.is_empty(), "nombre de skill no válido");
    let dest = skills_dir(ws).join(&id);
    let staging = skills_dir(ws).join(format!(".tmp-{id}"));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(p) = f.enclosed_name() else { continue };
        let s = p.to_string_lossy().replace('\\', "/");
        let Some(rel) = s.strip_prefix(&root) else { continue };
        if rel.is_empty() || f.is_dir() {
            continue;
        }
        let out = staging.join(rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = std::fs::File::create(&out)?;
        std::io::copy(&mut f, &mut w)?;
    }
    let loaded = load_dir(&staging)?;
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&staging, &dest).or_else(|_| {
        // cross-device or locked: copy then clean
        copy_dir(&staging, &dest).map(|_| {
            let _ = std::fs::remove_dir_all(&staging);
        })
    })?;
    upsert(db, &id, &loaded, builtins().iter().any(|(b, _)| *b == id), false)?;
    get(db, &id).ok_or_else(|| anyhow::anyhow!("no se pudo registrar la skill"))
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t)?;
        } else {
            std::fs::copy(&p, &t)?;
        }
    }
    Ok(())
}

fn row_revision(r: &rusqlite::Row) -> rusqlite::Result<Revision> {
    let rules: String = r.get(3)?;
    let targets: String = r.get(4)?;
    Ok(Revision {
        skill_id: r.get(0)?,
        rev: r.get(1)?,
        status: r.get(2)?,
        rules: serde_json::from_str(&rules).unwrap_or_default(),
        targets: serde_json::from_str(&targets).unwrap_or(json!({})),
        rationale: r.get(5)?,
        created_at: r.get(6)?,
        decided_at: r.get(7)?,
        runs: 0,
        avg_score: None,
    })
}

const REV_COLS: &str = "skill_id, rev, status, rules_json, targets_json, rationale, created_at, decided_at";

fn with_stats(db: &DbPool, mut r: Revision) -> Revision {
    let scores = run_scores(db, &r.skill_id, Some(r.rev), 50);
    r.runs = scores.len();
    r.avg_score = (!scores.is_empty()).then(|| (scores.iter().sum::<f64>() / scores.len() as f64 * 10.0).round() / 10.0);
    r
}

pub fn revisions(db: &DbPool, skill_id: &str) -> Vec<Revision> {
    let list: Vec<Revision> = {
        let conn = db.lock().unwrap();
        let Ok(mut st) = conn.prepare(&format!("SELECT {REV_COLS} FROM skill_revisions WHERE skill_id = ?1 ORDER BY rev DESC")) else { return vec![] };
        st.query_map([skill_id], row_revision).map(|it| it.flatten().collect()).unwrap_or_default()
    };
    list.into_iter().map(|r| with_stats(db, r)).collect()
}

fn revision_with(db: &DbPool, skill_id: &str, status: &str) -> Option<Revision> {
    let r = {
        let conn = db.lock().unwrap();
        conn.query_row(
            &format!("SELECT {REV_COLS} FROM skill_revisions WHERE skill_id = ?1 AND status = ?2 ORDER BY rev DESC LIMIT 1"),
            params![skill_id, status],
            row_revision,
        )
        .optional()
        .ok()
        .flatten()
    }?;
    Some(with_stats(db, r))
}

fn label(version: &str, rev: i64) -> String {
    if rev == 0 {
        version.to_string()
    } else {
        format!("{version}-r{rev}")
    }
}

pub fn list(db: &DbPool) -> Vec<SkillInfo> {
    let ids: Vec<String> = {
        let conn = db.lock().unwrap();
        conn.prepare("SELECT id FROM skills ORDER BY is_primary DESC, builtin DESC, name")
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|it| it.flatten().collect()))
            .unwrap_or_default()
    };
    ids.iter().filter_map(|id| get(db, id)).collect()
}

pub fn get(db: &DbPool, id: &str) -> Option<SkillInfo> {
    let mut info = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT id, name, description, version, enabled, is_primary, builtin, targets_json, files_json, prompt, skill_md, installed_at, updated_at, in_rotation,
                    (SELECT COUNT(*) FROM projects p WHERE json_extract(p.script_json, '$.skill.id') = skills.id) FROM skills WHERE id = ?1",
            [id],
            |r| {
                let targets: String = r.get(7)?;
                let files: String = r.get(8)?;
                let prompt: String = r.get(9)?;
                let md: String = r.get(10)?;
                let t: Value = serde_json::from_str(&targets).unwrap_or(json!({}));
                Ok(SkillInfo {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    version: r.get(3)?,
                    enabled: r.get::<_, i64>(4)? == 1,
                    primary: r.get::<_, i64>(5)? == 1,
                    in_rotation: r.get::<_, i64>(13)? == 1,
                    drives_format: is_sketch(&t) || t.get("guion").map(|g| g.is_object()).unwrap_or(false),
                    kind: if is_sketch(&t) { "sketch" } else if t.get("guion").is_some() { "narrado" } else { "guia" }.into(),
                    episodes: r.get(14)?,
                    builtin: r.get::<_, i64>(6)? == 1,
                    has_targets: t.as_object().map(|o| !o.is_empty()).unwrap_or(false),
                    has_compact_prompt: !prompt.is_empty() && prompt != front_matter(&md).3,
                    files: serde_json::from_str(&files).unwrap_or_default(),
                    installed_at: r.get(11)?,
                    updated_at: r.get(12)?,
                    ..Default::default()
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }?;
    info.champion = revision_with(db, id, "champion");
    info.candidate = revision_with(db, id, "candidate");
    info.version_label = label(&info.version, info.champion.as_ref().map(|r| r.rev).unwrap_or(0));
    Some(info)
}

pub fn set_enabled(db: &DbPool, id: &str, enabled: bool) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute("UPDATE skills SET enabled = ?2, is_primary = CASE WHEN ?2 = 0 THEN 0 ELSE is_primary END WHERE id = ?1", params![id, enabled as i64])?;
    anyhow::ensure!(n > 0, "esa skill no existe");
    Ok(())
}

/// Makes `id` the skill that drives the video format (or none with an empty id).
pub fn set_primary(db: &DbPool, id: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    if id.is_empty() {
        conn.execute("UPDATE skills SET is_primary = 0", [])?;
        return Ok(());
    }
    let n = conn.execute("UPDATE skills SET enabled = 1 WHERE id = ?1", [id])?;
    anyhow::ensure!(n > 0, "esa skill no existe");
    conn.execute("UPDATE skills SET is_primary = (id = ?1)", [id])?;
    Ok(())
}

pub fn delete(db: &DbPool, ws: &Path, id: &str) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        let builtin: Option<i64> = conn.query_row("SELECT builtin FROM skills WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        anyhow::ensure!(builtin.is_some(), "esa skill no existe");
        anyhow::ensure!(builtin != Some(1), "La skill incluida no se borra: desactívala si no quieres usarla");
        conn.execute("DELETE FROM skills WHERE id = ?1", [id])?;
        conn.execute("DELETE FROM skill_revisions WHERE skill_id = ?1", [id])?;
    }
    let _ = std::fs::remove_dir_all(skills_dir(ws).join(id));
    Ok(())
}

/// Reads one text file of an installed skill (for the viewer). Paths stay inside the folder.
pub fn read_file(ws: &Path, id: &str, rel: &str) -> Result<String> {
    anyhow::ensure!(!rel.contains("..") && !rel.starts_with(['/', '\\']) && !rel.contains(':'), "ruta no permitida");
    let p = skills_dir(ws).join(sanitize_id(id)).join(rel);
    let meta = std::fs::metadata(&p).context("ese archivo no existe")?;
    anyhow::ensure!(meta.len() < 2 * 1024 * 1024, "archivo demasiado grande para mostrarlo");
    String::from_utf8(std::fs::read(&p)?).map_err(|_| anyhow::anyhow!("no es un archivo de texto"))
}

// ---------------------------------------------------------------------------------------------
// The active skill for a production
// ---------------------------------------------------------------------------------------------

/// Applies a revision's adjustments ("guion.ppm_total": 186) to the "objetivo" fields.
pub fn apply_targets(base: &Value, adj: &Value) -> Value {
    let mut t = base.clone();
    if let Some(map) = adj.as_object() {
        for (k, v) in map {
            let Some(val) = v.as_f64() else { continue };
            let ptr = format!("/{}", k.replace('.', "/"));
            if let Some(node) = t.pointer_mut(&ptr).filter(|n| n.is_object()) {
                node["objetivo"] = json!(val);
            }
        }
    }
    t
}

/// Skill in charge of the episode being made or audited (None = the main one).
static TURN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Puts a skill in charge until `end_turn` (the auditors use the one that made the episode).
pub fn take_turn(id: &str) {
    *TURN.lock().unwrap() = Some(id.to_string());
}

pub fn end_turn() {
    *TURN.lock().unwrap() = None;
}

/// rotate | fixed
pub fn mode(db: &DbPool) -> String {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT skill_mode FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap_or_else(|_| "rotate".into())
}

pub fn set_mode(db: &DbPool, mode: &str) -> Result<()> {
    anyhow::ensure!(["rotate", "fixed"].contains(&mode), "modo no válido");
    let conn = db.lock().unwrap();
    conn.execute("UPDATE company_state SET skill_mode = ?1 WHERE id = 1", [mode])?;
    Ok(())
}

pub fn set_in_rotation(db: &DbPool, id: &str, on: bool) -> Result<()> {
    let conn = db.lock().unwrap();
    let n = conn.execute("UPDATE skills SET in_rotation = ?2 WHERE id = ?1", params![id, on as i64])?;
    anyhow::ensure!(n > 0, "esa skill no existe");
    Ok(())
}

/// Whose turn is it: among the enabled skills that drive a format, the one whose last episode is
/// the oldest (one that never made any goes first; the main one breaks ties).
pub fn next_in_turn(db: &DbPool) -> Option<String> {
    let rows: Vec<(String, String, Option<String>)> = {
        let conn = db.lock().unwrap();
        conn.prepare(
            "SELECT s.id, s.targets_json, (SELECT MAX(p.created_at) FROM projects p WHERE json_extract(p.script_json, '$.skill.id') = s.id)
             FROM skills s WHERE s.enabled = 1 AND s.in_rotation = 1 ORDER BY s.is_primary DESC, s.builtin DESC, s.name",
        )
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default()
    };
    rows.into_iter()
        .filter(|(_, t, _)| serde_json::from_str::<Value>(t).map(|t| is_sketch(&t) || t.get("guion").map(|g| g.is_object()).unwrap_or(false)).unwrap_or(false))
        .min_by(|a, b| a.2.cmp(&b.2))
        .map(|(id, _, _)| id)
}

/// The calendar already decided which skill makes the next episode.
static CHOSEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn choose_next(id: &str) {
    *CHOSEN.lock().unwrap() = Some(id.to_string()).filter(|s| !s.is_empty());
}

/// Decides the skill of the next episode and puts it in charge.
pub fn begin_turn(db: &DbPool) -> Option<ActiveSkill> {
    end_turn();
    let chosen = CHOSEN.lock().unwrap().take();
    if let Some(id) = chosen.filter(|id| get(db, id).map(|s| s.enabled).unwrap_or(false)) {
        take_turn(&id);
    } else if mode(db) == "rotate" {
        if let Some(id) = next_in_turn(db) {
            take_turn(&id);
        }
    }
    let sk = primary(db);
    if let Some(s) = &sk {
        crate::operation::stage("Skill", &format!("Este video lo hace la skill «{}»", s.name));
    }
    sk
}

/// The skill in charge as the agents should use it now: the candidate revision while the test mode
/// is evaluating it, the champion otherwise.
pub fn primary(db: &DbPool) -> Option<ActiveSkill> {
    let evaluating = crate::testmode::in_round();
    let turn = TURN.lock().unwrap().clone().unwrap_or_default();
    let (id, name, version, prompt, templates, targets): (String, String, String, String, String, String) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT id, name, version, prompt, templates, targets_json FROM skills
             WHERE enabled = 1 AND (id = ?1 OR is_primary = 1) ORDER BY (id = ?1) DESC LIMIT 1",
            [&turn],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .ok()
        .flatten()
    }?;
    let rev = if evaluating { revision_with(db, &id, "candidate").or_else(|| revision_with(db, &id, "champion")) } else { revision_with(db, &id, "champion") };
    let base: Value = serde_json::from_str(&targets).unwrap_or(json!({}));
    let rev = rev.unwrap_or_default();
    Some(ActiveSkill {
        version_label: label(&version, rev.rev),
        candidate: rev.status == "candidate",
        rev: rev.rev,
        targets: apply_targets(&base, &rev.targets),
        rules: rev.rules.into_iter().filter(|r| crate::knowledge::usable_rule(r)).collect(),
        id,
        name,
        prompt,
        templates,
    })
}

/// Splits a condensed prompt into (heading, text) sections. Headings are lines whose first word
/// is an all-caps word (MODOS, REGLAS VISUALES, COLOR (estilo tech)…).
fn sections(prompt: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![(String::new(), String::new())];
    for line in prompt.lines() {
        let t = line.trim();
        let first = t.split_whitespace().next().unwrap_or("");
        let heading = first.chars().count() >= 4
            && first.chars().all(|c| c.is_alphabetic() && (c.is_uppercase() || !c.is_lowercase()))
            && !t.starts_with(['-', '|', '['])
            && t.split_whitespace().nth(1).map(|w| !w.ends_with(':')).unwrap_or(true);
        if heading {
            out.push((t.to_string(), String::new()));
        }
        let last = out.last_mut().unwrap();
        last.1.push_str(line);
        last.1.push('\n');
    }
    out.retain(|(_, b)| !b.trim().is_empty());
    out
}

/// The parts of the skill each agent needs (keeps small local models within their context).
fn excerpt(prompt: &str, task: TaskKind) -> String {
    let secs = sections(prompt);
    if secs.len() < 3 {
        return prompt.chars().take(7000).collect();
    }
    let want = |h: &str| -> bool {
        let h = h.to_uppercase();
        match task {
            TaskKind::Script | TaskKind::Critic => true,
            TaskKind::Light => h.is_empty() || h.contains("VISUAL") || h.contains("COLOR") || h.contains("ARTE"),
            TaskKind::Strategy | TaskKind::Research => h.is_empty() || h.contains("FORMATO") && !h.contains("GUION") || h.contains("REGLAS DE GUION"),
        }
    };
    secs.into_iter().filter(|(h, _)| want(h)).map(|(_, b)| b).collect::<Vec<_>>().join("\n")
}

fn targets_summary(t: &Value) -> String {
    let g = &t["guion"];
    let mut out = Vec::new();
    for (k, label) in [
        ("ppm_total", "palabras por minuto"),
        ("gancho_palabras", "palabras del gancho"),
        ("palabras_por_oracion", "palabras por frase"),
        ("item_dur_s", "segundos por ítem"),
        ("cta_inicio_pct", "% del video donde empieza el CTA"),
    ] {
        if let Some(n) = g.get(k) {
            let obj = n.get("objetivo").and_then(|v| v.as_f64());
            let (lo, hi) = (n.get("min").and_then(|v| v.as_f64()), n.get("max").and_then(|v| v.as_f64()));
            if let (Some(lo), Some(hi)) = (lo, hi) {
                out.push(match obj {
                    Some(o) => format!("{label}: {o} ({lo}–{hi})"),
                    None => format!("{label}: {lo}–{hi}"),
                });
            }
        }
    }
    out.join("; ")
}

/// Orivon-specific adaptations of any style skill (the voice is synthesized and nothing is sent
/// to commenters automatically).
pub const ORIVON_NOTES: &str = "ADAPTACIÓN A ORIVON (obligatoria): todo lo que va en VOZ se locuta con voz sintética, así que nunca escribas \
[DATO: …], corchetes, emojis ni acotaciones en la VOZ; si no tienes una cifra verificable, no la uses. Orivon no envía archivos a quien comenta: \
si el CTA es «Comenta [PALABRA]…», promete algo que el canal sí publica (la parte 2, el siguiente video) o pide una opinión. La firma del canal se añade sola: no la escribas.";

/// The part of the skill an auditor judges with: script and subtitle rules, never its palette (each
/// episode has its own art direction).
pub fn rules_for_auditor(db: &DbPool, task: TaskKind) -> String {
    let Some(sk) = primary(db) else { return String::new() };
    let want = |h: &str| {
        let h = h.to_uppercase();
        if h.contains("COLOR") || h.contains("CHEQUEO") {
            return false;
        }
        match task {
            TaskKind::Critic => h.contains("GUION") || h.contains("SONIDO") || h.contains("SUBT") || h.contains("REMATE") || h.contains("VOZ"),
            _ => h.contains("VISUAL") || h.contains("SUBT"),
        }
    };
    let text: String = sections(&sk.prompt).into_iter().filter(|(h, _)| want(h)).map(|(_, b)| b).collect::<Vec<_>>().join("\n");
    // lines that fix colours, signature or effects the renderer applies on its own
    let text: String = text.lines().filter(|l| !["#", "azul noche", "@usuario", "crash zoom", "mascota"].iter().any(|b| l.to_lowercase().contains(b) && !l.starts_with('#'))).collect::<Vec<_>>().join("\n");
    if text.trim().is_empty() { String::new() } else { format!("\n\nREGLAS DEL FORMATO («{}»):\n{}\n", sk.name, text.chars().take(2600).collect::<String>()) }
}

/// Text appended to every agent's system prompt (via knowledge::context_for).
pub fn context_for(db: &DbPool, task: TaskKind) -> String {
    let mut out = String::new();
    if let Some(sk) = primary(db) {
        out.push_str(&format!(
            "\n\nSKILL PRINCIPAL «{}» v{} (manda sobre el estilo genérico; sus números son mediciones reales):\n{}\n",
            sk.name,
            sk.version_label,
            excerpt(&sk.prompt, task).trim()
        ));
        if !sk.rules.is_empty() {
            out.push_str("\nAJUSTES APRENDIDOS EN MODO PRUEBA (afinan la skill sin cambiar su línea):\n");
            for r in &sk.rules {
                out.push_str(&format!("- {r}\n"));
            }
        }
        let ts = targets_summary(&sk.targets);
        if !ts.is_empty() && !matches!(task, TaskKind::Light) {
            out.push_str(&format!("Objetivos vigentes: {ts}.\n"));
        }
        if matches!(task, TaskKind::Script | TaskKind::Critic) && !sk.is_sketch() {
            out.push_str(ORIVON_NOTES);
            out.push('\n');
        }
    }
    // Other enabled skills: short extra guidance for the writers and reviewers.
    if matches!(task, TaskKind::Script | TaskKind::Critic | TaskKind::Strategy) {
        let extra: Vec<(String, String)> = {
            let conn = db.lock().unwrap();
            conn.prepare("SELECT name, prompt FROM skills WHERE enabled = 1 AND is_primary = 0 AND json_extract(targets_json, '$.guion') IS NULL AND json_extract(targets_json, '$.formato.tipo') IS NULL ORDER BY name")
                .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
                .unwrap_or_default()
        };
        for (name, prompt) in extra.into_iter().take(3) {
            let p: String = prompt.chars().take(2500).collect();
            out.push_str(&format!("\n\nSKILL ADICIONAL «{name}» (úsala si aplica al tema):\n{}\n", p.trim()));
        }
    }
    out
}

/// The "fórmulas" section of the templates (hooks, re-hooks, CTAs): short enough for local models.
pub fn formulas(sk: &ActiveSkill) -> String {
    let t = &sk.templates;
    if let Some(p) = t.find("## 5.") {
        let rest = &t[p..];
        let end = rest[4..].find("\n## ").map(|e| e + 4).unwrap_or(rest.len());
        return rest[..end].trim().to_string();
    }
    String::new()
}

// ---------------------------------------------------------------------------------------------
// Runs and evolution (test mode)
// ---------------------------------------------------------------------------------------------

pub fn record_run(db: &DbPool, project_id: &str, skill_id: &str, rev: i64, demo: bool, compliance: Option<f64>, auditors: Option<f64>, qa: Option<f64>) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO skill_runs (project_id, skill_id, rev, demo, compliance, auditors, qa, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(project_id) DO UPDATE SET compliance = COALESCE(excluded.compliance, compliance), auditors = COALESCE(excluded.auditors, auditors), qa = COALESCE(excluded.qa, qa)",
        params![project_id, skill_id, rev, demo as i64, compliance, auditors, qa, Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

pub fn set_run_stars(db: &DbPool, project_id: &str, stars: i64) {
    let conn = db.lock().unwrap();
    let _ = conn.execute("UPDATE skill_runs SET stars = ?2 WHERE project_id = ?1", params![project_id, stars.clamp(1, 5)]);
}

/// 0–100 per run: skill compliance 40 %, auditors 35 %, QA 25 %; the owner's stars, when given,
/// weigh as much as all of that together.
fn run_score(compliance: Option<f64>, auditors: Option<f64>, qa: Option<f64>, stars: Option<i64>) -> Option<f64> {
    let parts: Vec<(f64, f64)> = [(compliance, 0.40), (auditors, 0.35), (qa, 0.25)].into_iter().filter_map(|(v, w)| v.map(|v| (v, w))).collect();
    let wsum: f64 = parts.iter().map(|(_, w)| w).sum();
    let machine = (wsum > 0.0).then(|| parts.iter().map(|(v, w)| v * w).sum::<f64>() / wsum);
    match (machine, stars) {
        (Some(m), Some(s)) => Some(0.5 * m + 0.5 * s as f64 * 20.0),
        (None, Some(s)) => Some(s as f64 * 20.0),
        (m, None) => m,
    }
}

fn run_scores(db: &DbPool, skill_id: &str, rev: Option<i64>, limit: usize) -> Vec<f64> {
    let conn = db.lock().unwrap();
    let sql = "SELECT compliance, auditors, qa, stars FROM skill_runs WHERE skill_id = ?1 AND (?2 IS NULL OR rev = ?2) AND demo = 1 ORDER BY created_at DESC LIMIT ?3";
    conn.prepare(sql)
        .and_then(|mut st| {
            st.query_map(params![skill_id, rev, limit as i64], |r| Ok(run_score(r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .map(|it| it.flatten().flatten().collect())
        })
        .unwrap_or_default()
}

fn runs_since(db: &DbPool, skill_id: &str, rev: i64, since: &str) -> usize {
    let conn = db.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM skill_runs WHERE skill_id = ?1 AND rev = ?2 AND demo = 1 AND created_at > ?3",
        params![skill_id, rev, since],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0) as usize
}

/// Keeps only adjustments of numeric targets that exist in the skill, clamped to their measured
/// range: the line of the skill can be fine-tuned, never moved outside what was measured.
pub fn sanitize_targets(base: &Value, proposed: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(map) = proposed.as_object() {
        for (k, v) in map.iter().take(6) {
            let Some(val) = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())) else { continue };
            let mut node = base;
            let mut ok = true;
            for part in k.split('.') {
                match node.get(part) {
                    Some(n) => node = n,
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            let (lo, hi) = (node.get("min").and_then(|x| x.as_f64()), node.get("max").and_then(|x| x.as_f64()));
            if let (true, Some(lo), Some(hi)) = (ok, lo, hi) {
                let v = (val.clamp(lo, hi) * 10.0).round() / 10.0;
                out.insert(k.clone(), json!(v));
            }
        }
    }
    Value::Object(out)
}

fn clean_rules(rules: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rules {
        let r = r.trim().trim_start_matches(['-', '*', '•', ' ']).trim().to_string();
        let n = r.chars().count();
        if !(12..=240).contains(&n) || !crate::knowledge::usable_rule(&r) {
            continue;
        }
        if !out.iter().any(|o| crate::knowledge::same_rule(o, &r)) {
            out.push(r);
        }
    }
    out
}

fn set_status(db: &DbPool, skill_id: &str, rev: i64, status: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    if status == "champion" {
        conn.execute(
            "UPDATE skill_revisions SET status = 'retired', decided_at = ?2 WHERE skill_id = ?1 AND status = 'champion'",
            params![skill_id, Utc::now().to_rfc3339()],
        )?;
    }
    let n = conn.execute(
        "UPDATE skill_revisions SET status = ?3, decided_at = ?4 WHERE skill_id = ?1 AND rev = ?2",
        params![skill_id, rev, status, Utc::now().to_rfc3339()],
    )?;
    anyhow::ensure!(n > 0, "esa revisión no existe");
    Ok(())
}

/// Owner action: make a revision the champion (also to go back to the original, rev 0).
pub fn promote(db: &DbPool, skill_id: &str, rev: i64) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        // a pending candidate other than this one is dropped
        conn.execute(
            "UPDATE skill_revisions SET status = 'retired', decided_at = ?3 WHERE skill_id = ?1 AND status = 'candidate' AND rev <> ?2",
            params![skill_id, rev, Utc::now().to_rfc3339()],
        )?;
    }
    set_status(db, skill_id, rev, "champion")
}

/// Owner action: discard a candidate.
pub fn retire(db: &DbPool, skill_id: &str, rev: i64) -> Result<()> {
    let is_champion = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT status FROM skill_revisions WHERE skill_id = ?1 AND rev = ?2", params![skill_id, rev], |r| r.get::<_, String>(0))
            .optional()?
            .map(|s| s == "champion")
            .unwrap_or(false)
    };
    anyhow::ensure!(!is_champion, "La versión vigente no se descarta: promueve otra (o la original) primero");
    set_status(db, skill_id, rev, "retired")
}

/// Evidence for the skill editor: what the recent episodes missed.
fn evidence(db: &DbPool, skill_id: &str, rev: i64) -> String {
    let rows: Vec<(String, String, Option<f64>, Option<f64>, Option<f64>, Option<i64>)> = {
        let conn = db.lock().unwrap();
        conn.prepare(
            "SELECT r.project_id, COALESCE(p.title, ''), r.compliance, r.auditors, r.qa, r.stars FROM skill_runs r LEFT JOIN projects p ON p.id = r.project_id
             WHERE r.skill_id = ?1 AND r.rev = ?2 AND r.demo = 1 ORDER BY r.created_at DESC LIMIT 6",
        )
        .and_then(|mut st| st.query_map(params![skill_id, rev], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default()
    };
    let mut out = String::new();
    for (pid, title, comp, aud, qa, stars) in rows {
        out.push_str(&format!(
            "\n«{title}»: cumplimiento {}, auditores {}, QA {}{}\n",
            comp.map(|v| format!("{v:.0}")).unwrap_or("—".into()),
            aud.map(|v| format!("{v:.0}")).unwrap_or("—".into()),
            qa.map(|v| format!("{v:.0}")).unwrap_or("—".into()),
            stars.map(|s| format!(", dueño {s}★")).unwrap_or_default()
        ));
        for a in crate::auditors::audits_for(db, &pid) {
            let f: Vec<String> = a.findings.iter().take(3).cloned().collect();
            if !f.is_empty() {
                out.push_str(&format!("  {} ({:.0}): {}\n", a.name, a.score, f.join(" · ")));
            }
        }
    }
    out
}

/// Called after every demo round: evaluates a pending candidate (promote or retire) or proposes a
/// new one every `PROPOSE_EVERY` champion rounds. Returns a short note for the owner.
pub async fn evolve(db: &DbPool, ws: &Path) -> Option<String> {
    let (id, name, prompt, base_targets): (String, String, String, String) = {
        let conn = db.lock().unwrap();
        let turn = TURN.lock().unwrap().clone().unwrap_or_default();
        conn.query_row("SELECT id, name, prompt, targets_json FROM skills WHERE enabled = 1 AND (id = ?1 OR is_primary = 1) ORDER BY (id = ?1) DESC LIMIT 1", [&turn], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()
        .ok()
        .flatten()
    }?;
    let base: Value = serde_json::from_str(&base_targets).unwrap_or(json!({}));
    let champion = revision_with(db, &id, "champion")?;
    if let Some(cand) = revision_with(db, &id, "candidate") {
        let cand_scores = run_scores(db, &id, Some(cand.rev), EVAL_ROUNDS);
        if cand_scores.len() < EVAL_ROUNDS {
            return Some(format!("Evaluando la versión candidata r{} de la skill ({}/{EVAL_ROUNDS} rondas)", cand.rev, cand_scores.len()));
        }
        let cand_avg = cand_scores.iter().sum::<f64>() / cand_scores.len() as f64;
        let champ_scores = run_scores(db, &id, Some(champion.rev), 6);
        let champ_avg = if champ_scores.is_empty() { 0.0 } else { champ_scores.iter().sum::<f64>() / champ_scores.len() as f64 };
        return Some(if cand_avg >= champ_avg - 1.0 {
            let _ = set_status(db, &id, cand.rev, "champion");
            format!("Skill mejorada: la versión r{} queda vigente ({cand_avg:.0} vs {champ_avg:.0})", cand.rev)
        } else {
            let _ = set_status(db, &id, cand.rev, "retired");
            format!("La versión candidata r{} no superó a la vigente ({cand_avg:.0} vs {champ_avg:.0}); se descarta", cand.rev)
        });
    }
    let since = champion.decided_at.clone().unwrap_or_else(|| champion.created_at.clone());
    let fresh = runs_since(db, &id, champion.rev, &since);
    if fresh < PROPOSE_EVERY {
        return None;
    }
    // Ask the skill editor (Claude in hybrid mode, the local model otherwise) for a refinement.
    let ev = evidence(db, &id, champion.rev);
    let current_rules = if champion.rules.is_empty() { "(ninguno todavía)".to_string() } else { champion.rules.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n") };
    let group = if is_sketch(&base) { "sketch" } else { "guion" };
    let adjustable: Vec<String> = base
        .get(group)
        .and_then(|g| g.as_object())
        .map(|g| {
            g.iter()
                .filter(|(_, v)| v.get("min").is_some() && v.get("max").is_some())
                .map(|(k, v)| format!("{group}.{k} (objetivo {}, rango {}–{})", v.get("objetivo").map(|o| o.to_string()).unwrap_or("—".into()), v["min"], v["max"]))
                .collect()
        })
        .unwrap_or_default();
    let system = format!(
        "Eres el editor de la skill de estilo «{name}». Tu trabajo es AFINARLA para que los videos se parezcan más a las referencias y \
         gusten más, SIN cambiar su línea: no cambies formatos, tono, estructura, paleta ni ninguna regla de la skill; solo añades ajustes \
         concretos que la complementan y, si los datos lo justifican, mueves objetivos numéricos DENTRO de su rango medido.\n\
         SKILL (no se modifica):\n{}\n\
         Responde SOLO JSON: {{\"rules\": [\"hasta 4 ajustes imperativos y concretos, cada uno de una frase\"], \
         \"targets\": {{\"{group}.clave\": número}}, \"rationale\": \"por qué, en una frase\"}}. Si no hay nada que mejorar, devuelve listas vacías.",
        excerpt(&prompt, TaskKind::Critic).chars().take(6000).collect::<String>()
    );
    let user = format!(
        "Ajustes vigentes:\n{current_rules}\nObjetivos ajustables: {}\nObjetivos ajustados vigentes: {}\nResultados recientes con esta versión:{ev}\n\
         Comentarios del dueño:\n{}",
        adjustable.join("; "),
        champion.targets,
        crate::knowledge::owner_notes_text(db, 5)
    );
    let r = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest { agent_id: "skill_editor".into(), task: TaskKind::Strategy, system, prompt: user, want_json: true, schema: None },
    )
    .await;
    let v = r.ok.then(|| crate::brain::extract_json(&r.content)).flatten()?;
    let proposed: Vec<String> = v.get("rules").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut new_rules = clean_rules(&proposed);
    new_rules.truncate(4);
    // Guardian: the critic drops any adjustment that contradicts the skill.
    if !new_rules.is_empty() {
        new_rules = guard(db, ws, &prompt, new_rules).await;
    }
    let targets = sanitize_targets(&base, v.get("targets").unwrap_or(&json!({})));
    let mut merged_targets = champion.targets.as_object().cloned().unwrap_or_default();
    for (k, val) in targets.as_object().cloned().unwrap_or_default() {
        merged_targets.insert(k, val);
    }
    if new_rules.is_empty() && Value::Object(merged_targets.clone()) == champion.targets {
        // nothing new: count this as reviewed so we wait another PROPOSE_EVERY rounds
        let conn = db.lock().unwrap();
        let _ = conn.execute("UPDATE skill_revisions SET decided_at = ?3 WHERE skill_id = ?1 AND rev = ?2", params![id, champion.rev, Utc::now().to_rfc3339()]);
        return Some("El editor de la skill no encontró ajustes que valgan la pena esta vez".into());
    }
    let mut rules = champion.rules.clone();
    rules.extend(new_rules);
    let mut rules = clean_rules(&rules);
    if rules.len() > MAX_RULES {
        rules.drain(..rules.len() - MAX_RULES);
    }
    let rationale = v.get("rationale").and_then(|x| x.as_str()).unwrap_or("").chars().take(300).collect::<String>();
    let next: i64 = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT COALESCE(MAX(rev), 0) + 1 FROM skill_revisions WHERE skill_id = ?1", [&id], |r| r.get(0)).unwrap_or(1)
    };
    {
        let conn = db.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO skill_revisions (skill_id, rev, status, rules_json, targets_json, rationale, created_at) VALUES (?1,?2,'candidate',?3,?4,?5,?6)",
            params![id, next, serde_json::to_string(&rules).ok()?, Value::Object(merged_targets).to_string(), rationale, Utc::now().to_rfc3339()],
        );
    }
    Some(format!("Nueva versión candidata de la skill (r{next}): se prueba en las próximas {EVAL_ROUNDS} rondas"))
}

async fn guard(db: &DbPool, ws: &Path, prompt: &str, rules: Vec<String>) -> Vec<String> {
    let listing: String = rules.iter().enumerate().map(|(i, r)| format!("{i}. {r}\n")).collect();
    let r = crate::brain::think(
        db,
        ws,
        crate::brain::BrainRequest {
            agent_id: "skill_guardian".into(),
            task: TaskKind::Critic,
            system: format!(
                "Eres el guardián de una skill de estilo. Recibes ajustes propuestos y devuelves los que NO contradicen ninguna regla ni número \
                 de la skill. Responde SOLO JSON: {{\"ok\": [índices]}}.\nSKILL:\n{}",
                excerpt(prompt, TaskKind::Critic).chars().take(6000).collect::<String>()
            ),
            prompt: listing,
            want_json: true,
            schema: None,
        },
    )
    .await;
    let Some(v) = r.ok.then(|| crate::brain::extract_json(&r.content)).flatten() else { return rules };
    let Some(ok) = v.get("ok").and_then(|a| a.as_array()) else { return rules };
    let keep: Vec<usize> = ok.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect();
    rules.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_bundled_front_matter() {
        let (sketch, _, _, _) = front_matter(SKETCH_FILES[0].1);
        assert_eq!(sketch, SKETCH_ID);
        let t: Value = serde_json::from_str(SKETCH_FILES[3].1).unwrap();
        assert!(is_sketch(&t));
        let (name, desc, version, body) = front_matter(BUILTIN_FILES[0].1);
        assert_eq!(name, "biblia-reels");
        assert!(desc.starts_with("Biblia de estilo"));
        assert_eq!(version, "1.0");
        assert!(body.starts_with("# Biblia de reels"));
    }

    #[test]
    fn sections_split_the_condensed_prompt() {
        let secs = sections(BUILTIN_FILES[1].1);
        let heads: Vec<&str> = secs.iter().map(|(h, _)| h.as_str()).collect();
        assert!(heads.iter().any(|h| h.starts_with("REGLAS VISUALES")), "{heads:?}");
        assert!(heads.iter().any(|h| h.starts_with("COLOR")), "{heads:?}");
        assert!(!heads.iter().any(|h| h.starts_with("CHEQUEO") || h.starts_with("VOZ")), "{heads:?}");
        let art = excerpt(BUILTIN_FILES[1].1, TaskKind::Light);
        assert!(art.contains("crash zooms") && !art.contains("PLANTILLA FIJA"));
        assert!(excerpt(BUILTIN_FILES[1].1, TaskKind::Script).contains("PLANTILLA FIJA"));
    }

    #[test]
    fn targets_stay_inside_the_measured_range() {
        let base: Value = serde_json::from_str(BUILTIN_FILES[4].1).unwrap();
        let t = sanitize_targets(&base, &json!({"guion.ppm_total": 260, "guion.gancho_palabras": "13", "guion.nope": 4, "formato.fps": 60}));
        assert_eq!(t["guion.ppm_total"], json!(210.0));
        assert_eq!(t["guion.gancho_palabras"], json!(13.0));
        assert!(t.get("guion.nope").is_none() && t.get("formato.fps").is_none());
        let eff = apply_targets(&base, &t);
        assert_eq!(eff["guion"]["ppm_total"]["objetivo"], json!(210.0));
        assert_eq!(eff["guion"]["ppm_total"]["min"], json!(164));
    }

    #[test]
    fn run_score_weighs_owner_stars() {
        assert_eq!(run_score(Some(80.0), Some(70.0), Some(90.0), None).map(|v| v.round()), Some(79.0));
        assert_eq!(run_score(Some(80.0), Some(70.0), Some(90.0), Some(5)).map(|v| v.round()), Some(90.0));
        assert_eq!(run_score(None, None, None, None), None);
        assert_eq!(sanitize_id("Biblia Reels v2!"), "biblia-reels-v2");
    }
}
