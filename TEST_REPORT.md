# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits (`v0.1.3` — Bloque 3) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (9 tests) | PASSED | 10 passed, 0 failed (incl. `test_oauth_pkce_tunnel_config_and_node_failover`, `test_vault_vector_store_and_autonomous_tick`, `test_audio_mix_zero_clipping_and_runtime_tools_probe`) |
| `npm.cmd run build` | `apps/desktop` (`v0.1.3` incl. OAuth2 Wizard, Tunnel & Compute Nodes) | PASSED | Built `dist/assets/index-CLeAytlv.js` (202.24 kB) in 3.37s |
| `cargo build --release` | `orivon-api.exe`, `orivon-desktop.exe`, `Orivon-Setup-0.1.3-x64.exe` | PASSED | Compiled all 3 release binaries cleanly |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`v0.1.3`) | PASSED | 35 tasks in 40s; generated `Orivon-CEO-Remote-0.1.3.apk` |
| Live Bloque 3 API Probe | `/api/v1/tunnel/*`, `/api/v1/security/pair-android`, `/api/v1/social/triage`, `/api/v1/nodes/*`, `/api/v1/oauth/youtube/*` | PASSED | Verified post-install extraction from `Orivon-Setup-0.1.3-x64.exe` |
