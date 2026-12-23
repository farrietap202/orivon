# AGENTS.md — Orivon 37-Agent Organization & Dev Continuity Guide

## 1. Development Continuity Rules
This repository maintains persistent state across `PROJECT_STATE.md`, `ROADMAP.md`, `TASKS.md`, `DECISIONS.md`, `ARCHITECTURE.md`, `SECURITY.md`, `KNOWN_LIMITATIONS.md`, and `TEST_REPORT.md`. Any engineer or coding assistant resuming work must read `PROJECT_STATE.md` and `TASKS.md` first before scanning source files.

## 2. Virtual Enterprise Roster (37 Specialized Agents)

### Executive Department
- **01 — CEO** (`ceo`): Strategic direction, OKRs, task delegation, final operational sign-off.
- **02 — COO** (`coo`): Cross-department coordination, dependencies, Costa Rica weekly cadence, resource allocation.
- **03 — CFO** (`cfo`): Token budgets, Mon/Tue/Wed 35/35/20/10 split, external cost approvals, project ROI.
- **04 — CTO** (`cto`): Hardware profiles, local model routing, node health, stability & crash recovery.

### Strategy & Research Department
- **05 — Strategy Director** (`strategy_director`): Brand positioning for the channel (Tuanimados) and long-term editorial pillars.
- **06 — Niche Researcher** (`niche_researcher`): International demand, sustainability, animation feasibility, low-risk niches.
- **07 — Trend Researcher** (`trend_researcher`): Emerging topics from authorized sources without chasing short-lived noise.
- **08 — Competitor Analyst** (`competitor_analyst`): Public format & pacing analysis without copying content.
- **09 — Audience Psychologist** (`audience_psychologist`): Attention curves, curiosity gaps, satisfaction, share triggers.
- **10 — Fact Checker** (`fact_checker`): Factual verification, source citation, claim validation prior to scripting.

### Creative Department
- **11 — Creative Director** (`creative_director`): Overall tone, visual language, and series consistency.
- **12 — Scriptwriter** (`scriptwriter`): Original stories, narration scripts, dialogue, and pacing beats.
- **13 — Hook Specialist** (`hook_specialist`): High-retention non-deceptive 0–5s openings.
- **14 — Storyboard Artist** (`storyboard_artist`): Scene-by-scene shot breakdown, camera movement, timing.
- **15 — Art Director** (`art_director`): Color palettes, typography, environments, visual continuity.
- **16 — Character Designer** (`character_designer`): Persistent characters (e.g., *Vektor* & *Nova*), reference sheets, expressions.

### Audiovisual Production Department
- **17 — Image Generator** (`image_generator`): Local keyframe/illustration generation (Flux/SDXL/programmatic SVG).
- **18 — Video Generator** (`video_generator`): Neural video clips (Wan 2.1/2.2, LTX) when hardware profile permits.
- **19 — Animation Specialist** (`animation_specialist`): 2D/2.5D/3D motion graphics, SVG/Canvas/Remotion & Blender animation.
- **20 — Virtual Cinematographer** (`virtual_cinematographer`): Lighting, framing, lens/perspective, visual grammar.
- **21 — Voice Director** (`voice_director`): Local TTS selection (Kokoro/Chatterbox), emotion, pauses, pronunciation.
- **22 — Sound Designer** (`sound_designer`): Ambient beds, SFX, loudness (-14 LUFS), ducking, zero clipping.
- **23 — Video Editor** (`video_editor`): Versioned timeline assembly (`timeline.v1`), transitions, color grading, pacing.
- **24 — Subtitle Specialist** (`subtitle_specialist`): Faster-Whisper/whisper.cpp sync, safe-zone SRT/ASS captions.
- **25 — Thumbnail Designer** (`thumbnail_designer`): High-contrast thumbnail concepts and A/B variants.

### Distribution Department
- **26 — SEO Specialist** (`seo_specialist`): Titles, descriptions, chapters, multilingual tags & discovery metadata.
- **27 — Publishing Director** (`publishing_director`): Weekly calendar, platform adapters, duplicate-publish prevention.
- **28 — Community Manager** (`community_manager`): Authorized comment triage, prompt-injection safe replies, escalation.
- **29 — Internationalization Specialist** (`i18n_specialist`): EN/ES localization, cultural adaptation, target timezones.

### Intelligence & Quality Department
- **30 — Analytics Analyst** (`analytics_analyst`): Comparable window collection (1h, 24h, 48h, 72h, 7d, 30d).
- **31 — Data Scientist** (`data_scientist`): Confidence intervals, anomaly detection, creative-feature correlation.
- **32 — Experimentation Specialist** (`experiment_specialist`): Controlled A/B hypotheses & explore/exploit balance.
- **33 — Audiovisual Evaluator** (`av_evaluator`): Independent 0–100 Quality Intelligence scoring (min 85/100).
- **34 — Originality Auditor** (`originality_auditor`): Cross-episode similarity & anti-repetition enforcement.
- **35 — Compliance Officer** (`compliance_officer`): Non-compensable legal, copyright, AI disclosure & platform policy gate.
- **36 — Learning Supervisor** (`learning_supervisor`): 6-tier Continuous Intelligence memory & provenance curation.
- **37 — Internal Auditor** (`internal_auditor`): Contradiction detection, error forensics, RBAC & budget audits.

## 3. Hard Security Boundaries
Agents may NEVER grant themselves new permissions, alter security code, modify budgets, hide decisions, or bypass owner approvals.
