//! Exporting a game. For Windows or Linux: the GEX player (renamed after the game, with the
//! project's icon on Windows) next to a copy of the project. For the web and Android: the player
//! built for it with the game packed inside (gex-export). (No macOS or iOS exports: the owner
//! dropped them, and their players aren't built.)
//!
//! A desktop game's program is gex-game, the player alone (a fraction of the editor's size):
//! for this computer, the one next to GEX (the editor itself when there's none). Players are
//! also looked for in a `players` folder next to the editor (`gex-game-windows.exe`,
//! `gex-game-linux`), then among the ones downloaded before. Whatever is found next to GEX is
//! only used when it was built from this same version (`gex_player::built_from`): GEX updates
//! itself but not those files, and an old player doesn't know the newer commands; otherwise they're downloaded once, for this version of GEX, from
//! its GitHub release (checked against the release's SHA256SUMS) and kept.

use gex_core::disk::PathExt as _;
use std::path::{Path, PathBuf};

pub use gex_player::program_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    Web,
    Android,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_arch = "wasm32") {
            Platform::Web
        } else {
            Platform::Linux
        }
    }
    pub const ALL: [Platform; 4] = [Platform::Windows, Platform::Linux, Platform::Web, Platform::Android];
    pub fn label(self) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::Linux => "Linux",
            Platform::Web => "Web",
            Platform::Android => "Android",
        }
    }
    /// The release file with this system's player.
    pub fn asset(self) -> &'static str {
        match self {
            Platform::Windows => "gex-windows.exe",
            Platform::Linux => "gex-linux",
            Platform::Web => "gex-web.zip",
            Platform::Android => "gex-android.zip",
        }
    }
    /// The release file with this system's game program alone (gex-game), for desktops.
    pub fn game_asset(self) -> Option<&'static str> {
        match self {
            Platform::Windows => Some("gex-game-windows.exe"),
            Platform::Linux => Some("gex-game-linux"),
            _ => None,
        }
    }
    /// A program next to a game folder (Windows, Linux), not a packed game.
    pub fn is_desktop(self) -> bool {
        matches!(self, Platform::Windows | Platform::Linux)
    }
    /// A name for it in commands (`gex --export`): windows, linux, web, android.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn word(self) -> &'static str {
        match self {
            Platform::Windows => "windows",
            Platform::Linux => "linux",
            Platform::Web => "web",
            Platform::Android => "android",
        }
    }
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn from_word(w: &str) -> Option<Platform> {
        Platform::ALL.into_iter().find(|p| p.word() == w.to_lowercase())
    }
}

/// What an export is: installed on the computer or phone, or played from where it's unpacked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    /// Installs the game like any app: Windows setup, a Linux .deb, an installable web
    /// app, an Android .apk.
    Installer,
    /// Unzip and play, nothing installed: a .zip with the program and the game (and on the web,
    /// a plain page).
    Portable,
    /// For an app store (Google Play's .aab).
    Store,
}

