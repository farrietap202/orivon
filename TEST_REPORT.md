# TEST_REPORT.md — Verification & Evidence Ledger

All checks below were executed after final source edits (`v0.1.6` — `WebView2Loader.dll` fix + Private-Repo Auto-Updater) and directly observed in tool output.

| Check | Scope | Status | Observed Evidence |
|---|---|---|---|
| `cargo test -p orivon-core -p orivon-api --offline` | `enterprise_e2e` (1 test) + `unit_suite` (10 tests) | PASSED | 11 passed, 0 failed (incl. `test_updater_semver_and_config_persistence` covering Windows/macOS-ARM64/macOS-Intel/Android private-repo asset selection) |
| `npm.cmd run build` | `apps/desktop` (`v0.1.6` using `platform=auto`) | PASSED | Built `dist/assets/index-e1MYJtkj.js` (217.07 kB) in 2.88s |
| `cargo build --release` | `orivon-api.exe`, `orivon-desktop.exe`, `Orivon-Setup-0.1.6-x64.exe` | PASSED | Bundled `WebView2Loader.dll` alongside `orivon-desktop.exe` |
| `gradle.bat assembleDebug --no-daemon --offline` | `apps/android` (`v0.1.6` incl. inline Token dialog, S3 redirect fix, unknown-sources check) | PASSED | 35 tasks in 34s; generated `Orivon-CEO-Remote-0.1.6.apk` |
| Installer Extraction Verification | `Orivon-Setup-0.1.6-x64.exe --no-launch` | PASSED | Extracted `orivon-desktop.exe`, `WebView2Loader.dll`, `orivon-api.exe`, `orivon.ico`, `Uninstall-Orivon.cmd` |
