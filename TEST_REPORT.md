# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test --workspace --offline` | `enterprise_e2e` (1 test) + `unit_suite` (6 tests) | PASSED | 7 passed, 0 failed (`test_full_enterprise_end_to_end`, `test_dag_deadlock_detection`, `test_backup_wrong_passphrase_rejected`, `test_claude_tuesday_rollover_and_wednesday_cap`, `test_quality_fallback_reserve_after_max_regens`, `test_evolution_rollback_and_cr_weekend_guard`, `test_updater_semver_and_config_persistence`) |
| `npm.cmd run build` | `apps/desktop` (`tsc && vite build` incl. Updater modal) | PASSED | Built `dist/assets/index-BF5x5uj3.js` (189.47 kB) in 2.77s |
| `cargo build --release --workspace --offline` | `orivon-core`, `orivon-api`, `orivon-installer` | PASSED | Compiled `orivon-api.exe` (16,539,353 B) and `Orivon-Setup-0.1.0-x64.exe` (51,817,962 B) |
| `cargo build --release --offline` (`src-tauri`) | Tauri 2 Desktop binary | PASSED | Compiled `orivon-desktop.exe` (33,994,787 B) |
| Installer Extraction Verification | `Orivon-Setup-0.1.0-x64.exe --dir <tmp> --no-launch` | PASSED | Extracted `orivon-desktop.exe`, `orivon-api.exe`, `orivon.ico`, `Uninstall-Orivon.cmd` cleanly |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (incl. `Actualizar` + `FileProvider` APK install) | PASSED | 35 tasks; built `Orivon-CEO-Remote-0.1.0.apk` (16,030,869 B) |
| Live `orivon-api.exe` Probe | `/health`, `/api/v1/dashboard`, `/api/v1/projects/produce` | PASSED | HTTP 200; 37 agents; QA `92.0/100 approved`; real `master_16x9.mp4`, `short_9x16.mp4`, `thumbnail.png`, `captions.srt` |
| `pytest services/tests` | Python FastAPI AI/Media services | NOT RUN ON HOST | Python 3.11+ not installed on host (automated in `.github/workflows/ci.yml`) |
