use crate::db::DbPool;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const DIM: usize = 128;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorMatch {
    pub id: String,
    pub namespace: String,
    pub ref_id: String,
    pub text: String,
    pub similarity: f32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OriginalityReport {
    pub original: bool,
    pub max_similarity: f32,
    pub closest_ref_id: Option<String>,
}

/// Deterministic 128-dim normalized trigram/word-hash embedding for offline semantic search & originality checks.
pub fn compute_local_embedding(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; DIM];
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();

    // Word hashes (higher weight)
    for word in lower.split(|c: char| !c.is_alphanumeric()) {
        if word.len() < 2 {
            continue;
        }
        let mut h = 2166136261u32;
        for &b in word.as_bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        vec[(h as usize) % DIM] += 2.0;
    }

    // Character trigram hashes (captures morphological similarity across EN/ES)
    for win in bytes.windows(3) {
        let mut h = 2166136261u32;
        for &b in win {
            h ^= b as u32;
            h = h.wrapping_mul(16777619);
        }
        vec[(h as usize) % DIM] += 1.0;
    }

    let norm = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-6 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum::<f32>().clamp(-1.0, 1.0)
}

pub fn index_document(db: &DbPool, namespace: &str, ref_id: &str, text: &str) -> Result<String> {
    let id = Uuid::new_v4().to_string();
    let emb = compute_local_embedding(text);
    let now = Utc::now().to_rfc3339();
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO vector_documents (id, namespace, ref_id, text, embedding_json, created_at)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![id, namespace, ref_id, text, serde_json::to_string(&emb)?, now],
    )?;
    Ok(id)
}

pub fn search_similar(db: &DbPool, namespace: Option<&str>, query: &str, top_k: usize) -> Result<Vec<VectorMatch>> {
    let q_emb = compute_local_embedding(query);
    let conn = db.lock().unwrap();
    let mut stmt = if namespace.is_some() {
        conn.prepare(
            "SELECT id, namespace, ref_id, text, embedding_json, created_at
             FROM vector_documents WHERE namespace = ?1",
        )?
    } else {
        conn.prepare(
            "SELECT id, namespace, ref_id, text, embedding_json, created_at
             FROM vector_documents",
        )?
    };

    let mapper = |r: &rusqlite::Row| -> rusqlite::Result<(String, String, String, String, String, String)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
    };

    let rows = if let Some(ns) = namespace {
        stmt.query_map([ns], mapper)?
    } else {
        stmt.query_map([], mapper)?
    };

    let mut matches = Vec::new();
    for row in rows {
        let (id, ns, ref_id, text, emb_json, created_at) = row?;
        let emb: Vec<f32> = serde_json::from_str(&emb_json).unwrap_or_default();
        let sim = cosine_similarity(&q_emb, &emb);
        matches.push(VectorMatch {
            id,
            namespace: ns,
            ref_id,
            text,
            similarity: sim,
            created_at,
        });
    }
    matches.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(std::cmp::Ordering::Equal));
    matches.truncate(top_k.max(1));
    Ok(matches)
}

pub fn check_originality(db: &DbPool, candidate_text: &str, max_allowed_similarity: f32) -> Result<OriginalityReport> {
    let matches = search_similar(db, Some("scripts"), candidate_text, 1)?;
    if let Some(top) = matches.first() {
        return Ok(OriginalityReport {
            original: top.similarity < max_allowed_similarity,
            max_similarity: top.similarity,
            closest_ref_id: Some(top.ref_id.clone()),
        });
    }
    Ok(OriginalityReport {
        original: true,
        max_similarity: 0.0,
        closest_ref_id: None,
    })
}
