use crate::db::DbPool;
use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, Utc, Weekday};
use chrono_tz::America::Costa_Rica;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklyCadenceStatus {
    pub timezone: String,
    pub current_time_cr: String,
    pub weekday: String,
    pub operational_phase: String,
    pub heavy_production_allowed: bool,
    pub horizon_start_wed_cr: String,
    pub horizon_end_next_wed_cr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledPost {
    pub id: String,
    pub project_id: String,
    pub platform: String,
    pub scheduled_at_utc: String,
    pub scheduled_at_cr: String,
    pub timezone_target: String,
    pub day_role: String,
    pub status: String,
    pub external_post_id: Option<String>,
    pub draft_bundle_path: Option<String>,
    pub idempotency_key: String,
    pub created_at: String,
}

pub fn get_costa_rica_cadence(now_utc: DateTime<Utc>) -> WeeklyCadenceStatus {
    let cr_now = now_utc.with_timezone(&Costa_Rica);
    let wd = cr_now.weekday();
    // Production now runs every day under a daily quota (see autonomous_loop::episodes_per_day);
    // the weekday only labels the week's focus.
    let (phase, heavy) = match wd {
        Weekday::Mon => ("Lunes — planificación y tendencias", true),
        Weekday::Tue | Weekday::Wed | Weekday::Thu => ("Producción y publicación diaria", true),
        Weekday::Fri => ("Viernes — producción y revisión de métricas", true),
        _ => ("Fin de semana — producción y publicación diaria", true),
    };

    let days_since_wed = (wd.num_days_from_monday() as i64 - Weekday::Wed.num_days_from_monday() as i64).rem_euclid(7);
    let wed_start = cr_now - Duration::days(days_since_wed);
    let next_wed = wed_start + Duration::days(7);

    WeeklyCadenceStatus {
        timezone: "America/Costa_Rica (UTC-6)".into(),
        current_time_cr: cr_now.to_rfc3339(),
        weekday: format!("{wd:?}"),
        operational_phase: phase.into(),
        heavy_production_allowed: heavy,
        horizon_start_wed_cr: wed_start.format("%Y-%m-%d").to_string(),
        horizon_end_next_wed_cr: next_wed.format("%Y-%m-%d").to_string(),
    }
}

pub fn schedule_post(
    db: &DbPool,
    project_id: &str,
    platform: &str,
    scheduled_at_utc: DateTime<Utc>,
    day_role: &str,
    draft_bundle_path: Option<String>,
) -> Result<ScheduledPost> {
    let idempotency_key = format!("{}:{}:{}", project_id, platform, scheduled_at_utc.format("%Y%m%d%H"));
    let cr_str = scheduled_at_utc.with_timezone(&Costa_Rica).to_rfc3339();
    let utc_str = scheduled_at_utc.to_rfc3339();
    let now = Utc::now().to_rfc3339();
    let id = Uuid::new_v4().to_string();

    let conn = db.lock().unwrap();
    // Deduplicate against same project + platform + hour
    let existing: std::result::Result<String, _> = conn.query_row(
        "SELECT id FROM scheduled_posts WHERE idempotency_key = ?1",
        [&idempotency_key],
        |r| r.get(0),
    );
    if let Ok(eid) = existing {
        anyhow::bail!("Duplicate scheduled post prevented (existing id: {eid})");
    }

    conn.execute(
        "INSERT INTO scheduled_posts
        (id, project_id, platform, scheduled_at_utc, scheduled_at_cr, timezone_target, day_role, status, draft_bundle_path, idempotency_key, created_at)
         VALUES (?1,?2,?3,?4,?5,'America/Costa_Rica',?6,'draft_ready',?7,?8,?9)",
        params![id, project_id, platform, utc_str, cr_str, day_role, draft_bundle_path, idempotency_key, now],
    )?;

    Ok(ScheduledPost {
        id,
        project_id: project_id.into(),
        platform: platform.into(),
        scheduled_at_utc: utc_str,
        scheduled_at_cr: cr_str,
        timezone_target: "America/Costa_Rica".into(),
        day_role: day_role.into(),
        status: "draft_ready".into(),
        external_post_id: None,
        draft_bundle_path,
        idempotency_key,
        created_at: now,
    })
}

pub fn list_scheduled_posts(db: &DbPool) -> Result<Vec<ScheduledPost>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, project_id, platform, scheduled_at_utc, scheduled_at_cr, timezone_target,
                day_role, status, external_post_id, draft_bundle_path, idempotency_key, created_at
         FROM scheduled_posts ORDER BY scheduled_at_utc ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ScheduledPost {
            id: r.get(0)?,
            project_id: r.get(1)?,
            platform: r.get(2)?,
            scheduled_at_utc: r.get(3)?,
            scheduled_at_cr: r.get(4)?,
            timezone_target: r.get(5)?,
            day_role: r.get(6)?,
            status: r.get(7)?,
            external_post_id: r.get(8)?,
            draft_bundle_path: r.get(9)?,
            idempotency_key: r.get(10)?,
            created_at: r.get(11)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn cancel_scheduled_post(db: &DbPool, post_id: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE scheduled_posts SET status = 'cancelled_by_owner' WHERE id = ?1",
        [post_id],
    )?;
    Ok(())
}
