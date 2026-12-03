//! A Windows installer for a game: `Name Setup.exe`, the game's own program (the GEX player
//! with the game's icon) carrying the game zipped on its end. Run, it sees what it carries and
//! installs instead of playing (see gex-player's install.rs): for this user only, so no
//! administrator is asked for, into `%LOCALAPPDATA%\Programs\<Name>`, with a Start menu
//! shortcut and an entry in Settings → Apps to uninstall it.
//!
//! The end of the file: the zip, its length (8 bytes, little-endian), then `GEXSETUP`.

use std::path::Path;

pub use gex_player::setup::*;

/// Makes the installer. `program`: the game's program (the player with its icon); `game`: the
/// game folder that goes next to it.
/// `icon`: the game's icon as a PNG, for the installer's window.
pub fn setup(program: &[u8], game: &Path, info: &SetupInfo, icon: &[u8], out: &Path) -> Result<(), String> {
    let tmp = out.with_extension("zip.part");
    let r = (|| {
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(|e| format!("{}: {}", tmp.display(), e))?));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        z.start_file("setup.json", opts).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut z, &serde_json::to_vec_pretty(info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        z.start_file("icon.png", opts).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut z, icon).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        crate::archive::list(game, game, &mut files)?;
        files.sort();
        for rel in files {
            z.start_file(format!("game/{}", rel), opts).map_err(|e| e.to_string())?;
            let mut f = std::fs::File::open(game.join(&rel)).map_err(|e| format!("{}: {}", rel, e))?;
            std::io::copy(&mut f, &mut z).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
        let zip_len = std::fs::metadata(&tmp).map_err(|e| e.to_string())?.len();
        let mut o = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| format!("{}: {}", out.display(), e))?);
        use std::io::Write;
        o.write_all(program).map_err(|e| e.to_string())?;
        std::io::copy(&mut std::fs::File::open(&tmp).map_err(|e| e.to_string())?, &mut o).map_err(|e| e.to_string())?;
        o.write_all(&zip_len.to_le_bytes()).map_err(|e| e.to_string())?;
        o.write_all(MAGIC).map_err(|e| e.to_string())?;
        o.flush().map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&tmp);
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn setup_round_trip() {
        let dir = std::env::temp_dir().join(format!("gex-setup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("game/sub")).unwrap();
        std::fs::write(dir.join("game/project.jproj"), "p").unwrap();
        std::fs::write(dir.join("game/sub/a.txt"), "aaa").unwrap();
        let info = super::SetupInfo { name: "Dash".into(), id: "gex.game.dash".into(), version: "1.0".into(), exe: "Dash.exe".into(), options: gex_core::project::InstallerOptions { license: "Be nice.".into(), ..Default::default() } };
        let out = dir.join("Dash Setup.exe");
        super::setup(b"MZprogram", &dir.join("game"), &info, b"png", &out).unwrap();
        let (program, _, _) = super::find_setup(&out).unwrap();
        assert_eq!(&std::fs::read(&out).unwrap()[..program as usize], b"MZprogram");
        let (got, mut z) = super::open_setup(&out).unwrap();
        assert_eq!(got, info);
        assert_eq!(super::setup_icon(&mut z).unwrap(), b"png");
        let inst = dir.join("installed");
        super::unpack_game(&mut z, &inst, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read_to_string(inst.join("game/sub/a.txt")).unwrap(), "aaa");
        assert!(super::find_setup(&dir.join("game/sub/a.txt")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn installs_and_uninstalls() {
        let dir = std::env::temp_dir().join(format!("gex-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("game")).unwrap();
        std::fs::write(dir.join("game/project.jproj"), "p").unwrap();
        let info = super::SetupInfo { name: "Dash".into(), id: "gex.game.dash".into(), version: "1.0.1".into(), exe: "Dash.exe".into(), options: Default::default() };
        let setup = dir.join("Dash Setup.exe");
        super::setup(b"MZthe program", &dir.join("game"), &info, b"png", &setup).unwrap();
        let to = dir.join("Programs/Dash");
        let exe = gex_player::install::install(&setup, &to, false, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZthe program");
        assert!(to.join("game/project.jproj").is_file() && to.join(gex_player::install::INSTALLED).is_file());
        // Installing again (an update) works over it.
        gex_player::install::install(&setup, &to, false, &mut |_| {}).unwrap();
        gex_player::install::uninstall(&to).unwrap();
        // (On Windows the folder goes a moment later, once nothing in it is running.)
        for _ in 0..100 {
            if !to.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!to.exists());
        // Into a folder that has other things in it (Documents, say): the game gets a folder of
        // its own there, and uninstalling takes only that.
        let docs = dir.join("Documents");
        std::fs::create_dir_all(docs.join("game")).unwrap();
        std::fs::write(docs.join("letter.txt"), "mine").unwrap();
        std::fs::write(docs.join("game/save.txt"), "mine too").unwrap();
        let exe = gex_player::install::install(&setup, &docs, false, &mut |_| {}).unwrap();
        assert_eq!(exe, docs.join("Dash/Dash.exe"));
        assert_eq!(std::fs::read_to_string(docs.join("game/save.txt")).unwrap(), "mine too");
        gex_player::install::uninstall(&docs.join("Dash")).unwrap();
        for _ in 0..100 {
            if !docs.join("Dash").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!docs.join("Dash").exists());
        assert!(docs.join("letter.txt").is_file() && docs.join("game/save.txt").is_file());
        // A file of the player's own put in the game's folder stays (and so does the folder).
        let to = dir.join("Programs/Dash2");
        gex_player::install::install(&setup, &to, false, &mut |_| {}).unwrap();
        std::fs::write(to.join("notes.txt"), "keep").unwrap();
        gex_player::install::uninstall(&to).unwrap();
        for _ in 0..100 {
            if !to.join("Dash.exe").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(to.join("notes.txt").is_file() && !to.join("game").exists() && !to.join("Dash.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
