//! Reading a game's Windows installer (`Name Setup.exe`: the game's program with the game
//! zipped on its end, made by gex_export::windows): what's in it, and unpacking it.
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

/// An installer's parts: the program's length (what's before the zip) and the zip's place and
/// length in the file. None for a program that isn't an installer.
pub fn find_setup(file: &Path) -> Option<(u64, u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = gex_core::disk::File::open(file).ok()?;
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
    let f = gex_core::disk::File::open(file).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(Slice {
        f,
        start: at,
        len,
        pos: 0,
    })
    .map_err(|e| e.to_string())?;
    let info: SetupInfo = {
        let mut s = String::new();
        std::io::Read::read_to_string(
            &mut z.by_name("setup.json").map_err(|e| e.to_string())?,
            &mut s,
        )
        .map_err(|e| e.to_string())?;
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
    f: gex_core::disk::File,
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
        self.f
            .seek(std::io::SeekFrom::Start(self.start + self.pos))?;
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
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "before the start",
            ));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}

/// Unpacks the installer's game into `dir` (its `game` folder), reporting progress (0..1).
pub fn unpack_game(
    z: &mut zip::ZipArchive<Slice>,
    dir: &Path,
    progress: &mut dyn FnMut(f32),
) -> Result<(), String> {
    let n = z.len();
    for i in 0..n {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        if !rel.starts_with("game") || f.is_dir() {
            continue;
        }
        let out = dir.join(rel);
        if let Some(p) = out.parent() {
            gex_core::disk::create_dir_all(p).map_err(|e| format!("{}: {}", p.display(), e))?;
        }
        let mut o =
            gex_core::disk::File::create(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        std::io::copy(&mut f, &mut o).map_err(|e| format!("{}: {}", out.display(), e))?;
        progress((i + 1) as f32 / n.max(1) as f32);
    }
    Ok(())
}
