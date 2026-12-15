"""Voice & Sound Engine: Kokoro-82M (Apache 2.0), Chatterbox (MIT), Faster-Whisper (MIT), LUFS mastering."""
from fastapi import APIRouter
from pydantic import BaseModel

router = APIRouter()


class VoiceSynthesisSpec(BaseModel):
    text: str
    language: str = "en"
    voice_id: str = "af_heart"
    target_lufs: float = -14.0
    ducking_db: float = -12.0


@router.get("/voices")
def list_voices():
    return {
        "brand": "VektorLab",
        "voices": [
            {"id": "am_adam", "character": "Vektor", "lang": "en", "engine": "kokoro-82m", "license": "Apache-2.0"},
            {"id": "af_heart", "character": "Nova", "lang": "en", "engine": "kokoro-82m", "license": "Apache-2.0"},
            {"id": "em_alex", "character": "Vektor", "lang": "es", "engine": "kokoro-82m", "license": "Apache-2.0"},
            {"id": "ef_dora", "character": "Nova", "lang": "es", "engine": "kokoro-82m", "license": "Apache-2.0"},
        ],
        "voice_cloning_policy": "Third-party voice cloning strictly forbidden without explicit written authorization",
    }


@router.post("/plan")
def plan_audio_mix(spec: VoiceSynthesisSpec):
    return {
        "tts_engine": "kokoro-82m-v1",
        "stt_alignment": "faster-whisper-small",
        "mastering": {"target_lufs": spec.target_lufs, "true_peak_db": -1.0, "ducking_db": spec.ducking_db},
        "clipping_guard": True,
    }
