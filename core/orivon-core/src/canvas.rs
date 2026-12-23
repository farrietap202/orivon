//! The shape of the video being made: vertical (1080×1920, TikTok/Reels) or wide (1920×1080,
//! YouTube). One production runs at a time, so the shape is a setting of the running episode, like
//! its theme. Every drawing asks here instead of assuming a phone screen.

use std::sync::atomic::{AtomicBool, Ordering};

static WIDE: AtomicBool = AtomicBool::new(false);

pub fn set_wide(on: bool) {
    WIDE.store(on, Ordering::SeqCst);
}

pub fn is_wide() -> bool {
    WIDE.load(Ordering::SeqCst)
}

/// Pixels of the finished video.
pub fn dims() -> (u32, u32) {
    if is_wide() { (1920, 1080) } else { (1080, 1920) }
}

/// Pixels asked from the picture generator.
pub fn picture() -> (u32, u32) {
    if is_wide() { (1344, 768) } else { (768, 1344) }
}

/// Name used in the database and in the files: "16:9" | "9:16".
pub fn name() -> &'static str {
    if is_wide() { "16:9" } else { "9:16" }
}

/// Goes back to vertical when the wide episode ends, also on errors.
pub struct Wide;

impl Wide {
    pub fn start(on: bool) -> Self {
        set_wide(on);
        Wide
    }
}

impl Drop for Wide {
    fn drop(&mut self) {
        set_wide(false);
    }
}
