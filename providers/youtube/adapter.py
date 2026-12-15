"""Official YouTube Data API v3 & YouTube Analytics API adapter contract."""
YOUTUBE_SCOPES = [
    "https://www.googleapis.com/auth/youtube.upload",
    "https://www.googleapis.com/auth/youtube.force-ssl",
    "https://www.googleapis.com/auth/yt-analytics.readonly",
]

def capability_summary(oauth_configured: bool) -> dict:
    return {
        "platform": "youtube",
        "connected": oauth_configured,
        "can_publish": oauth_configured,
        "can_schedule": oauth_configured,
        "can_read_comments": oauth_configured,
        "can_reply_comments": oauth_configured,
        "can_read_analytics": oauth_configured,
        "required_scopes": YOUTUBE_SCOPES,
    }
