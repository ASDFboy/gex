//! How jlb reads files (programs it runs, READ, WRITE). The program embedding jlb can swap
//! these for its own: a game whose files are packed up, or a web page with no disk.

use std::path::Path;
use std::sync::OnceLock;
use crate::time::SystemTime;

#[derive(Clone, Copy)]
pub struct Files {
    pub read_to_string: fn(&Path) -> std::io::Result<String>,
    pub write: fn(&Path, &[u8]) -> std::io::Result<()>,
    /// When the file last changed and its size (None: there's no such file).
    pub stamp: fn(&Path) -> Option<(Option<SystemTime>, u64)>,
}

static FILES: OnceLock<Files> = OnceLock::new();

/// Sets how files are read (once, before anything is run).
pub fn set(f: Files) {
    let _ = FILES.set(f);
}

fn disk_stamp(p: &Path) -> Option<(Option<SystemTime>, u64)> {
    let m = std::fs::metadata(p).ok()?;
    #[cfg(not(target_arch = "wasm32"))]
    let t = m.modified().ok();
    #[cfg(target_arch = "wasm32")]
    let t = None;
    Some((t, m.len()))
}

fn get() -> Files {
    *FILES.get_or_init(|| Files { read_to_string: |p| std::fs::read_to_string(p), write: |p, b| std::fs::write(p, b), stamp: disk_stamp })
}

pub fn read_to_string(p: &Path) -> std::io::Result<String> {
    (get().read_to_string)(p)
}

pub fn write(p: &Path, b: &[u8]) -> std::io::Result<()> {
    (get().write)(p, b)
}

pub fn stamp(p: &Path) -> Option<(Option<SystemTime>, u64)> {
    (get().stamp)(p)
}
