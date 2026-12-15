# Releasing Orivon (Windows + macOS + Android together)

Every release ships the **same version on all three platforms at the same time**, or nothing ships.

## Single version source
`VERSION` (repo root) is the only place a version is decided. `scripts/bump-version.mjs` copies it into:
the Cargo workspace (core, api, installer → `env!("CARGO_PKG_VERSION")`), `apps/desktop/src-tauri/Cargo.toml`,
`tauri.conf.json`, `package.json` (→ `__APP_VERSION__` in the UI) and both `Cargo.lock` files.
Android reads `VERSION` directly in `app/build.gradle.kts`; `versionCode = major*10000 + minor*100 + patch`.

CI runs `node scripts/bump-version.mjs --check` on every push, so a mismatch fails the build.

## One-time setup
1. Install GitHub CLI and sign in: `winget install GitHub.cli`, then `gh auth login`.
2. Run `./scripts/setup-release-secrets.ps1`. It stores:
   - `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` —
     the keystore that signed the APKs already installed on phones (`%USERPROFILE%\.android\debug.keystore`,
     SHA-256 `30:DC:4D:57:…:7B:6C`). Using another key would make Android refuse the update.
   - `RELEASES_TOKEN` — fine-grained PAT, *Contents: read & write* on `farrietap202/orivon-releases`.

## Cutting a release
```powershell
./scripts/release.ps1 0.2.3
```
This bumps `VERSION`, commits, tags `v0.2.3` and pushes. The tag starts `.github/workflows/release.yml`:

| Job | Runner | Output |
|---|---|---|
| version | ubuntu | fails if tag ≠ `VERSION` ≠ manifests |
| windows | windows-latest | `Orivon-Setup-X.Y.Z-x64.exe` (custom installer embedding desktop + API) |
| macos (×2) | macos-latest | `Orivon-X.Y.Z-macos-apple-silicon.dmg`, `Orivon-X.Y.Z-macos-intel.dmg` |
| android | ubuntu | `Orivon-CEO-Remote-X.Y.Z.apk` (signed, verified with apksigner) + `.aab` |
| publish | ubuntu | runs only if **all** builds pass; creates the release as a draft with every asset + `SHA256SUMS.txt` + `latest.json`, then publishes it |

The desktop updater checks the downloaded installer against `SHA256SUMS.txt` before launching it.

## macOS signing status
DMGs are ad-hoc signed (`signingIdentity: "-"`) but **not notarized**. The first launch needs
right-click → Open, or `xattr -cr /Applications/Orivon.app`. Notarization requires an Apple Developer
account (secrets `APPLE_CERTIFICATE`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` for `tauri build`).

## Re-running
`workflow_dispatch` with an existing tag rebuilds it. The publish job refuses to overwrite a release that
already exists: bump the version instead.
