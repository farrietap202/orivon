//! Full data-folder move against temporary folders (LOCALAPPDATA/HOME redirected).
use std::path::PathBuf;

#[test]
fn move_copies_verifies_switches_and_cleans_up() {
    let base = tempfile::TempDir::new().unwrap();
    std::env::set_var("LOCALAPPDATA", base.path());
    std::env::set_var("HOME", base.path());
    std::env::remove_var("ORIVON_DATA_DIR");

    // A real app data folder: database with data, a render, the API token.
    let old = orivon_core::storage::default_data_dir();
    let db = orivon_core::bootstrap_enterprise(&old.join("orivon.db")).unwrap();
    db.lock().unwrap().execute("UPDATE company_state SET media_brand = 'Vórtica-test' WHERE id = 1", []).unwrap();
    drop(db);
    std::fs::create_dir_all(old.join("renders/p1")).unwrap();
    std::fs::write(old.join("renders/p1/short_9x16.mp4"), vec![3u8; 2_000_000]).unwrap();
    let token = orivon_core::security::local_desktop_token(&old);

    let target: PathBuf = base.path().join("other_drive").join("Orivon").join("data");
    // Nested or populated destinations are refused.
    assert!(orivon_core::storage::request_move(&old, &old.join("x").to_string_lossy()).is_err());
    assert!(orivon_core::storage::request_move(&old, "relative/path").is_err());
    orivon_core::storage::request_move(&old, &target.to_string_lossy()).unwrap();
    assert_eq!(orivon_core::storage::read_pointer().pending_move_to, target.to_string_lossy());

    // Next start: the move runs before the database opens.
    let now = orivon_core::storage::apply_pending_move();
    assert_eq!(now, target);
    assert_eq!(orivon_core::storage::current_data_dir(), target);
    assert!(!old.exists(), "old copy removed only after verification");
    assert_eq!(std::fs::read(target.join("renders/p1/short_9x16.mp4")).unwrap().len(), 2_000_000);
    assert_eq!(orivon_core::security::local_desktop_token(&target), token, "same API token after the move");
    let db = orivon_core::bootstrap_enterprise(&target.join("orivon.db")).unwrap();
    let brand: String = db.lock().unwrap().query_row("SELECT media_brand FROM company_state WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert_eq!(brand, "Vórtica-test");
    drop(db);
    assert!(orivon_core::storage::read_pointer().last_move.contains("movidos"));

    // A failing move (destination already has a database) keeps the current folder untouched.
    let bad = base.path().join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("orivon.db"), b"other").unwrap();
    assert!(orivon_core::storage::request_move(&target, &bad.to_string_lossy()).is_err());
}
