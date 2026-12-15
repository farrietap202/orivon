use crate::db::DbPool;
use crate::security;
use anyhow::Result;
use chrono::{Datelike, Utc, Weekday};
use chrono_tz::America::Costa_Rica;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClaudeMode {
    LocalOnly,
    HybridEco,
    HybridCreative,
    HybridMaximum,
    HybridCustom,
}

impl ClaudeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ClaudeMode::LocalOnly => "LocalOnly",
            ClaudeMode::HybridEco => "HybridEco",
            ClaudeMode::HybridCreative => "HybridCreative",
            ClaudeMode::HybridMaximum => "HybridMaximum",
            ClaudeMode::HybridCustom => "HybridCustom",
        }
    }
    pub fn from_str(s: &str) -> Self {
        match s {
            "HybridEco" => ClaudeMode::HybridEco,
            "HybridCreative" => ClaudeMode::HybridCreative,
            "HybridMaximum" => ClaudeMode::HybridMaximum,
            "HybridCustom" => ClaudeMode::HybridCustom,
            _ => ClaudeMode::LocalOnly,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenGovernorStatus {
    pub mode: String,
    pub weekly_budget_usd: f64,
    pub monday_cap_usd: f64,
    pub tuesday_cap_usd: f64,
    pub wednesday_cap_usd: f64,
    pub emergency_reserve_usd: f64,
    pub spent_monday_usd: f64,
    pub spent_tuesday_usd: f64,
    pub spent_wednesday_usd: f64,
    pub rollover_available_usd: f64,
    pub total_spent_week_usd: f64,
    pub remaining_week_usd: f64,
    pub is_estimated: bool,
}

pub fn get_claude_mode(db: &DbPool) -> Result<ClaudeMode> {
    let conn = db.lock().unwrap();
    let s: String = conn.query_row(
        "SELECT claude_mode FROM company_state WHERE id = 1",
        [],
        |r| r.get(0),
    )?;
    Ok(ClaudeMode::from_str(&s))
}

pub fn set_claude_mode(db: &DbPool, mode: ClaudeMode, actor: &str) -> Result<()> {
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET claude_mode = ?1, updated_at = ?2 WHERE id = 1",
            params![mode.as_str(), Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(db, actor, "set_claude_mode", mode.as_str(), true, "Claude hybrid mode updated")?;
    Ok(())
}

pub fn set_weekly_budget(db: &DbPool, weekly_budget_usd: f64, actor: &str) -> Result<()> {
    anyhow::ensure!(weekly_budget_usd >= 0.0, "budget must be non-negative");
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "UPDATE company_state SET weekly_claude_budget_usd = ?1, updated_at = ?2 WHERE id = 1",
            params![weekly_budget_usd, Utc::now().to_rfc3339()],
        )?;
    }
    security::record_audit(
        db,
        actor,
        "set_weekly_budget",
        "claude",
        true,
        &format!("Weekly budget set to ${weekly_budget_usd:.2}"),
    )?;
    Ok(())
}

pub fn estimate_request_cost_usd(input_tokens: i64, output_tokens: i64, cache_hit: bool) -> f64 {
    let in_rate = if cache_hit { 0.30 / 1_000_000.0 } else { 3.00 / 1_000_000.0 };
    let out_rate = 15.00 / 1_000_000.0;
    (input_tokens as f64) * in_rate + (output_tokens as f64) * out_rate
}

pub fn prompt_dedup_hash(agent_id: &str, prompt: &str) -> String {
    let mut h = Sha256::new();
    h.update(agent_id.as_bytes());
    h.update(b":");
    h.update(prompt.as_bytes());
    hex::encode(h.finalize())
}

pub fn get_governor_status(db: &DbPool) -> Result<TokenGovernorStatus> {
    let conn = db.lock().unwrap();
    let (mode, weekly_budget): (String, f64) = conn.query_row(
        "SELECT claude_mode, weekly_claude_budget_usd FROM company_state WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let sum_day = |day: &str| -> f64 {
        conn.query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0) FROM token_ledger WHERE provider = 'claude' AND day_of_week = ?1",
            [day],
            |r| r.get(0),
        )
        .unwrap_or(0.0)
    };

    let spent_mon = sum_day("Mon");
    let spent_tue = sum_day("Tue");
    let spent_wed = sum_day("Wed");
    let total_spent: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(cost_usd), 0.0) FROM token_ledger WHERE provider = 'claude'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let mon_cap = weekly_budget * 0.35;
    let tue_cap = weekly_budget * 0.35;
    let wed_cap = weekly_budget * 0.20;
    let reserve = weekly_budget * 0.10;

    let cr_now = Utc::now().with_timezone(&Costa_Rica);
    let unused_mon = (mon_cap - spent_mon).max(0.0);
    let unused_tue = (tue_cap - spent_tue).max(0.0);
    let rollover = match cr_now.weekday() {
        Weekday::Tue => unused_mon,
        Weekday::Wed => unused_mon + unused_tue,
        _ => 0.0,
    };

    Ok(TokenGovernorStatus {
        mode,
        weekly_budget_usd: weekly_budget,
        monday_cap_usd: mon_cap,
        tuesday_cap_usd: tue_cap,
        wednesday_cap_usd: wed_cap,
        emergency_reserve_usd: reserve,
        spent_monday_usd: spent_mon,
        spent_tuesday_usd: spent_tue,
        spent_wednesday_usd: spent_wed,
        rollover_available_usd: rollover,
        total_spent_week_usd: total_spent,
        remaining_week_usd: (weekly_budget - total_spent).max(0.0),
        is_estimated: true,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeConsultationOutcome {
    pub allowed_external: bool,
    pub fallback_to_local: bool,
    pub reason: String,
    pub estimated_cost_usd: f64,
}

/// Checks Claude mode, agent authorization, and Mon 35% / Tue 35% / Wed 20% / Reserve 10% governor.
/// Never blocks operations: falls back to local AI automatically and queues an owner approval when needed.
pub fn authorize_claude_consultation(
    db: &DbPool,
    agent_id: &str,
    day_label: &str, // "Mon" | "Tue" | "Wed" | "Thu..Sun"
    input_tokens: i64,
    output_tokens: i64,
    emergency_override: bool,
) -> Result<ClaudeConsultationOutcome> {
    let status = get_governor_status(db)?;
    let mode = ClaudeMode::from_str(&status.mode);
    if mode == ClaudeMode::LocalOnly {
        return Ok(ClaudeConsultationOutcome {
            allowed_external: false,
            fallback_to_local: true,
            reason: "LocalOnly mode active: external inference disabled".into(),
            estimated_cost_usd: 0.0,
        });
    }

    let agent_allowed = match mode {
        ClaudeMode::LocalOnly => false,
        ClaudeMode::HybridEco => matches!(agent_id, "ceo" | "strategy_director" | "av_evaluator"),
        ClaudeMode::HybridCreative => matches!(
            agent_id,
            "ceo" | "creative_director" | "scriptwriter" | "hook_specialist" | "av_evaluator"
        ),
        ClaudeMode::HybridMaximum | ClaudeMode::HybridCustom => true,
    };

    if !agent_allowed {
        return Ok(ClaudeConsultationOutcome {
            allowed_external: false,
            fallback_to_local: true,
            reason: format!("Agent {agent_id} not authorized in {} mode; using local AI", mode.as_str()),
            estimated_cost_usd: 0.0,
        });
    }

    let est_cost = estimate_request_cost_usd(input_tokens, output_tokens, false);
    let (day_spent, day_cap) = match day_label {
        "Mon" => (status.spent_monday_usd, status.monday_cap_usd),
        "Tue" => (status.spent_tuesday_usd, status.tuesday_cap_usd + (status.monday_cap_usd - status.spent_monday_usd).max(0.0)),
        "Wed" => (
            status.spent_wednesday_usd,
            status.wednesday_cap_usd
                + (status.monday_cap_usd - status.spent_monday_usd).max(0.0)
                + (status.tuesday_cap_usd - status.spent_tuesday_usd).max(0.0),
        ),
        _ => (0.0, 0.0),
    };

    let effective_cap = if emergency_override {
        day_cap + status.emergency_reserve_usd
    } else {
        day_cap
    };

    if day_spent + est_cost > effective_cap || status.total_spent_week_usd + est_cost > status.weekly_budget_usd {
        // Request owner approval for extra spend while seamlessly falling back to local AI
        let conn = db.lock().unwrap();
        let aid = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO approvals (id, kind, title, description, requested_by_agent, amount_usd, status, created_at)
             VALUES (?1,'extra_token_budget','Claude Daily/Weekly Cap Reached',?2,'cfo',?3,'pending',?4)",
            params![
                aid,
                format!("Agent {agent_id} requested ${est_cost:.4} on {day_label} (cap ${effective_cap:.4}); auto-continuing with local AI until approved."),
                est_cost,
                Utc::now().to_rfc3339()
            ],
        )?;
        return Ok(ClaudeConsultationOutcome {
            allowed_external: false,
            fallback_to_local: true,
            reason: format!("Cap reached on {day_label} (${day_spent:.4}/${effective_cap:.4}); continuing with local AI"),
            estimated_cost_usd: est_cost,
        });
    }

    // Record conservative estimated ledger entry
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO token_ledger (id, provider, agent_id, day_of_week, input_tokens, output_tokens, cost_usd, is_estimated, cache_hit, created_at)
         VALUES (?1,'claude',?2,?3,?4,?5,?6,1,0,?7)",
        params![
            Uuid::new_v4().to_string(),
            agent_id,
            day_label,
            input_tokens,
            output_tokens,
            est_cost,
            Utc::now().to_rfc3339()
        ],
    )?;

    Ok(ClaudeConsultationOutcome {
        allowed_external: true,
        fallback_to_local: false,
        reason: "Authorized within Token Governor window".into(),
        estimated_cost_usd: est_cost,
    })
}
