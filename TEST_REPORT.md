# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.2.1`) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed (0 warnings, 0 console errors) |
| `npm.cmd run build` | `apps/desktop` (`v0.2.1`) | PASSED | Built `dist/assets/index-RKe5u1q_.js` (251.28 kB) in 3.22s |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.2.1`) | PASSED | Embeds `index-RKe5u1q_.js` |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 12`, `v0.2.1`) | PASSED | `BUILD SUCCESSFUL in 30s` (`Orivon-CEO-Remote-0.2.1.apk`, `15,680,677` bytes) |
| Live E2E Probe (Ollama GPU + Gemini + Spanish TTS + NVENC) | Extracted `Orivon-Setup-0.2.1-x64.exe` (`55,517,316` bytes) | PASSED | `ollama_available: true`, `GEMINI_BRAIN= true` (`gemini-3.1-flash-lite`, `SAVED_ID= true`), `GEMINI_IMG= true` (`gemini-3.1-flash-lite (SVG Vectorial)`, `1903` B, `200 image/svg+xml`), 2 unique Ollama-authored Spanish episodes (`DIFFERENT_SCRIPTS= true`), `TTS1= windows_sapi_es`, `CLIPS1= 0` |
