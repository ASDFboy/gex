//! How far along picture loading is, for LOADING_PROGRESS: the renderer counts what it was
//! asked for and what's ready, and a running game reads it. (One game runs at a time.)

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static ASKED: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicUsize = AtomicUsize::new(0);
/// A renderer exists (without one, as in tests, nothing ever loads: everything's "ready").
static RENDERER: AtomicBool = AtomicBool::new(false);
/// A game started and the renderer hasn't yet listed the pictures its warm-up will load.
static WAITING: AtomicBool = AtomicBool::new(false);

pub fn renderer_started() {
    RENDERER.store(true, Relaxed);
}
/// A picture was asked for (loading in the background).
pub fn asked() {
    ASKED.fetch_add(1, Relaxed);
}
/// One is ready (or failed: it won't come either way).
pub fn ready() {
    READY.fetch_add(1, Relaxed);
}
/// What was on its way was dropped (textures reloaded).
pub fn forget() {
    READY.store(ASKED.load(Relaxed), Relaxed);
}
/// A game is starting: it isn't loaded until the warm-up has listed its pictures.
pub fn game_started() {
    WAITING.store(RENDERER.load(Relaxed), Relaxed);
}
/// The warm-up has asked for everything it's going to.
pub fn warm_listed() {
    WAITING.store(false, Relaxed);
}

/// 0 to 1: how much of what was asked for is ready (1 when nothing is loading).
pub fn progress() -> f64 {
    if !RENDERER.load(Relaxed) {
        return 1.0;
    }
    if WAITING.load(Relaxed) {
        return 0.0;
    }
    let (a, r) = (ASKED.load(Relaxed), READY.load(Relaxed));
    if r >= a { 1.0 } else { r as f64 / a.max(1) as f64 }
}
