from fastapi import APIRouter
from pydantic import BaseModel
import math

router = APIRouter()


class WilsonRequest(BaseModel):
    successes: int
    trials: int


@router.post("/wilson-ci")
def wilson_ci(req: WilsonRequest):
    if req.trials <= 0 or req.successes < 0 or req.successes > req.trials:
        return {"valid": False, "lower": None, "upper": None}
    z = 1.96
    p = req.successes / req.trials
    denom = 1 + (z * z) / req.trials
    center = p + (z * z) / (2 * req.trials)
    margin = z * math.sqrt((p * (1 - p) + (z * z) / (4 * req.trials)) / req.trials)
    return {
        "valid": True,
        "lower": max(0.0, (center - margin) / denom),
        "upper": min(1.0, (center + margin) / denom),
    }
