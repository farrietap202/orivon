# DECISIONS.md — Architectural Decision Log

## ADR-001: Brand Names — Orivon (Platform) & VektorLab (Media Brand)
- **Context**: Need short, pronounceable, international names with no dominant AI-video software collision.
- **Decision**: **Orivon** for the desktop/mobile autonomous enterprise OS; **VektorLab** for the flagship visual-science & hidden-phenomena media brand.
- **Note**: Web search showed no dominant AI video suite under "Orivon" (minor unrelated web-builder/lead-gen sites exist); formal trademark registration checks remain an owner responsibility prior to commercial trademark filing.

## ADR-002: Rust Control Plane + Isolated Python AI Services
- **Context**: Target host has Rust 1.100.1, Node 26, JDK 17, Gradle 8.10.2, Android SDK 35, while Python/FFmpeg/Ollama may not be installed on every user machine initially.
- **Decision**: Build all state, DB, security, orchestration, hardware profiling, scheduling, token governance, and deterministic media container synthesis in `orivon-core` (Rust), and pair with `orivon-api` (Axum) and modular Python FastAPI services (`services/`) for optional/heavy ML workers.

## ADR-003: License Hygiene (Zero AGPL/GPL Contamination)
- **Decision**: Exclude AGPL projects (OpenMontage, Postiz). Invoke GPL tools (Blender, ComfyUI, Piper, GPL FFmpeg) strictly out-of-process via CLI or localhost HTTP. Keep Remotion optional behind an adapter due to its 4+ employee commercial licensing threshold.

## ADR-004: Local-Only Default & Official APIs Only
- **Decision**: Claude integration defaults to `LocalOnly` (disabled). Social adapters use official OAuth/REST contracts only and emit ready-to-publish draft bundles whenever credentials or platform audits are pending.

## ADR-005: Synchronized Multiplatform Releases
- **Context**: Windows `.exe` and Android `.apk` were built and uploaded by hand to `farrietap202/orivon-releases`; macOS DMGs never reached it, and the version lived in 9 places.
- **Decision**: Root `VERSION` is the single source (`scripts/bump-version.mjs`). A tag push runs one workflow that builds Windows, macOS (Apple Silicon + Intel) and Android in parallel and publishes all assets in one release only if every build succeeds. Android keeps the existing signing key so installed apps keep updating. See `docs/RELEASING.md`.

## ADR-0XX: Media brand renamed to Vórtica (2026-12-16)
- **Decision**: The media channel is **Vórtica** (golden-spiral mark, handles @vortica). Supersedes VektorLab / PrismaOculto in ADR-001. Orivon stays the platform name. See docs/BRAND.md.

## ADR-0XX: Daily production quota (2026-12-16)
- **Decision**: The autonomous loop produces every day up to `episodes_per_day` (default 2) and pauses when the publishing queue holds ~3 days of posts. Replaces the Mon/Tue-only window, which produced every 15 minutes on those days and nothing the rest of the week.

## ADR: The channel is called Tuanimados (2026-12-22)
- **Decision**: Owner disliked Vórtica (science spiral) once the channel became comedy and animation. **Tuanimados** = *tuanis* + *animados*, with a laughing toucan. The name lives in the database (`brand_json`), so it can change without a release. Orivon gets a new icon: an open O with a play button.

## ADR: The week is the unit of work (2026-12-22)
- **Decision**: `calendar.rs` plans 3 videos a day for the vertical networks and 3 for YouTube, one week ahead, makes them in order and publishes through the networks' own schedulers when they have one. A place the owner empties is planned again with another idea. When a week is made, the team reviews it (scores, stars, comments, views) and writes what changes before planning the next one. Replaces the daily quota.
- **Why**: the owner wants to see and change what goes out, and the learning needs a closed set of videos to compare.

## ADR: One shape per episode (2026-12-22)
- **Decision**: YouTube episodes are produced in 16:9 and the rest in 9:16, instead of cropping one into the other: the crop made captions bigger than the picture.

## ADR: The phone shows the computer's screens (2026-12-22)
- **Decision**: the React screens are built once more as a script inside the APK (`assets/studio`). The WebView never holds the token: GETs are proxied and orders go through a JS bridge in `StudioView.kt`. One set of screens means the phone cannot fall behind the PC.
