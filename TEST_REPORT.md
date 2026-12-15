# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.1.7` — Tauri `custom-protocol` bundled frontend + resilient `data_dir` + non-fatal `47821` bind) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed |
| `npm.cmd run build` | `apps/desktop` (`v0.1.7`) | PASSED | Built `dist/assets/index-BtXnzmZk.js` (217.07 kB) in 3.58s |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.1.7`) | PASSED | `orivon-desktop.exe` (35,166,633 bytes) contains embedded `index-BtXnzmZk.js` (`HAS_INDEX_JS= true`) |
| `cargo build --release -p orivon-api -p orivon-installer --offline` | `orivon-api.exe` + `Orivon-Setup-0.1.7-x64.exe` | PASSED | `Orivon-Setup-0.1.7-x64.exe` (`54,245,354` bytes) |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 8`, `v0.1.7`) | PASSED | `BUILD SUCCESSFUL in 30s` (35 tasks); `Orivon-CEO-Remote-0.1.7.apk` (`15,647,913` bytes) |
| Installer Extraction & Live Boot | `Orivon-Setup-0.1.7-x64.exe --no-launch` + launch `orivon-desktop.exe` | PASSED | Extracted all 5 files (`WebView2Loader.dll` 160,880 B, `orivon-desktop.exe` 35,166,633 B with `index-BtXnzmZk.js`); `http://127.0.0.1:47821/health` returned HTTP `200` (`CHILD_ALIVE= true`) |
