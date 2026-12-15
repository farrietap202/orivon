use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const COMPARABLE_WINDOWS: &[&str] = &["1h", "24h", "48h", "72h", "7d", "30d"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricWindowRecord {
    pub id: String,
    pub project_id: String,
    pub platform: String,
    pub window_label: String,
    pub views: Option<i64>,
    pub impressions: Option<i64>,
    pub ctr: Option<f64>,
    pub avg_retention: Option<f64>,
    pub watch_time_seconds: Option<i64>,
    pub likes: Option<i64>,
    pub comments: Option<i64>,
    pub shares: Option<i64>,
    pub saves: Option<i64>,
    pub follower_delta: Option<i64>,
    pub data_quality: String,
    pub collected_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentRecord {
    pub id: String,
    pub hypothesis: String,
    pub variable: String,
    pub control: serde_json::Value,
    pub variant: serde_json::Value,
    pub explore_ratio: f64,
    pub status: String,
    pub result_summary: Option<String>,
    pub confidence: Option<f64>,
    pub created_at: String,
}

/// Wilson score 95% confidence interval for conversion/CTR proportions (never fakes causality).
pub fn wilson_confidence_interval(successes: f64, trials: f64) -> Option<(f64, f64)> {
    if trials <= 0.0 || successes < 0.0 || successes > trials {
        return None;
    }
    let z = 1.96f64;
    let p = successes / trials;
    let denom = 1.0 + (z * z) / trials;
    let center = p + (z * z) / (2.0 * trials);
    let margin = z * ((p * (1.0 - p) + (z * z) / (4.0 * trials)) / trials).sqrt();
    Some((((center - margin) / denom).max(0.0), ((center + margin) / denom).min(1.0)))
}

/// Simple z-score anomaly detector over comparable metric windows.
pub fn detect_metric_anomaly(history: &[f64], latest: f64) -> Option<String> {
    if history.len() < 3 {
        return None;
    }
    let mean = history.iter().sum::<f64>() / history.len() as f64;
    let var = history.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / history.len() as f64;
    let std = var.sqrt();
    if std < 1e-6 {
        return None;
    }
    let z = (latest - mean) / std;
    if z >= 2.0 {
        Some(format!("positive_outlier (z={z:.2})"))
    } else if z <= -2.0 {
        Some(format!("negative_drop (z={z:.2})"))
    } else {
        None
    }
}

pub fn record_metric_window(db: &DbPool, mut rec: MetricWindowRecord) -> Result<MetricWindowRecord> {
    if !COMPARABLE_WINDOWS.contains(&rec.window_label.as_str()) {
        anyhow::bail!("Invalid comparable window: {}", rec.window_label);
    }
    if rec.id.is_empty() {
        rec.id = Uuid::new_v4().to_string();
    }
    rec.collected_at = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO metrics_windows
        (id, project_id, platform, window_label, views, impressions, ctr, avg_retention,
         watch_time_seconds, likes, comments, shares, saves, follower_delta, data_quality, collected_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
        params![
            rec.id,
            rec.project_id,
            rec.platform,
            rec.window_label,
            rec.views,
            rec.impressions,
            rec.ctr,
            rec.avg_retention,
            rec.watch_time_seconds,
            rec.likes,
            rec.comments,
            rec.shares,
            rec.saves,
            rec.follower_delta,
            rec.data_quality,
            rec.collected_at,
        ],
    )?;
    Ok(rec)
}

pub fn list_metrics(db: &DbPool) -> Result<Vec<MetricWindowRecord>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, project_id, platform, window_label, views, impressions, ctr, avg_retention,
                watch_time_seconds, likes, comments, shares, saves, follower_delta, data_quality, collected_at
         FROM metrics_windows ORDER BY collected_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MetricWindowRecord {
            id: r.get(0)?,
            project_id: r.get(1)?,
            platform: r.get(2)?,
            window_label: r.get(3)?,
            views: r.get(4)?,
            impressions: r.get(5)?,
            ctr: r.get(6)?,
            avg_retention: r.get(7)?,
            watch_time_seconds: r.get(8)?,
            likes: r.get(9)?,
            comments: r.get(10)?,
            shares: r.get(11)?,
            saves: r.get(12)?,
            follower_delta: r.get(13)?,
            data_quality: r.get(14)?,
            collected_at: r.get(15)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_experiment(
    db: &DbPool,
    hypothesis: &str,
    variable: &str,
    control: serde_json::Value,
    variant: serde_json::Value,
    explore_ratio: f64,
) -> Result<ExperimentRecord> {
    let rec = ExperimentRecord {
        id: Uuid::new_v4().to_string(),
        hypothesis: hypothesis.into(),
        variable: variable.into(),
        control,
        variant,
        explore_ratio: explore_ratio.clamp(0.05, 0.35),
        status: "running".into(),
        result_summary: None,
        confidence: None,
        created_at: Utc::now().to_rfc3339(),
    };
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO experiments (id, hypothesis, variable, control_json, variant_json, explore_ratio, status, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            rec.id,
            rec.hypothesis,
            rec.variable,
            serde_json::to_string(&rec.control)?,
            serde_json::to_string(&rec.variant)?,
            rec.explore_ratio,
            rec.status,
            rec.created_at
        ],
    )?;
    Ok(rec)
}

pub fn list_experiments(db: &DbPool) -> Result<Vec<ExperimentRecord>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, hypothesis, variable, control_json, variant_json, explore_ratio, status, result_summary, confidence, created_at
         FROM experiments ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ExperimentRecord {
            id: r.get(0)?,
            hypothesis: r.get(1)?,
            variable: r.get(2)?,
            control: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(serde_json::json!({})),
            variant: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(serde_json::json!({})),
            explore_ratio: r.get(5)?,
            status: r.get(6)?,
            result_summary: r.get(7)?,
            confidence: r.get(8)?,
            created_at: r.get(9)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
