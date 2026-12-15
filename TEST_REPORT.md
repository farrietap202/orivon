# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.1.9`) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests incl. Gemini offline learning, distillation guard, 6-digit single-use PIN, zero-auth releases repo) | PASSED | 11 passed, 0 failed |
| `npm.cmd run build` | `apps/desktop` (`v0.1.9`) | PASSED | Built `dist/assets/index-oXE6lT8v.js` (248.43 kB) in 3.24s |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.1.9`) | PASSED | Embeds `index-oXE6lT8v.js` (`HAS_INDEX_JS= true`) |
| `cargo build --release -p orivon-api -p orivon-installer --offline` | `orivon-api.exe` + `Orivon-Setup-0.1.9-x64.exe` (`54,879,364` bytes) | PASSED | Clean shutdown of previous instances + Firewall LAN rules + `WebView2Loader.dll` |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 10`, `v0.1.9`, 100% ES, Wi-Fi UDP discovery + PIN + zero-token updater) | PASSED | `BUILD SUCCESSFUL in 39s` (`Orivon-CEO-Remote-0.1.9.apk`, `15,664,297` bytes) |
| Live LAN + PIN + UDP Beacon + Gemini Offline Verification | Extracted `Orivon-Setup-0.1.9-x64.exe` running live | PASSED | `/health` HTTP `200` (`version: 0.1.9`, `lan_endpoint: http://192.168.100.98:47821`), `LAN_REACHABLE= true`, `PIN_PAIR_LAN_OK= true` (`AGENTS= 37`), `UDP_BEACON` responded JSON, `GEMINI_BRAIN_OFFLINE` HTTP `200` |
