use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentCard {
    pub id: String,
    pub code: i32,
    pub name: String,
    pub department: String,
    pub responsibility: String,
    pub assigned_model: String,
    pub allowed_tools: Vec<String>,
    pub status: String,
    pub enabled: bool,
    pub pending_tasks: i64,
    pub completed_tasks: i64,
    pub resource_usage_score: f64,
    pub performance_score: f64,
    pub evaluations: Vec<String>,
    pub decision_history: Vec<String>,
    pub dependencies: Vec<String>,
    pub updated_at: String,
    /// It can be switched off and the videos still get made (without what it adds).
    #[serde(default)]
    pub optional: bool,
    /// What it does in this app, in Spanish.
    #[serde(default)]
    pub responsibility_es: String,
}

/// The real job of each employee, in plain Spanish.
fn job_es(id: &str) -> &'static str {
    match id {
        "ceo" => "Arranca y detiene la jornada: lo que decides con «Operar ahora» y «Detener todo»",
        "coo" => "Lleva el orden del día: cuántos episodios faltan y cuál toca",
        "cfo" => "Cuida los límites: llamadas diarias a Claude y Gemini, y dinero de Kling y de la clave API",
        "cto" => "Revisa tu PC: tarjeta gráfica, memoria, Ollama y FFmpeg",
        "strategy_director" => "Decide el ángulo y el gancho de cada episodio",
        "niche_researcher" => "Compara nichos con las notas reales de tus videos",
        "trend_researcher" => "Lee las tendencias públicas y propone temas que encajan con tu canal",
        "competitor_analyst" => "Mide tus videos de referencia: ritmo, cortes, volumen y colores",
        "audience_psychologist" => "Cuida el giro y el final para que no abandonen el video",
        "fact_checker" => "Comprueba los datos del guion y pide corregir lo dudoso",
        "creative_director" => "Lee tus comentarios y los convierte en cambios concretos",
        "scriptwriter" => "Escribe los guiones y los diálogos cómicos",
        "hook_specialist" => "Hace que el gancho cumpla la skill y llegue en los primeros 3 segundos",
        "storyboard_artist" => "Divide el guion en escenas y planos",
        "art_director" => "Elige técnica, protagonista, mundo y colores, distintos en cada video",
        "character_designer" => "Viste al protagonista y mantiene su aspecto en todo el episodio",
        "image_generator" => "Dibuja las escenas en tu tarjeta gráfica",
        "video_generator" => "Anima tomas con Kling cuando lo activas",
        "animation_specialist" => "Mueve las escenas y anima a los personajes de los sketches",
        "virtual_cinematographer" => "Encuadra, acerca la cámara y enlaza las tomas",
        "voice_director" => "Graba la narración con tu voz o con la voz local",
        "sound_designer" => "Mezcla voz, música y efectos al volumen que piden las redes",
        "video_editor" => "Monta el video final en vertical y en horizontal",
        "subtitle_specialist" => "Pone los subtítulos al ritmo de la voz",
        "thumbnail_designer" => "Hace la miniatura con el gancho",
        "seo_specialist" => "Escribe título, descripción y hashtags",
        "publishing_director" => "Programa y sube los videos aprobados a cada red",
        "community_manager" => "Clasifica los comentarios que pegues en Calendario",
        "i18n_specialist" => "Cuida el español neutro para toda Latinoamérica",
        "analytics_analyst" => "Trae vistas, likes y retención de lo publicado",
        "data_scientist" => "Compara los videos antes y después de cada cambio",
        "experiment_specialist" => "Pone a prueba versiones de las skills y deshace lo que no mejora",
        "av_evaluator" => "Critica cada guion y manda reescribir los flojos",
        "originality_auditor" => "Comprueba que cada video sea distinto de los anteriores",
        "compliance_officer" => "Marca los videos como hechos con IA y añade los créditos de las licencias",
        "learning_supervisor" => "Convierte notas y resultados en reglas y mejora las skills",
        "internal_auditor" => "Anota en el registro quién hizo cada cambio",
        _ => "",
    }
}

/// Employees whose work is a decision of the brain and that production can do without. The others
/// are links of the production line: they are adjusted in their own screen, not switched off.
pub const OPTIONAL: [&str; 6] = ["strategy_director", "creative_director", "fact_checker", "av_evaluator", "trend_researcher", "learning_supervisor"];

