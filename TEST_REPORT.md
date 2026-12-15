# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test --workspace --offline` | `enterprise_e2e` (1 test) + `unit_suite` (5 tests) | PASSED | 6 passed, 0 failed (`test_full_enterprise_end_to_end`, `test_dag_deadlock_detection`, `test_backup_wrong_passphrase_rejected`, `test_claude_tuesday_rollover_and_wednesday_cap`, `test_quality_fallback_reserve_after_max_regens`, `test_evolution_rollback_and_cr_weekend_guard`) |
| `npm.cmd run build` | `apps/desktop` (`tsc && vite build`) | PASSED | Built `dist/assets/index-BUTscmOX.js` (186.13 kB) in 3.12s |
| `cargo build --release --workspace --offline` | `orivon-core` + `orivon-api` | PASSED | Compiled `target/release/orivon-api.exe` cleanly |
| `cargo build --release --offline` (`src-tauri`) | Tauri 2 Desktop binary | PASSED | Compiled `apps/desktop/src-tauri/target/release/orivon-desktop.exe` cleanly in 27.49s |
| Live `orivon-api.exe` Probe | `/health`, `/api/v1/dashboard`, `/api/v1/projects/produce` | PASSED | HTTP 200; 37 agents; `claude=LocalOnly`; QA `92.0/100 verdict=approved`; generated `master_16x9.mp4` (2,039,034 B), `short_9x16.mp4` (2,039,034 B), `thumbnail.png`, `captions.srt` |
| `gradle.bat assembleDebug --no-daemon` | `apps/android` (Kotlin + Jetpack Compose) | PASSED | 35 actionable tasks executed; generated `apps/android/app/build/outputs/apk/debug/app-debug.apk` (15,614,469 B) |
| `pytest services/tests` | Python FastAPI AI/Media services | NOT RUN ON HOST | Python 3.11+ not installed on this Windows host (configured in `.github/workflows/ci.yml`) |
