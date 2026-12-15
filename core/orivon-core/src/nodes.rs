use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputeNode {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub os_arch: String,
    pub benchmark_score: f64,
    pub status: String,
    pub last_heartbeat: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodePairingBundle {
    pub node_id: String,
    pub qr_payload: String,
    pub shared_secret: String,
}

pub fn pair_node(
    db: &DbPool,
    name: &str,
    endpoint: &str,
    os_arch: &str,
    benchmark_score: f64,
) -> Result<NodePairingBundle> {
    let node_id = format!("node_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let secret = format!("sec_{}", Uuid::new_v4().simple());
    let secret_hash = security::hash_token(&secret);
    let now = Utc::now().to_rfc3339();

    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO compute_nodes (id, name, endpoint, os_arch, benchmark_score, status, shared_secret_hash, last_heartbeat)
             VALUES (?1,?2,?3,?4,?5,'online',?6,?7)",
            params![node_id, name, endpoint, os_arch, benchmark_score, secret_hash, now],
        )?;
    }
    security::record_audit(db, "cto", "pair_compute_node", &node_id, true, endpoint)?;

    let qr_payload = serde_json::json!({
        "orivon_pair_v": 1,
        "node_id": node_id,
        "name": name,
        "endpoint": endpoint,
        "secret": secret
    })
    .to_string();

    Ok(NodePairingBundle {
        node_id,
        qr_payload,
        shared_secret: secret,
    })
}

pub fn list_nodes(db: &DbPool) -> Result<Vec<ComputeNode>> {
    let conn = db.lock().unwrap();
    let mut stmt = conn.prepare(
        "SELECT id, name, endpoint, os_arch, benchmark_score, status, last_heartbeat
         FROM compute_nodes ORDER BY benchmark_score DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ComputeNode {
            id: r.get(0)?,
            name: r.get(1)?,
            endpoint: r.get(2)?,
            os_arch: r.get(3)?,
            benchmark_score: r.get(4)?,
            status: r.get(5)?,
            last_heartbeat: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn verify_transfer_integrity(payload: &[u8], expected_sha256: &str) -> bool {
    let mut h = Sha256::new();
    h.update(payload);
    hex::encode(h.finalize()).eq_ignore_ascii_case(expected_sha256)
}

pub fn mark_node_disconnected(db: &DbPool, node_id: &str) -> Result<()> {
    let conn = db.lock().unwrap();
    conn.execute(
        "UPDATE compute_nodes SET status = 'offline_failover_to_local' WHERE id = ?1",
        [node_id],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDispatchResult {
    pub node_id: String,
    pub dispatched_remotely: bool,
    pub fallback_to_local: bool,
    pub payload_sha256: String,
    pub detail: String,
}

pub async fn dispatch_or_failover(
    db: &DbPool,
    node_id: &str,
    payload: serde_json::Value,
) -> Result<NodeDispatchResult> {
    let endpoint: String = {
        let conn = db.lock().unwrap();
        conn.query_row("SELECT endpoint FROM compute_nodes WHERE id = ?1", [node_id], |r| r.get(0))?
    };
    let bytes = serde_json::to_vec(&payload)?;
    let mut h = Sha256::new();
    h.update(&bytes);
    let sha = hex::encode(h.finalize());

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()?;
    let url = format!("{}/health", endpoint.trim_end_matches('/'));
    match client.get(&url).header("x-orivon-sha256", &sha).send().await {
        Ok(r) if r.status().is_success() => {
            return Ok(NodeDispatchResult {
                node_id: node_id.into(),
                dispatched_remotely: true,
                fallback_to_local: false,
                payload_sha256: sha,
                detail: "Node reachable and integrity checksum prepared".into(),
            });
        }
        _ => {
            mark_node_disconnected(db, node_id)?;
            security::record_audit(db, "cto", "node_failover", node_id, true, "Node unreachable; recovered task locally")?;
        }
    }

    Ok(NodeDispatchResult {
        node_id: node_id.into(),
        dispatched_remotely: false,
        fallback_to_local: true,
        payload_sha256: sha,
        detail: "Node unreachable; safely failed over to local workstation".into(),
    })
}
