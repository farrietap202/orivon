from fastapi import APIRouter

router = APIRouter()

LEARNING_TIERS = [
    "memory_retrieval",
    "procedure_optimization",
    "prompt_improvement",
    "statistical_optimization",
    "parameter_tuning",
    "real_model_training",
]


@router.get("/tiers")
def get_tiers():
    return {
        "tiers": LEARNING_TIERS,
        "claude_distillation_forbidden": True,
    }
