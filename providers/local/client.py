"""Local AI Adapters: Ollama, llama.cpp, Apple MLX, and ComfyUI (Wan/LTX/Flux)."""
import httpx


async def probe_local_endpoints() -> dict:
    endpoints = {
        "ollama": "http://127.0.0.1:11434/api/tags",
        "llama_cpp": "http://127.0.0.1:8080/health",
        "comfyui": "http://127.0.0.1:8188/system_stats",
    }
    results = {}
    async with httpx.AsyncClient(timeout=2.0) as client:
        for name, url in endpoints.items():
            try:
                r = await client.get(url)
                results[name] = r.status_code == 200
            except Exception:
                results[name] = False
    return results
