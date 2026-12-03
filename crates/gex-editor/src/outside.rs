//! Noticing files changed by another program without redrawing: a thread looks at the open
//! files' sizes and times every couple of seconds (a few file lookups, no drawing) and wakes
//! the editor only when one changed. The editor then reads them (EditorState::check_outside_changes).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

type Stamp = Option<(u64, std::time::SystemTime)>;

struct Shared {
    files: Mutex<Vec<PathBuf>>,
    changed: AtomicBool,
}

pub struct Watcher {
    shared: Arc<Shared>,
}

impl Watcher {
    pub fn start(ctx: &eframe::egui::Context) -> Watcher {
        let shared = Arc::new(Shared { files: Mutex::new(Vec::new()), changed: AtomicBool::new(false) });
        let weak = Arc::downgrade(&shared);
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new().name("outside changes".into()).spawn(move || {
            let mut last: Vec<(PathBuf, Stamp)> = Vec::new();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                // The editor closed (or opened another project): stop.
                let Some(s) = weak.upgrade() else { break };
                let files = s.files.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
                let now: Vec<(PathBuf, Stamp)> = files.into_iter().map(|f| {
                    let st = std::fs::metadata(&f).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
                    (f, st)
                }).collect();
                // A new list (other files open) isn't a change; a file in both that differs is.
                let differs = now.iter().any(|(f, st)| last.iter().any(|(g, old)| g == f && old != st));
                last = now;
                if differs {
                    s.changed.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                }
            }
        });
        Watcher { shared }
    }

    /// The files to look at.
    pub fn watch(&self, files: Vec<PathBuf>) {
        *self.shared.files.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = files;
    }

    /// True once after a file changed.
    pub fn take_changed(&self) -> bool {
        self.shared.changed.swap(false, Ordering::Relaxed)
    }
}
