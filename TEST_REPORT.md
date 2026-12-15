# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits (`v0.1.1` — Bloque 1) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (7 tests) | PASSED | 8 passed, 0 failed (`test_full_enterprise_end_to_end` + 7 unit tests incl. `test_audio_mix_zero_clipping_and_runtime_tools_probe` & `test_updater_semver_and_config_persistence`) |
| `npm.cmd run build` | `apps/desktop` (`v0.1.1` incl. `<video>`, `<audio>`, timeline editor & tools) | PASSED | Built `dist/assets/index-D6ZsiWXQ.js` (193.19 kB) in 3.13s |
| `cargo build --release` | `orivon-api.exe`, `orivon-desktop.exe`, `Orivon-Setup-0.1.1-x64.exe` | PASSED | `orivon-api.exe` (16,766,912 B), `orivon-desktop.exe` (34,220,543 B), `Orivon-Setup-0.1.1-x64.exe` (52,271,082 B) |
| Installer Extraction & Live Streaming Probe | `Orivon-Setup-0.1.1-x64.exe --no-launch` + `/api/v1/projects/:id/media/*` | PASSED | Extracted cleanly; `STREAM_16_9=200` (2,039,034 B), `STREAM_AUDIO=200` (1,234,844 B), `STREAM_THUMB=200` (3,687,468 B) |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`v0.1.1` incl. media streaming + APK updater) | PASSED | 35 tasks in 39s; `Orivon-CEO-Remote-0.1.1.apk` (15,647,909 B) |
