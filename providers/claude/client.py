"""Official Anthropic Claude API adapter (opt-in only, never web-automated)."""
import os
import httpx


async def consult_claude(system: str, prompt: str, model: str = "claude-sonnet-4-20250514", max_tokens: int = 1024) -> dict:
    api_key = os.environ.get("ANTHROPIC_API_KEY", "").strip()
    if not api_key:
        return {"ok": False, "fallback_to_local": True, "reason": "ANTHROPIC_API_KEY not configured"}
    headers = {
        "x-api-key": api_key,
        "anthropic-version": "2023-06-01",
        "content-type": "application/json",
    }
    payload = {
        "model": model,
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{"role": "user", "content": prompt}],
    }
    async with httpx.AsyncClient(timeout=25.0) as client:
        resp = await client.post("https://api.anthropic.com/v1/messages", headers=headers, json=payload)
        if resp.status_code != 200:
            return {"ok": False, "fallback_to_local": True, "status": resp.status_code, "detail": resp.text}
        return {"ok": True, "fallback_to_local": False, "data": resp.json()}
