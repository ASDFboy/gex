//! The Sprite editor: pixel art with layers, frames, tags (named animations) and onion skin,
//! opened in a tab like the Sound maker.
//!
//! It edits pictures themselves (PNG, JPEG, GIF, BMP, TGA, WebP, TIFF, ICO, QOI, PNM) and
//! Aseprite files. An Aseprite file is saved as one, with its layers, frames and their times,
//! tags and palette (the engine shows it as a sheet of its frames). Other pictures get their
//! frames laid out as a sprite sheet in the picture, with the picture's sprite settings
//! (`hero.png.sprite`: frames, speed and tags as animations), and their layers merged.
//! While it's open, the sprite is kept as text (the editor's undo and unsaved-changes dot work
//! on that), but only the picture is ever written.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::docs::Tip as _;
use crate::state::EditorState;
use crate::theme;

pub use gex_assets::aseprite::Tiles;
/// A slice: a named box of the sprite (the picture's parts, which a Sprite2D can show by name).
pub use gex_core::render::Part;
use image::ImageEncoder as _;

mod doc;
pub use doc::*;
mod shapes;
use shapes::*;
mod edit;
use edit::*;
mod files;
pub use files::*;
mod ui;
pub use ui::*;
mod canvas;
use canvas::*;
mod tiles;
use tiles::*;
mod slices;
use slices::*;
mod timeline;
use timeline::*;
#[cfg(test)]
mod tests;

const MAX_SIDE: u32 = 2048;

/// Picture formats the Sprite editor writes back to.
const WRITES: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tga", "webp", "tif", "tiff", "ico", "qoi", "pbm", "pgm", "ppm", "pnm", "pam"];

fn ext_of(res: &str) -> String {
    res.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn stem_of(res: &str) -> &str {
    res.rsplit_once('.').map(|(s, _)| s).filter(|s| !s.ends_with('/')).unwrap_or(res)
}

/// Aseprite's own files: opened and saved as themselves, layers and all.
pub fn is_aseprite(res: &str) -> bool {
    gex_assets::aseprite::is_aseprite(res)
}

/// A picture the Sprite editor opens and saves to.
pub fn is_pixel(res: &str) -> bool {
    WRITES.contains(&ext_of(res).as_str()) || is_aseprite(res)
}

/// The picture saving writes (the picture itself).
pub fn sheet_of(res: &str) -> String {
    res.to_string()
}