impl Kind {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn word(self) -> &'static str {
        match self {
            Kind::Installer => "installer",
            Kind::Portable => "portable",
            Kind::Store => "store",
        }
    }
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn from_word(w: &str) -> Option<Kind> {
        [Kind::Installer, Kind::Portable, Kind::Store].into_iter().find(|k| k.word() == w.to_lowercase())
    }
    /// Its name in the export window, for `p`.
    pub fn label(self, p: Platform) -> &'static str {
        match (p, self) {
            (Platform::Windows, Kind::Installer) => "Installer (Setup.exe)",
            (Platform::Linux, Kind::Installer) => "Package to install (.deb)",
            (Platform::Web, Kind::Installer) => "Installable web app (.zip)",
            (Platform::Web, Kind::Portable) => "Web page (.zip)",
            (Platform::Android, Kind::Installer) => "App (.apk)",
            (Platform::Android, Kind::Store) => "Google Play bundle (.aab)",
            (_, Kind::Portable) => "Portable (.zip)",
            (_, Kind::Store) => "Store bundle",
        }
    }
    /// What it does, for the export window.
    pub fn note(self, p: Platform) -> &'static str {
        match (p, self) {
            (Platform::Windows, Kind::Installer) => "Installs the game for whoever runs it (no administrator needed): a Start menu shortcut, and an entry in Settings → Apps to uninstall it.",
            (Platform::Windows, _) => "Unzip it anywhere (a USB stick too) and run the program: nothing is installed.",
            (Platform::Linux, Kind::Installer) => "For Ubuntu, Debian, Mint and the like: the software manager (or sudo apt install ./file.deb) installs it with a menu entry, and removes it.",
            (Platform::Linux, _) => "Unzip it anywhere and run the program: nothing is installed.",
            (Platform::Web, Kind::Installer) => "A web page that browsers (Chrome, Edge, Safari) also offer to install as an app with its own window and icon, playing without the internet.",
            (Platform::Web, _) => "A web page: upload the .zip to itch.io as an HTML game, or its files to any web server.",
            (Platform::Android, Kind::Installer) => "Installs on phones and tablets straight from the file. (Android has no apps that run without installing.)",
            (Platform::Android, _) => "What Google Play takes: upload it in Play Console, which makes the apps for each phone.",
        }
    }
}

/// The kinds of export each platform has, the usual one first.
pub fn kinds(p: Platform) -> Vec<Kind> {
    match p {
        Platform::Windows | Platform::Linux | Platform::Web => vec![Kind::Installer, Kind::Portable],
        Platform::Android => vec![Kind::Installer, Kind::Store],
    }
}

/// Where downloaded players are kept, one folder per GEX version.
pub fn players_dir() -> PathBuf {
    crate::state::config_dir().join("players").join(crate::update::VERSION)
}

/// The player for `p`, if it's already here: gex-game next to GEX (for its own system), one in
/// a `players` folder next to GEX, or one downloaded before. A file for desktop systems, a folder
/// for the others.
pub fn local_player(p: Platform) -> Option<PathBuf> {
    // (A browser has no program file: only players downloaded before.)
    let exe = std::env::current_exe().ok();
    player_among(p, exe.as_deref().and_then(Path::parent), &players_dir())
}

/// `local_player`, with GEX in `here` and downloaded players in `downloaded`.
fn player_among(p: Platform, here: Option<&Path>, downloaded: &Path) -> Option<PathBuf> {
    if let Some(here) = here {
        let own = (p == Platform::current()).then(|| here.join(if cfg!(windows) { "gex-game.exe" } else { "gex-game" }));
        let beside = p.game_asset().into_iter().chain(p.is_desktop().then_some(p.asset())).map(|a| here.join("players").join(a));
        // Only this version's: an update replaces GEX, not these.
        if let Some(f) = own.into_iter().chain(beside).find(|f| f.fs_is_file() && this_version(f)) {
            return Some(f);
        }
    }
    if let Some(f) = p.game_asset().map(|a| downloaded.join(a)).filter(|f| f.fs_is_file()) {
        return Some(f);
    }
    let f = downloaded.join(p.asset().trim_end_matches(".zip"));
    let ready = if p.is_desktop() { f.fs_is_file() } else { f.join(READY).fs_is_file() };
    ready.then_some(f)
}

/// Whether the player program `f` was built from this version of GEX. (Read once for each file
/// as it is: the export window asks every frame.)
fn this_version(f: &Path) -> bool {
    type Seen = std::collections::HashMap<PathBuf, (u64, Option<std::time::SystemTime>, bool)>;
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let Ok(m) = gex_core::disk::metadata(f) else { return false };
    let is = (m.len(), m.modified().ok());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let seen = seen.get_or_insert_with(Default::default);
    if let Some((len, at, ok)) = seen.get(f) {
        if (*len, *at) == is {
            return *ok;
        }
    }
    let ok = gex_core::disk::read(f).is_ok_and(|b| gex_player::built_from(&b, crate::update::VERSION));
    if !ok {
        log::warn!(target: "gex", "{} is from another version of GEX, so exports don't use it", f.display());
    }
    seen.insert(f.to_path_buf(), (is.0, is.1, ok));
    ok
}

