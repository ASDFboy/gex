//! A game's files in one file (a zip): what the web player downloads and what an Android app
//! carries. `pack` makes one from a project folder; `unpack_into_memory` (the web) and
//! `unpack_to` (Android, once per version of the game) open it.

use std::io::{Read, Write};
use std::path::Path;

/// The pack's name inside an exported web page or app.
pub const FILE: &str = "game.gexpack";

/// Packs a project folder: every file but hidden ones (.git, .gex), with the project file as
/// given (`project_file`: the exported game's own settings, with no mounts).
pub fn pack(dir: &Path, project_file: &str) -> Result<Vec<u8>, String> {
    pack_except(dir, project_file, &[])
}

/// `pack`, leaving out the folders in `skip` (an export folder inside the project).
pub fn pack_except(dir: &Path, project_file: &str, skip: &[std::path::PathBuf]) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    // Pictures, sounds and videos are compressed already: stored as they are (quicker to open).
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in gex_core::disk::read_dir(&d).map_err(|e| format!("{}: {}", d.display(), e))?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || skip.iter().any(|s| e.path().canonicalize().is_ok_and(|c| &c == s)) {
                continue;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(e.path());
            } else {
                files.push(e.path());
            }
        }
    }
    files.sort();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
        let bytes = if rel == gex_core::project::PROJECT_FILE { project_file.as_bytes().to_vec() } else { gex_core::disk::read(&f).map_err(|e| format!("{}: {}", f.display(), e))? };
        let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let packed = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "ogg" | "mp3" | "opus" | "mp4" | "m4a" | "webm" | "bc7" | "zip");
        zip.start_file(rel.as_str(), if packed { stored } else { deflate }).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

/// Each file in a pack: (path inside it, bytes).
pub fn files(pack: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(pack)).map_err(|e| format!("the game's pack is damaged: {}", e))?;
    let mut out = Vec::with_capacity(z.len());
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let Some(name) = f.enclosed_name() else { continue };
        let mut b = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut b).map_err(|e| e.to_string())?;
        out.push((name.to_string_lossy().replace('\\', "/"), b));
    }
    Ok(out)
}

/// A short fingerprint of a pack: when it changes (a new version of the game was installed), an
/// Android app unpacks the game's files again. (Saves are kept apart and stay.) The end of a
/// pack lists every file with its checksum, so a change of one letter shows there; a sample of
/// the rest missed those.
pub fn fingerprint(pack: &[u8]) -> String {
    let end = &pack[pack.len().saturating_sub(4 << 20)..];
    let h = end.iter().fold(0xcbf29ce484222325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3));
    format!("{}-{:016x}", pack.len(), h)
}

/// Unpacks into a folder on disk (an Android app, the first time it runs this version).
pub fn unpack_to(pack: &[u8], dir: &Path) -> Result<(), String> {
    for (name, bytes) in files(pack)? {
        let p = dir.join(&name);
        if let Some(parent) = p.parent() {
            gex_core::disk::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        gex_core::disk::write(&p, bytes).map_err(|e| format!("{}: {}", p.display(), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_changed_letter_changes_the_fingerprint() {
        use std::io::Write as _;
        // (Files kept as they are, and more of them than the part that's looked at.)
        let pack = |letter: u8| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            let mut script = vec![b'a'; 1000];
            script[777] = letter;
            z.start_file("main.jlb", o).unwrap();
            z.write_all(&script).unwrap();
            z.start_file("music.wav", o).unwrap();
            z.write_all(&vec![7; 5 << 20]).unwrap();
            z.finish().unwrap().into_inner()
        };
        assert_eq!(super::fingerprint(&pack(b'a')), super::fingerprint(&pack(b'a')));
        assert_ne!(super::fingerprint(&pack(b'a')), super::fingerprint(&pack(b'b')));
    }

    #[test]
    fn packs_and_unpacks_a_project() {
        let dir = std::env::temp_dir().join(format!("gex-pack-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(dir.join("art/.hidden")).unwrap();
        gex_core::disk::create_dir_all(dir.join(".git")).unwrap();
        gex_core::disk::write(dir.join("project.jproj"), "(name: \"Local\")").unwrap();
        gex_core::disk::write(dir.join("art/a.png"), [1, 2, 3]).unwrap();
        gex_core::disk::write(dir.join("main.jlb"), "PRINT(1)").unwrap();
        gex_core::disk::write(dir.join(".git/x"), "no").unwrap();
        let p = super::pack(&dir, "(name: \"Exported\")").unwrap();
        let mut f = super::files(&p).unwrap();
        f.sort();
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["art/a.png", "main.jlb", "project.jproj"]);
        assert_eq!(f[2].1, b"(name: \"Exported\")");
        let out = dir.join("out");
        super::unpack_to(&p, &out).unwrap();
        assert_eq!(gex_core::disk::read(out.join("art/a.png")).unwrap(), [1, 2, 3]);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