/// Employee that does the work of an internal role.
pub fn employee_of(role: &str) -> &str {
    match role {
        "comedy_writer" => "scriptwriter",
        "trend_hunter" => "trend_researcher",
        "skill_editor" | "skill_guardian" => "learning_supervisor",
        "publisher" => "publishing_director",
        r => r,
    }
}

/// Switched off by the owner: the brain does not call it.
pub fn is_off(db: &DbPool, role: &str) -> bool {
    let id = employee_of(role);
    if !OPTIONAL.contains(&id) {
        return false;
    }
    let conn = db.lock().unwrap();
    conn.query_row("SELECT enabled FROM agents WHERE id = ?1", [id], |r| r.get::<_, i64>(0)).map(|e| e == 0).unwrap_or(false)
}

/// Real work and marks of each employee: calls answered by the brain, episodes made by the
/// production line and the auditors' average of the part each one is responsible for.
fn fill_real_numbers(db: &DbPool, list: &mut [AgentCard]) {
    let conn = db.lock().unwrap();
    let calls: Vec<(String, i64, i64, String)> = conn
        .prepare("SELECT agent_id, COUNT(*), SUM(ok), COALESCE((SELECT model FROM brain_calls b WHERE b.agent_id = a.agent_id AND b.ok = 1 ORDER BY created_at DESC LIMIT 1), '') FROM brain_calls a GROUP BY agent_id")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    let marks: std::collections::HashMap<String, f64> = conn
        .prepare("SELECT auditor, AVG(score) FROM audits GROUP BY auditor")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.flatten().collect()))
        .unwrap_or_default();
    let episodes: i64 = conn.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0)).unwrap_or(0);
    let published: i64 = conn.query_row("SELECT COUNT(*) FROM scheduled_posts WHERE status = 'published'", [], |r| r.get(0)).unwrap_or(0);
    for a in list.iter_mut() {
        a.optional = OPTIONAL.contains(&a.id.as_str());
        a.responsibility_es = job_es(&a.id).to_string();
        let mine: Vec<&(String, i64, i64, String)> = calls.iter().filter(|c| employee_of(&c.0) == a.id).collect();
        let (n, ok) = mine.iter().fold((0, 0), |t, c| (t.0 + c.1, t.1 + c.2));
        let (done, mark, tool): (i64, Option<f64>, Option<&str>) = match a.id.as_str() {
            "image_generator" => (episodes, marks.get("images").copied(), Some("Z-Image-Turbo")),
            "animation_specialist" | "video_editor" => (episodes, marks.get("tecnico").copied(), Some("Orivon + FFmpeg")),
            "virtual_cinematographer" => (episodes, marks.get("visual").copied(), Some("Orivon")),
            "sound_designer" => (episodes, marks.get("audio").copied(), Some("FFmpeg")),
            "subtitle_specialist" => (episodes, marks.get("text").copied(), Some("Orivon")),
            "thumbnail_designer" => (episodes, None, Some("FFmpeg")),
            "originality_auditor" => (episodes, marks.get("variety").copied(), Some("Orivon")),
            "publishing_director" => (published.max(ok), None, None),
            "art_director" => (ok, marks.get("visual").copied(), None),
            "voice_director" => (episodes, marks.get("audio").copied(), None),
            _ => (ok, None, None),
        };
        a.completed_tasks = done;
        a.performance_score = mark.map(|m| m / 100.0).or((n > 0).then(|| ok as f64 / n as f64)).unwrap_or(0.0);
        a.assigned_model = mine.iter().map(|c| c.3.clone()).find(|m| !m.is_empty()).or(tool.map(String::from)).unwrap_or_else(|| "según el Cerebro IA".into());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentCreateInput {
    pub id: String,
    pub code: i32,
    pub name: String,
    pub department: String,
    pub responsibility: String,
    pub assigned_model: String,
    pub allowed_tools: Vec<String>,
    pub dependencies: Vec<String>,
}

pub fn seed_37_agents(db: &DbPool) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let roster: &[(&str, i32, &str, &str, &str, &str, &[&str], &[&str])] = &[
        ("ceo", 1, "CEO", "Executive", "Sets OKRs, approves production cycles, delegates across departments", "qwen2.5-7b-instruct-q4", &["delegate_task", "review_kpi", "request_owner_approval"], &[]),
        ("coo", 2, "COO", "Executive", "Coordinates departments, schedules, dependencies, and Costa Rica cadence", "qwen2.5-7b-instruct-q4", &["schedule_cadence", "coordinate_dag", "rebalance_tasks"], &["ceo"]),
        ("cfo", 3, "CFO", "Executive", "Controls token budgets, 35/35/20/10 weekly split, costs, and ROI", "qwen2.5-3b-instruct-q4", &["audit_budget", "forecast_cost", "request_spend_approval"], &["ceo"]),
        ("cto", 4, "CTO", "Executive", "Supervises hardware profiles, model routing, node stability, and recovery", "qwen2.5-7b-instruct-q4", &["probe_hardware", "route_model", "recover_tasks"], &["ceo"]),

        ("strategy_director", 5, "Director de Estrategia", "Strategy & Research", "Defines the channel's positioning, content pillars, and international focus", "qwen2.5-7b-instruct-q4", &["define_pillar", "read_memory"], &["ceo"]),
        ("niche_researcher", 6, "Investigador de Nichos", "Strategy & Research", "Evaluates sustainable, high-demand international niches", "qwen2.5-7b-instruct-q4", &["score_niche", "read_memory"], &["strategy_director"]),
        ("trend_researcher", 7, "Investigador de Tendencias", "Strategy & Research", "Detects emerging topics from authorized public feeds", "qwen2.5-3b-instruct-q4", &["scan_authorized_trends", "read_memory"], &["niche_researcher"]),
        ("competitor_analyst", 8, "Analista de Competencia", "Strategy & Research", "Studies public pacing and formats without copying content", "qwen2.5-3b-instruct-q4", &["analyze_public_formats"], &["niche_researcher"]),
        ("audience_psychologist", 9, "Psicología de Audiencia", "Strategy & Research", "Analyzes attention curves, curiosity gaps, and retention drivers", "qwen2.5-7b-instruct-q4", &["score_attention", "read_analytics"], &["strategy_director"]),
        ("fact_checker", 10, "Investigador Documental", "Strategy & Research", "Verifies factual claims, sources, and scientific accuracy before scripting", "qwen2.5-7b-instruct-q4", &["verify_claims", "cite_sources"], &["trend_researcher"]),

        ("creative_director", 11, "Director Creativo", "Creative", "Sets overall visual language, tone, and series continuity", "qwen2.5-7b-instruct-q4", &["set_creative_brief", "read_brand_memory"], &["strategy_director"]),
        ("scriptwriter", 12, "Guionista", "Creative", "Writes original narrations, visual science stories, and dialogue", "qwen2.5-7b-instruct-q4", &["write_script", "read_brand_memory"], &["fact_checker", "creative_director"]),
        ("hook_specialist", 13, "Especialista en Hooks", "Creative", "Crafts high-curiosity non-deceptive 0-5s openings", "qwen2.5-7b-instruct-q4", &["optimize_hook", "score_viral_signals"], &["scriptwriter", "audience_psychologist"]),
        ("storyboard_artist", 14, "Storyboard Artist", "Creative", "Breaks scripts into shots, camera motion, and scene timing", "qwen2.5-7b-instruct-q4", &["create_storyboard", "read_brand_memory"], &["scriptwriter", "hook_specialist"]),
        ("art_director", 15, "Director de Arte", "Creative", "Enforces palette, typography, lighting, and visual coherence", "qwen2.5-7b-instruct-q4", &["enforce_style_guide", "read_brand_memory"], &["creative_director"]),
        ("character_designer", 16, "Diseñador de Personajes", "Creative", "Maintains persistent character sheets (Vektor & Nova) and lore", "qwen2.5-7b-instruct-q4", &["update_character_sheet", "read_brand_memory"], &["art_director"]),

        ("image_generator", 17, "Generador de Imágenes", "Audiovisual", "Generates keyframes and visual diagrams locally", "flux1-schnell-fp8", &["generate_image_local", "render_svg_asset"], &["storyboard_artist", "art_director"]),
        ("video_generator", 18, "Generador de Video", "Audiovisual", "Produces neural clips via Wan/LTX when hardware profile permits", "wan2.2-1.3b-t2v", &["generate_video_local"], &["storyboard_artist"]),
        ("animation_specialist", 19, "Especialista en Animación", "Audiovisual", "Creates 2D/2.5D/3D motion graphics, SVG/Canvas, Remotion & Blender scenes", "qwen2.5-7b-instruct-q4", &["render_programmatic_animation", "run_blender_scene"], &["storyboard_artist", "character_designer"]),
        ("virtual_cinematographer", 20, "Director de Fotografía Virtual", "Audiovisual", "Supervises camera framing, parallax, lighting, and depth", "qwen2.5-vl-7b", &["review_framing", "set_camera_rig"], &["storyboard_artist"]),
        ("voice_director", 21, "Director de Voz", "Audiovisual", "Selects Kokoro/Chatterbox voices, pacing, emotion, and pronunciation", "kokoro-82m-v1", &["synthesize_voice_local", "read_brand_memory"], &["scriptwriter"]),
        ("sound_designer", 22, "Diseñador de Sonido", "Audiovisual", "Produces ambient music beds, SFX, ducking, and -14 LUFS mastering", "kokoro-82m-v1", &["mix_audio_local", "check_clipping"], &["voice_director"]),
        ("video_editor", 23, "Editor Audiovisual", "Audiovisual", "Assembles versioned timelines, transitions, color grading, and MP4 output", "qwen2.5-7b-instruct-q4", &["assemble_timeline", "render_mp4"], &["image_generator", "animation_specialist", "sound_designer"]),
        ("subtitle_specialist", 24, "Especialista en Subtítulos", "Audiovisual", "Aligns word-level SRT/ASS captions inside platform safe zones", "faster-whisper-small", &["align_subtitles", "generate_srt"], &["video_editor"]),
        ("thumbnail_designer", 25, "Diseñador de Miniaturas", "Audiovisual", "Creates and scores high-clarity non-clickbait thumbnails", "flux1-schnell-fp8", &["render_thumbnail_png", "score_thumbnail"], &["art_director", "hook_specialist"]),

        ("seo_specialist", 26, "Especialista SEO", "Distribution", "Optimizes titles, descriptions, chapters, and multilingual tags", "qwen2.5-7b-instruct-q4", &["optimize_metadata"], &["scriptwriter"]),
        ("publishing_director", 27, "Director de Publicaciones", "Distribution", "Manages cross-platform schedule and duplicate-free official publishing", "qwen2.5-3b-instruct-q4", &["schedule_post", "export_draft_bundle", "publish_authorized"], &["coo", "seo_specialist"]),
        ("community_manager", 28, "Community Manager", "Distribution", "Triages authorized comments, protects against prompt injection, escalates risks", "qwen2.5-7b-instruct-q4", &["read_comments", "draft_safe_reply", "escalate_to_owner"], &["publishing_director"]),
        ("i18n_specialist", 29, "Especialista en Internacionalización", "Distribution", "Adapts EN/ES phrasing, cultural context, and target timezones", "qwen2.5-7b-instruct-q4", &["localize_metadata", "localize_subtitles"], &["seo_specialist"]),

        ("analytics_analyst", 30, "Analista de Estadísticas", "Intelligence & Quality", "Collects 1h/24h/48h/72h/7d/30d platform metric windows", "qwen2.5-3b-instruct-q4", &["collect_metrics", "flag_unavailable_data"], &["publishing_director"]),
        ("data_scientist", 31, "Científico de Datos", "Intelligence & Quality", "Computes confidence intervals, anomaly detection, and feature correlations", "qwen2.5-7b-instruct-q4", &["run_statistical_analysis"], &["analytics_analyst"]),
        ("experiment_specialist", 32, "Especialista en Experimentación", "Intelligence & Quality", "Designs controlled A/B tests and tracks explore/exploit budgets", "qwen2.5-7b-instruct-q4", &["design_experiment", "evaluate_experiment"], &["data_scientist"]),
        ("av_evaluator", 33, "Evaluador Audiovisual", "Intelligence & Quality", "Scores independent 0-100 Quality Intelligence rubric (min 85)", "qwen2.5-vl-7b", &["inspect_media_deterministic", "score_quality_rubric"], &["video_editor", "subtitle_specialist"]),
        ("originality_auditor", 34, "Auditor de Originalidad", "Intelligence & Quality", "Detects cross-episode repetition or similarity risks before release", "bge-small-en-v1.5", &["check_originality_similarity"], &["video_editor"]),
        ("compliance_officer", 35, "Responsable de Cumplimiento", "Intelligence & Quality", "Enforces non-compensable legal, copyright, AI disclosure, and platform rules", "qwen2.5-7b-instruct-q4", &["verify_compliance_gate"], &["av_evaluator", "originality_auditor"]),
        ("learning_supervisor", 36, "Supervisor de Aprendizaje", "Intelligence & Quality", "Curates 6-tier Continuous Intelligence memory with provenance", "qwen2.5-7b-instruct-q4", &["record_learning", "query_memory"], &["data_scientist", "av_evaluator"]),
        ("internal_auditor", 37, "Auditor Interno", "Intelligence & Quality", "Audits agent contradictions, failed tasks, security events, and evolution diffs", "qwen2.5-7b-instruct-q4", &["audit_decisions", "propose_evolution"], &["compliance_officer", "cfo"]),
    ];

    let conn = db.lock().unwrap();
    for (id, code, name, dept, resp, model, tools, deps) in roster {
        let tools_json = serde_json::to_string(tools)?;
        let deps_json = serde_json::to_string(deps)?;
        conn.execute(
            "INSERT OR IGNORE INTO agents
            (id, code, name, department, responsibility, assigned_model, allowed_tools_json, dependencies_json, updated_at)
            VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, code, name, dept, resp, model, tools_json, deps_json, &now],
        )?;
    }
    Ok(())
}