/// Marks an unpacked player folder as complete.
const READY: &str = ".ready";

/// Downloads the player for `p` (for this version of GEX), checks it and keeps it. Slow: run it
/// off the UI thread.
pub fn download_player(p: Platform) -> Result<PathBuf, String> {
    // Offline (or a GEX that isn't released): this computer's games can still be made with the
    // editor itself as their program, as before gex-game.
    let r = fetch_player(p);
    if let (Err(e), true) = (&r, p == Platform::current()) {
        if let Ok(exe) = std::env::current_exe() {
            log::warn!(target: "gex", "{}; using GEX itself as the game's program", e);
            return Ok(exe);
        }
    }
    r
}

fn fetch_player(p: Platform) -> Result<PathBuf, String> {
    let dir = players_dir();
    gex_core::disk::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let base = format!("https://github.com/{}/releases/download/v{}/", crate::update::REPO, crate::update::VERSION);
    let fail = |e: String| format!("couldn't get the {} player for GEX {}: {}", p.label(), crate::update::VERSION, e);
    let sums_file = dir.join("SHA256SUMS.part");
    crate::update::download(&format!("{}SHA256SUMS", base), &sums_file, 64 << 10).map_err(fail)?;
    let sums = gex_core::disk::read_to_string(&sums_file).unwrap_or_default();
    let _ = gex_core::disk::remove_file(&sums_file);
    // A desktop game's program alone (gex-game) when the release has it, else the whole of GEX.
    let asset = p.game_asset().filter(|a| crate::update::listed_sum(&sums, a).is_some()).unwrap_or(p.asset());
    let want = crate::update::listed_sum(&sums, asset).ok_or_else(|| fail(format!("this release has no {} player", p.label())))?;
    let part = dir.join(format!("{}.part", asset));
    crate::update::download(&format!("{}{}", base, asset), &part, 1 << 30).map_err(fail)?;
    let got = crate::update::sha256_file(&part)?;
    if got != want {
        let _ = gex_core::disk::remove_file(&part);
        return Err(fail("the download doesn't match the release's checksum".into()));
    }
    let out = dir.join(asset.trim_end_matches(".zip"));
    if p.is_desktop() {
        gex_core::disk::rename(&part, &out).map_err(|e| e.to_string())?;
    } else {
        let bytes = gex_core::disk::read(&part).map_err(|e| e.to_string())?;
        let _ = gex_core::disk::remove_file(&part);
        let _ = gex_core::disk::remove_dir_all(&out);
        gex_player::pack::unpack_to(&bytes, &out).map_err(fail)?;
        gex_core::disk::write(out.join(READY), "").map_err(|e| e.to_string())?;
    }
    // Older versions' players aren't needed any more.
    if let Some(all) = dir.parent() {
        for e in gex_core::disk::read_dir(all).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy() != crate::update::VERSION {
                let _ = gex_core::disk::remove_dir_all(e.path());
            }
        }
    }
    Ok(out)
}

/// Puts an icon into a Windows program (as its main icon, the one Explorer shows).
pub fn set_exe_icon(exe: &[u8], rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).ok_or("the icon's pixels don't match its size")?;
    // Square it (icons are square) by padding with transparency.
    let side = w.max(h);
    let mut sq = image::RgbaImage::new(side, side);
    image::imageops::overlay(&mut sq, &img, ((side - w) / 2) as i64, ((side - h) / 2) as i64);
    let dynimg = image::DynamicImage::ImageRgba8(sq);
    let mut pe = editpe::Image::parse(exe).map_err(|e| format!("reading the Windows player: {}", e))?;
    let mut res = pe.resource_directory().cloned().unwrap_or_default();
    res.set_main_icon(dynimg).map_err(|e| format!("making the icon: {}", e))?;
    pe.set_resource_directory(res).map_err(|e| format!("adding the icon: {}", e))?;
    let mut out = Vec::new();
    pe.write_writer(&mut out).map_err(|e| format!("writing the program: {}", e))?;
    Ok(out)
}

