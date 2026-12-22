# TASKS.md — Granular Implementation Checklist

- [x] Phase 0.1: Repository skeleton & `.gitignore`
- [x] Phase 0.2: `STATE_OF_THE_ART.md` & living root docs
- [x] Phase 0.3: Brand manual + Orivon/VektorLab SVG/PNG/ICO/Android assets
- [x] Phase 0.4: GitHub Actions CI, Security & Release workflows
- [x] Phase 1: `orivon-core` DB (SQLite WAL + AES-GCM backup), Hardware Engine, Model Manager, Security
- [x] Phase 2: 37-Agent seed/CRUD, DAG Orchestrator, Event Bus, Local LLM adapters
- [x] Phase 3 & 4: Audiovisual Production Pipeline (16:9 + 9:16 MP4, PNG, SRT) & Quality Engine (0–100) + Human Review
- [x] Phase 5, 6 & 7: Social Adapters, Costa Rica Scheduler, Analytics/Learning (6 tiers), Claude Token Governor
- [x] Phase 8 & 9: Desktop UI (Tauri 2 + 12 views) + Android App (APK built) + Distributed Nodes + Evolution Engine
- [x] Phase 10: Full Test Suite, Release Builds, Live API/MP4 Probe & Docs

## Pendientes (2026-12-15)

- [x] CI `python-services`: falla al instalar el paquete (setuptools "Multiple top-level packages discovered in a flat-layout"). Declarar los paquetes en `services/pyproject.toml`.
- [x] CI `Security & Secret Scan`: cargo-audit reporta 1 vulnerabilidad en una dependencia de Rust (actualizarla o justificarla) y el job no puede publicar resultados ("Resource not accessible by integration": faltan permisos `security-events: write`).

## 0.4.0 (2026-12-21)

- [x] Voz propia: instalación corregida, interruptor en PC y celular, guion algo más corto para su ritmo natural
- [x] Cuadros sin texto, texto duplicado y transiciones: causas corregidas y auditor técnico que las bloquea
- [x] Segunda skill (biblia-sketches) medida en 7 videos, y turnos entre skills
- [x] Aprendizaje medible: comentarios y auditores mueven ajustes, se comprueban y se deshacen si no ayudan
- [x] Gemma 4 12B escribe y critica; Qwen 3.5 9B mira los videos
- [x] Opciones sin efecto retiradas o corregidas (nodos de cómputo, filtro legal fijo, presupuesto semanal de la clave API)
- [ ] Kling desde nuestro dibujo (imagen a video): probar con saldo real
- [ ] Firma y notarización de Mac
