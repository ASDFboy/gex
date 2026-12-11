//! An iPhone/iPad app (.ipa), not signed: the GEX player app (built by GitHub on a Mac) with the
//! game's files in it, its name and icon. Phones only run signed apps: sign it with your Apple
//! ID (free tools like Sideloadly or AltStore do it; free signing lasts 7 days) or a paid Apple
//! Developer account.

use gex_core::disk::PathExt as _;
use std::io::Write;
use std::path::Path;

/// `player`: the player app's folder (GEX.app, with its Info.plist and program).
pub fn export(dest: &Path, player: &Path, game: &crate::Game) -> Result<(), String> {
    let f = gex_core::disk::File::create(dest).map_err(|e| format!("{}: {}", dest.display(), e))?;
    let mut zip = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(0o644);
    let exe = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).unix_permissions(0o755);
    let app = "Payload/GEX.app";
    let mut stack = vec![player.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in gex_core::disk::read_dir(&d).map_err(|e| format!("the iOS player: {}", e))?.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(player).unwrap().to_string_lossy().replace('\\', "/");
            if p.fs_is_dir() {
                stack.push(p);
                continue;
            }
            // The game's own name and id; its icon below; its program is runnable.
            let bytes = if rel == "Info.plist" {
                info_plist(&gex_core::disk::read_to_string(&p).map_err(|e| e.to_string())?, game).into_bytes()
            } else if rel.starts_with("AppIcon") && rel.ends_with(".png") {
                game.icon_png(icon_size(&rel), &[])
            } else {
                gex_core::disk::read(&p).map_err(|e| e.to_string())?
            };
            zip.start_file(format!("{}/{}", app, rel), if rel == "gex-ios" { exe } else { opts }).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    zip.start_file(format!("{}/{}", app, gex_player::pack::FILE), opts).map_err(|e| e.to_string())?;
    zip.write_all(&game.pack).map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// AppIcon60x60@2x.png → 120.
fn icon_size(name: &str) -> u32 {
    let n = name.trim_start_matches("AppIcon").trim_end_matches(".png");
    let (base, scale) = n.split_once('@').unwrap_or((n, "1x"));
    let side: f32 = base.split('x').next().and_then(|s| s.parse().ok()).unwrap_or(60.0);
    let k: f32 = scale.trim_end_matches('x').parse().unwrap_or(1.0);
    (side * k).round() as u32
}

/// The player's Info.plist with the game's name and id put in.
fn info_plist(template: &str, game: &crate::Game) -> String {
    let name = game.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let orient = if game.landscape {
        "<string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string>"
    } else {
        "<string>UIInterfaceOrientationPortrait</string>"
    };
    template.replace("GEX_GAME_NAME", &name).replace("GEX_GAME_ID", &game.app_id()).replace("<!--GEX_ORIENTATIONS-->", orient)
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_sizes() {
        assert_eq!(super::icon_size("AppIcon60x60@2x.png"), 120);
        assert_eq!(super::icon_size("AppIcon76x76@2x.png"), 152);
        assert_eq!(super::icon_size("AppIcon83.5x83.5@2x.png"), 167);
    }
}
