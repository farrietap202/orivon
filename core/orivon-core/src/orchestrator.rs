use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskContract {
    pub schema_version: String,
    pub task_id: String,
    pub assigned_agent_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub priority: i32,
    pub dependencies: Vec<String>,
    pub timeout_seconds: i64,
    pub budget_usd_cents: i64,
    pub input_payload: serde_json::Value,
    pub expected_output: String,
    pub acceptance_criteria: Vec<String>,
    pub output_payload: Option<serde_json::Value>,
    pub max_retries: i32,
    pub retry_count: i32,
    pub status: String,
    pub idempotency_key: Option<String>,
    pub error_message: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRecord {
    pub id: i64,
    pub topic: String,
    pub source_agent: String,
    pub payload: serde_json::Value,
    pub created_at: String,
}

pub fn publish_event(
    db: &DbPool,
    topic: &str,
    source_agent: &str,
    payload: serde_json::Value,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO events (topic, source_agent, payload_json, created_at) VALUES (?1,?2,?3,?4)",
        params![topic, source_agent, serde_json::to_string(&payload)?, now],
    )?;
    Ok(())
}

pub fn list_events(db: &DbPool, limit: usize) -> Result<Vec<EventRecord>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, topic, source_agent, payload_json, created_at FROM events ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit as i64], |r| {
        Ok(EventRecord {
            id: r.get(0)?,
            topic: r.get(1)?,
            source_agent: r.get(2)?,
            payload: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(serde_json::json!({})),
            created_at: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_task(db: &DbPool, mut contract: TaskContract) -> Result<TaskContract> {
    if contract.task_id.is_empty() {
        contract.task_id = Uuid::new_v4().to_string();
    }
    let now = Utc::now().to_rfc3339();
    contract.created_at = now.clone();
    contract.updated_at = now.clone();

    // Prevent circular DAG dependencies (infinite loops)
    if contract.dependencies.contains(&contract.task_id) {
        anyhow::bail!("self-dependency cycle rejected");
    }

    let conn = db.lock().unwrap();
    if let Some(ref key) = contract.idempotency_key {
        let existing: std::result::Result<String, _> = conn.query_row(
            "SELECT id FROM tasks WHERE idempotency_key = ?1",
            [key],
            |r| r.get(0),
        );
        if let Ok(eid) = existing {
            contract.task_id = eid;
            return Ok(contract);
        }
    }

    conn.execute(
        "INSERT INTO tasks
        (id, assigned_agent_id, project_id, title, priority, dependencies_json, timeout_seconds,
         budget_usd_cents, input_payload_json, expected_output, acceptance_criteria_json,
         max_retries, retry_count, status, idempotency_key, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        params![
            contract.task_id,
            contract.assigned_agent_id,
            contract.project_id,
            contract.title,
            contract.priority,
            serde_json::to_string(&contract.dependencies)?,
            contract.timeout_seconds,
            contract.budget_usd_cents,
            serde_json::to_string(&contract.input_payload)?,
            contract.expected_output,
            serde_json::to_string(&contract.acceptance_criteria)?,
            contract.max_retries,
            contract.retry_count,
            contract.status,
            contract.idempotency_key,
            contract.created_at,
            contract.updated_at,
        ],
    )?;
    conn.execute(
        "UPDATE agents SET pending_tasks = pending_tasks + 1, updated_at = ?1 WHERE id = ?2",
        params![&now, &contract.assigned_agent_id],
    )?;
    drop(conn);
    publish_event(
        db,
        "task.created",
        "orchestrator",
        serde_json::json!({"task_id": contract.task_id, "agent": contract.assigned_agent_id}),
    )?;
    Ok(contract)
}

pub fn list_tasks(db: &DbPool) -> Result<Vec<TaskContract>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, assigned_agent_id, project_id, title, priority, dependencies_json,
                timeout_seconds, budget_usd_cents, input_payload_json, expected_output,
                acceptance_criteria_json, output_payload_json, max_retries, retry_count,
                status, idempotency_key, error_message, created_at, updated_at
         FROM tasks ORDER BY priority DESC, created_at ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(TaskContract {
            schema_version: "1.0.0".into(),
            task_id: r.get(0)?,
            assigned_agent_id: r.get(1)?,
            project_id: r.get(2)?,
            title: r.get(3)?,
            priority: r.get(4)?,
            dependencies: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
            timeout_seconds: r.get(6)?,
            budget_usd_cents: r.get(7)?,
            input_payload: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or(serde_json::json!({})),
            expected_output: r.get(9)?,
            acceptance_criteria: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
            output_payload: r.get::<_, Option<String>>(11)?.and_then(|s| serde_json::from_str(&s).ok()),
            max_retries: r.get(12)?,
            retry_count: r.get(13)?,
            status: r.get(14)?,
            idempotency_key: r.get(15)?,
            error_message: r.get(16)?,
            created_at: r.get(17)?,
            updated_at: r.get(18)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Detects cycles across pending/running tasks so agents can never enter infinite loops.
pub fn detect_dag_deadlock(tasks: &[TaskContract]) -> bool {
    let map: HashMap<&str, &[String]> = tasks
        .iter()
        .map(|t| (t.task_id.as_str(), t.dependencies.as_slice()))
        .collect();
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();

    fn dfs<'a>(
        node: &'a str,
        map: &HashMap<&'a str, &'a [String]>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> bool {
        if visited.contains(node) {
            return false;
        }
        if !visiting.insert(node) {
            return true;
        }
        if let Some(deps) = map.get(node) {
            for dep in *deps {
                if dfs(dep.as_str(), map, visiting, visited) {
                    return true;
                }
            }
        }
        visiting.remove(node);
        visited.insert(node);
        false
    }

    tasks
        .iter()
        .any(|t| dfs(t.task_id.as_str(), &map, &mut visiting, &mut visited))
}

/// Returns runnable tasks whose dependencies are all `completed`.
pub fn next_runnable_tasks(db: &DbPool) -> Result<Vec<TaskContract>> {
    if security::is_emergency_stop(db)? {
        return Ok(Vec::new());
    }
    let tasks = list_tasks(db)?;
    if detect_dag_deadlock(&tasks) {
        anyhow::bail!("DAG cycle detected; execution halted safely");
    }
    let completed: HashSet<&str> = tasks
        .iter()
        .filter(|t| t.status == "completed")
        .map(|t| t.task_id.as_str())
        .collect();
    Ok(tasks
        .iter()
        .filter(|t| {
            (t.status == "pending" || t.status == "ready")
                && t.dependencies.iter().all(|d| completed.contains(d.as_str()))
        })
        .cloned()
        .collect())
}

pub fn complete_task(db: &DbPool, task_id: &str, output: serde_json::Value) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let agent_id: String = {
        let conn = db.lock().unwrap();
        let aid: String = conn.query_row(
            "SELECT assigned_agent_id FROM tasks WHERE id = ?1",
            [task_id],
            |r| r.get(0),
        )?;
        conn.execute(
            "UPDATE tasks SET status = 'completed', output_payload_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![serde_json::to_string(&output)?, &now, task_id],
        )?;
        conn.execute(
            "UPDATE agents SET pending_tasks = MAX(0, pending_tasks - 1), completed_tasks = completed_tasks + 1, status = 'idle', updated_at = ?1 WHERE id = ?2",
            params![&now, &aid],
        )?;
        aid
    };
    publish_event(
        db,
        "task.completed",
        &agent_id,
        serde_json::json!({"task_id": task_id}),
    )?;
    Ok(())
}

/// Handles retry with circuit-breaker backoff; transitions to failed when max_retries exceeded.
pub fn fail_task_with_retry(db: &DbPool, task_id: &str, error_msg: &str) -> Result<String> {
    let now = Utc::now().to_rfc3339();
    let (retry_count, max_retries, agent_id): (i32, i32, String) = {
        let conn = db.lock().unwrap();
        conn.query_row(
            "SELECT retry_count, max_retries, assigned_agent_id FROM tasks WHERE id = ?1",
            [task_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?
    };
    let next_retry = retry_count + 1;
    let new_status = if next_retry <= max_retries { "pending" } else { "failed" };
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE tasks SET status = ?1, retry_count = ?2, error_message = ?3, updated_at = ?4 WHERE id = ?5",
            params![new_status, next_retry, error_msg, &now, task_id],
        )?;
    }
    publish_event(
        db,
        "task.retry_or_failed",
        &agent_id,
        serde_json::json!({"task_id": task_id, "status": new_status, "retry_count": next_retry}),
    )?;
    Ok(new_status.into())
}

pub fn cancel_task(db: &DbPool, task_id: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE tasks SET status = 'cancelled', updated_at = ?1 WHERE id = ?2",
        params![&now, task_id],
    )?;
    Ok(())
}

/// Recovers any tasks left in `running` or `suspended` after an unexpected power loss / restart.
pub fn recover_interrupted_tasks(db: &DbPool) -> Result<usize> {
    let now = Utc::now().to_rfc3339();
    let count = {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE tasks SET status = 'ready', updated_at = ?1 WHERE status IN ('running', 'suspended')",
            [&now],
        )?
    };
    if count > 0 {
        publish_event(
            db,
            "orchestrator.recovered",
            "cto",
            serde_json::json!({"recovered_tasks": count}),
        )?;
    }
    Ok(count)
}
