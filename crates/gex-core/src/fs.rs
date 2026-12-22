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
        or_spelled(p, |p| std::fs::read(p))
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
        let m = or_spelled(p, |p| std::fs::metadata(p))?;
        Ok(Meta { len: m.len(), is_dir: m.is_dir(), modified: m.modified().ok() })
    }
    pub fn read_dir(p: &Path) -> io::Result<Vec<Entry>> {
        Ok(or_spelled(p, |p| std::fs::read_dir(p))?.flatten().map(|e| Entry { dir: e.file_type().is_ok_and(|t| t.is_dir()), path: e.path() }).collect())
    }
    /// The file's one full path, however it was written.
    pub fn full_path(p: &Path) -> io::Result<PathBuf> {
        or_spelled(p, |p| p.canonicalize())
    }
    pub(super) fn names_has(p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_ok()
    }
    /// The names in a folder.
    pub(super) fn names(d: &Path) -> Vec<std::ffi::OsString> {
        std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name()).collect()
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    pub(crate) static FILES: Mutex<BTreeMap<PathBuf, Vec<u8>>> = Mutex::new(BTreeMap::new());
    /// Folders made on purpose (a folder also exists while files are in it).
    pub(crate) static DIRS: Mutex<std::collections::BTreeSet<PathBuf>> = Mutex::new(std::collections::BTreeSet::new());
    /// When each file last changed (ms since 1970).
    pub(crate) static TIMES: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());
    static ON_WRITE: Mutex<Option<fn(&Path, Option<&[u8]>)>> = Mutex::new(None);
    pub(crate) fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    pub(crate) fn now_ms() -> u64 {
        web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }
    pub(crate) fn told(p: &Path, b: Option<&[u8]>) {
        if let Some(f) = *lock(&ON_WRITE) {
            f(p, b);
        }
    }

    pub(crate) fn norm(p: &Path) -> PathBuf {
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
    pub(crate) fn missing(p: &Path) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, format!("{} isn't there", p.display()))
    }
    pub fn read(p: &Path) -> io::Result<Vec<u8>> {
        or_spelled(p, read_exact)
    }
    fn read_exact(p: &Path) -> io::Result<Vec<u8>> {
        lock(&FILES).get(&norm(p)).cloned().ok_or_else(|| missing(p))
    }
    /// The file's one full path, however it was written.
    pub fn full_path(p: &Path) -> io::Result<PathBuf> {
        or_spelled(p, |p| metadata_exact(p).map(|_| norm(p)))
    }
    pub(super) fn names_has(p: &Path) -> bool {
        metadata_exact(p).is_ok()
    }
    /// The names in a folder.
    pub(super) fn names(d: &Path) -> Vec<std::ffi::OsString> {
        read_dir_exact(d).into_iter().flatten().map(|e| e.file_name()).collect()
    }
    pub fn write(p: &Path, b: &[u8]) -> io::Result<()> {
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(norm(p), b.to_vec());
        lock(&TIMES).insert(norm(p), now_ms());
        if let Some(f) = *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
            f(&norm(p), Some(b));
        }
        Ok(())
    }
    pub fn create_dir_all(p: &Path) -> io::Result<()> {
        let p = norm(p);
        if lock(&FILES).contains_key(&p) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} is a file", p.display())));
        }
        let mut dirs = lock(&DIRS);
        let mut d = p.as_path();
        while d.as_os_str() != "" && dirs.insert(d.to_path_buf()) {
            told_dir(d);
            match d.parent() {
                Some(up) => d = up,
                None => break,
            }
        }
        Ok(())
    }
    /// Tells the keeper a folder was made (a path ending in "/", no bytes).
    pub(crate) fn told_dir(p: &Path) {
        if let Some(f) = *lock(&ON_WRITE) {
            f(&PathBuf::from(format!("{}/", p.display())), Some(&[]));
        }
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
        or_spelled(p, metadata_exact)
    }
    fn metadata_exact(p: &Path) -> io::Result<Meta> {
        let p = norm(p);
        let files = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(b) = files.get(&p) {
            let t = lock(&TIMES).get(&p).copied().unwrap_or(0);
            return Ok(Meta { len: b.len() as u64, is_dir: false, modified: Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(t)) });
        }
        if lock(&DIRS).contains(&p) || p.as_os_str() == "/" || files.range(p.clone()..).next().is_some_and(|(k, _)| k.starts_with(&p)) {
            return Ok(Meta { len: 0, is_dir: true, modified: None });
        }
        Err(missing(&p))
    }
    pub fn read_dir(p: &Path) -> io::Result<Vec<Entry>> {
        or_spelled(p, read_dir_exact)
    }
    fn read_dir_exact(p: &Path) -> io::Result<Vec<Entry>> {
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
        for k in lock(&DIRS).range(p.clone()..).take_while(|k| k.starts_with(&p)) {
            let Ok(rest) = k.strip_prefix(&p) else { continue };
            let Some(first) = rest.components().next() else { continue };
            if seen.insert(first.as_os_str().to_os_string()) {
                out.push(Entry { path: p.join(first), dir: true });
            }
        }
        if out.is_empty() && !files.contains_key(&p) && !lock(&DIRS).contains(&p) && p.as_os_str() != "" {
            return Err(missing(&p));
        }
        Ok(out)
    }
    /// Puts a file in (the game's pack, or saves the page kept).
    pub fn add(p: &Path, b: Vec<u8>) {
        if let Some(d) = p.to_str().and_then(|s| s.strip_suffix('/')) {
            lock(&DIRS).insert(norm(Path::new(d)));
            return;
        }
        FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(norm(p), b);
    }
    /// `add`, last changed at `ms` (since 1970; 0: unknown).
    pub fn add_at(p: &Path, b: Vec<u8>, ms: u64) {
        let dir = p.to_str().is_some_and(|s| s.ends_with('/'));
        add(p, b);
        if !dir && ms > 0 {
            lock(&TIMES).insert(norm(p), ms);
        }
    }
    /// Called with each write (None: removed), to keep saves.
    pub fn on_write(f: fn(&Path, Option<&[u8]>)) {
        *ON_WRITE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(f);
    }
}

