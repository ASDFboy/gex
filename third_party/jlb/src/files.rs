//! How jlb reads files (programs it runs, READ, WRITE). The program embedding jlb can swap
//! these for its own: a game whose files are packed up, or a web page with no disk.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use crate::time::SystemTime;

#[derive(Clone, Copy)]
pub struct Files {
    pub read_to_string: fn(&Path) -> std::io::Result<String>,
    pub write: fn(&Path, &[u8]) -> std::io::Result<()>,
    /// When the file last changed and its size (None: there's no such file).
    pub stamp: fn(&Path) -> Option<(Option<SystemTime>, u64)>,
    /// The file's one full path, however it was written (an error: there's no such file).
    pub full_path: fn(&Path) -> std::io::Result<PathBuf>,
    /// Whether there's a folder here (None: there's nothing).
    pub is_folder: fn(&Path) -> Option<bool>,
    pub remove: fn(&Path) -> std::io::Result<()>,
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
    *FILES.get_or_init(|| Files {
        read_to_string: |p| std::fs::read_to_string(p),
        write: |p, b| std::fs::write(p, b),
        stamp: disk_stamp,
        full_path: |p| p.canonicalize(),
        is_folder: |p| std::fs::metadata(p).ok().map(|m| m.is_dir()),
        remove: |p| std::fs::remove_file(p),
    })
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

pub fn full_path(p: &Path) -> std::io::Result<PathBuf> {
    (get().full_path)(p)
}

pub fn is_folder(p: &Path) -> Option<bool> {
    (get().is_folder)(p)
}

pub fn remove(p: &Path) -> std::io::Result<()> {
    (get().remove)(p)
}
