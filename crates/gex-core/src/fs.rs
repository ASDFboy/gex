//! Files, for the game's own files and its saves. On a computer or phone these are the
//! system's own (std::fs, unchanged). In a browser there is no disk: the game's files come from
//! its pack and live in memory here, and what the game writes (saves) is kept in memory too and
//! handed to `on_write` (the web player keeps it in the browser's storage).

use std::io;
use std::path::{Path, PathBuf};

/// A file or folder in a folder.
pub struct Entry {
    path: PathBuf,
    dir: bool,
}

impl Entry {
    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }
    pub fn file_name(&self) -> std::ffi::OsString {
        self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default()
    }
    pub fn is_dir(&self) -> bool {
        self.dir
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Meta {
    pub len: u64,
    pub is_dir: bool,
    /// When it last changed (unknown in a browser).
    pub modified: Option<std::time::SystemTime>,
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    pub fn read(p: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(p)
    }
    pub fn write(p: &Path, b: &[u8]) -> io::Result<()> {
        std::fs::write(p, b)
    }
    pub fn create_dir_all(p: &Path) -> io::Result<()> {
        std::fs::create_dir_all(p)
    }
    pub fn rename(a: &Path, b: &Path) -> io::Result<()> {
        std::fs::rename(a, b)
    }
    pub fn remove_file(p: &Path) -> io::Result<()> {
        std::fs::remove_file(p)
    }
    pub fn metadata(p: &Path) -> io::Result<Meta> {
        let m = std::fs::metadata(p)?;
        Ok(Meta { len: m.len(), is_dir: m.is_dir(), modified: m.modified().ok() })
    }
    pub fn read_dir(p: &Path) -> io::Result<Vec<Entry>> {
        Ok(std::fs::read_dir(p)?.flatten().map(|e| Entry { dir: e.file_type().is_ok_and(|t| t.is_dir()), path: e.path() }).collect())
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    static FILES: Mutex<BTreeMap<PathBuf, Vec<u8>>> = Mutex::new(BTreeMap::new());
    static ON_WRITE: Mutex<Option<fn(&Path, Option<&[u8]>)>> = Mutex::new(None);

    fn norm(p: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for c in p.components() {
            match c {
                std::path::Component::ParentDir => {
                    out.pop();
                }
                std::path::Component::CurDir => {}
                c => out.push(c),
            }
        }
        out
    }
    fn missing(p: &Path) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, format!("{} isn't there", p.display()))
    }
    pub fn read(p: &Path) -> io::Result<Vec<u8>> {
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&norm(p)).cloned().ok_or_else(|| missing(p))
    }
    pub fn write(p: &Path, b: &[u8]) -> io::Result<()> {
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(norm(p), b.to_vec());
        if let Some(f) = *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
            f(&norm(p), Some(b));
        }
        Ok(())
    }
    pub fn create_dir_all(_p: &Path) -> io::Result<()> {
        Ok(())
    }
    pub fn rename(a: &Path, b: &Path) -> io::Result<()> {
        let data = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&norm(a)).ok_or_else(|| missing(a))?;
        if let Some(f) = *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
            f(&norm(a), None);
        }
        write(b, &data)
    }
    pub fn remove_file(p: &Path) -> io::Result<()> {
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&norm(p)).ok_or_else(|| missing(p))?;
        if let Some(f) = *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
            f(&norm(p), None);
        }
        Ok(())
    }
    pub fn metadata(p: &Path) -> io::Result<Meta> {
        let p = norm(p);
        let files = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(b) = files.get(&p) {
            return Ok(Meta { len: b.len() as u64, is_dir: false, modified: None });
        }
        if files.range(p.clone()..).next().is_some_and(|(k, _)| k.starts_with(&p)) {
            return Ok(Meta { len: 0, is_dir: true, modified: None });
        }
        Err(missing(&p))
    }
    pub fn read_dir(p: &Path) -> io::Result<Vec<Entry>> {
        let p = norm(p);
        let files = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut seen = std::collections::BTreeSet::new();
        let mut out = Vec::new();
        for k in files.range(p.clone()..).map(|(k, _)| k).take_while(|k| k.starts_with(&p)) {
            let Ok(rest) = k.strip_prefix(&p) else { continue };
            let mut parts = rest.components();
            let Some(first) = parts.next() else { continue };
            let dir = parts.next().is_some();
            if seen.insert(first.as_os_str().to_os_string()) {
                out.push(Entry { path: p.join(first), dir });
            }
        }
        if out.is_empty() && !files.contains_key(&p) && p.as_os_str() != "" {
            return Err(missing(&p));
        }
        Ok(out)
    }
    /// Puts a file in (the game's pack, or saves the page kept).
    pub fn add(p: &Path, b: Vec<u8>) {
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(norm(p), b);
    }
    /// Called with each write (None: removed), to keep saves.
    pub fn on_write(f: fn(&Path, Option<&[u8]>)) {
        *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(f);
    }
}

pub use imp::*;

pub fn read_to_string(p: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(p.as_ref())?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn is_file(p: impl AsRef<Path>) -> bool {
    metadata(p.as_ref()).is_ok_and(|m| !m.is_dir)
}

pub fn is_dir(p: impl AsRef<Path>) -> bool {
    metadata(p.as_ref()).is_ok_and(|m| m.is_dir)
}
