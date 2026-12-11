//! Work off to the side: a thread on a computer; in a browser (no threads) the same work runs
//! a moment later on the page's own turn, so the frame that asked for it isn't held up.

/// Runs `f` in the background.
pub fn spawn<F: FnOnce() + Send + 'static>(f: F) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::thread::Builder::new().spawn(f);
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move { f() });
}
