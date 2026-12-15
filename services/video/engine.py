"""Multi-engine audiovisual orchestration: Wan/LTX (ComfyUI), Programmatic SVG/Remotion, Blender 3D, FFmpeg."""
from fastapi import APIRouter
from pydantic import BaseModel
import shutil
import subprocess

router = APIRouter()


class RenderPlan(BaseModel):
    project_id: str
    engine: str  # EngineA_Neural | EngineB_Programmatic | EngineC_Blender | EngineD_Hybrid
    aspect_ratio: str = "16:9"
    fps: int = 30
    output_path: str


@router.get("/capabilities")
def capabilities():
    return {
        "ffmpeg": shutil.which("ffmpeg") is not None,
        "ffprobe": shutil.which("ffprobe") is not None,
        "blender": shutil.which("blender") is not None,
        "engines": ["EngineA_Wan_LTX_ComfyUI", "EngineB_Programmatic", "EngineC_Blender3D", "EngineD_Hybrid_FFmpeg"],
    }


@router.post("/check-clip")
def check_clip(path: str):
    if shutil.which("ffprobe") is None:
        return {"available": False, "reason": "ffprobe not installed on host"}
    proc = subprocess.run(
        ["ffprobe", "-v", "error", "-show_format", "-show_streams", "-of", "json", path],
        capture_output=True,
        text=True,
    )
    return {"available": True, "returncode": proc.returncode, "stdout": proc.stdout[:2000]}
