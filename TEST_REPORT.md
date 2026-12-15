# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits (`v0.1.5` — Optional Gemini Image Generation) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed (incl. `test_gemini_image_disabled_by_default_and_vault`) |
| `npm.cmd run build` | `apps/desktop` (`v0.1.5` incl. Gemini Image ON/OFF card) | PASSED | Built `dist/assets/index-2PO-wNqn.js` (217.07 kB) in 3.21s |
| `cargo build --release` | `orivon-api.exe`, `orivon-desktop.exe`, `Orivon-Setup-0.1.5-x64.exe` | PASSED | Compiled all 3 release binaries cleanly |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`v0.1.5` incl. Gemini Img ON/OFF toggle) | PASSED | 35 tasks in 39s; generated `Orivon-CEO-Remote-0.1.5.apk` |
| Live `/api/v1/gemini/images` Probe | Default OFF -> Enable -> Disable | PASSED | Verified post-install extraction from `Orivon-Setup-0.1.5-x64.exe` |
