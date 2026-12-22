//! Project file operations for the Assets panel: new folders, importing, renaming (fixing every
//! reference in blueprints and scripts) and deleting (into a hidden .trash folder, so it can be undone
//! by hand).

use gex_core::disk::PathExt as _;
use std::path::{Path, PathBuf};

use gex_core::project::Project;

/// Files a rename looks inside to fix references.
fn text_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in gex_core::disk::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" {
            continue;
        }
        if p.fs_is_dir() {
            text_files(&p, out);
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("jblueprint" | "jlb" | "neo" | "anim" | "sfx" | "jproj" | "txt" | "json" | "vmt")) {
            out.push(p);
        }
    }
}

/// A name that's safe as one path part.
pub fn check_name(name: &str) -> Result<&str, String> {
    let n = name.trim();
    if n.is_empty() || n == "." || n == ".." || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) || n.starts_with('.') {
        return Err(format!("{:?} can't be used as a file name", name));
    }
    Ok(n)
}

fn join_res(dir: &str, name: &str) -> String {
    if dir.ends_with("://") {
        format!("{}{}", dir, name)
    } else {
        format!("{}/{}", dir.trim_end_matches('/'), name)
    }
}

pub fn new_folder(p: &Project, dir: &str, name: &str) -> Result<String, String> {
    let res = join_res(dir, check_name(name)?);
    let path = p.res_to_path(&res).ok_or("not a project folder")?;
    if path.fs_exists() {
        return Err(format!("{} already exists", res));
    }
    gex_core::disk::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(res)
}

/// A file in `dir` called `name`, or `name_2`, `name_3`... if that's taken. A blueprint's
/// name is kept free in the whole project (blueprints go by their names, with no folder).
pub fn free_name(p: &Project, dir: &str, name: &str) -> Option<String> {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{}", e)),
        _ => (name.to_string(), String::new()),
    };
    let blueprints = if ext == ".jblueprint" { blueprint_names(p) } else { Vec::new() };
    (1..10000)
        .map(|i| if i == 1 { join_res(dir, name) } else { join_res(dir, &format!("{}_{}{}", stem, i, ext)) })
        .find(|r| p.res_to_path(r).is_some_and(|x| !x.fs_exists()) && !blueprints.iter().any(|(n, _)| n.eq_ignore_ascii_case(blueprint_name(r))))
}

/// A blueprint's name: its file's, without the folder or ".jblueprint".
pub fn blueprint_name(res: &str) -> &str {
    let file = res.rsplit('/').next().unwrap_or(res);
    file.strip_suffix(".jblueprint").unwrap_or(file)
}

/// Every blueprint in the project: (name, res:// path).
pub fn blueprint_names(p: &Project) -> Vec<(String, String)> {
    blueprint_files(p).into_iter().filter_map(|f| p.path_to_res(&f)).map(|r| (blueprint_name(&r).to_string(), r)).collect()
}

/// Another blueprint already called `name` (no two blueprints share a name): its path.
pub fn blueprint_name_taken(p: &Project, name: &str, except: &str) -> Option<String> {
    blueprint_names(p).into_iter().find(|(n, r)| n.eq_ignore_ascii_case(name) && r != except).map(|(_, r)| r)
}

/// Copies files (and folders) from anywhere on disk into a project folder. Gives the new paths.
pub fn import(p: &Project, dir: &str, files: &[PathBuf]) -> Result<Vec<String>, String> {
    let mut made = Vec::new();
    if let Some(d) = p.res_to_path(dir) {
        let _ = gex_core::disk::create_dir_all(d);
    }
    for f in files {
        let name = f.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
        // An asset pack's .zip is unpacked into a folder of its name.
        if f.fs_is_file() && name.to_lowercase().ends_with(".zip") {
            let res = free_name(p, dir, &name[..name.len() - 4]).ok_or("no free name")?;
            let to = p.res_to_path(&res).ok_or("not a project folder")?;
            if let Err(e) = unzip(f, &to) {
                let _ = gex_core::disk::remove_dir_all(&to);
                return Err(format!("{}: {}", f.display(), e));
            }
            made.push(res);
            continue;
        }
        let res = free_name(p, dir, &name).ok_or("no free name")?;
        let to = p.res_to_path(&res).ok_or("not a project folder")?;
        if to.starts_with(f) {
            return Err("can't copy a folder into itself".into());
        }
        copy_all(f, &to).map_err(|e| format!("{}: {}", f.display(), e))?;
        made.push(res);
    }
    Ok(made)
}

