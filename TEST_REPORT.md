# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits (`v0.1.2` — Bloque 2) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (8 tests) | PASSED | 9 passed, 0 failed (incl. `test_vault_vector_store_and_autonomous_tick`, `test_audio_mix_zero_clipping_and_runtime_tools_probe`, `test_updater_semver_and_config_persistence`) |
| `npm.cmd run build` | `apps/desktop` (`v0.1.2` incl. Autonomy Loop, Vector Search, OS Vault & Live Consult) | PASSED | Built `dist/assets/index-DfNDYOjm.js` (197.09 kB) in 3.30s |
| `cargo build --release` | `orivon-api.exe`, `orivon-desktop.exe`, `Orivon-Setup-0.1.2-x64.exe` | PASSED | Compiled all 3 release binaries cleanly |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`v0.1.2` incl. `Ejecutar Ciclo Autónomo`) | PASSED | 35 tasks in 39s; generated `Orivon-CEO-Remote-0.1.2.apk` |
| Live Bloque 2 API Probe | `/api/v1/autonomy/tick`, `/api/v1/vectors/search`, `/api/v1/vault/status`, `/api/v1/claude/consult` | PASSED | Verified post-install extraction from `Orivon-Setup-0.1.2-x64.exe` |
