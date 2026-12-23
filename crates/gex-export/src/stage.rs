//! A project copied as an exported game has it: every file but hidden ones (and the export's
//! own folder), the project file without mounts (an exported game reads only its own files),
//! and copies of the installed fonts it asks for by name, so it looks the same everywhere.

use gex_core::disk::PathExt as _;
use std::path::Path;

/// Copies `project` into `game_dir`, leaving out `skip` (where exports go). Returns the number
/// of files and any warnings.
pub fn stage_game(project: &gex_core::project::Project, game_dir: &Path, skip: &Path) -> Result<(usize, Vec<String>), String> {
    gex_core::disk::create_dir_all(game_dir).map_err(|e| format!("{}: {}", game_dir.display(), e))?;
    let mut warnings = Vec::new();
    let schemes: Vec<String> = project.config.mounts.iter().map(|m| format!("{}://", m.scheme)).collect();
    let skip = skip.canonicalize().unwrap_or(skip.to_path_buf());
    let mut stack = vec![project.dir.clone()];
    let mut files = 0;
    let mut texts = Vec::new();
    while let Some(dir) = stack.pop() {
        for e in gex_core::disk::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            let fname = e.file_name().to_string_lossy().into_owned();
            // (Earlier exports, wherever this one goes: they made the next one huge. Build leaves
            // these folders out too.)
            if dir == project.dir && matches!(fname.as_str(), "export" | "target") && p.fs_is_dir() {
                continue;
            }
            if fname.starts_with('.') || p.canonicalize().map(|c| c == skip || c.starts_with(&skip)).unwrap_or(false) {
                continue;
            }
            let rel = p.strip_prefix(&project.dir).unwrap().to_path_buf();
            if p.fs_is_dir() {
                stack.push(p);
                continue;
            }
            let out = game_dir.join(&rel);
            if let Some(parent) = out.parent() {
                gex_core::disk::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            files += 1;
            if fname == gex_core::project::PROJECT_FILE {
                let mut cfg = project.config.clone();
                cfg.mounts.clear();
                let text = ron::ser::to_string_pretty(&cfg, ron::ser::PrettyConfig::new().struct_names(false)).map_err(|e| e.to_string())?;
                gex_core::disk::write(&out, text).map_err(|e| e.to_string())?;
                continue;
            }
            // Text files are read for font names (and, in scripts, files from mounts).
            if e.metadata().is_ok_and(|m| m.len() < 4 << 20) && !is_binary_name(&fname) {
                if let Ok(text) = gex_core::disk::read_to_string(&p) {
                    if fname.ends_with(".jblueprint") || gex_core::neo::is_script(&fname) {
                        for s in &schemes {
                            if text.contains(s.as_str()) {
                                warnings.push(format!("{} uses files from {} (they aren't included, so they'll be missing)", rel.display(), s));
                            }
                        }
                    }
                    texts.push(text);
                }
            }
            gex_core::disk::copy(&p, &out).map_err(|e| format!("{}: {}", rel.display(), e))?;
        }
    }
    // Fonts asked for by name: the installed file goes in with the game.
    for (family, path) in gex_assets::text::fonts_named_in(&texts) {
        let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("ttf").to_lowercase();
        let rel = gex_assets::text::bundled_font_path(&family, &ext);
        let out = game_dir.join(rel.trim_start_matches("res://"));
        if out.fs_exists() {
            continue;
        }
        if let Some(parent) = out.parent() {
            gex_core::disk::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        gex_core::disk::copy(&path, &out).map_err(|e| format!("the font {}: {}", family, e))?;
        files += 1;
        warnings.push(format!(
            "included the font {} from this computer ({}), so the game looks the same everywhere. Check that its license lets you share it: fonts that come with Windows or macOS usually don't; free fonts (Google Fonts, for one) do.",
            family,
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    Ok((files, warnings))
}

#[cfg(test)]
mod tests {
    use gex_core::disk::PathExt as _;

    #[test]
    fn earlier_exports_are_left_out() {
        let dir = std::env::temp_dir().join(format!("gex-stage-test-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        for f in ["g/export/Game (web).zip", "g/art/export/a.txt", "g/project.jproj"] {
            gex_core::disk::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            gex_core::disk::write(dir.join(f), "()").unwrap();
        }
        let p = gex_core::project::Project::open(&dir.join("g")).unwrap();
        // To a folder that isn't the project's own export folder.
        super::stage_game(&p, &dir.join("out"), &dir.join("desktop")).unwrap();
        assert!(!dir.join("out/export").fs_exists() && dir.join("out/art/export/a.txt").fs_exists());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}

/// Files that are never text (not read for font names).
fn is_binary_name(f: &str) -> bool {
    let ext = f.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tga" | "ogg" | "mp3" | "wav" | "flac" | "opus" | "mp4" | "m4a" | "webm" | "ttf" | "otf" | "glb" | "gltf" | "bin" | "obj" | "fbx" | "vpk" | "vtf" | "mdl" | "zip" | "exe" | "dll" | "so" | "bc7"
    )
}
