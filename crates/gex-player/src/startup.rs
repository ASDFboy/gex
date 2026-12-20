//! Starting up safely (the editor, and a game's own program): a log file, a message box when
//! something goes wrong (release builds on Windows have no console to print to), and trying
//! other graphics APIs when the first one won't start.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// The graphics APIs to try, in order, when the window can't start with the default choice.
const FALLBACKS: [&str; 3] = ["vulkan", "dx12", "gl"];

/// Set once the window has drawn a frame: a window that closes before that didn't start.
static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Set once the window is closing (everything saved): a crash after that is only clean-up.
pub static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set when the window closes to start again on a fresh graphics device (the card stopped
/// under it): why, and the arguments to start with.
static RESTART: Mutex<Option<(String, Vec<std::ffi::OsString>)>> = Mutex::new(None);
/// How many times in a row a program starts again after losing the graphics card before it
/// gives up and says so.
const GPU_RESTARTS: u32 = 3;
/// Counts those restarts (passed to the program started again).
const GPU_RESTART_ENV: &str = "GEX_GPU_RESTART";

/// The window closes to start again on a fresh graphics device, with `args` (None: the same
/// ones). The window is closed by the caller.
pub fn restart_after_gpu_loss(why: &str, args: Option<Vec<std::ffi::OsString>>) {
    let args = args.unwrap_or_else(|| std::env::args_os().skip(1).collect());
    let mut r = RESTART
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if r.is_none() {
        note(&format!(
            "starting again on a fresh graphics device ({})",
            why
        ));
        *r = Some((why.to_string(), args));
    }
}

/// Started again after the graphics card stopped (how many times in a row).
pub fn gpu_restarts() -> u32 {
    std::env::var(GPU_RESTART_ENV)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// Starts the program again if the window closed for that (see restart_after_gpu_loss).
fn restart_if_asked() -> Option<std::process::ExitCode> {
    let (why, args) = RESTART
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()?;
    let n = gpu_restarts();
    if n >= GPU_RESTARTS {
        message(
            &format!("{} stopped", name()),
            &format!("The graphics card keeps stopping ({}).\n\nThis is usually the graphics driver. Updating it often helps.\nDetails are in {}", why, log_path().display()),
        );
        return Some(std::process::ExitCode::FAILURE);
    }
    let exe = std::env::current_exe().ok()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args)
        .env(GPU_RESTART_ENV, (n + 1).to_string())
        .env_remove("GEX_TEST_LOSE_GPU");
    // A Build run from the editor: this program waits for the new one (the editor watches this
    // one, and reads what it prints). Otherwise this one ends at once (it holds memory).
    if std::env::var_os("GEX_STOP_ON_EOF").is_some() {
        let status = cmd.status().ok()?;
        return Some(if status.success() {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        });
    }
    cmd.spawn().ok()?;
    Some(std::process::ExitCode::SUCCESS)
}

/// What's running ("GEX", or the game's name) and where its log goes.
static WHO: OnceLock<(String, PathBuf)> = OnceLock::new();

pub fn mark_running() {
    if !RUNNING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        note("window is up");
    }
}

/// Where the log goes (set by init).
pub fn log_path() -> PathBuf {
    WHO.get()
        .map(|w| w.1.clone())
        .unwrap_or_else(|| std::env::temp_dir().join("gex.log"))
}

fn name() -> String {
    WHO.get()
        .map(|w| w.0.clone())
        .unwrap_or_else(|| "GEX".into())
}

struct FileLog(Mutex<Option<gex_core::disk::File>>);

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
            || (m.level() <= log::Level::Info && m.target().starts_with("gex"))
    }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let line = format!("[{}] {}: {}\n", r.level(), r.target(), r.args());
        if let Some(f) = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            let _ = f.write_all(line.as_bytes());
            let _ = f.flush();
        }
        eprint!("{}", line);
    }
    fn flush(&self) {}
}

/// Write a line to the log.
pub fn note(s: &str) {
    log::info!(target: "gex", "{}", s);
}

#[cfg(not(windows))]
pub fn message(title: &str, text: &str) {
    // Elsewhere it's usually started from a terminal, which shows this.
    eprintln!("{}: {}", title, text);
}

#[cfg(windows)]
pub fn message(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (t, m) = (wide(title), wide(text));
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            m.as_ptr(),
            t.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// How a crash starts in the log.
pub const CRASH_MARK: &str = "crashed: ";
/// How many crash reports are kept.
const KEEP_CRASHES: usize = 20;

/// Where crash reports go: beside the log.
pub fn crash_dir(log: &std::path::Path) -> PathBuf {
    log.parent()
        .map(|d| d.join("crash reports"))
        .unwrap_or_else(|| PathBuf::from("crash reports"))
}

/// A log that says it crashed is kept in the crash reports folder (named by when it was last
/// written, as seconds since 1970), the newest KEEP_CRASHES of them.
fn keep_crash_report(log: &std::path::Path) {
    let Ok(text) = gex_core::disk::read_to_string(log) else {
        return;
    };
    if !text.contains(&format!("gex: {}", CRASH_MARK)) {
        return;
    }
    let when = gex_core::disk::metadata(log)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = crash_dir(log);
    if gex_core::disk::create_dir_all(&dir).is_err() {
        return;
    }
    let stem = log
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "gex".into());
    let _ = gex_core::disk::write(dir.join(format!("{} {}.log", when, stem)), text);
    let mut all: Vec<PathBuf> = gex_core::disk::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    while all.len() > KEEP_CRASHES {
        let _ = gex_core::disk::remove_file(all.remove(0));
    }
}

