//! Video frames on their way from a playing video (decoded on a thread of its own) to the
//! renderer, which draws a sprite whose texture is the video's key ("@video:..."). Only the
//! newest frame is kept: a slow frame is skipped, never queued.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// RGBA, top row first.
    pub rgba: Vec<u8>,
    /// Counts up with each new frame.
    pub seq: u64,
}

#[derive(Default)]
pub struct Shared {
    pub frame: Mutex<Option<Frame>>,
}

fn all() -> &'static Mutex<HashMap<String, Arc<Shared>>> {
    static ALL: std::sync::OnceLock<Mutex<HashMap<String, Arc<Shared>>>> = std::sync::OnceLock::new();
    ALL.get_or_init(Default::default)
}

/// A new video's frames, under `key`.
pub fn open(key: &str) -> Arc<Shared> {
    let s = Arc::new(Shared::default());
    all().lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key.to_string(), s.clone());
    s
}

pub fn get(key: &str) -> Option<Arc<Shared>> {
    all().lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(key).cloned()
}

pub fn close(key: &str) {
    all().lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(key);
}

/// Texture names of video frames start with this.
pub const PREFIX: &str = "@video:";
