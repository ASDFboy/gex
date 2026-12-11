//! Files and folders the way `std::fs` does them, everywhere GEX runs. On a computer this *is*
//! `std::fs` (nothing in between). In a browser there is no disk: files live in memory
//! (`crate::fs`, shared with the web player) and the page keeps them in its storage.
//!
//! Code that must run in the browser editor uses `crate::disk` instead of `std::fs`, and
//! `PathExt` (`p.fs_exists()`...) instead of `Path::exists`/`is_file`/`is_dir`, which always say
//! no in a browser.

use std::path::Path;

/// `Path::exists`/`is_file`/`is_dir`, through this module.
pub trait PathExt {
    fn fs_exists(&self) -> bool;
    fn fs_is_file(&self) -> bool;
    fn fs_is_dir(&self) -> bool;
}

impl<P: AsRef<Path> + ?Sized> PathExt for P {
    fn fs_exists(&self) -> bool {
        metadata(self.as_ref()).is_ok()
    }
    fn fs_is_file(&self) -> bool {
        metadata(self.as_ref()).is_ok_and(|m| m.is_file())
    }
    fn fs_is_dir(&self) -> bool {
        metadata(self.as_ref()).is_ok_and(|m| m.is_dir())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(target_arch = "wasm32")]
mod web {
    use crate::fs::{lock, missing, norm, told, DIRS, FILES, TIMES};
    use std::ffi::OsString;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;