/// Unpacks a .zip into a folder; entries that would land outside it are skipped. A single
/// top folder inside (as most packs have) is unwrapped, so files aren't a folder deeper.
pub fn unzip(zip: &Path, to: &Path) -> Result<(), String> {
    let f = gex_core::disk::File::open(zip).map_err(|e| e.to_string())?;
    let mut a = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| format!("not a zip file ({})", e))?;
    let names: Vec<PathBuf> = (0..a.len()).filter_map(|i| a.by_index(i).ok().and_then(|e| e.enclosed_name())).collect();
    let first = |p: &PathBuf| p.components().next().map(|c| c.as_os_str().to_owned());
    let top = names.first().and_then(first).filter(|t| names.iter().all(|n| first(n).as_ref() == Some(t) && n.components().count() > 1 || n.as_os_str() == t.as_os_str()) && names.iter().any(|n| n.components().count() > 1));
    gex_core::disk::create_dir_all(to).map_err(|e| e.to_string())?;
    for i in 0..a.len() {
        let mut e = a.by_index(i).map_err(|e| e.to_string())?;
        let Some(mut rel) = e.enclosed_name() else { continue };
        if let Some(t) = &top {
            rel = rel.strip_prefix(t).map(Path::to_path_buf).unwrap_or(rel);
        }
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = to.join(&rel);
        if e.is_dir() {
            gex_core::disk::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(d) = out.parent() {
            gex_core::disk::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut w = gex_core::disk::File::create(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        std::io::copy(&mut e, &mut w).map_err(|e| format!("{}: {}", out.display(), e))?;
    }
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.fs_is_dir() {
        gex_core::disk::create_dir_all(to)?;
        for e in gex_core::disk::read_dir(from)?.flatten() {
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(d) = to.parent() {
            gex_core::disk::create_dir_all(d)?;
        }
        gex_core::disk::copy(from, to).map(|_| ())
    }
}

/// Swaps `old` for `new` where it's a whole path (or the start of one, for folders) inside quotes.
pub fn replace_ref(text: &str, old: &str, new: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(i) = rest.find(old) {
        let after = &rest[i + old.len()..];
        // (JLB text can be in single quotes too.)
        let quote = rest[..i].chars().last().filter(|c| matches!(c, '"' | '\''));
        let starts = quote.is_some();
        let ends = quote.is_some_and(|q| after.starts_with(q)) || after.starts_with('/');
        out.push_str(&rest[..i]);
        if ends && starts {
            out.push_str(new);
            changed = true;
        } else {
            out.push_str(old);
        }
        rest = after;
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// Renames a file or folder and fixes every `"res://..."` that pointed at it in the project's
/// blueprints, scripts and settings. Gives the new path and the files it fixed.
pub fn rename(p: &Project, old: &str, new_name: &str) -> Result<(String, Vec<String>), String> {
    let from = p.res_to_path(old).ok_or("not a project file")?;
    if !from.fs_exists() {
        return Err(format!("{} doesn't exist", old));
    }
    // A whole res:// path moves it; a bare name renames it where it is.
    let new = if new_name.starts_with("res://") {
        check_name(new_name.rsplit('/').next().unwrap_or(""))?;
        if new_name == old || new_name.starts_with(&format!("{}/", old)) {
            return Err("a folder can't go inside itself".into());
        }
        new_name.to_string()
    } else {
        let parent = old.rsplit_once('/').map(|(d, _)| d.to_string()).filter(|d| d.contains("://") && !d.ends_with(':')).unwrap_or_else(|| "res://".into());
        join_res(&parent, check_name(new_name)?)
    };
    let to = p.res_to_path(&new).ok_or("not a project path")?;
    if to.fs_exists() {
        return Err(format!("{} already exists", new));
    }
    if new.ends_with(".jblueprint") {
        if let Some(other) = blueprint_name_taken(p, blueprint_name(&new), old) {
            return Err(format!("there's already a blueprint called {} ({}): blueprints need names of their own", blueprint_name(&new), other));
        }
    }
    gex_core::disk::rename(&from, &to).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    text_files(&p.dir, &mut files);
    let mut fixed = Vec::new();
    for f in files {
        let Ok(text) = gex_core::disk::read_to_string(&f) else { continue };
        if let Some(t) = replace_ref(&text, old, &new) {
            if gex_core::disk::write(&f, t).is_ok() {
                fixed.push(p.path_to_res(&f).unwrap_or_default());
            }
        }
    }
    Ok((new, fixed))
}

/// The project's blueprint files and scripts that mention this path.
pub fn users(p: &Project, res: &str) -> Vec<String> {
    let mut files = Vec::new();
    text_files(&p.dir, &mut files);
    files.into_iter().filter(|f| gex_core::disk::read_to_string(f).is_ok_and(|t| t.contains(res))).filter_map(|f| p.path_to_res(&f)).filter(|r| r != res && !r.starts_with(&format!("{}/", res))).collect()
}

/// The project's blueprint files (not hidden ones).
pub fn blueprint_files(p: &Project) -> Vec<PathBuf> {
    let mut files = Vec::new();
    text_files(&p.dir, &mut files);
    files.retain(|f| f.extension().is_some_and(|e| e == "jblueprint"));
    files
}

/// Moves a file or folder into the project's hidden `.trash` folder (not shown in the editor,
/// never exported). Gives where it went on disk.
pub fn trash(p: &Project, res: &str) -> Result<PathBuf, String> {
    let from = p.res_to_path(res).ok_or("not a project file")?;
    if from == p.dir {
        return Err("that's the whole project".into());
    }
    if !from.fs_exists() {
        return Err(format!("{} doesn't exist", res));
    }
    let stamp = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let rel = res.trim_start_matches("res://");
    let to = p.dir.join(".trash").join(stamp.to_string()).join(rel);
    gex_core::disk::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
    gex_core::disk::rename(&from, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Opens a folder in the system's file manager.
/// Opens a file in the program this computer opens it with.
pub fn open_with_system(path: &Path) {
    // A browser can't open files on the computer: it downloads the file.
    #[cfg(target_arch = "wasm32")]
    download(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

pub fn reveal(path: &Path) {
    let dir = if path.fs_is_dir() { path.to_path_buf() } else { path.parent().map(Path::to_path_buf).unwrap_or_default() };
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    // A browser has no file manager: it downloads the folder as a .zip instead.
    #[cfg(target_arch = "wasm32")]
    download(&dir);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

/// In a browser: a file downloads as itself, a folder as a .zip.
#[cfg(target_arch = "wasm32")]
fn download(path: &Path) {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "files".into());
    let r = if path.fs_is_dir() {
        crate::web::download_folder(path, &name)
    } else {
        gex_core::disk::read(path).map(|b| crate::web::download(&name, &b)).map_err(|e| e.to_string())
    };
    if let Err(e) = r {
        log::warn!("download {}: {}", path.display(), e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_only_whole_paths() {
        let t = r#"scripts: ["res://scripts/a.jlb", "res://scripts/ab.jlb"], x: "res://scripts/a.jlbx""#;
        assert_eq!(replace_ref(t, "res://scripts/a.jlb", "res://scripts/b.jlb").unwrap(), r#"scripts: ["res://scripts/b.jlb", "res://scripts/ab.jlb"], x: "res://scripts/a.jlbx""#);
        // Folders: anything under them.
        let t = r#"Res("res://art/hero.png") Res("res://artwork/x.png")"#;
        assert_eq!(replace_ref(t, "res://art", "res://gfx").unwrap(), r#"Res("res://gfx/hero.png") Res("res://artwork/x.png")"#);
        assert!(replace_ref("nothing here", "res://a", "res://b").is_none());
    }

    #[test]
    fn zips_unpack_safely() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("gex-unzip-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(&dir).unwrap();
        let make = |name: &str, entries: &[&str]| {
            let p = dir.join(name);
            let mut z = zip::ZipWriter::new(gex_core::disk::File::create(&p).unwrap());
            for e in entries {
                z.start_file(*e, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"x").unwrap();
            }
            z.finish().unwrap();
            p
        };
        // One top folder is unwrapped.
        unzip(&make("a.zip", &["pack/a.png", "pack/sub/b.png"]), &dir.join("a")).unwrap();
        assert!(dir.join("a/a.png").fs_exists() && dir.join("a/sub/b.png").fs_exists());
        // Loose files stay as they are; a single loose file too.
        unzip(&make("b.zip", &["x.png", "y/z.png"]), &dir.join("b")).unwrap();
        assert!(dir.join("b/x.png").fs_exists() && dir.join("b/y/z.png").fs_exists());
        unzip(&make("c.zip", &["only.png"]), &dir.join("c")).unwrap();
        assert!(dir.join("c/only.png").fs_exists());
        // Nothing escapes.
        unzip(&make("d.zip", &["../escape.png", "ok.png"]), &dir.join("d")).unwrap();
        assert!(!dir.join("escape.png").fs_exists() && dir.join("d/ok.png").fs_exists());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    #[test]
    fn blueprint_names_are_unique() {
        let dir = std::env::temp_dir().join(format!("gex-bp-names-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        gex_core::disk::create_dir_all(dir.join("blueprints/enemies")).unwrap();
        // Another folder doesn't make the name free.
        assert!(rename(&p, "res://blueprints/coin.jblueprint", "menu.jblueprint").is_err());
        assert!(rename(&p, "res://blueprints/coin.jblueprint", "res://blueprints/enemies/MENU.jblueprint").unwrap_err().contains("already a blueprint called MENU"));
        assert_eq!(free_name(&p, "res://blueprints/enemies", "coin.jblueprint").as_deref(), Some("res://blueprints/enemies/coin_2.jblueprint"));
        // Moving a blueprint keeps its own name.
        assert!(rename(&p, "res://blueprints/coin.jblueprint", "res://blueprints/enemies/coin.jblueprint").is_ok());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    #[test]
    fn copy_a_builtin_into_the_project() {
        let dir = std::env::temp_dir().join(format!("gex-copy-builtin-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(p);
        st.copy_builtin("gex://shapes/red/star.png");
        assert_eq!(st.asset_selected.as_deref(), Some("res://assets/placeholders/shapes/red/star.png"));
        assert!(dir.join("assets/placeholders/shapes/red/star.png").fs_is_file());
        // A second copy doesn't overwrite the first.
        st.copy_builtin("gex://shapes/red/star.png");
        assert_eq!(st.asset_selected.as_deref(), Some("res://assets/placeholders/shapes/red/star_2.png"));
        st.undo_file_op();
        assert!(!dir.join("assets/placeholders/shapes/red/star_2.png").fs_exists());
    }

    #[test]
    fn deleting_takes_uses_out_and_moving_keeps_them() {
        let dir = std::env::temp_dir().join(format!("gex-forget-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(p);
        let main = gex_core::disk::read_to_string(dir.join("blueprints/main.jblueprint")).unwrap();
        assert!(main.contains("res://scripts/player.jlb"));
        // Moving into a new folder: the blueprint follows.
        let folder = st.new_folder("res://").unwrap();
        let moved = st.move_asset("res://scripts/player.jlb", &folder).unwrap();
        assert_eq!(moved, format!("{}/player.jlb", folder));
        // Deleting: the open blueprint loses the script (undoable there), and so do files on disk.
        st.delete_asset(&moved).unwrap();
        assert!(!st.tree.objects.iter().any(|(_, n)| n.scripts.iter().any(|s| s.contains("player.jlb"))));
        st.save_all();
        assert!(!gex_core::disk::read_to_string(dir.join("blueprints/main.jblueprint")).unwrap().contains("player.jlb"));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    #[test]
    fn rename_import_trash() {
        let dir = std::env::temp_dir().join(format!("gex-files-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        let (new, fixed) = rename(&p, "res://scripts/player.jlb", "hero_moves.jlb").unwrap();
        assert_eq!(new, "res://scripts/hero_moves.jlb");
        assert!(fixed.contains(&"res://blueprints/main.jblueprint".to_string()), "{:?}", fixed);
        let main = gex_core::disk::read_to_string(dir.join("blueprints/main.jblueprint")).unwrap();
        assert!(main.contains("res://scripts/hero_moves.jlb") && !main.contains("res://scripts/player.jlb"));
        // A folder rename fixes everything under it, and the game still loads.
        rename(&p, "res://assets", "art").unwrap();
        assert!(gex_core::disk::read_to_string(dir.join("blueprints/platformer.jblueprint")).unwrap().contains("res://art/tiles.png"));
        let tree = gex_core::blueprint::load(&gex_core::disk::read_to_string(dir.join("blueprints/main.jblueprint")).unwrap(), &|r: &str| p.read_text(r)).unwrap();
        assert!(tree.find_path(None, "Level/Player").is_some());
        // Import copies, picking a free name.
        let ext = dir.join("outside.txt");
        gex_core::disk::write(&ext, "hi").unwrap();
        let made = import(&p, "res://art", &[ext.clone(), ext.clone()]).unwrap();
        assert_eq!(made, vec!["res://art/outside.txt".to_string(), "res://art/outside_2.txt".to_string()]);
        assert!(new_folder(&p, "res://", "levels").is_ok());
        assert!(new_folder(&p, "res://", "../escape").is_err());
        // Trash moves it out of sight but keeps it.
        let gone = trash(&p, "res://art/outside.txt").unwrap();
        assert!(gone.fs_is_file() && !dir.join("art/outside.txt").fs_exists());
        assert!(trash(&p, "res://").is_err());
    }

    #[test]
    fn editor_follows_a_rename() {
        let dir = std::env::temp_dir().join(format!("gex-files-st-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(Project::open(&dir).unwrap());
        st.open_blueprint("res://blueprints/main.jblueprint");
        st.open_script("res://scripts/player.jlb", None);
        assert!(!st.blueprint_dirty());
        st.rename_asset("res://scripts", "code").unwrap();
        let player = st.tree.find_path(None, "Level/Player").unwrap();
        assert_eq!(st.tree.objects[player].scripts, vec!["res://code/player.jlb".to_string()]);
        assert!(st.scripts.contains_key("res://code/player.jlb"));
        assert!(!st.blueprint_dirty(), "the open blueprint matches the fixed file");
        st.delete_asset("res://code/player.jlb").unwrap();
        assert!(!st.scripts.contains_key("res://code/player.jlb"));
        // Undo: the delete, then the rename, then a new script.
        st.undo_file_op();
        assert!(dir.join("code/player.jlb").fs_exists(), "put back from the trash");
        st.undo_file_op();
        assert!(dir.join("scripts/player.jlb").fs_exists() && !dir.join("code").fs_exists());
        let player = st.tree.find_path(None, "Level/Player").unwrap();
        assert_eq!(st.tree.objects[player].scripts, vec!["res://scripts/player.jlb".to_string()]);
        assert!(gex_core::disk::read_to_string(dir.join("blueprints/main.jblueprint")).unwrap().contains("res://scripts/player.jlb"));
        assert!(st.file_undo.is_empty());
        // Deleting the blueprint being edited closes it.
        st.delete_asset("res://blueprints/main.jblueprint").unwrap();
        assert!(st.blueprint_res.as_deref() != Some("res://blueprints/main.jblueprint") && st.tree.root.is_some());
        st.undo_file_op();
        let made = st.new_script_file("res://scripts", false).unwrap();
        assert!(st.project.res_to_path(&made).unwrap().fs_exists());
        st.undo_file_op();
        assert!(!st.project.res_to_path(&made).unwrap().fs_exists());
    }
}