pub use imp::*;

/// Does `f` with a path; when there's no such file, with the file whose name differs only in
/// capital letters (or that was written with "\\"). Windows doesn't mind either, so a game made
/// there may say "art/Hero.png" for "Art/hero.png": it has to find it on Linux, phones and the
/// web too. (Costs nothing until something is missing.)
fn or_spelled<T>(p: &Path, f: impl Fn(&Path) -> io::Result<T>) -> io::Result<T> {
    let r = f(p);
    match &r {
        Err(e) if !cfg!(windows) && matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => match as_spelled(p) {
            Some(q) => f(&q),
            None => r,
        },
        _ => r,
    }
}

/// The path of the file on disk that `p` names, but for capitals and "\\" (None: there's none,
/// or it's `p` itself).
fn as_spelled(p: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let text = p.to_str()?.replace('\\', "/");
    let mut at = PathBuf::new();
    for c in Path::new(&text).components() {
        let Component::Normal(name) = c else {
            at.push(c);
            continue;
        };
        let here = if at.as_os_str().is_empty() { Path::new(".") } else { at.as_path() };
        let next = at.join(name);
        // (The exact name first: two files may differ only in capitals.)
        if imp::names_has(&next) {
            at = next;
            continue;
        }
        let want = name.to_str()?.to_lowercase();
        let mut same: Vec<_> = imp::names(here).into_iter().filter(|n| n.to_str().is_some_and(|n| n.to_lowercase() == want)).collect();
        same.sort();
        at.push(same.into_iter().next()?);
    }
    (at != p).then_some(at)
}

pub fn read_to_string(p: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(p.as_ref())?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn is_file(p: impl AsRef<Path>) -> bool {
    metadata(p.as_ref()).is_ok_and(|m| !m.is_dir)
}

pub fn is_dir(p: impl AsRef<Path>) -> bool {
    metadata(p.as_ref()).is_ok_and(|m| m.is_dir)
}

/// Whether a browser should keep a write between visits: files under /tmp (picked files on
/// their way in, zips on their way out) are only for now.
pub fn worth_keeping(p: &Path) -> bool {
    !p.starts_with("/tmp")
}

#[cfg(test)]
mod spelling_tests {
    use super::*;

    #[test]
    fn files_are_found_whatever_their_capitals() {
        // (Bug: a game made on Windows that said "art/Hero.png" for Art/hero.png lost the picture
        // on Linux, Android and the web.)
        let dir = std::env::temp_dir().join(format!("gex-spelling-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Art/Big")).unwrap();
        std::fs::write(dir.join("Art/Big/hero.png"), "h").unwrap();
        std::fs::write(dir.join("a.txt"), "small").unwrap();
        assert_eq!(read(&dir.join("art/big/Hero.PNG")).unwrap(), b"h");
        assert_eq!(read(&dir.join("Art\\Big\\hero.png")).unwrap(), b"h");
        assert!(is_file(dir.join("ART/BIG/HERO.PNG")) && is_dir(dir.join("art/BIG")));
        assert_eq!(read_dir(&dir.join("art/big")).unwrap().len(), 1);
        assert_eq!(full_path(&dir.join("art/big/HERO.png")).unwrap(), full_path(&dir.join("Art/Big/hero.png")).unwrap());
        assert!(read(&dir.join("art/villain.png")).is_err() && !is_file(dir.join("a.txt/b")));
        if !cfg!(any(windows, target_os = "macos")) {
            std::fs::write(dir.join("A.txt"), "big").unwrap();
            assert_eq!((read(&dir.join("a.txt")).unwrap(), read(&dir.join("A.txt")).unwrap()), (b"small".to_vec(), b"big".to_vec()), "the exact name wins");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod keep_tests {
    use super::*;

    #[test]
    fn temp_files_are_not_kept() {
        assert!(!worth_keeping(Path::new("/tmp/picked/17/a.png")));
        assert!(!worth_keeping(Path::new("/tmp")));
        assert!(worth_keeping(Path::new("/projects/Demo/a.png")));
        assert!(worth_keeping(Path::new("/tmpl/a.png")));
    }
}
