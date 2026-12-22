//! Turning a game into what each platform runs. The web, Android and iOS start from the GEX
//! player built for that platform and the game's pack (gex_player::pack); Windows, macOS and
//! Linux from the editor's export (the player program next to the game's folder), which this
//! packs as an installer (setup .exe, .pkg, .deb) or a portable .zip.

pub mod aab;
pub mod android;
pub mod archive;
pub mod bom;
pub mod ios;
pub mod linux;
pub mod macos;
pub mod stage;
pub mod web;
pub mod windows;

/// The Android version games are made for: Google Play takes no app or update for an older one
/// than the year's (36 since 31 August 2026; look at the next one's changes before raising it).
/// 36 brings a new way Back works, which the native activity doesn't have: the manifest keeps
/// the old one (enableOnBackInvokedCallback), so Back stays a key the game gets.
pub const ANDROID_TARGET: u32 = 36;
/// What an Android game may do: use the internet (multiplayer, score boards). Android gives
/// this one without asking the player.
pub const ANDROID_PERMISSIONS: [&str; 1] = ["android.permission.INTERNET"];

/// Every configuration change an Android game handles itself (so Android never restarts its
/// activity for one), by name and as the manifest's number.
pub const ANDROID_CONFIG_CHANGES: &str = "mcc|mnc|locale|touchscreen|keyboard|keyboardHidden|navigation|orientation|screenLayout|uiMode|screenSize|smallestScreenSize|density|layoutDirection|colorMode|grammaticalGender|fontWeightAdjustment|fontScale";
pub const ANDROID_CONFIG_CHANGES_BITS: u32 = 0x5000_ffff;

/// What every export needs to know about the game.
pub struct Game {
    /// Its name, as people see it.
    pub name: String,
    /// The game's files (gex_player::pack::pack).
    pub pack: Vec<u8>,
    /// The project's icon (RGBA), if it has one.
    pub icon: Option<image::RgbaImage>,
    /// Wider than tall (phones turn sideways for it).
    pub landscape: bool,
    /// Google Play Games on Android: the game's project id and the player's Java part for it
    /// (None: not used, or the player doesn't have it).
    pub play_games: Option<PlayGames>,
    /// The game's version as players see it ("" for "1.0").
    pub version: String,
}

/// What an Android app needs for Google Play Games: the game's project id (Play Console), and
/// the player's Java part (GexPlay with Google's library, built by CI: gex-android/java).
#[derive(Clone)]
pub struct PlayGames {
    pub project_id: String,
    pub dex: Vec<u8>,
    /// The Play services version its library was made for, and the Play Games library's.
    pub gms_version: i32,
    pub games_version: String,
}

impl PlayGames {
    /// The player's Java part (its `java` folder), for a game with this Play Games project id.
    /// None when there's no id, or the player has no Java part (then achievements stay on the
    /// phone).
    pub fn from_player(player: &std::path::Path, project_id: &str) -> Option<PlayGames> {
        let project_id = project_id.trim();
        if project_id.is_empty() {
            return None;
        }
        let java = player.join("java");
        let dex = gex_core::disk::read(java.join("classes.dex")).ok()?;
        let gms_version = gex_core::disk::read_to_string(java.join("gms_version.txt")).ok()?.trim().parse().ok()?;
        let games_version = gex_core::disk::read_to_string(java.join("games_version.txt")).ok()?.trim().to_string();
        Some(PlayGames { project_id: project_id.to_string(), dex, gms_version, games_version })
    }
}

/// Framework theme: @android:style/Theme.Translucent.NoTitleBar (what Play services' own
/// activities use).
pub const TRANSLUCENT_THEME: u32 = 0x0103_000f;
/// The activities Play services and Play Games open (Export puts them in the manifest).
pub const PLAY_ACTIVITIES: [&str; 2] = ["com.google.android.gms.common.api.GoogleApiActivity", "com.google.android.gms.games.internal.v2.resolution.GamesResolutionActivity"];
/// The apps Play Games has to see (Android 11's package visibility).
pub const PLAY_QUERIES: [&str; 2] = ["com.google.android.gms", "com.android.vending"];

impl Game {
    /// The version players see ("1.0" when the project has none).
    pub fn version_name(&self) -> &str {
        let v = self.version.trim();
        if v.is_empty() { "1.0" } else { v }
    }

    /// An id for app stores and phones (`gex.game.<name>`): letters and digits only.
    pub fn app_id(&self) -> String {
        let n: String = self.name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        let n = if n.is_empty() { "game".to_string() } else { n };
        // A Java package part can't start with a digit.
        if n.starts_with(|c: char| c.is_ascii_digit()) {
            format!("gex.game.g{}", n)
        } else {
            format!("gex.game.{}", n)
        }
    }

    /// The icon as a square PNG of `size` pixels (the GEX game icon when there's none).
    pub fn icon_png(&self, size: u32, fallback: &[u8]) -> Vec<u8> {
        let img = match &self.icon {
            Some(i) => i.clone(),
            None => image::load_from_memory(fallback).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1)),
        };
        let side = img.width().max(img.height()).max(1);
        let mut sq = image::RgbaImage::new(side, side);
        image::imageops::overlay(&mut sq, &img, ((side - img.width()) / 2) as i64, ((side - img.height()) / 2) as i64);
        let out = image::imageops::resize(&sq, size, size, image::imageops::FilterType::Lanczos3);
        let mut png = Vec::new();
        let _ = image::DynamicImage::ImageRgba8(out).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        png
    }
}

/// A name for packages and file systems: lowercase letters, digits and dashes ("My Game!" →
/// "my-game").
pub fn package_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.len() < 2 { format!("game-{}", out) } else { out }
}

/// A version number that goes up with every export (minutes since 2025), so a phone takes a
/// newer export as an update.
pub fn build_number() -> u32 {
    let secs = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ((secs.saturating_sub(1_735_689_600)) / 60) as u32 + 1
}
