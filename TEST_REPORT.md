# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.2.0` — **PrismaOculto**, Gemini 3.8 + SVG fallback, zero console errors, persistent Virtual Office HQ, and live 4G/5G Cloudflare Tunnel) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed (zero console/PowerShell error noise) |
| `npm.cmd run build` | `apps/desktop` (`v0.2.0`) | PASSED | Built `dist/assets/index-Be8mLgXE.js` (251.27 kB) in 3.43s |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.2.0`) | PASSED | Embeds `index-Be8mLgXE.js` (`HAS_INDEX_JS= true`) |
| `cargo build --release -p orivon-api -p orivon-installer --offline` | `orivon-api.exe` + `Orivon-Setup-0.2.0-x64.exe` (`55,384,196` bytes) | PASSED | Silent clean shutdown + Firewall LAN rules + `WebView2Loader.dll` |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 11`, `v0.2.0`, dual Wi-Fi/4G-5G endpoint failover) | PASSED | `BUILD SUCCESSFUL in 40s` (`Orivon-CEO-Remote-0.2.0.apk`, `15,680,681` bytes) |
| Live Cloudflare Tunnel + PIN + PrismaOculto Verification | Extracted `Orivon-Setup-0.2.0-x64.exe` live probe | PASSED | `/health` HTTP `200` (`media_brand: PrismaOculto`, `version: 0.2.0`), `POST /api/v1/tunnel/start` HTTP `200` (`RUNNING= true`, live `https://*.trycloudflare.com` URL), `PIN_REMOTE_INCLUDED= true`, `PRESEEDED_CLOUDFLARED= true` |
