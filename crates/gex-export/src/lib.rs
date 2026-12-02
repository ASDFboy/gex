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
}

impl Game {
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
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ((secs.saturating_sub(1_735_689_600)) / 60) as u32 + 1
}
