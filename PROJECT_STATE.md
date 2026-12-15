# PROJECT_STATE.md — Live Engineering Checkpoint

- **Current Phase**: Phases 0–10 Complete + Ready-to-Install Packages + Self-Updater
- **Platform Brand**: Orivon (`v0.1.0`)
- **Media Brand**: VektorLab (*Visual Science & Hidden Phenomena*)
- **Workspace Root**: `C:\Users\franc\.gemini\antigravity\scratch\orivon`
- **Installers Ready (`dist-installers/`)**:
  - Windows Setup Installer: `dist-installers/Orivon-Setup-0.1.0-x64.exe` (51,817,962 bytes)
  - Android CEO Remote APK: `dist-installers/Orivon-CEO-Remote-0.1.0.apk` (16,030,869 bytes)
  - Checksums: `dist-installers/SHA256SUMS.txt`
- **In-App Auto-Updater**:
  - Default GitHub Releases repo: `farrietap202/orivon` (configurable in-app with optional private repo token).
  - Desktop sidebar button: **Actualizar (v0.1.0)** -> checks `GET /api/v1/updates/check?platform=windows` and downloads/launches `.exe`.
  - Android top bar & Settings button: **Actualizar** / **Actualizar App** -> checks `/api/v1/updates/check?platform=android` or GitHub Releases directly and triggers `FileProvider` APK install.
