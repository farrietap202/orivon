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
