# PROJECT_STATE.md — Live Engineering Checkpoint

- **Current Version**: `v0.2.2` (Full Windows Desktop UX & Button Audit: every action button across all 13 modules + sidebar + update modal now transitions cleanly to busy state with spinner and double-click lock, unified error handling & floating toast notifications, silent cold-start retry, per-episode Studio review state, 37-agent department/text filter, active Claude mode highlight, clipboard Copy buttons for Tunnel URL & PIN, and zero leftover Vektor dialogue strings)
- **Platform Brand**: Orivon
- **Media Brand**: PrismaOculto (*Ciencia Visual y Fenómenos Ocultos*)
- **Repository**: `https://github.com/farrietap202/orivon` (private)
- **Release Pipeline**: Single `VERSION` source + tag-triggered workflow that publishes Windows, macOS (Apple Silicon + Intel) and Android together to `farrietap202/orivon-releases` (see `docs/RELEASING.md`). Desktop updater verifies `SHA256SUMS.txt`.

- 2026-12-15 Fase 2: router "Cerebro IA" (Claude por suscripción vía Claude Code CLI, Gemini API con grounding, Antigravity experimental, Claude API, Ollama), cliente Kling con presupuesto, render 1080p con movimiento por escena, guionista + crítico, QA con nota del crítico, token local por instalación. Ver docs/AI_BRAIN.md.
