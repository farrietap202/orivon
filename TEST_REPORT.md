# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.2.2`) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed (`5.21s` E2E + `8.02s` unit suite) |
| `npm.cmd run build` | `apps/desktop` (`v0.2.2`) | PASSED | 0 TypeScript errors; built `dist/assets/index-CSVIDCVZ.js` (`265.26 kB`) & `index-D3_01vRx.css` (`3.36 kB`) in `3.36s` |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.2.2`) | PASSED | Finished in `47.13s`; verified `index-CSVIDCVZ.js` and `index-D3_01vRx.css` embedded inside `orivon-desktop.exe` (`35,814,365` bytes) + `WebView2Loader.dll` (`160,880` bytes) |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 13`, `v0.2.2`) | PASSED | `BUILD SUCCESSFUL in 34s` (`Orivon-CEO-Remote-0.2.2.apk`, `15,680,677` bytes) |
| Live Extraction & HTTP Smoke Probe (`ORIVON_PORT=47899`) | Extracted `Orivon-Setup-0.2.2-x64.exe` (`55,523,460` bytes) | PASSED | `/health` → `{"status":"ok","platform":"Orivon","media_brand":"PrismaOculto","version":"0.2.2"}`; `/api/v1/dashboard` → `PrismaOculto`, `37/37` agents; `/api/v1/tools/status` → `ollama=True` |
