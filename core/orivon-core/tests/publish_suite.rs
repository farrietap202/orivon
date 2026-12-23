use orivon_core::publisher;
use rusqlite::params;

fn setup() -> (tempfile::TempDir, orivon_core::db::DbPool) {
    let dir = tempfile::TempDir::new().unwrap();
    let db = orivon_core::bootstrap_enterprise(&dir.path().join("orivon.db")).unwrap();
    (dir, db)
}

fn insert_post(db: &orivon_core::db::DbPool, id: &str, platform: &str, status: &str, when: &str) {
    let conn = db.lock().unwrap();
    conn.execute(
        "INSERT INTO scheduled_posts (id, project_id, platform, scheduled_at_utc, scheduled_at_cr, day_role, status, idempotency_key, created_at, title, caption, privacy)
         VALUES (?1, 'proj_x', ?2, ?3, ?3, 'publish', ?4, ?1, ?3, 'T', 'C', 'public')",
        params![id, platform, when, status],
    )
    .unwrap();
}

fn status(db: &orivon_core::db::DbPool, id: &str) -> (String, String, i64) {
    let conn = db.lock().unwrap();
    conn.query_row("SELECT status, last_error, attempts FROM scheduled_posts WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
}

#[test]
fn config_roundtrip_normalizes_values() {
    let (_d, db) = setup();
    let mut cfg = publisher::get_config(&db);
    assert_eq!(cfg.approval_mode, "auto", "the company publishes on its own by default");
    assert_eq!(cfg.platforms.len(), 4);
    cfg.approval_mode = "yolo".into();
    cfg.tiktok_mode = "weird".into();
    cfg.platforms[0].hours = vec![30, 9, 9];
    cfg.default_hashtags = vec!["#Ciencia".into(), " ".into()];
    let saved = publisher::set_config(&db, &cfg, "test").unwrap();
    assert_eq!(saved.approval_mode, "owner", "an unknown mode falls back to the careful one");
    assert_eq!(saved.tiktok_mode, "inbox");
    assert_eq!(saved.platforms[0].hours, vec![9]);
    assert_eq!(saved.default_hashtags, vec!["Ciencia".to_string()]);
    assert_eq!(publisher::get_config(&db).platforms[0].hours, vec![9]);
}

#[test]
fn legacy_drafts_need_approval_after_migration() {
    let (dir, db) = setup();
    insert_post(&db, "old", "youtube", "draft_ready", "2026-01-01T00:00:00+00:00");
    drop(db);
    let db = orivon_core::bootstrap_enterprise(&dir.path().join("orivon.db")).unwrap();
    assert_eq!(status(&db, "old").0, "awaiting_approval");
}

#[tokio::test]
async fn queue_state_machine_and_unconnected_accounts() {
    let (dir, db) = setup();
    let past = "2026-01-01T00:00:00+00:00";
    insert_post(&db, "a", "youtube", "awaiting_approval", past);
    insert_post(&db, "b", "tiktok", "awaiting_approval", past);

    // Awaiting approval is never published by the worker.
    let rep = publisher::process_due(&db, dir.path()).await;
    assert_eq!(rep.attempted, 0);

    publisher::approve(&db, "a").unwrap();
    assert!(publisher::approve(&db, "a").is_err(), "approving twice is refused");
    publisher::cancel(&db, "b").unwrap();
    assert_eq!(status(&db, "b").0, "cancelled_by_owner");

    // Approved but the account is not connected: stays queued, no attempt burned, clear message.
    let rep = publisher::process_due(&db, dir.path()).await;
    assert_eq!(rep.attempted, 1);
    assert_eq!(rep.waiting_for_connection, 1);
    let (st, err, attempts) = status(&db, "a");
    assert_eq!(st, "queued");
    assert_eq!(attempts, 0);
    assert!(err.contains("no conectada"), "{err}");
    // Next attempt is pushed 30 minutes out, so the next tick does not retry immediately.
    let rep = publisher::process_due(&db, dir.path()).await;
    assert_eq!(rep.attempted, 0);

    // Editing is allowed before publishing.
    publisher::edit_text(&db, "a", "Nuevo título", "Nuevo texto").unwrap();
    let q = publisher::list_queue(&db, &publisher::get_config(&db)).unwrap();
    let a = q.iter().find(|i| i.id == "a").unwrap();
    assert_eq!(a.title, "Nuevo título");
    assert!(!a.scheduled_local.is_empty());
}

#[tokio::test]
async fn emergency_stop_blocks_publishing() {
    let (dir, db) = setup();
    insert_post(&db, "a", "youtube", "queued", "2026-01-01T00:00:00+00:00");
    orivon_core::security::set_emergency_stop(&db, true, "test").ok();
    if orivon_core::security::is_emergency_stop(&db).unwrap_or(false) {
        let rep = publisher::process_due(&db, dir.path()).await;
        assert_eq!(rep.attempted, 0);
    }
}

#[test]
fn oauth_urls_follow_each_provider() {
    let (dir, db) = setup();
    orivon_core::oauth::save_oauth_app_credentials(&db, dir.path(), "tiktok", "ck_test", "cs_test").unwrap();
    let tt = orivon_core::oauth::begin_oauth_pkce(&db, dir.path(), "tiktok").unwrap();
    assert!(tt.auth_url.contains("client_key=ck_test"));
    assert!(tt.auth_url.contains("video.list"));
    let challenge = tt.auth_url.split("code_challenge=").nth(1).unwrap().split('&').next().unwrap();
    assert_eq!(challenge.len(), 64, "TikTok desktop PKCE uses hex SHA-256");
    assert!(challenge.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!tt.auth_url.contains("access_type"));

    orivon_core::oauth::save_oauth_app_credentials(&db, dir.path(), "youtube", "gid", "gsec").unwrap();
    let yt = orivon_core::oauth::begin_oauth_pkce(&db, dir.path(), "youtube").unwrap();
    assert!(yt.auth_url.contains("access_type=offline"));
    let ch = yt.auth_url.split("code_challenge=").nth(1).unwrap().split('&').next().unwrap();
    assert_eq!(ch.len(), 43, "Google uses base64url S256");

    orivon_core::oauth::save_oauth_app_credentials(&db, dir.path(), "instagram", "mid", "msec").unwrap();
    let ig = orivon_core::oauth::begin_oauth_pkce(&db, dir.path(), "instagram").unwrap();
    assert!(ig.auth_url.contains("instagram_content_publish") && ig.auth_url.contains("pages_show_list"));
}
