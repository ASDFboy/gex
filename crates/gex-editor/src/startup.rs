//! Starting the editor safely (see gex_player::startup): its log is gex.log in GEX's settings
//! folder (build.log for a game started by Build). In the browser editor the log is kept the
//! same way, in the page's files, and also goes to the browser's console.

use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
pub use gex_player::startup::{crash_dir, mark_running, run, CLOSING, CRASH_MARK};

pub fn log_path() -> PathBuf {
    // A game started by Build has a log of its own (it used to empty the editor's).
    let name = if std::env::var_os("GEX_STOP_ON_EOF").is_some() { "build.log" } else { "gex.log" };
    crate::state::config_dir().join(name)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init() {
    gex_player::startup::init("GEX", log_path());
}

#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::path::PathBuf;
    use std::sync::Mutex;

    pub static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub const CRASH_MARK: &str = "crashed: ";
    const KEEP_CRASHES: usize = 20;

    pub fn crash_dir(log: &std::path::Path) -> PathBuf {
        log.parent().map(|d| d.join("crash reports")).unwrap_or_else(|| PathBuf::from("crash reports"))
    }

    pub fn mark_running() {}

    /// The log: the console, and gex.log (written out a moment later, in one go).
    struct PageLog(Mutex<String>);
    impl log::Log for PageLog {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Info
        }
        fn log(&self, r: &log::Record) {
            if !self.enabled(r.metadata()) {
                return;
            }
            let line = format!("{} {}: {}", r.level(), r.target(), r.args());
            if r.level() <= log::Level::Warn {
                web_sys::console::warn_1(&line.as_str().into());
            } else {
                web_sys::console::log_1(&line.as_str().into());
            }
            let mut text = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            text.push_str(&line);
            text.push('\n');
            // (The whole log is stored again with each line: keep it small, newest lines kept.)
            if text.len() > 64 * 1024 {
                let cut = text.len() - 48 * 1024;
                if let Some(i) = text.as_bytes()[cut..].iter().position(|&b| b == b'\n') {
                    text.drain(..cut + i + 1);
                }
            }
            let _ = gex_core::disk::write(super::log_path(), text.as_bytes());
        }
        fn flush(&self) {}
    }

    pub fn init() {
        let log = super::log_path();
        if let Some(dir) = log.parent() {
            let _ = gex_core::disk::create_dir_all(dir);
        }
        keep_crash_report(&log);
        if log::set_boxed_logger(Box::new(PageLog(Mutex::new(String::new())))).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        log::info!(target: "gex", "GEX {} in the browser ({})", env!("CARGO_PKG_VERSION"), web_sys::window().and_then(|w| w.navigator().user_agent().ok()).unwrap_or_default());
        std::panic::set_hook(Box::new(|info| {
            let at = info.location().map(|l| format!(" ({}:{})", l.file(), l.line())).unwrap_or_default();
            let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown error".into());
            log::error!(target: "gex", "{}{}{}", CRASH_MARK, what, at);
            crate::web::crashed(&format!("{}{}", what, at));
        }));
    }

    /// The last visit's log, when it crashed, is kept as a crash report.
    fn keep_crash_report(log: &std::path::Path) {
        let Ok(text) = gex_core::disk::read_to_string(log) else { return };
        if !text.contains(&format!("gex: {}", CRASH_MARK)) {
            return;
        }
        let when = gex_core::disk::metadata(log).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let dir = crash_dir(log);
        if gex_core::disk::create_dir_all(&dir).is_err() {
            return;
        }
        let _ = gex_core::disk::write(dir.join(format!("{} gex.log", when)), text);
        let mut all: Vec<PathBuf> = gex_core::disk::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        while all.len() > KEEP_CRASHES {
            let _ = gex_core::disk::remove_file(all.remove(0));
        }
    }
}
