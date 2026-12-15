"""Official Instagram Graph API adapter contract for Professional Reels accounts."""
def capability_summary(ig_token_present: bool) -> dict:
    return {
        "platform": "instagram",
        "connected": ig_token_present,
        "can_publish": ig_token_present,
        "can_schedule": False,
        "can_read_comments": ig_token_present,
        "can_reply_comments": ig_token_present,
        "can_read_analytics": ig_token_present,
    }