/// Starts the log (at `log`) and the crash report. `who`: what's running, for the messages
/// ("GEX", or a game's name).
pub fn init(who: &str, log: PathBuf) {
    let _ = WHO.set((who.to_string(), log.clone()));
    if let Some(dir) = log.parent() {
        let _ = gex_core::disk::create_dir_all(dir);
    }
    // A retry appends to the log of the first attempt.
    let retry = std::env::var_os("GEX_BACKEND_TRY").is_some()
        || std::env::var_os(GPU_RESTART_ENV).is_some();
    // The last run crashed: its log is kept as a crash report before this run's replaces it.
    if !retry {
        keep_crash_report(&log);
    }
    let file = gex_core::disk::OpenOptions::new()
        .create(true)
        .write(true)
        .append(retry)
        .truncate(!retry)
        .open(&log)
        .ok();
    if log::set_boxed_logger(Box::new(FileLog(Mutex::new(file)))).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    note(&format!(
        "{} (GEX {}) on {} {}, graphics: {}",
        who,
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "default".into())
    ));
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|l| format!(" ({}:{})", l.file(), l.line()))
            .unwrap_or_default();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown error".into());
        // Closing: everything's already saved, so a graphics driver tripping over its own
        // clean-up (seen with OpenGL on Windows) just ends the program quietly (and isn't a
        // crash report).
        if CLOSING.load(std::sync::atomic::Ordering::Relaxed) {
            log::warn!(target: "gex", "clean-up after closing failed: {}{}", what, at);
            std::process::exit(
                restart_if_asked()
                    .map(|c| {
                        if c == std::process::ExitCode::SUCCESS {
                            0
                        } else {
                            1
                        }
                    })
                    .unwrap_or(0),
            );
        }
        let main = std::thread::current().name() == Some("main");
        // The graphics card stopped under the window (its driver restarted) and something
        // tripped over it before the window could close: start again, not a crash.
        if main {
            if let Some(why) = crate::gpu_lost::lost() {
                log::warn!(target: "gex", "after the graphics card stopped: {}{}", what, at);
                restart_after_gpu_loss(&why, None);
                // (A Build run from the editor ends: the editor sees it close.)
                if std::env::var_os("GEX_STOP_ON_EOF").is_none() {
                    let (_, args) = RESTART
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone()
                        .unwrap_or_default();
                    if gpu_restarts() < GPU_RESTARTS {
                        if let Ok(exe) = std::env::current_exe() {
                            let _ = std::process::Command::new(exe)
                                .args(args)
                                .env(GPU_RESTART_ENV, (gpu_restarts() + 1).to_string())
                                .env_remove("GEX_TEST_LOSE_GPU")
                                .spawn();
                        }
                    }
                }
                std::process::exit(1);
            }
        }
        log::error!(target: "gex", "{}{}{}\n{}", CRASH_MARK, what, at, std::backtrace::Backtrace::force_capture());
        default_hook(info);
        // Only the main thread's crash ends the program; game-thread crashes are reported in
        // the editor.
        if main {
            message(
                &format!("{} crashed", name()),
                &format!("{}{}\n\nDetails are in {}", what, at, log_path().display()),
            );
            // Ends here: unwinding through the graphics driver's clean-up can crash a second
            // time (wgpu's OpenGL backend on Windows: "The requested transformation operation
            // is not supported"), a second message about the same crash.
            std::process::exit(101);
        }
    }));
}

/// Runs the window. If it can't start (usually the graphics driver and the graphics API not
/// getting along), starts the program again with the next graphics API, and if none works,
/// says so.
pub fn run(r: eframe::Result) -> std::process::ExitCode {
    if let Some(code) = restart_if_asked() {
        return code;
    }
    // eframe logs some startup failures (a lost graphics device) and returns Ok.
    let e = match r {
        Ok(()) if RUNNING.load(std::sync::atomic::Ordering::Relaxed) => {
            return std::process::ExitCode::SUCCESS
        }
        Ok(()) => "the window closed before it could draw anything (the graphics device stopped)"
            .to_string(),
        Err(e) => e.to_string(),
    };
    log::error!(target: "gex", "couldn't start: {}", e);
    let tried: usize = std::env::var("GEX_BACKEND_TRY")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let user_choice = std::env::var_os("WGPU_BACKEND").is_some() && tried == 0;
    if !user_choice && tried < FALLBACKS.len() {
        let next = FALLBACKS[tried];
        note(&format!("trying again with {}", next));
        if let Ok(exe) = std::env::current_exe() {
            let status = std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env("WGPU_BACKEND", next)
                .env("GEX_BACKEND_TRY", (tried + 1).to_string())
                .status();
            if let Ok(s) = status {
                return if s.success() {
                    std::process::ExitCode::SUCCESS
                } else {
                    std::process::ExitCode::FAILURE
                };
            }
        }
    }
    if tried == 0 || tried >= FALLBACKS.len() || user_choice {
        message(
            &format!("{} couldn't start", name()),
            &format!("{}\n\nThis is usually the graphics driver. Updating it often helps.\nDetails are in {}", e, log_path().display()),
        );
    }
    std::process::ExitCode::FAILURE
}
