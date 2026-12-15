from fastapi import APIRouter
from pydantic import BaseModel
import httpx

router = APIRouter()


class InferenceRequest(BaseModel):
    provider: str = "ollama"
    model: str = "qwen2.5:7b"
    prompt: str
    local_only: bool = True


@router.post("/infer")
async def infer(req: InferenceRequest):
    if req.local_only and req.provider == "claude":
        return {"blocked": True, "reason": "LocalOnly mode forbids external Claude inference"}

    if req.provider == "ollama":
        try:
            async with httpx.AsyncClient(timeout=5.0) as client:
                r = await client.post(
                    "http://127.0.0.1:11434/api/generate",
                    json={"model": req.model, "prompt": req.prompt, "stream": False},
                )
                if r.status_code == 200:
                    return {"provider": "ollama", "live": True, "response": r.json().get("response", "")}
        except Exception as exc:
            return {"provider": "ollama", "live": False, "error": str(exc)}

    if req.provider == "llama.cpp":
        try:
            async with httpx.AsyncClient(timeout=5.0) as client:
                r = await client.post(
                    "http://127.0.0.1:8080/v1/completions",
                    json={"model": req.model, "prompt": req.prompt, "max_tokens": 512},
                )
                if r.status_code == 200:
                    return {"provider": "llama.cpp", "live": True, "response": r.json()}
        except Exception as exc:
            return {"provider": "llama.cpp", "live": False, "error": str(exc)}

    return {"provider": req.provider, "live": False, "detail": "Provider offline or unsupported"}
