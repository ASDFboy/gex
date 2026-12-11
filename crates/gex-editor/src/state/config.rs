//! GEX's settings folder, recent projects, the Android key and the shared Half-Life 2 mount.

use super::*;

/// The key exported Android apps are signed with: made once on this computer and kept (phones
/// only update an app with one signed by the same key).
pub fn android_key_file() -> PathBuf {
    config_dir().join("android-signing.pem")
}

/// Where the editor keeps its own settings (recent projects).
pub fn config_dir() -> PathBuf {
    // In a browser: the page's own files.
    if cfg!(target_arch = "wasm32") {
        return PathBuf::from("/gex/config");
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("gex")
}

/// The Half-Life 2 mount set on this computer, for every project: Some(Some(m)) mounted,
/// Some(None) turned off, None never set (projects keep their own).
pub fn shared_hl2() -> Option<Option<gex_core::project::MountConfig>> {
    let text = gex_core::disk::read_to_string(config_dir().join("hl2_mount.ron")).ok()?;
    ron::from_str(&text).ok()
}

pub fn set_shared_hl2(m: Option<&gex_core::project::MountConfig>) {
    let _ = gex_core::disk::create_dir_all(config_dir());
    if let Ok(text) = ron::to_string(&m) {
        let _ = gex_core::disk::write(config_dir().join("hl2_mount.ron"), text);
    }
}

/// Gives a project this computer's Half-Life 2 mount (or takes it away when it was turned
/// off), saving the project when that changes it. True if it changed.
pub fn apply_shared_hl2(p: &mut gex_core::project::Project) -> bool {
    let shared = shared_hl2();
    if shared.is_none() {
        // Never set on this computer: a project that has it mounted sets it for all.
        // (Only when it's there: a project from another computer names that computer's folder.)
        if let Some(m) = p.config.mounts.iter().find(|m| m.scheme == "hl2" && matches!(&m.kind, gex_core::project::MountKind::SourceGame { install, games } if install.fs_is_dir() && games.iter().all(|g| gex_assets::source::HL2_GAMES.contains(&g.as_str())))) {
            set_shared_hl2(Some(m));
        }
    }
    apply_hl2(p, shared)
}

pub(super) fn apply_hl2(p: &mut gex_core::project::Project, shared: Option<Option<gex_core::project::MountConfig>>) -> bool {
    let now: Vec<_> = p.config.mounts.iter().filter(|m| m.scheme == "hl2").cloned().collect();
    let Some(shared) = shared else { return false };
    let want: Vec<_> = shared.into_iter().collect();
    if now == want {
        return false;
    }
    p.config.mounts.retain(|m| m.scheme != "hl2");
    p.config.mounts.extend(want);
    let _ = p.save();
    true
}

pub fn recent_projects() -> Vec<PathBuf> {
    gex_core::disk::read_to_string(config_dir().join("recent.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(PathBuf::from)
        .filter(|p| p.join(gex_core::project::PROJECT_FILE).fs_is_file())
        .collect()
}

pub fn remember_project(dir: &Path) {
    let mut list = recent_projects();
    list.retain(|p| p != dir);
    list.insert(0, dir.to_path_buf());
    list.truncate(40);
    let _ = gex_core::disk::create_dir_all(config_dir());
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = gex_core::disk::write(config_dir().join("recent.txt"), text.join("\n"));
}

pub(super) fn write_recent(list: &[PathBuf]) {
    let _ = gex_core::disk::create_dir_all(config_dir());
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = gex_core::disk::write(config_dir().join("recent.txt"), text.join("\n"));
}

/// Takes a project off the launcher's list (its folder isn't touched).
pub fn forget_project(dir: &Path) {
    let mut list = recent_projects();
    list.retain(|p| p != dir);
    write_recent(&list);
}

/// A project's folder was renamed.
pub fn replace_project(old: &Path, new: &Path) {
    let list: Vec<PathBuf> = recent_projects().into_iter().map(|p| if p == old { new.to_path_buf() } else { p }).collect();
    // recent_projects drops folders that are gone; the new one exists by now.
    let mut list = list;
    if !list.iter().any(|p| p == new) {
        list.insert(0, new.to_path_buf());
    }
    write_recent(&list);
}
