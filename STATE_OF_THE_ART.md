# STATE_OF_THE_ART.md — Orivon Technical Landscape Analysis (Dec 2026)

## 1. Analyzed Projects & Technologies

### Orchestration & Automated Video Pipelines
- **OpenMontage (`OpenMontageInc/OpenMontage`)**:
  - *Architecture*: Agent-as-orchestrator pattern using YAML pipeline manifests, Markdown stage-director skills, Python tool registry (100+ tools), and JSON state checkpoints across 12 production pipelines (documentaries, talking heads, repurposing) with retrieval-first corpora (Pexels, NASA, Archive.org).
  - *License*: **AGPL-3.0**. *Risk*: Strong copyleft network clause makes it unsuitable for direct code inclusion in proprietary/dual-licensed desktop products; we adopt its *pattern* (manifest-driven DAG + JSON checkpoints + retrieval-first assets) cleanly from scratch.
- **MoneyPrinterTurbo & MoneyPrinterV2**:
  - *Architecture*: FastAPI/Python pipeline (LLM script -> TTS -> stock footage -> Whisper timestamps -> FFmpeg/MoviePy stitching).
  - *License*: **MIT**. *Limitation*: Produces repetitive "stock clip + centered caption" videos lacking character consistency, multi-engine 3D/programmatic composition, quality gating, or enterprise memory.
- **ShortGPT (`RayVentura/ShortGPT`)**:
  - *Architecture*: Modular Python framework wrapping cloud LLMs/TTS and FFmpeg templates for short-form/localized clips.
  - *License*: **MIT**. *Limitation*: Scripted pipeline without persistent company state, hardware intelligence, or self-evaluation loops.
- **Postiz (`gitroomhq/postiz`)**:
  - *Architecture*: NestJS + Next.js + PostgreSQL + Redis queues for multi-platform social scheduling and AI repurposing.
  - *License*: **AGPL-3.0 / Open-Core**. *Decision*: Do not embed; implement native lightweight Rust/Python official API adapters (`youtube`, `tiktok`, `facebook`, `instagram`) with SQLite WAL persistence.
- **Recent / Emerging Alternatives (2025–2026)**:
  - **AutoClip (`zhouxiaoka/autoclip`)**: Local-first AI clipping & editing.
  - **OpenCut-AI (`Ekaanth/OpenCut-AI`)**: Local AI editor with transcription and voice cloning.
  - **HKUDS/ViMax**: Agentic multi-stage video generation research pipeline.
  - **LTX Desktop (`ltx.io`)**: Native desktop studio wrapper around LTX generative video with audio sync.

### Generative Video & Image Engines
- **ComfyUI**: Node-graph local diffusion server (GPL-3.0). Communicate strictly over local HTTP/WebSocket API as an external isolated worker process so our core remains license-clean.
- **Wan Series (`Wan 2.1 / Wan 2.2 / Wan Animate`)**: Alibaba Tongyi Lab MoE/DiT video models (1.3B, 5B, 14B/A14B). **Apache 2.0** license — commercially permissive. 1.3B/5B fit 8–16 GB VRAM; 14B FP8 requires 24 GB+ VRAM.
- **LTX Series (`LTX-Video / LTX-2 / LTX-2.5`)**: Lightricks DiT models with native synchronized audio+video generation. **LTX Community / Open Weights** license (commercial up to revenue cap; gated acceptance on Hugging Face).
- **Mira / Open-Sora / CogVideoX**: Research video models; useful as optional adapters in `Model Intelligence Router` but heavier/less consistent than Wan 2.2 / LTX-2.5 for local consumer GPUs.

### Programmatic & 3D Video Engines
- **Remotion**: React-based programmatic video framework. **Source-Available Dual License**: free for individuals and companies with <= 3 employees; paid Company/Automators license ($100/mo min or $25/seat) for 4+ employees or SaaS automation. We support Remotion as an optional Engine B adapter while shipping a **zero-license-fee native Rust/Canvas/SVG/FFmpeg programmatic renderer** by default.
- **Blender**: **GPL-2.0+**. CLI invocation (`blender --background --python render_scene.py`) keeps rendered outputs and scripts 100% ours with zero GPL contamination on Orivon binaries.
- **FFmpeg**: **LGPL-2.1+ or GPL-2.0+** depending on build flags (`--enable-gpl`, `libx264`). Invoking external LGPL/GPL `ffmpeg` CLI as a subprocess avoids linking restrictions; our core also implements a pure-Rust container/frame fallback for deterministic verification.

