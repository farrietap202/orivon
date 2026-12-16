# KNOWN_LIMITATIONS.md — Verified Environment & External Limitations

1. **Host Tooling Availability (Current Build Environment)**:
   - `python`, `ffmpeg`, `ollama`, `blender`, and `ComfyUI` are not pre-installed on this machine's PATH. Therefore:
     - Rust core generates deterministic, spec-compliant playable ISO-BMFF/MP4 and PNG outputs natively for E2E verification, and automatically delegates to FFmpeg/Blender/ComfyUI/Python workers when installed on the target workstation.
     - Python `services/` modules are implemented with full FastAPI routers, Pydantic schemas, and pytest suites, ready for Python 3.11+ environments and CI runners.
2. **External Platform Integrations (Require Owner Credentials / Audits)**:
   - **GitHub Private Repo**: `gh` CLI is not authenticated on this host; repository creation/push requires owner `gh auth login` or PAT.
   - **YouTube / Meta (Facebook & Instagram) / TikTok**: Require owner OAuth client credentials and, for TikTok Content Posting API / Meta App Review, platform audit approval. Public TikTok APIs do not support full arbitrary comment reading/replying.
   - **Anthropic Claude API**: Disabled by default (`LocalOnly`); requires owner API key to activate hybrid modes.
3. **Offline Scheduling When PC Is Powered Off**:
   - Local desktop processes cannot execute while the machine is powered off. Thursday–Sunday scheduled posts must be pre-uploaded to native platform scheduling queues on Wednesday or routed through an explicitly authorized remote relay (e.g., Cloudflare Worker/Tunnel).
4. **Legal Trademark Clearance**:
   - Preliminary web/GitHub searches found no conflicting open-source AI video OS named "Orivon" or channel named "VektorLab", which is not a formal legal trademark search.
5. **macOS Notarization**:
   - DMGs are ad-hoc signed but not notarized (no Apple Developer account yet). First launch requires right-click → Open or `xattr -cr /Applications/Orivon.app`.

6. **Cerebro IA:** Claude por suscripción depende de que Claude Code esté instalado y con sesión
   iniciada en esta PC, y consume los límites del plan del dueño. Antigravity CLI es experimental.
   El costo de Kling es una estimación local hasta conciliarlo con la facturación de Kling.
   El aprendizaje de la IA local a partir de los resultados aprobados corresponde a la Fase 3.