    #[derive(Clone, Debug)]
    pub struct Metadata {
        len: u64,
        dir: bool,
        modified: u64,
    }
    impl Metadata {
        pub fn len(&self) -> u64 {
            self.len
        }
        pub fn is_dir(&self) -> bool {
            self.dir
        }
        pub fn is_file(&self) -> bool {
            !self.dir
        }
        pub fn is_symlink(&self) -> bool {
            false
        }
        pub fn file_type(&self) -> FileType {
            FileType(self.dir)
        }
        pub fn modified(&self) -> io::Result<SystemTime> {
            Ok(std::time::UNIX_EPOCH + std::time::Duration::from_millis(self.modified))
        }
        pub fn created(&self) -> io::Result<SystemTime> {
            self.modified()
        }
        pub fn permissions(&self) -> Permissions {
            Permissions(false)
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct FileType(bool);
    impl FileType {
        pub fn is_dir(&self) -> bool {
            self.0
        }
        pub fn is_file(&self) -> bool {
            !self.0
        }
        pub fn is_symlink(&self) -> bool {
            false
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Permissions(bool);
    impl Permissions {
        pub fn readonly(&self) -> bool {
            self.0
        }
        pub fn set_readonly(&mut self, r: bool) {
            self.0 = r;
        }
    }

    pub struct DirEntry {
        path: PathBuf,
        dir: bool,
    }
    impl DirEntry {
        pub fn path(&self) -> PathBuf {
            self.path.clone()
        }
        pub fn file_name(&self) -> OsString {
            self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default()
        }
        pub fn file_type(&self) -> io::Result<FileType> {
            Ok(FileType(self.dir))
        }
        pub fn metadata(&self) -> io::Result<Metadata> {
            metadata(&self.path)
        }
    }

    pub struct ReadDir(std::vec::IntoIter<DirEntry>);
    impl Iterator for ReadDir {
        type Item = io::Result<DirEntry>;
        fn next(&mut self) -> Option<Self::Item> {
            self.0.next().map(Ok)
        }
    }

    pub fn metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> {
        let m = crate::fs::metadata(p.as_ref())?;
        let modified = m.modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
        Ok(Metadata { len: m.len, dir: m.is_dir, modified })
    }
    pub fn symlink_metadata<P: AsRef<Path>>(p: P) -> io::Result<Metadata> {
        metadata(p)
    }
    pub fn exists<P: AsRef<Path>>(p: P) -> io::Result<bool> {
        Ok(metadata(p).is_ok())
    }
    pub fn read<P: AsRef<Path>>(p: P) -> io::Result<Vec<u8>> {
        crate::fs::read(p.as_ref())
    }
    pub fn read_to_string<P: AsRef<Path>>(p: P) -> io::Result<String> {
        crate::fs::read_to_string(p)
    }
    pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(p: P, c: C) -> io::Result<()> {
        let p = p.as_ref();
        if let Some(up) = norm(p).parent() {
            if up.as_os_str() != "" && crate::fs::metadata(up).is_err() {
                return Err(missing(up));
            }
        }
        crate::fs::write(p, c.as_ref())
    }
    pub fn create_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> {
        crate::fs::create_dir_all(p.as_ref())
    }
    pub fn create_dir<P: AsRef<Path>>(p: P) -> io::Result<()> {
        if metadata(p.as_ref()).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} is already there", p.as_ref().display())));
        }
        crate::fs::create_dir_all(p.as_ref())
    }
    pub fn read_dir<P: AsRef<Path>>(p: P) -> io::Result<ReadDir> {
        let v = crate::fs::read_dir(p.as_ref())?;
        Ok(ReadDir(v.into_iter().map(|e| DirEntry { dir: e.is_dir(), path: e.path() }).collect::<Vec<_>>().into_iter()))
    }
    pub fn remove_file<P: AsRef<Path>>(p: P) -> io::Result<()> {
        let r = crate::fs::remove_file(p.as_ref());
        lock(&TIMES).remove(&norm(p.as_ref()));
        r
    }
    pub fn remove_dir<P: AsRef<Path>>(p: P) -> io::Result<()> {
        let p = norm(p.as_ref());
        if crate::fs::read_dir(&p)?.into_iter().next().is_some() {
            return Err(io::Error::other(format!("{} isn't empty", p.display())));
        }
        forget_dir(&p);
        Ok(())
    }
    fn forget_dir(p: &Path) {
        if lock(&DIRS).remove(p) {
            told(&PathBuf::from(format!("{}/", p.display())), None);
        }
    }
    pub fn remove_dir_all<P: AsRef<Path>>(p: P) -> io::Result<()> {
        let p = norm(p.as_ref());
        if crate::fs::metadata(&p).is_err() {
            return Err(missing(&p));
        }
        let files: Vec<PathBuf> = lock(&FILES).range(p.clone()..).map(|(k, _)| k.clone()).take_while(|k| k.starts_with(&p)).collect();
        for f in files {
            let _ = remove_file(&f);
        }
        let dirs: Vec<PathBuf> = lock(&DIRS).range(p.clone()..).cloned().take_while(|k| k.starts_with(&p)).collect();
        for d in dirs.iter().rev() {
            forget_dir(d);
        }
        Ok(())
    }
    pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(a: P, b: Q) -> io::Result<()> {
        let (a, b) = (norm(a.as_ref()), norm(b.as_ref()));
        let m = crate::fs::metadata(&a)?;
        if !m.is_dir {
            if lock(&DIRS).contains(&b) {
                return Err(io::Error::other(format!("{} is a folder", b.display())));
            }
            return crate::fs::rename(&a, &b);
        }
        let files: Vec<PathBuf> = lock(&FILES).range(a.clone()..).map(|(k, _)| k.clone()).take_while(|k| k.starts_with(&a)).collect();
        let dirs: Vec<PathBuf> = lock(&DIRS).range(a.clone()..).cloned().take_while(|k| k.starts_with(&a)).collect();
        crate::fs::create_dir_all(&b)?;
        for d in &dirs {
            if let Ok(rest) = d.strip_prefix(&a) {
                crate::fs::create_dir_all(&b.join(rest))?;
            }
        }
        for f in files {
            if let Ok(rest) = f.strip_prefix(&a) {
                crate::fs::rename(&f, &b.join(rest))?;
            }
        }
        for d in dirs.iter().rev() {
            forget_dir(d);
        }
        Ok(())
    }
    pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(a: P, b: Q) -> io::Result<u64> {
        let data = read(a)?;
        write(b, &data)?;
        Ok(data.len() as u64)
    }
    pub fn canonicalize<P: AsRef<Path>>(p: P) -> io::Result<PathBuf> {
        let p = norm(p.as_ref());
        crate::fs::metadata(&p)?;
        Ok(p)
    }
    pub fn set_permissions<P: AsRef<Path>>(_p: P, _perm: Permissions) -> io::Result<()> {
        Ok(())
    }

    /// A file being written or read whole (what GEX does with `File`).
    pub struct File {
        path: PathBuf,
        data: Vec<u8>,
        pos: std::sync::atomic::AtomicUsize,
        write: bool,
    }
    impl File {
        pub fn create<P: AsRef<Path>>(p: P) -> io::Result<File> {
            write(p.as_ref(), [])?;
            Ok(File { path: norm(p.as_ref()), data: Vec::new(), pos: 0.into(), write: true })
        }
        pub fn open<P: AsRef<Path>>(p: P) -> io::Result<File> {
            Ok(File { data: read(p.as_ref())?, path: norm(p.as_ref()), pos: 0.into(), write: false })
        }
        pub fn metadata(&self) -> io::Result<Metadata> {
            Ok(Metadata { len: self.data.len() as u64, dir: false, modified: crate::fs::now_ms() })
        }
        /// What's in it (for reads at any place).
        pub fn bytes(&self) -> &[u8] {
            &self.data
        }
        pub fn sync_all(&self) -> io::Result<()> {
            Ok(())
        }
        pub fn set_len(&mut self, n: u64) -> io::Result<()> {
            self.data.resize(n as usize, 0);
            Ok(())
        }
    }
    /// How to open a file (`std::fs::OpenOptions`).
    #[derive(Clone, Debug, Default)]
    pub struct OpenOptions {
        write: bool,
        append: bool,
        truncate: bool,
        create: bool,
    }
    impl OpenOptions {
        pub fn new() -> Self {
            Self::default()
        }
        pub fn read(&mut self, _r: bool) -> &mut Self {
            self
        }
        pub fn write(&mut self, w: bool) -> &mut Self {
            self.write = w;
            self
        }
        pub fn append(&mut self, a: bool) -> &mut Self {
            self.append = a;
            self
        }
        pub fn truncate(&mut self, t: bool) -> &mut Self {
            self.truncate = t;
            self
        }
        pub fn create(&mut self, c: bool) -> &mut Self {
            self.create = c;
            self
        }
        pub fn create_new(&mut self, c: bool) -> &mut Self {
            self.create = c;
            self
        }
        pub fn open<P: AsRef<Path>>(&self, p: P) -> io::Result<File> {
            let path = norm(p.as_ref());
            let data = match read(&path) {
                Ok(d) if !self.truncate => d,
                Ok(_) => Vec::new(),
                Err(_) if self.create => {
                    write(&path, [])?;
                    Vec::new()
                }
                Err(e) => return Err(e),
            };
            let pos = if self.append { data.len() } else { 0 };
            Ok(File { path, data, pos: pos.into(), write: self.write || self.append })
        }
    }

    impl File {
        fn at(&self) -> usize {
            self.pos.load(std::sync::atomic::Ordering::Relaxed)
        }
        fn go(&self, p: usize) {
            self.pos.store(p, std::sync::atomic::Ordering::Relaxed)
        }
        fn read_here(&self, b: &mut [u8]) -> usize {
            let at = self.at();
            let n = b.len().min(self.data.len().saturating_sub(at));
            b[..n].copy_from_slice(&self.data[at..at + n]);
            self.go(at + n);
            n
        }
        fn seek_to(&self, to: io::SeekFrom) -> u64 {
            let p = match to {
                io::SeekFrom::Start(n) => n as i64,
                io::SeekFrom::End(n) => self.data.len() as i64 + n,
                io::SeekFrom::Current(n) => self.at() as i64 + n,
            };
            self.go(p.max(0) as usize);
            self.at() as u64
        }
    }
    impl io::Write for File {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            let at = self.at();
            let end = at + b.len();
            if self.data.len() < end {
                self.data.resize(end, 0);
            }
            self.data[at..end].copy_from_slice(b);
            self.go(end);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            if self.write {
                crate::fs::write(&self.path, &self.data)?;
            }
            Ok(())
        }
    }
    impl io::Read for File {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            Ok(self.read_here(b))
        }
    }
    impl io::Read for &File {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            Ok(self.read_here(b))
        }
    }
    impl io::Seek for File {
        fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
            Ok(self.seek_to(to))
        }
    }
    impl io::Seek for &File {
        fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
            Ok(self.seek_to(to))
        }
    }
    impl Drop for File {
        fn drop(&mut self) {
            let _ = io::Write::flush(self);
        }
    }
}

/// A folder for files that don't need keeping (`std::env::temp_dir`, which a browser has not).
pub fn temp_dir() -> std::path::PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    return std::env::temp_dir();
    #[cfg(target_arch = "wasm32")]
    return std::path::PathBuf::from("/tmp");
}

/// This program's process id (`std::process::id`, which panics in a browser: 0 there).
pub fn pid() -> u32 {
    #[cfg(not(target_arch = "wasm32"))]
    return std::process::id();
    #[cfg(target_arch = "wasm32")]
    return 0;
}
