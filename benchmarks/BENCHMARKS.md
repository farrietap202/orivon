# Orivon — Hardware & Pipeline Benchmarks

## Micro-Benchmark & Hardware Profile Thresholds
- **Light**: Integrated GPU / <16 GB RAM -> Engine B (Programmatic motion + lightweight local LLM `qwen2.5-3b-instruct-q4`), concurrency = 1.
- **Balanced**: >=6 GB VRAM or >=16 GB RAM -> Engine D (Hybrid composition + `qwen2.5-7b-instruct-q4`), concurrency = 2.
- **Advanced**: >=11 GB VRAM & >=28 GB RAM -> Engine A/D (Wan 2.2 / LTX + Flux + `qwen2.5-14b-instruct-q5`), concurrency = 3.
- **Workstation**: >=22 GB VRAM & >=60 GB RAM & >=16 threads -> Multi-process neural + 3D Blender pipeline, concurrency = 4.
- **Thermal / Memory Safety**: Automatically throttles concurrency to 1 when temperature > 88 C or free RAM < 1024 MB (never alters hardware voltages or clock limits).
