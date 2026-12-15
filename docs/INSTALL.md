# Orivon — Installation & Setup Manual

## 1. Windows 11 (x64 / ARM64)
1. **Desktop + API Core**:
   - Build or run `orivon-api.exe` (`cargo build --release --workspace`) and launch the Tauri 2 desktop app (`apps/desktop`).
   - Optional local AI workers: install [Ollama](https://ollama.com), [FFmpeg](https://ffmpeg.org), [Blender](https://blender.org), and Python 3.11+ (`pip install -e ./services`).
2. **Configuration**:
   - All data is stored locally in `ORIVON_DATA_DIR` (`orivon.db` with SQLite WAL + `renders/` + `publish_drafts/`).
   - Claude remains **disabled by default (`LocalOnly`)**. To enable hybrid consultation, configure `ANTHROPIC_API_KEY` via OS Credential Manager and select a mode in **Claude Center**.

## 2. macOS (Apple Silicon & Intel)
- `orivon-core` detects Apple Silicon (`aarch64`) unified memory and enables `Metal` / `MLX` routing automatically.
- Build via `.github/workflows/release.yml` (`tauri-apps/tauri-action`) or locally with `cargo build --release` and `npm run tauri build` (Xcode Command Line Tools required for `.dmg` notarization/signing).

## 3. Android CEO Remote Control
1. Install `apps/android/app/build/outputs/apk/debug/app-debug.apk` (or signed release APK/AAB).
2. In Orivon Desktop → **Security Center**, click **Generate QR Pairing Token** (select Read-Only or Full CEO access).
3. Apply the QR JSON payload in the Android app's **Pair** tab. No social credentials or Claude keys are stored inside the APK.

## 4. Private GitHub Repository Setup
Because `gh` CLI is unauthenticated in the build sandbox, push from your authenticated workstation:
```powershell
gh auth login
gh repo create orivon --private --source=. --remote=origin --push
```
