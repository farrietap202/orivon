# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final edits (`v0.1.8`) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed |
| `npm.cmd run build` | `apps/desktop` (`v0.1.8`, 100% ES/EN + Open-Plan HQ) | PASSED | Built `dist/assets/index-iQlCQr8v.js` (242.04 kB) in 2.85s |
| `cargo build --release --features custom-protocol --offline` | `apps/desktop/src-tauri` (`v0.1.8`) | PASSED | `orivon-desktop.exe` (`35,181,089` bytes) embeds `index-iQlCQr8v.js` (`HAS_INDEX_JS= true`) |
| `cargo build --release -p orivon-api -p orivon-installer --offline` | `orivon-api.exe` + `Orivon-Setup-0.1.8-x64.exe` | PASSED | `Orivon-Setup-0.1.8-x64.exe` (`54,273,002` bytes) |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`versionCode = 9`, `v0.1.8`) | PASSED | `BUILD SUCCESSFUL in 24s` (35 tasks); `Orivon-CEO-Remote-0.1.8.apk` (`15,647,913` bytes) |
| Live Extraction & API/GPU Probe | `Orivon-Setup-0.1.8-x64.exe --no-launch` + launch `orivon-desktop.exe` | PASSED | Extracted all 5 files; `/health` HTTP `200`; `/api/v1/hardware` detected `NVIDIA GeForce RTX 4070 Ti` (`VRAM_MB= 12282`, `VRAM_USED_MB= 2025`, `GPU_UTIL= 7%`, `ENC= [ 'NVENC_H264', 'NVENC_HEVC' ]`) |
