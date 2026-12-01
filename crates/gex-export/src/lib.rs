//! Exporting a game for the web, Android and iOS (Windows, Linux and macOS are the editor's own
//! export: the player program next to the game's folder).
//!
//! Each starts from the GEX player built for that platform (downloaded by the editor for its
//! own version) and the game's pack (gex_player::pack).

pub mod android;
pub mod ios;
pub mod web;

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

/// A version number that goes up with every export (minutes since 2025), so a phone takes a
/// newer export as an update.
pub fn build_number() -> u32 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    ((secs.saturating_sub(1_735_689_600)) / 60) as u32 + 1
}