### Local LLM, Multimodal, Audio & Speech
- **llama.cpp (MIT)**, **Ollama (MIT)**, **Apple MLX (MIT)**: Permissive local inference runtimes. Note: runtime licenses are MIT, while *model weights* (Llama, Qwen, Gemma, Mistral) carry individual licenses verified by our Model Manager.
- **Kokoro TTS (`Kokoro-82M`)**: **Apache 2.0**, 82M params, <2 GB VRAM, fast CPU/GPU multi-language synthesis (EN, ES, JP, FR, etc.). Top default local TTS choice.
- **Chatterbox TTS**: **MIT**, expressive speech + zero-shot voice cloning (only for original brand voices, never unauthorized third-party cloning).
- **Piper TTS**: Engine **GPL-3.0-or-later** (Open Home Foundation), ONNX VITS CPU edge inference; individual voice cards vary in license. Use as isolated external binary only if user opts in.
- **Faster Whisper (MIT)** & **whisper.cpp (MIT)**: Fast local transcription & word-level subtitle alignment.

---

## 2. Six Mandatory Findings

1. **Problems Already Solved**:
   - Local LLM serving (Ollama, llama.cpp, MLX).
   - Local STT and word timestamps (whisper.cpp, Faster Whisper).
   - Expressive local TTS under permissive licenses (Kokoro-82M Apache 2.0, Chatterbox MIT).
   - Node-based image/video diffusion execution (ComfyUI) and open Apache 2.0 video weights (Wan 2.1/2.2).
   - 3D rendering (Blender) and transcoding/filtering (FFmpeg).
2. **Technologies to Integrate**:
   - Rust + Tauri 2 + SQLite WAL (core control plane, security, persistence, desktop shell).
   - Kotlin + Jetpack Compose (Android CEO Remote Control).
   - Ollama / llama.cpp / MLX / Anthropic Official API (hybrid intelligence routing).
   - ComfyUI HTTP API (Wan/LTX/Flux), Kokoro/Chatterbox, Faster Whisper, Blender CLI, FFmpeg CLI, optional Remotion.
3. **Capabilities Requiring Original Development**:
   - Persistent 37-agent corporate organization with role isolation, RBAC, and structured JSON contracts.
   - Hardware Intelligence Engine (dynamic Light/Balanced/Advanced/Workstation profiling + thermal/memory throttling).
   - Quality Intelligence Engine (0–100 9-category scoring + deterministic FFmpeg checks + 85/100 gate + regeneration loop).
   - Intelligent Token Governor (Mon 35% / Tue 35% / Wed 20% / Emergency 10% budget split + rollover + local fallback).
   - Persistent Creative Identity (character sheets, voice consistency, series memory) & VektorLab brand system.
   - Continuous Intelligence Engine (6 distinct learning tiers) + Champion/Challenger Evolution Engine.
   - `America/Costa_Rica` weekly cadence + Android QR-paired remote control.
4. **Limitations Preventing Full End-to-End Autonomy**:
   - Social platforms (YouTube, TikTok, Facebook, Instagram) enforce human OAuth consent, app review/audits (especially TikTok Content Posting API & Meta Business verification), CAPTCHAs, and 2FA during account onboarding.
   - TikTok public APIs restrict reading/replying to arbitrary comments compared to YouTube Data API.
   - Local machines powered off Thu–Sun cannot execute local uploads unless scheduled natively on platforms or via an authorized remote relay.
   - Consumer CPUs/integrated GPUs cannot run 14B+ neural video diffusion in real time; Light profile must rely on programmatic animation + hybrid composition.
5. **Competitive Advantages of Orivon**:
   - True company simulation (37 specialized roles, CFO/CTO/QA separation of duties, audit trail) rather than a single-prompt video script.
   - Hardware-aware multi-engine video synthesis (seamlessly mixing programmatic motion graphics, 3D Blender, and neural clips).
   - Strict quality & originality gate (prevents "AI slop" spam and protects channel health).
   - Zero mandatory paid AI dependency + deterministic Token Governor when Claude is enabled.
   - Native Desktop + Android CEO remote cockpit.
6. **Dependencies That Could Compromise Privacy or Commercial Distribution**:
   - **AGPL-3.0** code (OpenMontage, Postiz): excluded from codebase.
   - **GPL-3.0** engines (ComfyUI, Blender, Piper TTS, GPL FFmpeg builds): never statically/dynamically linked into Orivon; invoked strictly as external user-installed/sandboxed processes over HTTP or CLI.
   - **Remotion**: commercial license required for teams >= 4 or automated SaaS; kept strictly optional behind an adapter while Orivon ships an independent MIT/Apache-clean programmatic compositor.
   - **Model weights**: Gated/revenue-capped weights (LTX Community, Llama Community) flagged explicitly in Model Manager license checks.
