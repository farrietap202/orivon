"""Official Meta Graph API adapter contract for Facebook Pages & Reels."""
def capability_summary(page_token_present: bool) -> dict:
    return {
        "platform": "facebook",
        "connected": page_token_present,
        "can_publish": page_token_present,
        "can_schedule": page_token_present,
        "can_read_comments": page_token_present,
        "can_reply_comments": page_token_present,
        "can_read_analytics": page_token_present,
    }
