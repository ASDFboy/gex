//! A Windows installer for a game: `Name Setup.exe`, the game's own program (the GEX player
//! with the game's icon) carrying the game zipped on its end. Run, it sees what it carries and
//! installs instead of playing (see the editor's install.rs): for this user only, so no
//! administrator is asked for, into `%LOCALAPPDATA%\Programs\<Name>`, with a Start menu
//! shortcut and an entry in Settings → Apps to uninstall it.
//!
//! The end of the file: the zip, its length (8 bytes, little-endian), then `GEXSETUP`.

use std::path::Path;

pub const MAGIC: &[u8; 8] = b"GEXSETUP";

/// What the installer shows and registers, kept in the zip as setup.json.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct SetupInfo {
    pub name: String,
    /// For the uninstall entry (gex.game.<name>).
    pub id: String,
    pub version: String,
    /// The program's file name in the install folder ("Name.exe").
    pub exe: String,
    /// The project's installer settings (older installers have none: the defaults).
    #[serde(default)]
    pub options: gex_core::project::InstallerOptions,
}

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

/// An installer's parts: the program's length (what's before the zip) and the zip's place and
/// length in the file. None for a program that isn't an installer.
pub fn find_setup(file: &Path) -> Option<(u64, u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(file).ok()?;
    let total = f.metadata().ok()?.len();
    if total < 16 {
        return None;
    }
    f.seek(SeekFrom::End(-16)).ok()?;
    let mut tail = [0u8; 16];
    f.read_exact(&mut tail).ok()?;
    if &tail[8..] != MAGIC {
        return None;
    }
    let zip_len = u64::from_le_bytes(tail[..8].try_into().unwrap());
    let program = total.checked_sub(16 + zip_len)?;
    Some((program, program, zip_len))
}

/// The installer's zip (setup.json and game/...).
pub fn open_setup(file: &Path) -> Result<(SetupInfo, zip::ZipArchive<Slice>), String> {
    let (_, at, len) = find_setup(file).ok_or("this program isn't an installer")?;
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(Slice { f, start: at, len, pos: 0 }).map_err(|e| e.to_string())?;
    let info: SetupInfo = {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("setup.json").map_err(|e| e.to_string())?, &mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| e.to_string())?
    };
    Ok((info, z))
}

/// The game's icon (a PNG) kept in an installer.
pub fn setup_icon(z: &mut zip::ZipArchive<Slice>) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name("icon.png").ok()?, &mut b).ok()?;
    Some(b)
}

/// Part of a file, read as a file of its own.
pub struct Slice {
    f: std::fs::File,
    start: u64,
    len: u64,
    pos: u64,
}

impl std::io::Read for Slice {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::Seek;
        let left = self.len.saturating_sub(self.pos) as usize;
        let n = buf.len().min(left);
        if n == 0 {
            return Ok(0);
        }
        self.f.seek(std::io::SeekFrom::Start(self.start + self.pos))?;
        let got = self.f.read(&mut buf[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}

impl std::io::Seek for Slice {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        let p = match to {
            std::io::SeekFrom::Start(p) => p as i64,
            std::io::SeekFrom::End(d) => self.len as i64 + d,
            std::io::SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if p < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "before the start"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

/// Unpacks the installer's game into `dir` (its `game` folder), reporting progress (0..1).
pub fn unpack_game(z: &mut zip::ZipArchive<Slice>, dir: &Path, progress: &mut dyn FnMut(f32)) -> Result<(), String> {
    let n = z.len();
    for i in 0..n {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else { continue };
        if !rel.starts_with("game") || f.is_dir() {
            continue;
        }
        let out = dir.join(rel);
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {}", p.display(), e))?;
        }
        let mut o = std::fs::File::create(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        std::io::copy(&mut f, &mut o).map_err(|e| format!("{}: {}", out.display(), e))?;
        progress((i + 1) as f32 / n.max(1) as f32);
    }
    Ok(())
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
}
