//! Backups: before GEX writes over a blueprint or script, the version on disk is kept, so an
//! earlier one can be put back (right-click it in Assets → Earlier versions). They're kept in
//! GEX's own folder on this computer, not in the project (so they're never synced or shipped),
//! the last KEEP of each file.

use gex_core::disk::PathExt as _;
use std::path::{Path, PathBuf};

/// How many earlier versions of each file are kept.
pub const KEEP: usize = 30;

/// The files backed up: blueprints and scripts (typed and neoScripts).
pub fn backed_up(res: &str) -> bool {
    res.ends_with(".jblueprint") || gex_core::neo::is_script(res)
}

/// Where a project's backups go: one folder per project (by where it is).
fn project_dir(project: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    project.to_string_lossy().hash(&mut h);
    let name: String = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ').collect();
    crate::state::config_dir().join("backups").join(format!("{} {:08x}", name.trim(), h.finish() as u32))
}

/// The folder for one file's backups.
fn file_dir(project: &Path, res: &str) -> PathBuf {
    let rel = res.trim_start_matches("res://").replace(['/', '\\', ':'], "~");
    project_dir(project).join(rel)
}

/// Keeps the file as it is on disk now, if it's about to be written with something else.
pub fn keep(project: &Path, res: &str, path: &Path, new: &[u8]) {
    // (A tutorial's project is thrown away at its end.)
    if !backed_up(res) || crate::tutorial::is_tutorial(project) {
        return;
    }
    let Ok(old) = gex_core::disk::read(path) else { return };
    if old == new || old.is_empty() {
        return;
    }
    let dir = file_dir(project, res);
    if gex_core::disk::create_dir_all(&dir).is_err() {
        return;
    }
    // Named by when it was replaced (sorts by time), never written over.
    let stamp = chrono_stamp();
    let mut f = dir.join(&stamp);
    let mut n = 2;
    while f.fs_exists() {
        f = dir.join(format!("{} ({})", stamp, n));
        n += 1;
    }
    if gex_core::disk::write(&f, &old).is_ok() {
        let mut all = versions(project, res);
        while all.len() > (crate::view_tools::prefs().backups_kept.max(1) as usize) {
            let (p, _) = all.remove(all.len() - 1);
            let _ = gex_core::disk::remove_file(p);
        }
    }
}

/// A file's earlier versions, newest first: (where, when as "2026-12-09 21:44:05").
pub fn versions(project: &Path, res: &str) -> Vec<(PathBuf, String)> {
    let mut v: Vec<(PathBuf, String)> = gex_core::disk::read_dir(file_dir(project, res))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().fs_is_file())
        .map(|e| (e.path(), e.file_name().to_string_lossy().replace('_', ":")))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

/// Local time as "YYYY-MM-DD HH_MM_SS" (file-name safe; shown with colons).
fn chrono_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H_%M_%S").to_string()
}

