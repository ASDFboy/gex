//! Zips of a folder (portable exports, web pages), keeping which files are programs: a zip made
//! on Windows still runs on a Mac or Linux.

use gex_core::disk::PathExt as _;
use std::io::Write;
use std::path::Path;

/// Zips everything in `dir` as `prefix` + its path inside (`prefix` "" or ending in "/").
/// Files for which `runnable` says yes are marked runnable (and programs show as such once
/// unzipped on macOS and Linux).
pub fn zip_folder(dir: &Path, prefix: &str, out: &Path, runnable: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let file = gex_core::disk::File::create(out).map_err(|e| format!("{}: {}", out.display(), e))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let mut files = Vec::new();
    list(dir, dir, &mut files)?;
    files.sort();
    for rel in files {
        let name = format!("{}{}", prefix, rel);
        let mode = if runnable(&rel) { 0o755 } else { 0o644 };
        // Pictures, sounds and the like are compressed already: storing them is as small and far faster.
        let packed = matches!(rel.rsplit('.').next().map(|e| e.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "ogg" | "mp3" | "mp4" | "webm" | "zip" | "gexpack" | "vpk"));
        let method = if packed { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
        let opts = zip::write::SimpleFileOptions::default().compression_method(method).unix_permissions(mode).large_file(true);
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        let mut f = gex_core::disk::File::open(dir.join(&rel)).map_err(|e| format!("{}: {}", rel, e))?;
        std::io::copy(&mut f, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Every file under `dir`, as paths with "/" from `root`.
pub fn list(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    for e in gex_core::disk::read_dir(dir).map_err(|e| format!("{}: {}", dir.display(), e))?.flatten() {
        let p = e.path();
        if p.fs_is_dir() {
            list(root, &p, out)?;
        } else {
            out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}
