"""Official TikTok Content Posting & Display API adapter contract."""
def capability_summary(audited_token_present: bool) -> dict:
    return {
        "platform": "tiktok",
        "connected": audited_token_present,
        "can_publish": audited_token_present,
        "can_schedule": False,
        "can_read_comments": False,  # Restricted on public TikTok APIs
        "can_reply_comments": False,
        "can_read_analytics": audited_token_present,
        "note": "Requires TikTok App Audit for public Content Posting; draft bundle fallback enabled.",
    }
