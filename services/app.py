"""Orivon AI & Media Microservice Gateway (runs strictly on localhost with bearer auth)."""
from fastapi import FastAPI, Header, HTTPException
from pydantic import BaseModel
import os
import shutil

from .ai.router import router as ai_router
from .video.engine import router as video_router
from .audio.engine import router as audio_router
from .analytics.stats import router as analytics_router
from .learning.memory import router as learning_router
from .publishing.adapter import router as publishing_router

app = FastAPI(title="Orivon Local AI Services", version="0.1.0")


def verify_local_token(authorization: str | None = Header(default=None)):
    expected = os.environ.get("ORIVON_SERVICE_TOKEN", "orivon-local-dev-token")
    if authorization != f"Bearer {expected}":
        raise HTTPException(status_code=401, detail="Unauthorized local service call")


@app.get("/health")
def health():
    return {
        "status": "ok",
        "ffmpeg_available": shutil.which("ffmpeg") is not None,
        "blender_available": shutil.which("blender") is not None,
    }


app.include_router(ai_router, prefix="/ai", tags=["ai"])
app.include_router(video_router, prefix="/video", tags=["video"])
app.include_router(audio_router, prefix="/audio", tags=["audio"])
app.include_router(analytics_router, prefix="/analytics", tags=["analytics"])
app.include_router(learning_router, prefix="/learning", tags=["learning"])
app.include_router(publishing_router, prefix="/publishing", tags=["publishing"])
