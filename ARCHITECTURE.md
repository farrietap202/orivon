# ARCHITECTURE.md — Orivon System Architecture

## 1. High-Level Topology
Orivon is structured as a local-first, modular multi-platform enterprise operating system:

```
+-------------------------------------------------------------------+
|  Desktop App (Tauri 2 + React + TypeScript + Tailwind)            |
|  Android CEO Remote (Kotlin + Jetpack Compose + Material 3)       |
+-------------------------------+-----------------------------------+
                                | Local Authenticated HTTP/WS (Bearer + QR Pairing)
+-------------------------------v-----------------------------------+
|  orivon-api (Axum REST + Event Stream on 127.0.0.1:47821)         |
+-------------------------------+-----------------------------------+
|  orivon-core (Rust)                                               |
|  - DB (SQLite WAL + migrations + encrypted backups)               |
|  - Security (RBAC, Prompt-Injection Sanitizer, Emergency Stop)    |
|  - Hardware Intelligence (sysinfo + GPU probe + microbench)       |
|  - Model Router & Manager (SHA-256, license gate, local-only)     |
|  - Orchestrator (37 agents, DAG tasks, circuit breaker, recovery) |
|  - Production Pipeline (4 engines + pure-Rust/FFmpeg compositor)  |
|  - Quality Engine (9-category 0-100 rubric + legal hard-gate)     |
|  - Scheduler (America/Costa_Rica UTC-6 Mon-Wed / Thu-Sun)         |
|  - Hybrid Claude Token Governor (35/35/20/10 + local fallback)    |
|  - Continuous Intelligence (6 tiers) & Evolution (Champ/Chall)    |
|  - Distributed Nodes (QR mutual auth, benchmark, integrity)       |
+-------------------------------+-----------------------------------+
        |                       |                       |
+-------v--------+    +---------v---------+    +--------v-----------+
| Local Providers|    | Python AI Services|    | Official Cloud APIs|
| Ollama/llama   |    | FastAPI Workers   |    | Claude (Opt-in)    |
| ComfyUI/MLX    |    | Video/Audio/STT   |    | YT/TikTok/Meta     |
+----------------+    +-------------------+    +--------------------+
```

## 2. Core Design Choices
1. **Rust Control Plane (`core/orivon-core`, `core/orivon-api`)**: Guarantees memory safety, deterministic crash recovery, fast SQLite WAL concurrency, and native cross-platform compilation (Windows x64/ARM64, macOS Apple Silicon/Intel, Linux) without forcing users to install Python first.
2. **Isolated Python AI/Media Services (`services/`)**: FastAPI modular workers for heavy ML pipelines (Kokoro TTS, Faster Whisper, ComfyUI, Blender orchestration, analytics math) communicating via authenticated localhost IPC.
3. **Pure-Rust Deterministic Media Fallback**: Even before optional external tools (FFmpeg/Blender/ComfyUI) are installed, `orivon-core` can synthesize valid playable baseline H.264/MP4-compatible or MJPEG-in-MP4/ISO-BMFF video + PCM/WAV/MP4 audio + valid PNG thumbnails so the full production, inspection, and quality pipeline is testable offline out of the box, and upgrades seamlessly to FFmpeg/ComfyUI/Blender when present.
4. **Dual-Brand Separation**:
   - **Orivon**: Software OS / enterprise control plane.
   - **Tuanimados**: the channel that publishes the videos (*La vida, pero animada*; before: Vórtica, PrismaOculto, VektorLab). The owner can rename it in *Publicación*.