/// Where the exported program and the game's files go, for one system. Returns (program path,
/// game folder).
pub fn layout(dest: &Path, platform: Platform, name: &str) -> (PathBuf, PathBuf) {
    match platform {
        Platform::Windows => (dest.join(format!("{}.exe", name)), dest.join("game")),
        Platform::Linux | Platform::Web | Platform::Android => (dest.join(name), dest.join("game")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_layouts() {
        assert_eq!(program_name("My Game: Part 2!"), "My Game_ Part 2_");
        assert_eq!(program_name("  "), "game");
        let (exe, game) = layout(Path::new("/out"), Platform::Linux, "Dash");
        assert_eq!(exe, Path::new("/out/Dash"));
        assert_eq!(game, Path::new("/out/game"));
        let (exe, _) = layout(Path::new("/out"), Platform::Windows, "Dash");
        assert_eq!(exe, Path::new("/out/Dash.exe"));
    }

    #[test]
    fn a_player_from_another_version_is_never_used() {
        // (Bug: a 0.9.0 gex-linux in the players folder next to GEX went into every Linux export
        // after GEX updated itself: "TOUCHES isn't a command .jlb knows".)
        let dir = std::env::temp_dir().join(format!("gex-players-test-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let (here, kept) = (dir.join("gex"), dir.join("kept"));
        gex_core::disk::create_dir_all(here.join("players")).unwrap();
        gex_core::disk::create_dir_all(&kept).unwrap();
        let old = here.join("players/gex-linux");
        gex_core::disk::write(&old, "a player from before they said their version").unwrap();
        let next = here.join("players/gex-game-linux");
        gex_core::disk::write(&next, format!("..{}..", gex_player::build_mark("0.0.1"))).unwrap();
        assert_eq!(player_among(Platform::Linux, Some(&here), &kept), None, "so the right one gets downloaded");
        let own = here.join(if cfg!(windows) { "gex-game.exe" } else { "gex-game" });
        gex_core::disk::write(&own, "old").unwrap();
        assert_eq!(player_among(Platform::current(), Some(&here), &kept), None);
        gex_core::disk::write(kept.join("gex-game-linux"), "downloaded for this version").unwrap();
        assert_eq!(player_among(Platform::Linux, Some(&here), &kept), Some(kept.join("gex-game-linux")));
        gex_core::disk::write(&next, format!("..{}....", gex_player::build_mark(crate::update::VERSION))).unwrap();
        assert_eq!(player_among(Platform::Linux, Some(&here), &kept), Some(next));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// Downloads this version's web and Android players from its GitHub release (needs the
    /// release and the internet).
    #[test]
    #[ignore]
    fn downloads_players_from_the_release() {
        for p in [Platform::Web, Platform::Android] {
            let dir = download_player(p).unwrap();
            assert_eq!(local_player(p), Some(dir.clone()));
            let inside = match p {
                Platform::Web => dir.join("gex_web_bg.wasm"),
                _ => dir.join("lib/arm64-v8a/libgex_android.so"),
            };
            assert!(inside.fs_is_file(), "{}", inside.display());
        }
    }

    /// Needs a Windows build of GEX: GEX_TEST_WINEXE=path/to/gex.exe
    #[test]
    #[ignore]
    fn icon_goes_into_a_windows_program() {
        let path = std::env::var("GEX_TEST_WINEXE").expect("GEX_TEST_WINEXE");
        let exe = gex_core::disk::read(path).unwrap();
        let mut px = Vec::new();
        for y in 0..40u32 {
            for x in 0..64u32 {
                px.extend_from_slice(&[(x * 4) as u8, (y * 6) as u8, 200, 255]);
            }
        }
        let out = set_exe_icon(&exe, &px, 64, 40).unwrap();
        let pe = editpe::Image::parse(out.as_slice()).unwrap();
        let icon = pe.resource_directory().unwrap().get_main_icon().unwrap();
        assert!(icon.is_some_and(|i| !i.is_empty()));
    }
}