pub fn list_agents(db: &DbPool) -> Result<Vec<AgentCard>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, code, name, department, responsibility, assigned_model, allowed_tools_json,
                status, enabled, pending_tasks, completed_tasks, resource_usage_score, performance_score,
                evaluations_json, decision_history_json, dependencies_json, updated_at
         FROM agents ORDER BY code ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(AgentCard {
            id: r.get(0)?,
            code: r.get(1)?,
            name: r.get(2)?,
            department: r.get(3)?,
            responsibility: r.get(4)?,
            assigned_model: r.get(5)?,
            allowed_tools: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
            status: r.get(7)?,
            enabled: r.get::<_, i32>(8)? != 0,
            pending_tasks: r.get(9)?,
            completed_tasks: r.get(10)?,
            resource_usage_score: r.get(11)?,
            performance_score: r.get(12)?,
            evaluations: serde_json::from_str(&r.get::<_, String>(13)?).unwrap_or_default(),
            decision_history: serde_json::from_str(&r.get::<_, String>(14)?).unwrap_or_default(),
            dependencies: serde_json::from_str(&r.get::<_, String>(15)?).unwrap_or_default(),
            updated_at: r.get(16)?,
            optional: false,
            responsibility_es: String::new(),
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    drop(stmt);
    drop(conn);
    fill_real_numbers(db, &mut out);
    Ok(out)
}

pub fn add_or_replace_agent(db: &DbPool, input: AgentCreateInput) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO agents (id, code, name, department, responsibility, assigned_model, allowed_tools_json, dependencies_json, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           department = excluded.department,
           responsibility = excluded.responsibility,
           assigned_model = excluded.assigned_model,
           allowed_tools_json = excluded.allowed_tools_json,
           dependencies_json = excluded.dependencies_json,
           updated_at = excluded.updated_at",
        params![
            input.id,
            input.code,
            input.name,
            input.department,
            input.responsibility,
            input.assigned_model,
            serde_json::to_string(&input.allowed_tools)?,
            serde_json::to_string(&input.dependencies)?,
            &now
        ],
    )?;
    Ok(())
}

pub fn set_agent_enabled(db: &DbPool, agent_id: &str, enabled: bool) -> Result<()> {
    anyhow::ensure!(
        enabled || OPTIONAL.contains(&agent_id),
        "Este empleado es parte de la línea de producción: sin él no hay video. Su trabajo se ajusta en Calidad de video, Skills o Publicación"
    );
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE agents SET enabled = ?1, status = ?2, updated_at = ?3 WHERE id = ?4",
        params![enabled as i32, if enabled { "idle" } else { "disabled" }, &now, agent_id],
    )?;
    Ok(())
}

pub fn assign_agent_model(db: &DbPool, agent_id: &str, model_id: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE agents SET assigned_model = ?1, updated_at = ?2 WHERE id = ?3",
        params![model_id, &now, agent_id],
    )?;
    Ok(())
}
