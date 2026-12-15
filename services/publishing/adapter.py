from fastapi import APIRouter

router = APIRouter()


@router.get("/matrix")
def default_matrix():
    return {
        "youtube": {"api": "YouTube Data API v3 + Analytics", "oauth_required": True},
        "tiktok": {"api": "Content Posting API + Display API", "audit_required": True, "comment_api_restricted": True},
        "facebook": {"api": "Meta Graph API (Pages/Reels)", "app_review_required": True},
        "instagram": {"api": "Instagram Graph API (Professional)", "app_review_required": True},
    }
