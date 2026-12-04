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

// ------------------------------------------------------------------------------------ the file

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Layer {
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default = "full")]
    pub opacity: u8,
    /// Aseprite's blend mode (0: normal), kept for Aseprite files.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blend: u16,
}

fn is_zero(v: &u16) -> bool {
    *v == 0
}

fn yes() -> bool {
    true
}
fn full() -> u8 {
    255
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
}

#[derive(Serialize, Deserialize, Default)]
struct FileData {
    width: u32,
    height: u32,
    #[serde(default)]
    fps: f32,
    layers: Vec<Layer>,
    /// [frame][layer]: a PNG in base64, or "" for an empty cel.
    cels: Vec<Vec<String>>,
    #[serde(default)]
    tags: Vec<Tag>,
    #[serde(default)]
    palette: Vec<String>,
    /// Each frame's own time in milliseconds (an Aseprite file's), when they differ.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    durations: Vec<u16>,
}

/// A sprite in memory: every cel is width × height RGBA (not premultiplied).
#[derive(Clone, PartialEq, Debug)]
pub struct Doc {
    pub w: u32,
    pub h: u32,
    pub fps: f32,
    pub layers: Vec<Layer>,
    /// [frame][layer]
    pub cels: Vec<Vec<Vec<u8>>>,
    pub tags: Vec<Tag>,
    pub palette: Vec<[u8; 4]>,
    /// Each frame's own time in milliseconds, kept from an Aseprite file (used while there's
    /// one for every frame; otherwise every frame takes 1/fps).
    pub durations: Vec<u16>,
}

/// A starting palette: PICO-8's sixteen colors and a few grays.
const DEFAULT_PALETTE: &[u32] = &[
    0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8, 0xff004d, 0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa, 0x222222, 0x444444, 0x888888, 0xbbbbbb, 0xffffff,
];

impl Doc {
    /// A frame put in at `at` (its own time copied from the frame it copies, if frames have
    /// their own times; tags after it move along).
    fn insert_frame(&mut self, at: usize, row: Vec<Vec<u8>>, like: Option<usize>) {
        let own = self.durations.len() == self.frames();
        self.cels.insert(at, row);
        if own {
            let ms = like.and_then(|f| self.durations.get(f).copied()).unwrap_or((1000.0 / self.fps.max(0.5)).round() as u16);
            self.durations.insert(at.min(self.durations.len()), ms);
        }
        shift_tags(&mut self.tags, at, 1);
    }

    /// Frame `f` taken out (and its time; a tag only on it goes, others close up).
    fn remove_frame(&mut self, f: usize) {
        let own = self.durations.len() == self.frames();
        self.cels.remove(f);
        if own {
            self.durations.remove(f);
        }
        self.tags.retain_mut(|t| {
            if t.from > f {
                t.from -= 1;
                t.to -= 1;
            } else if t.to >= f {
                if t.from == f && t.to == f {
                    return false;
                }
                t.to -= 1;
            }
            true
        });
    }

    fn swap_frames(&mut self, a: usize, b: usize) {
        if self.durations.len() == self.frames() {
            self.durations.swap(a, b);
        }
        self.cels.swap(a, b);
    }

    pub fn new(w: u32, h: u32) -> Doc {
        Doc {
            w,
            h,
            fps: 8.0,
            layers: vec![Layer { name: "Layer 1".into(), visible: true, opacity: 255, blend: 0 }],
            cels: vec![vec![vec![0; (w * h * 4) as usize]]],
            tags: Vec::new(),
            palette: DEFAULT_PALETTE.iter().map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect(),
            durations: Vec::new(),
        }
    }

    fn blank(&self) -> Vec<u8> {
        vec![0; (self.w * self.h * 4) as usize]
    }

    pub fn frames(&self) -> usize {
        self.cels.len()
    }

    fn bytes(&self) -> usize {
        (self.w * self.h * 4) as usize * self.cels.len() * self.layers.len()
    }

    pub fn parse(text: &str) -> Result<Doc, String> {
        let f: FileData = ron::from_str(text).map_err(|e| e.to_string())?;
        if f.width == 0 || f.height == 0 || f.width > MAX_SIDE || f.height > MAX_SIDE {
            return Err("odd size".into());
        }
        if f.layers.is_empty() || f.cels.is_empty() {
            return Err("no layers or frames".into());
        }
        let n = (f.width * f.height * 4) as usize;
        let mut cels = Vec::new();
        for row in &f.cels {
            let mut out = Vec::new();
            for l in 0..f.layers.len() {
                let s = row.get(l).map(String::as_str).unwrap_or("");
                let px = if s.is_empty() {
                    vec![0; n]
                } else {
                    let bytes = crate::themes::b64::decode(s).ok_or("a cel isn't base64")?;
                    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
                    if img.width() != f.width || img.height() != f.height {
                        return Err("a cel is the wrong size".into());
                    }
                    img.into_raw()
                };
                out.push(px);
            }
            cels.push(out);
        }
        let palette = f.palette.iter().filter_map(|h| parse_hex(h)).collect::<Vec<_>>();
        Ok(Doc { w: f.width, h: f.height, fps: f.fps, layers: f.layers, cels, tags: f.tags, palette, durations: f.durations })
    }

    pub fn to_text(&self) -> String {
        let cels = self.cels.iter().map(|row| row.iter().map(|px| if px.iter().skip(3).step_by(4).all(|a| *a == 0) { String::new() } else { crate::themes::b64::encode(&png(self.w, self.h, px)) }).collect()).collect();
        let f = FileData {
            width: self.w,
            height: self.h,
            fps: self.fps,
            layers: self.layers.clone(),
            cels,
            tags: self.tags.clone(),
            palette: self.palette.iter().map(|c| hex(*c)).collect(),
            durations: self.durations.clone(),
        };
        ron::ser::to_string_pretty(&f, ron::ser::PrettyConfig::new().struct_names(false)).unwrap_or_default()
    }

    /// Frame `f` with its visible layers on top of each other.
    pub fn composite(&self, f: usize) -> Vec<u8> {
        let mut out = self.blank();
        for (l, layer) in self.layers.iter().enumerate() {
            if !layer.visible || layer.opacity == 0 {
                continue;
            }
            let Some(src) = self.cels.get(f).and_then(|r| r.get(l)) else { continue };
            for (d, s) in out.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
                let a = s[3] as u32 * layer.opacity as u32 / 255;
                if a == 0 {
                    continue;
                }
                blend(d, [s[0], s[1], s[2], a as u8]);
            }
        }
        out
    }

    /// How frames sit in the sheet: (across, down), rows no wider than 8192 pixels.
    pub fn sheet_grid(&self) -> (u32, u32) {
        let n = self.frames().max(1) as u32;
        let across = n.min((8192 / self.w).max(1));
        (across, n.div_ceil(across))
    }

    pub fn sheet(&self) -> image::RgbaImage {
        let (across, down) = self.sheet_grid();
        let mut img = image::RgbaImage::new(self.w * across, self.h * down);
        for f in 0..self.frames() {
            let px = self.composite(f);
            let (fx, fy) = ((f as u32 % across) * self.w, (f as u32 / across) * self.h);
            for y in 0..self.h {
                for x in 0..self.w {
                    let i = ((y * self.w + x) * 4) as usize;
                    img.put_pixel(fx + x, fy + y, image::Rgba([px[i], px[i + 1], px[i + 2], px[i + 3]]));
                }
            }
        }
        img
    }

    /// From a picture cut into frames (its sprite settings).
    pub fn from_picture(img: &image::RgbaImage, hframes: u32, vframes: u32, count: u32) -> Doc {
        let (hf, vf) = (hframes.max(1), vframes.max(1));
        let (w, h) = ((img.width() / hf).clamp(1, MAX_SIDE), (img.height() / vf).clamp(1, MAX_SIDE));
        let mut d = Doc::new(w, h);
        let n = if count == 0 { hf * vf } else { count.min(hf * vf) };
        d.cels.clear();
        for f in 0..n {
            let (fx, fy) = ((f % hf) * w, (f / hf) * h);
            let mut px = d.blank();
            for y in 0..h {
                for x in 0..w {
                    if let Some(p) = img.get_pixel_checked(fx + x, fy + y) {
                        let i = ((y * w + x) * 4) as usize;
                        px[i..i + 4].copy_from_slice(&p.0);
                    }
                }
            }
            d.cels.push(vec![px]);
        }
        d
    }

    /// From an Aseprite file: its image layers (not groups), frames, tags and speed.
    pub fn from_aseprite(bytes: &[u8]) -> Result<Doc, String> {
        let a = gex_assets::aseprite::read(bytes)?;
        if a.w > MAX_SIDE || a.h > MAX_SIDE {
            return Err("too big for the Sprite editor".into());
        }
        let n = (a.w * a.h * 4) as usize;
        let mut d = Doc::new(a.w, a.h);
        d.layers = a.layers.iter().map(|l| Layer { name: l.name.clone(), visible: l.visible, opacity: l.opacity, blend: l.blend }).collect();
        d.cels = a.frames.iter().map(|f| f.cels.iter().map(|c| c.clone().unwrap_or_else(|| vec![0; n])).collect()).collect();
        d.tags = a.tags.iter().map(|t| Tag { name: t.name.replace([' ', ';', '=', ','], "_"), from: t.from as usize, to: t.to as usize }).collect();
        let ms: Vec<u16> = a.frames.iter().map(|f| f.ms).collect();
        let avg = ms.iter().map(|m| *m as u32).sum::<u32>() / ms.len().max(1) as u32;
        d.fps = if avg > 0 { (1000.0 / avg as f32).clamp(0.5, 60.0) } else { 8.0 };
        // Frames with times of their own keep them.
        if ms.iter().any(|m| *m != ms[0]) {
            d.durations = ms;
        }
        let colors: Vec<[u8; 4]> = a.palette.iter().copied().filter(|c| c[3] > 0).take(256).collect();
        if !colors.is_empty() {
            d.palette = colors;
        }
        Ok(d)
    }

    /// As an Aseprite file: its layers, frames (with their times), tags and palette.
    pub fn to_aseprite(&self) -> Result<Vec<u8>, String> {
        use gex_assets::aseprite as ase;
        let uniform = (1000.0 / self.fps.max(0.5)).round() as u16;
        let own = self.durations.len() == self.frames();
        let s = ase::Sprite {
            w: self.w,
            h: self.h,
            layers: self.layers.iter().map(|l| ase::Layer { name: l.name.clone(), visible: l.visible, opacity: l.opacity, blend: l.blend }).collect(),
            frames: self
                .cels
                .iter()
                .enumerate()
                .map(|(f, row)| ase::Frame {
                    ms: if own { self.durations[f] } else { uniform },
                    cels: row.iter().map(|px| px.as_chunks::<4>().0.iter().any(|p| p[3] > 0).then(|| px.clone())).collect(),
                })
                .collect(),
            tags: self.tags.iter().map(|t| ase::Tag { name: t.name.clone(), from: t.from as u16, to: t.to as u16 }).collect(),
            palette: self.palette.clone(),
        };
        ase::write(&s)
    }

    /// The `animations` text a Sprite2D takes ("idle=0-3; run=4-9").
    pub fn animations(&self) -> String {
        let a: Vec<(String, Vec<u32>)> = self.tags.iter().map(|t| (t.name.clone(), (t.from.min(t.to) as u32..=t.to.max(t.from) as u32).collect())).collect();
        crate::sprites::write(&a)
    }

    /// A new canvas size; `center` keeps the picture in the middle, else at the top-left.
    pub fn resize(&mut self, w: u32, h: u32, center: bool) {
        let (w, h) = (w.clamp(1, MAX_SIDE), h.clamp(1, MAX_SIDE));
        let (dx, dy) = if center { ((w as i64 - self.w as i64) / 2, (h as i64 - self.h as i64) / 2) } else { (0, 0) };
        for row in &mut self.cels {
            for px in row.iter_mut() {
                let mut out = vec![0; (w * h * 4) as usize];
                for y in 0..self.h as i64 {
                    for x in 0..self.w as i64 {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && nx < w as i64 && ny < h as i64 {
                            let s = ((y * self.w as i64 + x) * 4) as usize;
                            let d = ((ny * w as i64 + nx) * 4) as usize;
                            out[d..d + 4].copy_from_slice(&px[s..s + 4]);
                        }
                    }
                }
                *px = out;
            }
        }
        self.w = w;
        self.h = h;
    }

    /// The whole sprite turned a quarter: clockwise, or the other way.
    pub fn rotate(&mut self, clockwise: bool) {
        let (w, h) = (self.w, self.h);
        for row in &mut self.cels {
            for px in row.iter_mut() {
                let mut out = vec![0; px.len()];
                for y in 0..h {
                    for x in 0..w {
                        let (nx, ny) = if clockwise { (h - 1 - y, x) } else { (y, w - 1 - x) };
                        let s = ((y * w + x) * 4) as usize;
                        let d = ((ny * h + nx) * 4) as usize;
                        out[d..d + 4].copy_from_slice(&px[s..s + 4]);
                    }
                }
                *px = out;
            }
        }
        self.w = h;
        self.h = w;
    }

    /// A one-pixel outline in `c` around what's drawn on layer `l`, in every frame.
    pub fn outline(&mut self, l: usize, c: [u8; 4], corners: bool) {
        let (w, h) = (self.w as i32, self.h as i32);
        for row in &mut self.cels {
            let px = &row[l];
            let solid = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && px[((y * w + x) * 4 + 3) as usize] > 0;
            let mut add = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    if solid(x, y) {
                        continue;
                    }
                    let side = solid(x - 1, y) || solid(x + 1, y) || solid(x, y - 1) || solid(x, y + 1);
                    let corner = corners && (solid(x - 1, y - 1) || solid(x + 1, y - 1) || solid(x - 1, y + 1) || solid(x + 1, y + 1));
                    if side || corner {
                        add.push(((y * w + x) * 4) as usize);
                    }
                }
            }
            let px = &mut row[l];
            for i in add {
                px[i..i + 4].copy_from_slice(&c);
            }
        }
    }

    /// Every pixel of one color on layer `l` (every frame) made another.
    pub fn replace(&mut self, l: usize, from: [u8; 4], to: [u8; 4]) -> usize {
        let mut n = 0;
        for row in &mut self.cels {
            for p in row[l].as_chunks_mut::<4>().0.iter_mut() {
                if *p == from || (p[3] == 0 && from[3] == 0) {
                    p.copy_from_slice(&to);
                    n += 1;
                }
            }
        }
        n
    }

    /// Every cel scaled by a whole number up (k > 0) or down (k < 0), nearest pixel.
    pub fn scale(&mut self, k: i32) {
        let (w, h) = if k > 0 { (self.w * k as u32, self.h * k as u32) } else { ((self.w / (-k) as u32).max(1), (self.h / (-k) as u32).max(1)) };
        if w > MAX_SIDE || h > MAX_SIDE || k == 0 {
            return;
        }
        for row in &mut self.cels {
            for px in row.iter_mut() {
                let mut out = vec![0; (w * h * 4) as usize];
                for y in 0..h {
                    for x in 0..w {
                        let (sx, sy) = if k > 0 { (x / k as u32, y / k as u32) } else { (x * (-k) as u32, y * (-k) as u32) };
                        let s = ((sy.min(self.h - 1) * self.w + sx.min(self.w - 1)) * 4) as usize;
                        let d = ((y * w + x) * 4) as usize;
                        out[d..d + 4].copy_from_slice(&px[s..s + 4]);
                    }
                }
                *px = out;
            }
        }
        self.w = w;
        self.h = h;
    }
}

/// A color with its hue turned (degrees) and saturation and brightness moved (-1 to 1).
fn adjust_color(c: [u8; 4], hue: f32, sat: f32, light: f32) -> [u8; 4] {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let v = max;
    let d = max - min;
    let mut s = if max > 0.0 { d / max } else { 0.0 };
    let mut h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    h = (h + hue).rem_euclid(360.0);
    s = if sat >= 0.0 { s + (1.0 - s) * sat } else { s * (1.0 + sat) };
    let v = if light >= 0.0 { v + (1.0 - v) * light } else { v * (1.0 + light) };
    let c2 = v * s;
    let x = c2 * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c2;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (c2, x, 0.0),
        1 => (x, c2, 0.0),
        2 => (0.0, c2, x),
        3 => (0.0, x, c2),
        4 => (x, 0.0, c2),
        _ => (c2, 0.0, x),
    };
    let q = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [q(r), q(g), q(b), c[3]]
}

fn blend(d: &mut [u8], s: [u8; 4]) {
    let sa = s[3] as f32 / 255.0;
    let da = d[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 0.0 {
        d.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    for c in 0..3 {
        d[c] = ((s[c] as f32 * sa + d[c] as f32 * da * (1.0 - sa)) / oa).round() as u8;
    }
    d[3] = (oa * 255.0).round() as u8;
}

fn png(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut out).write_image(px, w, h, image::ExtendedColorType::Rgba8);
    out
}

use image::ImageEncoder as _;

pub fn hex(c: [u8; 4]) -> String {
    if c[3] == 255 {
        format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3])
    }
}

pub fn parse_hex(s: &str) -> Option<[u8; 4]> {
    let s = s.trim().trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(s.get(i..i + 2)?, 16).ok();
    match s.len() {
        6 => Some([b(0)?, b(2)?, b(4)?, 255]),
        8 => Some([b(0)?, b(2)?, b(4)?, b(6)?]),
        _ => None,
    }
}


// ------------------------------------------------------------------------------------ drawing

/// Pixels of a line (Bresenham).
fn line(a: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    let (mut x, mut y) = a;
    let (dx, dy) = ((b.0 - x).abs(), -(b.1 - y).abs());
    let (sx, sy) = (if x < b.0 { 1 } else { -1 }, if y < b.1 { 1 } else { -1 });
    let mut err = dx + dy;
    let mut out = Vec::new();
    loop {
        out.push((x, y));
        if (x, y) == b {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
    out
}

fn rect_points(a: (i32, i32), b: (i32, i32), filled: bool) -> Vec<(i32, i32)> {
    let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if filled || x == x0 || x == x1 || y == y0 || y == y1 {
                out.push((x, y));
            }
        }
    }
    out
}

fn ellipse_points(a: (i32, i32), b: (i32, i32), filled: bool) -> Vec<(i32, i32)> {
    let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let (cx, cy) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0);
    let (rx, ry) = ((x1 - x0) as f32 / 2.0 + 0.5, (y1 - y0) as f32 / 2.0 + 0.5);
    let inside = |x: i32, y: i32| {
        let (u, v) = ((x as f32 - cx) / rx, (y as f32 - cy) / ry);
        u * u + v * v <= 1.0
    };
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if inside(x, y) && (filled || !inside(x - 1, y) || !inside(x + 1, y) || !inside(x, y - 1) || !inside(x, y + 1)) {
                out.push((x, y));
            }
        }
    }
    out
}

/// The pixels a flood fill from `at` reaches (same color, side by side), or every pixel of
/// that color with `all`.
fn fill_points(px: &[u8], w: u32, h: u32, at: (i32, i32), all: bool) -> Vec<(i32, i32)> {
    let idx = |x: i32, y: i32| ((y as u32 * w + x as u32) * 4) as usize;
    if at.0 < 0 || at.1 < 0 || at.0 >= w as i32 || at.1 >= h as i32 {
        return Vec::new();
    }
    let i = idx(at.0, at.1);
    let target = [px[i], px[i + 1], px[i + 2], px[i + 3]];
    let same = |x: i32, y: i32| {
        let i = idx(x, y);
        let p = [px[i], px[i + 1], px[i + 2], px[i + 3]];
        // Every fully clear pixel counts as the same, whatever color it once had.
        p == target || (p[3] == 0 && target[3] == 0)
    };
    let mut out = Vec::new();
    if all {
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if same(x, y) {
                    out.push((x, y));
                }
            }
        }
        return out;
    }
    let mut seen = vec![false; (w * h) as usize];
    let mut stack = vec![at];
    while let Some((x, y)) = stack.pop() {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            continue;
        }
        let k = (y as u32 * w + x as u32) as usize;
        if seen[k] || !same(x, y) {
            continue;
        }
        seen[k] = true;
        out.push((x, y));
        stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    out
}

/// Pixel-perfect strokes: a corner pixel of an L (three in a row turning) is dropped.
fn is_corner(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> bool {
    let side = |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs() + (p.1 - q.1).abs() == 1;
    side(a, b) && side(b, c) && (a.0 - c.0).abs() == 1 && (a.1 - c.1).abs() == 1
}

// ------------------------------------------------------------------------------------ editing

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Marquee,
    EllipseMarquee,
    Lasso,
    PolyLasso,
    Wand,
    Pencil,
    Spray,
    Eraser,
    Picker,
    Zoom,
    Hand,
    Move,
    Fill,
    Gradient,
    Line,
    Rect,
    Ellipse,
    Contour,
    Curve,
    Polygon,
    Blur,
    Jumble,
    Text,
}

impl Tool {
    /// A tool that picks pixels to work in.
    fn selects(self) -> bool {
        matches!(self, Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso | Tool::PolyLasso | Tool::Wand)
    }

    fn name(self) -> &'static str {
        TOOLS.iter().find(|t| t.0 == self).map(|t| t.1).unwrap_or("")
    }
}

/// The tools as Aseprite has them: (tool, name, what it does, its shortcut).
const TOOLS: &[(Tool, &str, &str, &str)] = &[
    (Tool::Marquee, "Rectangular marquee", "Drag a box to work in. Shift: add to the selection, Alt: take away, both: keep where they overlap. Ctrl+C, Ctrl+X, Ctrl+V and Delete work on it", "sprite.marquee"),
    (Tool::EllipseMarquee, "Elliptical marquee", "Drag a round selection (Shift and Alt as with the marquee)", "sprite.ellipse_marquee"),
    (Tool::Lasso, "Lasso", "Draw around what to select (Shift and Alt as with the marquee)", "sprite.lasso"),
    (Tool::PolyLasso, "Polygonal lasso", "Click the corners of what to select; click the first one again (or double-click, or Enter) to close it", "sprite.poly_lasso"),
    (Tool::Wand, "Magic wand", "Click a color to select the area of it (every pixel of it with Contiguous off). Shift and Alt as with the marquee", "sprite.wand"),
    (Tool::Pencil, "Pencil", "Draws. Right button: the background color. Shift+click: a line from the last point. Ink Shading moves pixels along the palette", "sprite.pencil"),
    (Tool::Spray, "Spray", "Sprinkles pixels around the mouse while held; the size sets how wide", "sprite.spray"),
    (Tool::Eraser, "Eraser", "Clears pixels", "sprite.eraser"),
    (Tool::Picker, "Eyedropper", "Takes the color under the mouse (or Alt+click with any tool). Right button: as the background color", "sprite.eyedropper"),
    (Tool::Zoom, "Zoom", "Click to zoom in; right click (or Alt+click) to zoom out", "sprite.zoom"),
    (Tool::Hand, "Hand", "Drags the view (or the middle button, or Space held)", "sprite.hand"),
    (Tool::Move, "Move", "Drags the selection's pixels, or the whole layer (or hold Ctrl with any tool)", "sprite.move"),
    (Tool::Fill, "Paint bucket", "Fills the area of one color", "sprite.bucket"),
    (Tool::Gradient, "Gradient", "Drag across the selection (or the layer) to fade from the foreground color to the background one; dithered for pixel art if you like", "sprite.gradient"),
    (Tool::Line, "Line", "Drag a line. Shift: straight or 45°", "sprite.line"),
    (Tool::Rect, "Rectangle", "Drag a box. Shift: a square. Its key again: filled", "sprite.rect"),
    (Tool::Ellipse, "Ellipse", "Drag a round shape. Shift: a circle. Its key again: filled", "sprite.ellipse"),
    (Tool::Contour, "Contour", "Draw around a shape: it's filled in", "sprite.contour"),
    (Tool::Curve, "Curve", "Drag a line, then drag again to bend it", "sprite.curve"),
    (Tool::Polygon, "Polygon", "Click the corners; click the first one again (or double-click, or Enter) to fill it", "sprite.polygon"),
    (Tool::Blur, "Blur", "Softens the pixels under the brush. Its key again: jumble", "sprite.blur"),
    (Tool::Jumble, "Jumble", "Shuffles the pixels under the brush a little (rough, noisy edges)", "sprite.jumble"),
    (Tool::Text, "Text", "Click where the text goes, type it, and put it down in the foreground color", "sprite.text"),
];

/// The tool bar's buttons, as in Aseprite: tools that share a button (right click it for the others).
const GROUPS: &[&[Tool]] = &[
    &[Tool::Marquee, Tool::EllipseMarquee, Tool::Lasso, Tool::PolyLasso, Tool::Wand],
    &[Tool::Pencil, Tool::Spray],
    &[Tool::Eraser],
    &[Tool::Picker],
    &[Tool::Zoom],
    &[Tool::Hand],
    &[Tool::Move],
    &[Tool::Fill, Tool::Gradient],
    &[Tool::Line, Tool::Curve],
    &[Tool::Rect],
    &[Tool::Ellipse],
    &[Tool::Contour, Tool::Polygon],
    &[Tool::Blur, Tool::Jumble],
    &[Tool::Text],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ink {
    /// The color as it is (a see-through color mixes in, a clear one erases).
    Simple,
    /// The color laid over what's there.
    Alpha,
    /// The color and its alpha replace what's there.
    Copy,
    /// Only where there are pixels already, keeping their alpha.
    Lock,
    /// Pixels move one color along the palette (left button on, right button back).
    Shading,
}

impl Ink {
    const ALL: [(Ink, &'static str, &'static str); 5] = [
        (Ink::Simple, "Simple", "The color as it is: a see-through color mixes in, a fully clear one erases"),
        (Ink::Alpha, "Alpha compositing", "The color laid over what's there"),
        (Ink::Copy, "Copy alpha+color", "The color, alpha and all, replaces what's there"),
        (Ink::Lock, "Lock alpha", "Paints only over pixels already there, keeping their alpha"),
        (Ink::Shading, "Shading", "Moves pixels one color along the palette: left button on, right button back. Lay a ramp of colors next to each other in the palette"),
    ];
}

/// `c` over `o` (straight alpha).
fn over(o: [u8; 4], c: [u8; 4]) -> [u8; 4] {
    let (ca, oa) = (c[3] as f32 / 255.0, o[3] as f32 / 255.0);
    let a = ca + oa * (1.0 - ca);
    if a <= 0.0 {
        return [0; 4];
    }
    let ch = |k: usize| ((c[k] as f32 * ca + o[k] as f32 * oa * (1.0 - ca)) / a).round().clamp(0.0, 255.0) as u8;
    [ch(0), ch(1), ch(2), (a * 255.0).round() as u8]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SelMode {
    Replace,
    Add,
    Subtract,
    Intersect,
}

/// What every sprite tab shares: the tool, colors and brush.
struct Kit {
    tool: Tool,
    color: [u8; 4],
    color2: [u8; 4],
    size: i32,
    mirror_x: bool,
    mirror_y: bool,
    perfect: bool,
    filled: bool,
    fill_all: bool,
    onion: bool,
    grid: bool,
    clip: Option<(u32, u32, Vec<u8>)>,
    lospec: String,
    lospec_note: String,
    tx: Sender<(String, Result<Vec<[u8; 4]>, String>)>,
    rx: Receiver<(String, Result<Vec<[u8; 4]>, String>)>,
    board: Option<egui::TextureHandle>,
    /// Gradients in two colors with a checker pattern, not blended.
    dither: bool,
    /// The sprite shown repeated around itself (for tiles).
    tiled: bool,
    seed: u64,
    ink: Ink,
    sel_mode: SelMode,
    timeline: bool,
    /// The tool each tool bar button shows (the one of its tools used last).
    shown: [Tool; 14],
    /// Round brushes (off: square), like Aseprite's brush type.
    round: bool,
    /// The Text tool's words and size.
    text: String,
    text_size: f32,
    /// The tool to go back to after a drag with Ctrl held (Move for a moment).
    back: Option<Tool>,
}

impl Default for Kit {
    fn default() -> Self {
        let (tx, rx) = channel();
        Kit {
            tool: Tool::Pencil,
            color: [0, 0, 0, 255],
            color2: [255, 255, 255, 255],
            size: 1,
            mirror_x: false,
            mirror_y: false,
            perfect: true,
            filled: false,
            fill_all: false,
            onion: false,
            grid: true,
            clip: None,
            lospec: String::new(),
            lospec_note: String::new(),
            tx,
            rx,
            board: None,
            dither: true,
            tiled: false,
            seed: 0x9e37_79b9_7f4a_7c15,
            ink: Ink::Simple,
            sel_mode: SelMode::Replace,
            timeline: true,
            shown: [Tool::Marquee, Tool::Pencil, Tool::Eraser, Tool::Picker, Tool::Zoom, Tool::Hand, Tool::Move, Tool::Fill, Tool::Line, Tool::Rect, Tool::Ellipse, Tool::Contour, Tool::Blur, Tool::Text],
            round: true,
            text: "Text".into(),
            text_size: 12.0,
            back: None,
        }
    }
}

struct Drag {
    button: egui::PointerButton,
    start: (i32, i32),
    last: (i32, i32),
    /// The cel as it was when the drag started.
    base: Vec<u8>,
    points: Vec<(i32, i32)>,
    /// Move: the selection when it started.
    sel: Option<(i32, i32, i32, i32)>,
    mask: Option<Vec<bool>>,
    /// Selecting: how the new shape joins the selection, and the selection before.
    mode: SelMode,
    before: Vec<bool>,
}

/// One open sprite.
struct Ed {
    doc: Doc,
    /// The text last read or written: anything else in the tab came from outside.
    synced: String,
    frame: usize,
    layer: usize,
    /// Frames picked for a tag: frame..=range_end.
    range_end: usize,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    changed: bool,
    tex: Option<egui::TextureHandle>,
    onion_tex: Option<egui::TextureHandle>,
    shown: Option<(usize, u64)>,
    zoom: f32,
    pan: Vec2,
    fitted: bool,
    /// Zoomed by hand: the view isn't fitted again when the tab changes size.
    user_zoom: bool,
    view_size: Vec2,
    drag: Option<Drag>,
    last_point: Option<(i32, i32)>,
    /// x, y, w, h
    sel: Option<(i32, i32, i32, i32)>,
    /// Which pixels of the canvas are selected, when it isn't the whole box.
    mask: Option<Vec<bool>>,
    /// The selection before Deselect (Reselect).
    last_sel: Option<(Option<(i32, i32, i32, i32)>, Option<Vec<bool>>)>,
    /// The pixel under the mouse.
    hover: Option<(i32, i32)>,
    /// Polygon and polygonal lasso: the corners clicked so far.
    poly: Vec<(i32, i32)>,
    /// Curve: the line drawn (its ends, and the layer before it), waiting to be bent.
    curve: Option<((i32, i32), (i32, i32), Vec<u8>)>,
    /// Text: where it goes (and where that is on screen, for the box to type in).
    text_at: Option<((i32, i32), Pos2)>,
    playing: Option<f64>,
    renaming: Option<(usize, String)>,
    tag_edit: Option<(usize, String)>,
    resize: Option<(u32, u32, bool)>,
    /// Adjust colors: hue (degrees), saturation and brightness (-1 to 1), and the cel before.
    /// Adjust colors: hue, saturation, brightness, the cel as it was, and which cel (frame,
    /// layer) it's for.
    adjust: Option<([f32; 3], Vec<u8>, usize, usize)>,
    version: u64,
}

impl Ed {
    fn new(doc: Doc, text: String) -> Ed {
        Ed {
            doc,
            synced: text,
            frame: 0,
            layer: 0,
            range_end: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            changed: false,
            tex: None,
            onion_tex: None,
            shown: None,
            zoom: 8.0,
            pan: Vec2::ZERO,
            fitted: false,
            user_zoom: false,
            view_size: Vec2::ZERO,
            drag: None,
            last_point: None,
            sel: None,
            mask: None,
            last_sel: None,
            hover: None,
            poly: Vec::new(),
            curve: None,
            text_at: None,
            playing: None,
            renaming: None,
            tag_edit: None,
            resize: None,
            adjust: None,
            version: 0,
        }
    }

    /// Call before a change, for undo.
    fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        let keep = (64 << 20) / self.doc.bytes().max(1);
        let keep = keep.clamp(10, 200);
        if self.undo.len() > keep {
            let n = self.undo.len() - keep;
            self.undo.drain(..n);
        }
        self.redo.clear();
    }

    fn touched(&mut self) {
        self.changed = true;
        self.version += 1;
    }

    fn fix_indexes(&mut self) {
        self.frame = self.frame.min(self.doc.frames() - 1);
        self.layer = self.layer.min(self.doc.layers.len() - 1);
        self.range_end = self.range_end.min(self.doc.frames() - 1);
        let n = self.doc.frames();
        self.doc.tags.retain(|t| t.from < n);
        for t in &mut self.doc.tags {
            t.to = t.to.min(n - 1);
        }
    }

    fn cel(&mut self) -> &mut Vec<u8> {
        &mut self.doc.cels[self.frame][self.layer]
    }

    fn in_sel(&self, x: i32, y: i32) -> bool {
        self.sel.is_none_or(|(sx, sy, sw, sh)| {
            x >= sx && y >= sy && x < sx + sw && y < sy + sh && self.mask.as_ref().is_none_or(|m| m.get((y * self.doc.w as i32 + x) as usize).copied().unwrap_or(false))
        })
    }

    /// The selection as one flag per pixel (all off when nothing is selected).
    fn sel_mask(&self) -> Vec<bool> {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let mut m = vec![false; (w * h) as usize];
        if self.sel.is_some() {
            for y in 0..h {
                for x in 0..w {
                    m[(y * w + x) as usize] = self.in_sel(x, y);
                }
            }
        }
        m
    }

    /// Selects the pixels flagged (a box when they make one).
    fn set_mask(&mut self, m: Vec<bool>) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
        let mut n = 0;
        for y in 0..h {
            for x in 0..w {
                if m[(y * w + x) as usize] {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                    n += 1;
                }
            }
        }
        if n == 0 {
            self.sel = None;
            self.mask = None;
            return;
        }
        self.sel = Some((x0, y0, x1 - x0 + 1, y1 - y0 + 1));
        self.mask = (n != (x1 - x0 + 1) * (y1 - y0 + 1)).then_some(m);
    }

    fn deselect(&mut self) {
        if self.sel.is_some() {
            self.last_sel = Some((self.sel, self.mask.clone()));
        }
        self.sel = None;
        self.mask = None;
    }

    fn undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    fn redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    /// After undo or redo: the doc may be another size, so a selection made for the other
    /// size goes, and half-done tools (a curve to bend, colors being adjusted) end.
    fn after_history(&mut self) {
        self.fix_indexes();
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let fits = |s: &Option<(i32, i32, i32, i32)>, m: &Option<Vec<bool>>| s.is_none_or(|(x, y, sw, sh)| x >= 0 && y >= 0 && x + sw <= w && y + sh <= h) && m.as_ref().is_none_or(|m| m.len() == (w * h) as usize);
        if !fits(&self.sel, &self.mask) {
            self.sel = None;
            self.mask = None;
        }
        if self.last_sel.as_ref().is_some_and(|(s, m)| !fits(s, m)) {
            self.last_sel = None;
        }
        self.curve = None;
        self.adjust = None;
        self.poly.clear();
        self.touched();
    }

    fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h || !self.in_sel(x, y) {
            return;
        }
        let i = ((y * w + x) * 4) as usize;
        self.cel()[i..i + 4].copy_from_slice(&c);
    }

    /// A pixel painted with the ink (the eraser always clears).
    fn ink_put(&mut self, kit: &Kit, x: i32, y: i32, c: [u8; 4]) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        if kit.tool == Tool::Eraser || x < 0 || y < 0 || x >= w || y >= h {
            return self.put(x, y, c);
        }
        let i = ((y * w + x) * 4) as usize;
        let o: [u8; 4] = self.doc.cels[self.frame][self.layer][i..i + 4].try_into().unwrap_or([0; 4]);
        let out = match kit.ink {
            Ink::Copy => c,
            Ink::Simple | Ink::Shading => {
                if c[3] == 255 || c[3] == 0 {
                    c
                } else {
                    over(o, c)
                }
            }
            Ink::Alpha => over(o, c),
            Ink::Lock => {
                if o[3] == 0 {
                    return;
                }
                let m = over([o[0], o[1], o[2], 255], c);
                [m[0], m[1], m[2], o[3]]
            }
        };
        self.put(x, y, out);
    }

    /// Blur (or jumble) the pixels under the brush.
    fn soften(&mut self, kit: &mut Kit, x: i32, y: i32, jumble: bool) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let s = kit.size.max(2);
        let o = s / 2;
        let r = s as f32 / 2.0;
        let src = self.doc.cels[self.frame][self.layer].clone();
        let at = |x: i32, y: i32| -> Option<[u8; 4]> { (x >= 0 && y >= 0 && x < w && y < h).then(|| src[((y * w + x) * 4) as usize..((y * w + x) * 4) as usize + 4].try_into().unwrap_or([0; 4])) };
        for dy in 0..s {
            for dx in 0..s {
                let (u, v) = (dx as f32 + 0.5 - r, dy as f32 + 0.5 - r);
                if kit.round && s >= 3 && u * u + v * v > r * r + 0.1 {
                    continue;
                }
                let (px, py) = (x + dx - o, y + dy - o);
                let Some(me) = at(px, py) else { continue };
                if jumble {
                    let (a, b) = (rand01(&mut kit.seed), rand01(&mut kit.seed));
                    let (qx, qy) = (px + (a * 3.0) as i32 - 1, py + (b * 3.0) as i32 - 1);
                    if let Some(them) = at(qx, qy).filter(|_| self.in_sel(qx, qy)) {
                        self.put(px, py, them);
                        self.put(qx, qy, me);
                    }
                } else {
                    // The 3×3 around it, colors weighted by how solid they are.
                    let (mut sum, mut a, mut n) = ([0.0f32; 3], 0.0f32, 0.0f32);
                    for (ex, ey) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                        if let Some(p) = at(px + ex, py + ey) {
                            let pa = p[3] as f32;
                            for k in 0..3 {
                                sum[k] += p[k] as f32 * pa;
                            }
                            a += pa;
                            n += 1.0;
                        }
                    }
                    if a > 0.0 {
                        self.put(px, py, [(sum[0] / a).round() as u8, (sum[1] / a).round() as u8, (sum[2] / a).round() as u8, (a / n).round() as u8]);
                    }
                }
            }
        }
    }

    /// A brush dab, mirrored as asked.
    fn dab(&mut self, kit: &Kit, x: i32, y: i32, c: [u8; 4]) {
        let s = kit.size.max(1);
        let o = s / 2;
        let r = s as f32 / 2.0;
        let mut spots = vec![(x, y)];
        if kit.mirror_x {
            spots.push((self.doc.w as i32 - 1 - x, y));
        }
        if kit.mirror_y {
            for i in 0..spots.len() {
                let (a, _) = spots[i];
                spots.push((a, self.doc.h as i32 - 1 - y));
            }
        }
        for (sx, sy) in spots {
            for dy in 0..s {
                for dx in 0..s {
                    if s >= 3 && kit.round {
                        let (u, v) = (dx as f32 + 0.5 - r, dy as f32 + 0.5 - r);
                        if u * u + v * v > r * r + 0.1 {
                            continue;
                        }
                    }
                    self.ink_put(kit, sx + dx - o, sy + dy - o, c);
                }
            }
        }
    }

    fn pixel(&self, f: usize, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.doc.w as i32 || y >= self.doc.h as i32 {
            return None;
        }
        let c = self.doc.composite(f);
        let i = ((y as u32 * self.doc.w + x as u32) * 4) as usize;
        Some([c[i], c[i + 1], c[i + 2], c[i + 3]])
    }

    fn sel_or_all(&self) -> (i32, i32, i32, i32) {
        self.sel.unwrap_or((0, 0, self.doc.w as i32, self.doc.h as i32))
    }

    fn copy(&self) -> (u32, u32, Vec<u8>) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        let src = &self.doc.cels[self.frame][self.layer];
        let mut out = vec![0; (sw * sh * 4) as usize];
        for y in 0..sh {
            for x in 0..sw {
                let (px, py) = (sx + x, sy + y);
                if px < self.doc.w as i32 && py < self.doc.h as i32 && self.in_sel(px, py) {
                    let s = ((py * self.doc.w as i32 + px) * 4) as usize;
                    let d = ((y * sw + x) * 4) as usize;
                    out[d..d + 4].copy_from_slice(&src[s..s + 4]);
                }
            }
        }
        (sw as u32, sh as u32, out)
    }

    fn clear_sel(&mut self) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                self.put(x, y, [0; 4]);
            }
        }
    }

    /// Pixels laid on the current cel at x, y (over what's there).
    fn stamp(&mut self, x0: i32, y0: i32, w: u32, h: u32, px: &[u8]) {
        let (dw, dh) = (self.doc.w as i32, self.doc.h as i32);
        let cel = self.cel();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (tx, ty) = (x0 + x, y0 + y);
                if tx < 0 || ty < 0 || tx >= dw || ty >= dh {
                    continue;
                }
                let s = ((y * w as i32 + x) * 4) as usize;
                if px[s + 3] == 0 {
                    continue;
                }
                let d = ((ty * dw + tx) * 4) as usize;
                blend(&mut cel[d..d + 4], [px[s], px[s + 1], px[s + 2], px[s + 3]]);
            }
        }
    }

    fn flip(&mut self, across: bool) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        let (_, _, px) = self.copy();
        let mut out = vec![0; px.len()];
        for y in 0..sh {
            for x in 0..sw {
                let (fx, fy) = if across { (sw - 1 - x, y) } else { (x, sh - 1 - y) };
                let s = ((y * sw + x) * 4) as usize;
                let d = ((fy * sw + fx) * 4) as usize;
                out[d..d + 4].copy_from_slice(&px[s..s + 4]);
            }
        }
        self.clear_sel();
        // A shaped selection turns over with its pixels.
        if let Some(m) = &self.mask {
            let w = self.doc.w as i32;
            let mut nm = vec![false; m.len()];
            for y in 0..sh {
                for x in 0..sw {
                    let (fx, fy) = if across { (sw - 1 - x, y) } else { (x, sh - 1 - y) };
                    nm[((sy + fy) * w + sx + fx) as usize] = m[((sy + y) * w + sx + x) as usize];
                }
            }
            self.mask = Some(nm);
        }
        for y in 0..sh {
            for x in 0..sw {
                let s = ((y * sw + x) * 4) as usize;
                self.put(sx + x, sy + y, [out[s], out[s + 1], out[s + 2], out[s + 3]]);
            }
        }
    }

    /// The selection's edge pixels (or the canvas's) in the color.
    fn stroke(&mut self, c: [u8; 4]) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        let mut edge = Vec::new();
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                let out = |x: i32, y: i32| x < 0 || y < 0 || x >= w || y >= h || !self.in_sel(x, y);
                if self.in_sel(x, y) && (out(x - 1, y) || out(x + 1, y) || out(x, y - 1) || out(x, y + 1)) {
                    edge.push((x, y));
                }
            }
        }
        for (x, y) in edge {
            self.put(x, y, c);
        }
    }

    fn fill_sel(&mut self, c: [u8; 4]) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                self.put(x, y, c);
            }
        }
    }
}

/// The new shape joined to the selection before.
fn combine(before: &[bool], shape: &[bool], mode: SelMode) -> Vec<bool> {
    before
        .iter()
        .zip(shape)
        .map(|(a, b)| match mode {
            SelMode::Replace => *b,
            SelMode::Add => *a || *b,
            SelMode::Subtract => *a && !*b,
            SelMode::Intersect => *a && *b,
        })
        .collect()
}

/// The pixels inside a drawn outline (and on it).
fn polygon_mask(points: &[(i32, i32)], w: i32, h: i32) -> Vec<bool> {
    let mut m = vec![false; (w * h).max(0) as usize];
    if points.is_empty() {
        return m;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for p in points {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    let n = points.len();
    for y in y0.max(0)..=y1.min(h - 1) {
        let cy = y as f32 + 0.5;
        // Where the outline crosses this row of pixel centres.
        let mut xs: Vec<f32> = Vec::new();
        for k in 0..n {
            let (a, b) = (points[k], points[(k + 1) % n]);
            let (ay, by) = (a.1 as f32 + 0.5, b.1 as f32 + 0.5);
            if (ay <= cy) != (by <= cy) {
                let t = (cy - ay) / (by - ay);
                xs.push(a.0 as f32 + 0.5 + t * (b.0 - a.0) as f32);
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for pair in xs.chunks(2) {
            if let [a, b] = pair {
                for x in (a.ceil() as i32 - 1).max(x0).max(0)..=(b.floor() as i32).min(x1).min(w - 1) {
                    let c = x as f32 + 0.5;
                    if c >= *a && c <= *b {
                        m[(y * w + x) as usize] = true;
                    }
                }
            }
        }
    }
    for k in 0..n {
        for (x, y) in line(points[k], points[(k + 1) % n]) {
            if x >= 0 && y >= 0 && x < w && y < h {
                m[(y * w + x) as usize] = true;
            }
        }
    }
    m
}

thread_local! {
    static KIT: RefCell<Kit> = RefCell::new(Kit::default());
    static EDS: RefCell<HashMap<String, Ed>> = RefCell::new(HashMap::new());
}

thread_local! {
    /// The palette last used: new sprites start with it.
    static LAST_PALETTE: RefCell<Option<Vec<[u8; 4]>>> = const { RefCell::new(None) };
}

/// A picture read into the Sprite editor (as the text it's kept in while open): frames from
/// its sprite settings (or a GIF's animation, or an Aseprite file's layers, frames and tags).
pub fn load_text(st: &EditorState, res: &str) -> Result<String, String> {
    let path = st.project.res_to_path(res).ok_or("not in the project")?;
    let mut doc = if is_aseprite(res) {
        Doc::from_aseprite(&std::fs::read(&path).map_err(|e| e.to_string())?)?
    } else {
        let settings = st.picture_meta(res).map(|(m, _)| (*m).clone());
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let animated = if ext_of(res) == "gif" && settings.as_ref().is_none_or(|s| s.hframes * s.vframes <= 1) { gif_frames(&bytes) } else { None };
        match animated {
            Some(d) => d,
            None => {
                let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
                if img.width() > MAX_SIDE * 8 || img.height() > MAX_SIDE * 8 {
                    return Err("too big for the Sprite editor".into());
                }
                let s = settings.clone().unwrap_or_default();
                let mut d = Doc::from_picture(&img, s.hframes, s.vframes, s.count());
                d.fps = if s.fps > 0.0 {
                    s.fps
                } else if s.anim_fps > 0.0 {
                    s.anim_fps
                } else {
                    8.0
                };
                d.tags = tags_of(&s.animations, d.frames());
                d
            }
        }
    };
    if let Some(p) = LAST_PALETTE.with(|p| p.borrow().clone()) {
        if !is_aseprite(res) {
            doc.palette = p;
        }
    }
    Ok(doc.to_text())
}

/// A GIF's frames (None for one that isn't animated).
fn gif_frames(bytes: &[u8]) -> Option<Doc> {
    use image::AnimationDecoder as _;
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let frames = dec.into_frames().collect_frames().ok()?;
    if frames.len() < 2 {
        return None;
    }
    let (w, h) = frames[0].buffer().dimensions();
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let mut d = Doc::new(w, h);
    let ms: u32 = frames.iter().map(|f| { let (n, dn) = f.delay().numer_denom_ms(); n / dn.max(1) }).sum::<u32>() / frames.len() as u32;
    d.fps = if ms > 0 { (1000.0 / ms as f32).clamp(0.5, 60.0) } else { 8.0 };
    d.cels = frames.into_iter().map(|f| vec![f.into_buffer().into_raw()]).collect();
    Some(d)
}

/// Tags from a picture's animations ("idle=0-3; run=4-9"): runs of frames only.
fn tags_of(animations: &str, frames: usize) -> Vec<Tag> {
    crate::sprites::parse(animations)
        .into_iter()
        .filter_map(|(name, f)| {
            let (a, b) = (*f.first()? as usize, *f.last()? as usize);
            (a < frames).then(|| Tag { name, from: a, to: b.min(frames - 1) })
        })
        .collect()
}

/// Saving: the sprite into its picture (layers merged, frames as a sheet in the picture's own
/// format), and the picture's sprite settings (frames, speed, tags as animations).
pub fn save_picture(st: &mut EditorState, res: &str) -> Result<(), String> {
    let text = st.scripts.get(res).map(|s| s.text.clone()).ok_or("not open")?;
    let doc = Doc::parse(&text)?;
    LAST_PALETTE.with(|p| *p.borrow_mut() = Some(doc.palette.clone()));
    let sheet = sheet_of(res);
    let path = st.project.res_to_path(&sheet).ok_or("not in the project")?;
    // An Aseprite file stays one, with its layers; its frames and tags are in it already (the
    // engine reads them from it), so no sprite settings are written.
    if is_aseprite(res) {
        let bytes = doc.to_aseprite()?;
        gex_core::project::write_if_changed(&path, &bytes).map_err(|e| e.to_string())?;
        st.forget_picture_meta(&sheet);
        if let Some(r) = &mut st.renderer {
            r.reload_textures();
        }
        st.status = format!("saved {}", sheet);
        return Ok(());
    }
    let img = image::DynamicImage::ImageRgba8(doc.sheet());
    let fmt = image::ImageFormat::from_path(&path).map_err(|e| e.to_string())?;
    // Formats without see-through pixels get colors only (or grays).
    let img = match ext_of(&sheet).as_str() {
        "jpg" | "jpeg" | "ppm" | "pnm" => image::DynamicImage::ImageRgb8(img.to_rgb8()),
        "pgm" | "pbm" => image::DynamicImage::ImageLuma8(img.to_luma8()),
        _ => img,
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, fmt).map_err(|e| format!("couldn't write {}: {}", sheet, e))?;
    gex_core::project::write_if_changed(&path, bytes.get_ref()).map_err(|e| e.to_string())?;
    let settings_res = gex_core::render::PictureSettings::file_for(&sheet);
    let had = st.project.res_to_path(&settings_res).is_some_and(|p| p.is_file());
    let mut s = st.project.read_text(&settings_res).ok().and_then(|t| gex_core::render::PictureSettings::parse(&t)).unwrap_or_default();
    let (across, down) = doc.sheet_grid();
    s.hframes = across;
    s.vframes = down;
    s.frames = if across * down == doc.frames() as u32 { 0 } else { doc.frames() as u32 };
    // Frames play by themselves only when there are no tags (animations played with ANIMATE).
    s.fps = if doc.frames() > 1 && doc.tags.is_empty() { doc.fps } else { 0.0 };
    // (The speed is kept with tags too, so the editor opens at it.)
    s.anim_fps = if doc.frames() > 1 && !doc.tags.is_empty() { doc.fps } else { 0.0 };
    s.animations = doc.animations();
    // A single picture with nothing to say needs no settings file.
    if had || doc.frames() > 1 || !doc.tags.is_empty() {
        if let Some(p) = st.project.res_to_path(&settings_res) {
            let _ = gex_core::project::write_if_changed(&p, s.to_text().as_bytes());
        }
    }
    st.forget_picture_meta(&sheet);
    if let Some(r) = &mut st.renderer {
        r.reload_textures();
    }
    st.status = format!("saved {}", sheet);
    Ok(())
}

/// A picture (or Aseprite file) opened in the Sprite editor, as a tab.
pub fn edit_picture(st: &mut EditorState, picture: &str) {
    if !is_pixel(picture) {
        st.status = format!("the Sprite editor can't save {} files (it opens PNG, JPEG, GIF, BMP, TGA, WebP, TIFF, ICO, QOI and PNM pictures)", ext_of(picture));
        return;
    }
    st.open_in_tab(picture, None);
}

/// A new, empty picture's bytes (a see-through PNG).
pub fn new_png(w: u32, h: u32) -> Vec<u8> {
    png(w, h, &vec![0; (w * h * 4) as usize])
}

// ------------------------------------------------------------------------------------ the tab

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    if !st.scripts.contains_key(res) {
        return;
    }
    KIT.with(|kit| {
        EDS.with(|eds| {
            let mut kit = kit.borrow_mut();
            let mut eds = eds.borrow_mut();
            // Opened, or changed from outside (reloaded from disk): read it again. (Compared in
            // place: the text is the whole picture, too big to copy every frame.)
            let fresh = st.scripts.get(res).is_some_and(|s| eds.get(res).is_none_or(|e| e.synced != s.text));
            if fresh {
                let text = st.scripts.get(res).map(|s| s.text.clone()).unwrap_or_default();
                match Doc::parse(&text) {
                    Ok(d) => {
                        let keep = eds.remove(res);
                        let mut e = Ed::new(d, text.clone());
                        if let Some(k) = keep {
                            (e.zoom, e.pan, e.fitted, e.frame, e.layer, e.undo) = (k.zoom, k.pan, k.fitted, k.frame, k.layer, k.undo);
                            e.fix_indexes();
                        }
                        eds.insert(res.to_string(), e);
                    }
                    Err(err) => {
                        ui.colored_label(theme::bad(), format!("This picture can't be opened in the Sprite editor: {}", err));
                        return;
                    }
                }
            }
            // Sprites no longer open let go of their pixels and undo.
            eds.retain(|r, _| st.scripts.contains_key(r));
            let Some(ed) = eds.get_mut(res) else { return };
            take_palette(&mut kit, ed);
            tab(ui, st, res, &mut kit, ed);
            // Written when nothing's being drawn, so a stroke is one change.
            if ed.changed && ed.drag.is_none() {
                ed.changed = false;
                let t = ed.doc.to_text();
                ed.synced = t.clone();
                if let Some(s) = st.scripts.get_mut(res) {
                    s.text = t;
                }
            }
        })
    });
}

fn take_palette(kit: &mut Kit, ed: &mut Ed) {
    while let Ok((name, r)) = kit.rx.try_recv() {
        match r {
            Ok(colors) if !colors.is_empty() => {
                ed.checkpoint();
                ed.doc.palette = colors;
                ed.touched();
                kit.lospec_note = format!("{} loaded", name);
            }
            Ok(_) => kit.lospec_note = format!("{} has no colors", name),
            Err(e) => kit.lospec_note = format!("couldn't load {}: {}", name, e),
        }
    }
}

fn load_lospec(kit: &Kit, ctx: &egui::Context) {
    let slug: String = kit.lospec.trim().to_lowercase().replace(' ', "-").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if slug.is_empty() {
        return;
    }
    let (tx, ctx) = (kit.tx.clone(), ctx.clone());
    std::thread::spawn(move || {
        let url = format!("https://lospec.com/palette-list/{}.json", slug);
        let r = crate::update::curl_cmd()
            .args(["-m", "20", &url])
            .output()
            .map_err(|e| e.to_string())
            .and_then(|o| if o.status.success() { Ok(o.stdout) } else { Err("not found".into()) })
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|e| e.to_string()))
            .map(|v| v["colors"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().and_then(parse_hex)).collect()).unwrap_or_default());
        let _ = tx.send((slug, r));
        ctx.request_repaint();
    });
}

fn swatch(ui: &mut egui::Ui, c: [u8; 4], size: f32, picked: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let p = ui.painter();
    checker(p, rect, 4.0);
    p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
    if picked || r.hovered() {
        p.rect_stroke(rect, 0.0, Stroke::new(if picked { 2.0 } else { 1.0 }, theme::accent()), egui::StrokeKind::Inside);
    }
    r
}

fn checker(p: &egui::Painter, rect: Rect, cell: f32) {
    p.rect_filled(rect, 0.0, Color32::from_gray(200));
    let (nx, ny) = ((rect.width() / cell).ceil() as i32, (rect.height() / cell).ceil() as i32);
    if nx * ny > 4096 {
        return;
    }
    for y in 0..ny {
        for x in 0..nx {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(rect.min + Vec2::new(x as f32 * cell, y as f32 * cell), Vec2::splat(cell)).intersect(rect);
                p.rect_filled(r, 0.0, Color32::from_gray(150));
            }
        }
    }
}

fn tab(ui: &mut egui::Ui, st: &mut EditorState, res: &str, kit: &mut Kit, ed: &mut Ed) {
    let ctx = ui.ctx().clone();
    let typing = ctx.text_edit_focused();
    let mut run: Vec<&'static str> = Vec::new();
    let item = |ui: &mut egui::Ui, run: &mut Vec<&'static str>, text: &str, id: &'static str| {
        if theme::menu_item(ui, text, &crate::shortcuts::label(id)).clicked() {
            run.push(id);
            ui.close();
        }
    };
    // The menus, as Aseprite's.
    ui.horizontal(|ui| {
        crate::docs::menu(ui, "File", |ui| {
            theme::fade_in(ui);
            let dirty = st.scripts.get(res).is_some_and(|s| s.dirty()) || ed.changed;
            if ui.add_enabled(dirty, egui::Button::new("Save").shortcut_text(crate::shortcuts::label("save"))).tip(format!("Writes {} (layers merged; frames as a sheet, with its sprite settings)", sheet_of(res).trim_start_matches("res://"))).clicked() {
                run.push("save");
                ui.close();
            }
            let sel_sprite = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D));
            if ui.add_enabled(sel_sprite.is_some(), egui::Button::new("Use on the selected Sprite2D")).tip("Gives the selected Sprite2D this sprite's sheet, and its tags as animations (save first)").clicked() {
                run.push("use");
                ui.close();
            }
            ui.separator();
            if ui.button("Export animated GIF").tip("Saves the frames as a .gif next to the file, for sharing").clicked() {
                st.status = export_gif(st, res, &ed.doc);
                ui.close();
            }
            if ui.button("Export this frame as PNG").clicked() {
                let out = format!("{}_frame{}.png", stem_of(res), ed.frame);
                let img = image::RgbaImage::from_raw(ed.doc.w, ed.doc.h, ed.doc.composite(ed.frame));
                st.status = match (img, st.project.res_to_path(&out)) {
                    (Some(i), Some(p)) => i.save(p).map(|_| format!("saved {}", out)).unwrap_or_else(|e| e.to_string()),
                    _ => "couldn't export".into(),
                };
                ui.close();
            }
        });
        crate::docs::menu(ui, "Edit", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "Undo", "sprite.undo");
            item(ui, &mut run, "Redo", "sprite.redo");
            ui.separator();
            for (text, id, key) in [("Cut", "cut", "Ctrl+X"), ("Copy", "copy", "Ctrl+C"), ("Paste", "paste", "Ctrl+V")] {
                if theme::menu_item(ui, text, key).clicked() {
                    run.push(id);
                    ui.close();
                }
            }
            item(ui, &mut run, "Clear", "sprite.clear");
            ui.separator();
            item(ui, &mut run, "Fill", "sprite.fill");
            item(ui, &mut run, "Stroke", "sprite.stroke");
            ui.separator();
            item(ui, &mut run, "Flip horizontal", "sprite.flip_h");
            item(ui, &mut run, "Flip vertical", "sprite.flip_v");
            ui.separator();
            item(ui, &mut run, "Replace color (background → foreground)", "sprite.replace_color");
            item(ui, &mut run, "Outline", "sprite.outline");
            if ui.button("Outline with corners").tip("The outline with the corners filled in too (a thicker look)").clicked() {
                ed.checkpoint();
                ed.doc.outline(ed.layer, kit.color, true);
                ed.touched();
                ui.close();
            }
            if ui.button("Adjust colors…").tip("Hue, saturation and brightness of the selection (or this layer) in this frame").clicked() {
                ed.checkpoint();
                ed.adjust = Some(([0.0; 3], ed.doc.cels[ed.frame][ed.layer].clone(), ed.frame, ed.layer));
                ui.close();
            }
        });
        crate::docs::menu(ui, "Sprite", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "Canvas size…", "sprite.canvas_size");
            for (label, k) in [("Scale ×2", 2), ("Scale ×3", 3), ("Scale ×½", -2)] {
                if ui.button(label).tip("Every frame and layer, nearest pixel").clicked() {
                    ed.checkpoint();
                    ed.doc.scale(k);
                    ed.deselect();
                    ed.fitted = false;
                    ed.touched();
                    ui.close();
                }
            }
            ui.separator();
            for (label, cw) in [("Rotate 90° clockwise", true), ("Rotate 90° counterclockwise", false)] {
                if ui.button(label).tip("The whole sprite, a quarter turn (every frame and layer)").clicked() {
                    ed.checkpoint();
                    ed.doc.rotate(cw);
                    ed.deselect();
                    ed.fitted = false;
                    ed.touched();
                    ui.close();
                }
            }
        });
        crate::docs::menu(ui, "Layer", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "New layer", "sprite.new_layer");
            item(ui, &mut run, "Layer properties (rename)", "sprite.layer_rename");
            item(ui, &mut run, "Show / hide", "sprite.layer_visible");
            if ui.button("Add a picture as a layer…").tip("A picture from your computer on a new layer in this frame, at the top-left (cut to the sprite's size)").clicked() {
                run.push("picture_layer");
                ui.close();
            }
        });
        crate::docs::menu(ui, "Frame", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "New frame", "sprite.new_frame");
            item(ui, &mut run, "New empty frame", "sprite.new_empty_frame");
            item(ui, &mut run, "Delete frame", "sprite.remove_frame");
            ui.separator();
            item(ui, &mut run, "Play animation", "sprite.play");
            item(ui, &mut run, "First frame", "sprite.first_frame");
            item(ui, &mut run, "Previous frame", "sprite.prev_frame");
            item(ui, &mut run, "Next frame", "sprite.next_frame");
            item(ui, &mut run, "Last frame", "sprite.last_frame");
        });
        crate::docs::menu(ui, "Select", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "All", "sprite.select_all");
            item(ui, &mut run, "Deselect", "sprite.deselect");
            item(ui, &mut run, "Reselect", "sprite.reselect");
            item(ui, &mut run, "Inverse", "sprite.invert");
            item(ui, &mut run, "The layer's content", "sprite.select_content");
        });
        crate::docs::menu(ui, "View", |ui| {
            theme::fade_in(ui);
            ui.checkbox(&mut kit.grid, "Pixel grid").tip(crate::shortcuts::tip("Lines between the pixels when zoomed in", "sprite.grid"));
            ui.checkbox(&mut kit.onion, "Onion skin").tip(crate::shortcuts::tip("The frames before (red) and after (blue), faintly", "sprite.onion"));
            ui.checkbox(&mut kit.tiled, "Tiled mode").tip("The sprite repeated around itself, to see how a tile joins up");
            ui.checkbox(&mut kit.timeline, "Timeline").tip(crate::shortcuts::tip("Frames, layers and tags", "sprite.timeline"));
            ui.separator();
            item(ui, &mut run, "Zoom in", "sprite.zoom_in");
            item(ui, &mut run, "Zoom out", "sprite.zoom_out");
            if ui.button("Fit on screen").clicked() {
                ed.fitted = false;
                ed.user_zoom = false;
                ui.close();
            }
            item(ui, &mut run, "Center", "sprite.center");
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sel_sprite = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D));
            if ui.add_enabled(sel_sprite.is_some(), egui::Button::new("Use on Sprite2D").small()).tip("Gives the selected Sprite2D this sprite's sheet, and its tags as animations (save first)").clicked() {
                run.push("use");
            }
            let dirty = st.scripts.get(res).is_some_and(|s| s.dirty()) || ed.changed;
            if ui.add_enabled(dirty, egui::Button::new("Save").small()).tip(crate::shortcuts::tip("Writes the picture (layers merged; frames as a sheet)", "save")).clicked() {
                run.push("save");
            }
        });
    });
    context_bar(ui, kit);
    if let Some((w, h, center)) = &mut ed.resize {
        let mut close = false;
        let mut apply = false;
        ui.horizontal(|ui| {
            ui.label("Width");
            ui.add(egui::DragValue::new(w).range(1..=MAX_SIDE));
            ui.label("Height");
            ui.add(egui::DragValue::new(h).range(1..=MAX_SIDE));
            ui.checkbox(center, "Keep it in the middle");
            apply = ui.button("Resize").clicked();
            close = ui.button("Cancel").clicked();
        });
        if apply {
            let (w, h, c) = (*w, *h, *center);
            ed.checkpoint();
            ed.doc.resize(w, h, c);
            ed.sel = None;
            ed.mask = None;
            ed.fitted = false;
            ed.touched();
            close = true;
        }
        if close {
            ed.resize = None;
        }
    }
    // Another frame or layer picked while adjusting: that adjustment is let go.
    if let Some((_, base, f, l)) = ed.adjust.clone().filter(|a| (a.2, a.3) != (ed.frame, ed.layer)) {
        if let Some(c) = ed.doc.cels.get_mut(f).and_then(|r| r.get_mut(l)) {
            *c = base;
        }
        ed.undo.pop();
        ed.adjust = None;
        ed.version += 1;
    }
    if let Some((v, base, _, _)) = &mut ed.adjust {
        let before = *v;
        let (mut ok, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut v[0], -180.0..=180.0).text("hue").suffix("°"));
            ui.add(egui::Slider::new(&mut v[1], -1.0..=1.0).text("saturation"));
            ui.add(egui::Slider::new(&mut v[2], -1.0..=1.0).text("brightness"));
            ok = ui.button("OK").clicked();
            cancel = ui.button("Cancel").clicked();
        });
        let base = base.clone();
        if *v != before || ok {
            let [hue, sat, light] = *v;
            ed.doc.cels[ed.frame][ed.layer] = base.clone();
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let w = ed.doc.w as i32;
            // (Only the selected pixels of a shaped selection.)
            let inside = ed.mask.as_ref().map(|_| ed.sel_mask());
            let cel = &mut ed.doc.cels[ed.frame][ed.layer];
            for y in sy.max(0)..(sy + sh).min(ed.doc.h as i32) {
                for x in sx.max(0)..(sx + sw).min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    if cel[i + 3] > 0 && inside.as_ref().is_none_or(|m| m[(y * w + x) as usize]) {
                        let c = adjust_color([cel[i], cel[i + 1], cel[i + 2], cel[i + 3]], hue, sat, light);
                        cel[i..i + 4].copy_from_slice(&c);
                    }
                }
            }
            // Shown as it changes; written when it's OK'd.
            ed.version += 1;
        }
        if ok {
            ed.adjust = None;
            ed.touched();
        } else if cancel {
            ed.doc.cels[ed.frame][ed.layer] = base;
            ed.undo.pop();
            ed.adjust = None;
            ed.version += 1;
        }
    }
    let full = ui.available_rect_before_wrap();
    let (left_w, right_w, status_h) = (156.0, 34.0, 18.0);
    let time_h = if kit.timeline { (64.0 + 22.0 * ed.doc.layers.len() as f32).clamp(110.0, 240.0) } else { 0.0 };
    let body = full.max.y - status_h - if kit.timeline { time_h + 4.0 } else { 0.0 };
    let left = Rect::from_min_max(full.min, Pos2::new(full.min.x + left_w, body));
    let right = Rect::from_min_max(Pos2::new(full.max.x - right_w, full.min.y), Pos2::new(full.max.x, body));
    let canvas = Rect::from_min_max(Pos2::new(left.max.x + 4.0, full.min.y), Pos2::new(right.min.x - 4.0, body));
    let timeline = Rect::from_min_max(Pos2::new(full.min.x, body + 4.0), Pos2::new(full.max.x, full.max.y - status_h));
    let status = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - status_h), full.max);
    // Child areas that don't add to the tab's size (else the window grows a little every frame).
    let clip = ui.clip_rect();
    let mut child = |r: Rect| {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
        c.set_clip_rect(r.intersect(clip));
        c
    };
    color_bar(&mut child(left), kit, ed);
    tool_bar(&mut child(right), kit);
    if kit.timeline {
        timeline_ui(&mut child(timeline), ed);
    }
    status_bar(&mut child(status), kit, ed);
    let hovered = canvas_ui(ui, canvas, kit, ed, typing);
    // The Text tool's box, where it was clicked.
    if let Some((at, screen)) = ed.text_at {
        let mut put = false;
        let mut keep = true;
        egui::Area::new(egui::Id::new("pixel text box")).fixed_pos(screen + Vec2::new(8.0, 8.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut kit.text).desired_width(160.0));
                // Typed into straight away (once: a click on Size still works).
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if (r.lost_focus() || r.has_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    put = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Size");
                    ui.add(egui::DragValue::new(&mut kit.text_size).range(4.0..=128.0));
                    if ui.button("Put").clicked() {
                        put = true;
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        keep = false;
                    }
                });
            });
        });
        if put && !kit.text.trim().is_empty() {
            put_text(kit, ed, &st.vfs, at);
            keep = false;
        }
        if !keep || kit.tool != Tool::Text {
            ed.text_at = None;
        }
    }
    ui.allocate_rect(full, Sense::hover());
    // Its keys (Aseprite's), while the mouse is over this sprite: they win over the editor's.
    let here = hovered || ui.rect_contains_pointer(full);
    if here {
        crate::shortcuts::set_active(crate::shortcuts::Scope::Sprite, ctx.cumulative_frame_nr());
    }
    if here && !typing {
        ui.input_mut(|i| {
            for a in crate::shortcuts::ACTIONS.iter().filter(|a| a.scope == crate::shortcuts::Scope::Sprite) {
                if crate::shortcuts::consume(i, a.id) {
                    run.push(a.id);
                }
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Copy)) {
                run.push("copy");
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Cut)) {
                run.push("cut");
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || (i.modifiers.command && i.key_pressed(egui::Key::V)) {
                run.push("paste");
            }
        });
        run.dedup();
    }
    let now = ctx.input(|i| i.time);
    for id in run {
        command(id, st, res, kit, ed, now);
    }
}

/// A tool picked (and the tool bar button it's on shows it from now on).
fn pick(kit: &mut Kit, t: Tool) {
    kit.tool = t;
    if let Some(g) = GROUPS.iter().position(|g| g.contains(&t)) {
        kit.shown[g] = t;
    }
}

/// Zoom by steps that keep pixels square, around a point of the view (or its middle).
fn zoom_step(ed: &mut Ed, center: Pos2, at: Option<Pos2>, steps: i32) {
    const STEPS: [f32; 18] = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0, 256.0];
    let i = STEPS.iter().position(|s| *s >= ed.zoom - 0.01).unwrap_or(STEPS.len() - 1) as i32;
    let new = STEPS[(i + steps).clamp(0, STEPS.len() as i32 - 1) as usize];
    zoom_to(ed, center, at, new);
}

fn zoom_to(ed: &mut Ed, center: Pos2, at: Option<Pos2>, new: f32) {
    let m = at.unwrap_or(center);
    let c = center + ed.pan;
    let rel = (m - c) / ed.zoom;
    ed.pan += (m - c) - rel * new;
    ed.zoom = new;
    ed.user_zoom = true;
}

/// Runs a Sprite editor command (from its keys or menus).
fn command(id: &str, st: &mut EditorState, res: &str, kit: &mut Kit, ed: &mut Ed, now: f64) {
    if let Some(t) = TOOLS.iter().find(|t| t.3 == id) {
        if matches!(t.0, Tool::Rect | Tool::Ellipse) && kit.tool == t.0 {
            kit.filled = !kit.filled;
        }
        // Blur's key again: jumble (and back), as in Aseprite.
        let t = match (t.0, kit.tool) {
            (Tool::Blur, Tool::Blur) => Tool::Jumble,
            (Tool::Blur, Tool::Jumble) => Tool::Blur,
            (t, _) => t,
        };
        ed.curve = None;
        pick(kit, t);
        return;
    }
    // Enter closes a polygon being clicked; Esc lets it go.
    if !ed.poly.is_empty() && matches!(id, "sprite.play" | "sprite.deselect") {
        if id == "sprite.play" {
            finish_poly(kit, ed, kit.sel_mode);
        } else {
            ed.poly.clear();
        }
        return;
    }
    let frames = ed.doc.frames();
    let view = Pos2::ZERO + ed.view_size / 2.0;
    let new_frame = |ed: &mut Ed, empty: bool| {
        ed.checkpoint();
        let row: Vec<Vec<u8>> = if empty { ed.doc.layers.iter().map(|_| ed.doc.blank()).collect() } else { ed.doc.cels[ed.frame].clone() };
        let like = (!empty).then_some(ed.frame);
        ed.doc.insert_frame(ed.frame + 1, row, like);
        ed.frame += 1;
        ed.range_end = ed.frame;
        ed.touched();
    };
    match id {
        "save" => {
            if ed.changed {
                ed.changed = false;
                let t = ed.doc.to_text();
                ed.synced = t.clone();
                if let Some(s) = st.scripts.get_mut(res) {
                    s.text = t;
                }
            }
            st.save_script(res);
        }
        "use" => {
            let Some(id) = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D)) else { return };
            st.will_change("sprite editor");
            let sheet = sheet_of(res);
            let anims = ed.doc.animations();
            let (across, down) = ed.doc.sheet_grid();
            let n = &mut st.tree.objects[id];
            n.props.insert("texture".into(), gex_core::Variant::Res(sheet.clone()));
            n.props.insert("hframes".into(), gex_core::Variant::Num(across as f64));
            n.props.insert("vframes".into(), gex_core::Variant::Num(down as f64));
            if !anims.is_empty() {
                n.props.insert("animations".into(), gex_core::Variant::Text(anims));
                n.props.insert("anim_fps".into(), gex_core::Variant::Num(ed.doc.fps as f64));
            }
            st.forget_picture_meta(&sheet);
            st.size_to_picture(id);
            st.status = format!("{} uses {}", n_name(st, id), sheet);
        }
        "picture_layer" => {
            let Some(path) = crate::appearance::dialog::open("Pictures", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tga"]) else { return };
            match image::open(&path) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    ed.checkpoint();
                    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Picture".into());
                    ed.doc.layers.insert(ed.layer + 1, Layer { name, visible: true, opacity: 255, blend: 0 });
                    let blank = ed.doc.blank();
                    for row in &mut ed.doc.cels {
                        row.insert(ed.layer + 1, blank.clone());
                    }
                    ed.layer += 1;
                    let (w, h) = (ed.doc.w, ed.doc.h);
                    let cel = &mut ed.doc.cels[ed.frame][ed.layer];
                    for y in 0..h.min(img.height()) {
                        for x in 0..w.min(img.width()) {
                            let i = ((y * w + x) * 4) as usize;
                            cel[i..i + 4].copy_from_slice(&img.get_pixel(x, y).0);
                        }
                    }
                    ed.touched();
                }
                Err(e) => st.status = format!("couldn't open {}: {}", path.display(), e),
            }
        }
        "sprite.undo" => ed.undo(),
        "sprite.redo" => ed.redo(),
        "copy" | "cut" => {
            kit.clip = Some(ed.copy());
            if id == "cut" {
                ed.checkpoint();
                ed.clear_sel();
                ed.touched();
            }
        }
        "paste" => {
            if let Some((w, h, px)) = kit.clip.clone() {
                ed.checkpoint();
                let (x, y) = ed.sel.map(|s| (s.0, s.1)).unwrap_or((0, 0));
                ed.sel = None;
                ed.mask = None;
                ed.stamp(x, y, w, h, &px);
                ed.sel = Some((x, y, w as i32, h as i32));
                ed.set_mask(ed.sel_mask());
                pick(kit, Tool::Move);
                ed.touched();
            }
        }
        "sprite.clear" => {
            ed.checkpoint();
            ed.clear_sel();
            ed.touched();
        }
        "sprite.fill" | "sprite.stroke" => {
            ed.checkpoint();
            if id == "sprite.fill" {
                ed.fill_sel(kit.color);
            } else {
                ed.stroke(kit.color);
            }
            ed.touched();
        }
        "sprite.flip_h" | "sprite.flip_v" => {
            ed.checkpoint();
            ed.flip(id == "sprite.flip_h");
            ed.touched();
        }
        "sprite.replace_color" => {
            ed.checkpoint();
            let n = ed.doc.replace(ed.layer, kit.color2, kit.color);
            st.status = format!("{} pixel{} changed", n, if n == 1 { "" } else { "s" });
            ed.touched();
        }
        "sprite.outline" => {
            ed.checkpoint();
            ed.doc.outline(ed.layer, kit.color, false);
            ed.touched();
        }
        "sprite.canvas_size" => ed.resize = Some((ed.doc.w, ed.doc.h, true)),
        "sprite.select_all" => {
            ed.sel = Some((0, 0, ed.doc.w as i32, ed.doc.h as i32));
            ed.mask = None;
        }
        "sprite.deselect" => ed.deselect(),
        "sprite.reselect" => {
            if let Some((s, m)) = ed.last_sel.clone() {
                let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
                if m.as_ref().is_none_or(|m| m.len() == (w * h) as usize) && s.is_none_or(|(x, y, sw, sh)| x >= 0 && y >= 0 && x + sw <= w && y + sh <= h) {
                    ed.sel = s;
                    ed.mask = m;
                }
            }
        }
        "sprite.invert" => {
            let m: Vec<bool> = if ed.sel.is_none() { vec![true; (ed.doc.w * ed.doc.h) as usize] } else { ed.sel_mask().iter().map(|b| !b).collect() };
            ed.set_mask(m);
        }
        "sprite.select_content" => {
            let m: Vec<bool> = ed.doc.cels[ed.frame][ed.layer].chunks(4).map(|p| p[3] > 0).collect();
            ed.set_mask(m);
        }
        "sprite.new_layer" => {
            ed.checkpoint();
            let n = ed.doc.layers.len() + 1;
            ed.doc.layers.insert(ed.layer + 1, Layer { name: format!("Layer {}", n), visible: true, opacity: 255, blend: 0 });
            let blank = ed.doc.blank();
            for row in &mut ed.doc.cels {
                row.insert(ed.layer + 1, blank.clone());
            }
            ed.layer += 1;
            ed.touched();
        }
        "sprite.layer_visible" => {
            ed.checkpoint();
            let l = &mut ed.doc.layers[ed.layer];
            l.visible = !l.visible;
            ed.touched();
        }
        "sprite.layer_rename" => ed.renaming = Some((ed.layer, ed.doc.layers[ed.layer].name.clone())),
        "sprite.prev_layer" => ed.layer = ed.layer.saturating_sub(1),
        "sprite.next_layer" => ed.layer = (ed.layer + 1).min(ed.doc.layers.len() - 1),
        "sprite.new_frame" => new_frame(ed, false),
        "sprite.new_empty_frame" => new_frame(ed, true),
        "sprite.remove_frame" if frames > 1 => {
            ed.checkpoint();
            ed.doc.remove_frame(ed.frame);
            ed.fix_indexes();
            ed.range_end = ed.frame;
            ed.touched();
        }
        "sprite.prev_frame" | "sprite.next_frame" | "sprite.first_frame" | "sprite.last_frame" | "sprite.prev_tag_frame" | "sprite.next_tag_frame" => {
            let (a, b) = if id.ends_with("tag_frame") { play_range(ed) } else { (0, frames - 1) };
            let n = b - a + 1;
            ed.frame = match id {
                "sprite.first_frame" => 0,
                "sprite.last_frame" => frames - 1,
                _ if id.starts_with("sprite.prev") => a + (ed.frame.clamp(a, b) - a + n - 1) % n,
                _ => a + (ed.frame.clamp(a, b) - a + 1) % n,
            };
            ed.range_end = ed.frame;
        }
        "sprite.play" => ed.playing = if ed.playing.is_some() { None } else { Some(now) },
        "sprite.onion" => kit.onion = !kit.onion,
        "sprite.timeline" => kit.timeline = !kit.timeline,
        "sprite.grid" => kit.grid = !kit.grid,
        "sprite.zoom_in" => zoom_step(ed, view, None, 1),
        "sprite.zoom_out" => zoom_step(ed, view, None, -1),
        "sprite.center" => ed.pan = Vec2::ZERO,
        "sprite.swap_colors" => std::mem::swap(&mut kit.color, &mut kit.color2),
        "sprite.prev_color" | "sprite.next_color" if !ed.doc.palette.is_empty() => {
            let n = ed.doc.palette.len();
            kit.color = match ed.doc.palette.iter().position(|c| *c == kit.color) {
                Some(i) if id == "sprite.prev_color" => ed.doc.palette[(i + n - 1) % n],
                Some(i) => ed.doc.palette[(i + 1) % n],
                None => ed.doc.palette[0],
            };
        }
        "sprite.brush_bigger" => kit.size = (kit.size + 1).min(64),
        "sprite.brush_smaller" => kit.size = (kit.size - 1).max(1),
        z if z.starts_with("sprite.zoom_") => {
            if let Ok(pct) = z["sprite.zoom_".len()..].parse::<f32>() {
                zoom_to(ed, view, None, pct / 100.0);
            }
        }
        _ => {}
    }
}

/// Aseprite's context bar: the tool's options.
fn context_bar(ui: &mut egui::Ui, kit: &mut Kit) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(kit.tool.name()).strong());
        ui.separator();
        let t = kit.tool;
        if matches!(t, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Spray | Tool::Curve | Tool::Blur | Tool::Jumble) {
            ui.selectable_value(&mut kit.round, true, "●").on_hover_text("Round brush");
            ui.selectable_value(&mut kit.round, false, "■").on_hover_text("Square brush");
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut kit.size).range(1..=64)).tip(format!("Brush size ({} and {})", crate::shortcuts::label("sprite.brush_smaller"), crate::shortcuts::label("sprite.brush_bigger")));
        }
        if matches!(t, Tool::Pencil | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Spray | Tool::Curve | Tool::Contour | Tool::Polygon | Tool::Text) {
            ui.label("Ink");
            let name = Ink::ALL.iter().find(|i| i.0 == kit.ink).map(|i| i.1).unwrap_or("Simple");
            egui::ComboBox::from_id_salt("pixel ink").selected_text(name).show_ui(ui, |ui| {
                for (ink, name, tip) in Ink::ALL {
                    if ink != Ink::Shading || t == Tool::Pencil {
                        ui.selectable_value(&mut kit.ink, ink, name).on_hover_text(tip);
                    }
                }
            });
        }
        match t {
            Tool::Pencil => {
                ui.checkbox(&mut kit.perfect, "Pixel-perfect").tip("Smooths 1-pixel lines by leaving out L-shaped corners");
            }
            Tool::Text => {
                ui.add(egui::TextEdit::singleline(&mut kit.text).desired_width(120.0)).on_hover_text("The words to put down (click the canvas where they go)");
                ui.label("Size");
                ui.add(egui::DragValue::new(&mut kit.text_size).range(4.0..=128.0));
            }
            Tool::Rect | Tool::Ellipse => {
                ui.checkbox(&mut kit.filled, "Filled").tip(format!("Or press {} again", crate::shortcuts::label(if t == Tool::Rect { "sprite.rect" } else { "sprite.ellipse" })));
            }
            Tool::Fill | Tool::Wand => {
                let mut contiguous = !kit.fill_all;
                if ui.checkbox(&mut contiguous, "Contiguous").tip("Only the pixels touching; off: every pixel of that color").changed() {
                    kit.fill_all = !contiguous;
                }
            }
            Tool::Gradient => {
                ui.checkbox(&mut kit.dither, "Dithered").tip("Only the two colors, in a checker pattern that fades (pixel art); off: blended");
            }
            _ => {}
        }
        if t.selects() {
            for (m, label, tip) in [(SelMode::Replace, "Replace", "A new selection"), (SelMode::Add, "Add", "Adds to the selection (or hold Shift)"), (SelMode::Subtract, "Subtract", "Takes away from it (or hold Alt)"), (SelMode::Intersect, "Intersect", "Keeps where they overlap (or hold Shift+Alt)")] {
                ui.selectable_value(&mut kit.sel_mode, m, label).on_hover_text(tip);
            }
        }
        ui.separator();
        ui.label("Symmetry");
        ui.toggle_value(&mut kit.mirror_x, "↔").on_hover_text("Draws on both sides at once (across)");
        ui.toggle_value(&mut kit.mirror_y, "↕").on_hover_text("Draws on both sides at once (up and down)");
    });
}

/// The color bar on the left, as Aseprite's: the palette, then the foreground and background colors.
fn color_bar(ui: &mut egui::Ui, kit: &mut Kit, ed: &mut Ed) {
    egui::ScrollArea::vertical().id_salt("pixel colors").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(1.0);
            for (i, c) in ed.doc.palette.iter().enumerate() {
                let r = swatch(ui, *c, 16.0, *c == kit.color || *c == kit.color2).tip(format!("{}: left click for the foreground, right click for the background, middle click takes it off", hex(*c)));
                if r.clicked() {
                    kit.color = *c;
                }
                if r.secondary_clicked() {
                    kit.color2 = *c;
                }
                if r.middle_clicked() {
                    remove = Some(i);
                }
            }
            if ui.add_sized([16.0, 16.0], egui::Button::new("+")).tip("Adds the foreground color to the palette (kept in the file)").clicked() && !ed.doc.palette.contains(&kit.color) {
                ed.checkpoint();
                ed.doc.palette.push(kit.color);
                ed.touched();
            }
        });
        if let Some(i) = remove {
            ed.checkpoint();
            ed.doc.palette.remove(i);
            ed.touched();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba_unmultiplied(&mut kit.color).tip("Foreground color (left button)");
            if ui.small_button("⇄").tip(crate::shortcuts::tip("Swap the colors", "sprite.swap_colors")).clicked() {
                std::mem::swap(&mut kit.color, &mut kit.color2);
            }
            ui.color_edit_button_srgba_unmultiplied(&mut kit.color2).tip("Background color (right button)");
        });
        ui.label(RichText::new(format!("{}  ·  {}", hex(kit.color), hex(kit.color2))).small().color(theme::text_dim()));
        ui.add_space(4.0);
        ui.label(RichText::new("Palette from Lospec").small());
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut kit.lospec).hint_text("sweetie-16").desired_width(90.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.small_button("Load").tip("A palette's name from lospec.com/palette-list (like endesga-32)").clicked() || enter {
                kit.lospec_note = "loading…".into();
                load_lospec(kit, ui.ctx());
            }
        });
        if !kit.lospec_note.is_empty() {
            ui.label(RichText::new(&kit.lospec_note).small().color(theme::text_dim()));
        }
        // The sprite at its real size (and twice that while small), as the game shows it.
        if let Some(t) = &ed.tex {
            ui.add_space(6.0);
            ui.label(RichText::new("Preview").small());
            let (w, h) = (ed.doc.w as f32, ed.doc.h as f32);
            let k = if w.max(h) <= 64.0 { 2.0 } else { 1.0 };
            let fit = (140.0 / (w * k)).min(140.0 / (h * k)).min(1.0);
            let size = Vec2::new(w, h) * k * fit;
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            checker(ui.painter(), r, 4.0);
            ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    });
}

/// The tool bar on the right, as Aseprite's: one button for each group of tools (right click
/// for the others in it).
fn tool_bar(ui: &mut egui::Ui, kit: &mut Kit) {
    egui::ScrollArea::vertical().id_salt("pixel tool bar").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (g, group) in GROUPS.iter().enumerate() {
            let t = if group.contains(&kit.tool) { kit.tool } else { kit.shown[g] };
            let on = group.contains(&kit.tool);
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            let vis = ui.style().interact_selectable(&resp, on);
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 3.0, if on { ui.visuals().selection.bg_fill } else { vis.weak_bg_fill });
            }
            tool_icon(ui.painter(), r.shrink(7.0), t, vis.text_color(), kit.filled);
            if group.len() > 1 {
                let c = r.right_bottom() - Vec2::new(4.0, 4.0);
                ui.painter().add(egui::Shape::convex_polygon(vec![c, c - Vec2::new(5.0, 0.0), c - Vec2::new(0.0, 5.0)], vis.text_color(), Stroke::NONE));
            }
            let name = TOOLS.iter().find(|x| x.0 == t).map(|x| (x.1, x.2, x.3)).unwrap_or(("", "", ""));
            let resp = resp.tip(format!("{}\n{}{}", crate::shortcuts::tip(name.0, name.2), name.1, if group.len() > 1 { "\nRight click: the other tools here" } else { "" }));
            if resp.clicked() {
                pick(kit, t);
            }
            if group.len() > 1 {
                resp.context_menu(|ui| {
                    for t in group.iter() {
                        let (_, name, _, id) = TOOLS.iter().find(|x| x.0 == *t).copied().unwrap_or((*t, "", "", ""));
                        if ui.add(egui::Button::new(name).shortcut_text(crate::shortcuts::label(id)).selected(kit.tool == *t)).clicked() {
                            pick(kit, *t);
                            ui.close();
                        }
                    }
                });
            }
        }
    });
}

/// A tool's picture, drawn in lines (in the spirit of Aseprite's).
fn tool_icon(p: &egui::Painter, r: Rect, t: Tool, c: Color32, filled: bool) {
    let s = Stroke::new(1.5, c);
    let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * r.width() / 16.0;
    let dashed = |p: &egui::Painter, pts: &[Pos2]| {
        p.add(egui::Shape::dashed_line(pts, Stroke::new(1.5, c), 2.5, 2.0));
    };
    match t {
        Tool::Marquee => dashed(p, &[at(1.0, 2.0), at(15.0, 2.0), at(15.0, 14.0), at(1.0, 14.0), at(1.0, 2.0)]),
        Tool::EllipseMarquee => {
            let pts: Vec<Pos2> = (0..=24).map(|k| {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                at(8.0 + 7.0 * a.cos(), 8.0 + 6.0 * a.sin())
            }).collect();
            dashed(p, &pts);
        }
        Tool::Lasso => {
            let pts: Vec<Pos2> = (0..=20).map(|k| {
                let a = k as f32 / 20.0 * std::f32::consts::TAU;
                at(8.0 + 6.5 * a.cos(), 6.5 + 4.5 * a.sin())
            }).collect();
            p.add(egui::Shape::line(pts, s));
            p.line_segment([at(5.0, 10.5), at(3.0, 15.0)], s);
        }
        Tool::Wand => {
            p.line_segment([at(2.0, 15.0), at(10.0, 7.0)], Stroke::new(2.5, c));
            for (a, b) in [((12.0, 1.0), (12.0, 7.0)), ((9.0, 4.0), (15.0, 4.0)), ((10.0, 2.0), (14.0, 6.0)), ((14.0, 2.0), (10.0, 6.0))] {
                p.line_segment([at(a.0, a.1), at(b.0, b.1)], Stroke::new(1.0, c));
            }
        }
        Tool::Pencil => {
            p.line_segment([at(4.0, 12.0), at(13.0, 3.0)], Stroke::new(3.5, c));
            p.add(egui::Shape::convex_polygon(vec![at(2.0, 14.0), at(3.0, 10.5), at(5.5, 13.0)], c, Stroke::NONE));
        }
        Tool::Spray => {
            p.rect_stroke(Rect::from_min_max(at(2.0, 7.0), at(8.0, 15.0)), 1.0, s, egui::StrokeKind::Middle);
            p.line_segment([at(4.0, 7.0), at(4.0, 4.5)], s);
            for (x, y) in [(11.0, 3.0), (14.0, 5.0), (12.0, 7.0), (15.0, 2.0), (14.5, 8.5)] {
                p.circle_filled(at(x, y), 1.0, c);
            }
        }
        Tool::Eraser => {
            let body = vec![at(1.5, 10.0), at(7.5, 4.0), at(14.5, 11.0), at(8.5, 15.0)];
            p.add(egui::Shape::convex_polygon(vec![at(1.5, 10.0), at(4.5, 7.0), at(11.5, 13.0), at(8.5, 15.0)], c, Stroke::NONE));
            p.add(egui::Shape::closed_line(body, s));
        }
        Tool::Picker => {
            p.line_segment([at(2.5, 13.5), at(10.0, 6.0)], Stroke::new(2.0, c));
            p.circle_filled(at(12.0, 4.0), 3.0, c);
            p.line_segment([at(8.0, 3.0), at(13.0, 8.0)], Stroke::new(1.5, c));
        }
        Tool::Zoom => {
            p.circle_stroke(at(6.5, 6.5), r.width() / 16.0 * 4.5, s);
            p.line_segment([at(10.0, 10.0), at(15.0, 15.0)], Stroke::new(2.5, c));
        }
        Tool::Hand => {
            for (k, top) in [3.5f32, 2.0, 2.5, 4.0].iter().enumerate() {
                let x = 4.5 + k as f32 * 2.6;
                p.line_segment([at(x, *top), at(x, 9.0)], Stroke::new(2.0, c));
            }
            p.rect_filled(Rect::from_min_max(at(3.5, 8.0), at(13.5, 14.0)), 3.0, c);
            p.line_segment([at(3.5, 11.0), at(1.5, 8.0)], Stroke::new(2.0, c));
        }
        Tool::Move => {
            p.line_segment([at(8.0, 1.0), at(8.0, 15.0)], s);
            p.line_segment([at(1.0, 8.0), at(15.0, 8.0)], s);
            for (tip, a, b) in [((8.0, 1.0), (6.0, 3.5), (10.0, 3.5)), ((8.0, 15.0), (6.0, 12.5), (10.0, 12.5)), ((1.0, 8.0), (3.5, 6.0), (3.5, 10.0)), ((15.0, 8.0), (12.5, 6.0), (12.5, 10.0))] {
                p.add(egui::Shape::convex_polygon(vec![at(tip.0, tip.1), at(a.0, a.1), at(b.0, b.1)], c, Stroke::NONE));
            }
        }
        Tool::Fill => {
            p.add(egui::Shape::closed_line(vec![at(2.0, 7.0), at(7.0, 2.0), at(13.0, 8.0), at(8.0, 13.0)], s));
            p.add(egui::Shape::convex_polygon(vec![at(2.0, 7.0), at(13.0, 8.0), at(8.0, 13.0)], c, Stroke::NONE));
            p.circle_filled(at(14.0, 12.5), 1.6, c);
        }
        Tool::Gradient => {
            for k in 0..6 {
                let x = 2.0 + k as f32 * 2.0;
                p.rect_filled(Rect::from_min_max(at(x, 3.0), at(x + 2.0, 13.0)), 0.0, theme::alpha(c, (40 + k * 43) as u8));
            }
            p.rect_stroke(Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0)), 0.0, Stroke::new(1.0, c), egui::StrokeKind::Middle);
        }
        Tool::Line => {
            p.line_segment([at(2.0, 14.0), at(14.0, 2.0)], Stroke::new(2.0, c));
        }
        Tool::Rect => {
            let b = Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0));
            if filled {
                p.rect_filled(b, 0.0, c);
            } else {
                p.rect_stroke(b, 0.0, s, egui::StrokeKind::Middle);
            }
        }
        Tool::Ellipse => {
            let rad = r.width() / 16.0 * 6.0;
            if filled {
                p.circle_filled(at(8.0, 8.0), rad, c);
            } else {
                p.circle_stroke(at(8.0, 8.0), rad, s);
            }
        }
        Tool::PolyLasso => dashed(p, &[at(2.0, 4.0), at(10.0, 2.0), at(14.0, 9.0), at(7.0, 14.0), at(3.0, 10.0), at(2.0, 4.0)]),
        Tool::Curve => {
            let pts: Vec<Pos2> = (0..=16).map(|k| {
                let t = k as f32 / 16.0;
                let u = 1.0 - t;
                at(u * u * 2.0 + 2.0 * u * t * 3.0 + t * t * 14.0, u * u * 14.0 + 2.0 * u * t * 1.0 + t * t * 4.0)
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0, c)));
        }
        Tool::Polygon => {
            p.add(egui::Shape::closed_line(vec![at(3.0, 3.0), at(13.0, 5.0), at(11.0, 14.0), at(2.0, 11.0)], s));
            for q in [at(3.0, 3.0), at(13.0, 5.0), at(11.0, 14.0), at(2.0, 11.0)] {
                p.rect_filled(Rect::from_center_size(q, Vec2::splat(r.width() / 16.0 * 2.5)), 0.0, c);
            }
        }
        Tool::Blur => {
            p.circle_filled(at(8.0, 10.0), r.width() / 16.0 * 4.5, c);
            p.add(egui::Shape::convex_polygon(vec![at(8.0, 1.0), at(12.0, 8.0), at(4.0, 8.0)], c, Stroke::NONE));
        }
        Tool::Jumble => {
            for (x, y) in [(2.0, 2.0), (9.0, 3.0), (5.0, 7.0), (12.0, 9.0), (3.0, 12.0), (9.0, 12.0)] {
                p.rect_filled(Rect::from_min_size(at(x, y), Vec2::splat(r.width() / 16.0 * 3.0)), 0.0, c);
            }
        }
        Tool::Text => {
            p.line_segment([at(2.5, 3.0), at(13.5, 3.0)], Stroke::new(2.5, c));
            p.line_segment([at(8.0, 3.0), at(8.0, 14.0)], Stroke::new(2.5, c));
        }
        Tool::Contour => {
            let pts = vec![at(3.0, 4.0), at(9.0, 2.0), at(14.0, 6.0), at(11.0, 10.0), at(13.0, 14.0), at(5.0, 13.0), at(2.0, 9.0)];
            p.add(egui::Shape::closed_line(pts, s));
        }
    }
}

/// Aseprite's status bar: the tool, where the mouse is, the selection, the frame and the zoom.
fn status_bar(ui: &mut egui::Ui, kit: &Kit, ed: &Ed) {
    ui.horizontal(|ui| {
        let dim = |t: String| RichText::new(t).small().color(theme::text_dim());
        ui.label(dim(kit.tool.name().to_string()));
        if let Some((x, y)) = ed.hover {
            ui.label(dim(format!("Pos {} {}", x, y)));
        }
        if let Some((_, _, w, h)) = ed.sel {
            ui.label(dim(format!("Selection {}×{}", w, h)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(dim(format!("{}%", (ed.zoom * 100.0).round())));
            ui.label(dim(format!("Frame {} of {}", ed.frame + 1, ed.doc.frames())));
            ui.label(dim(format!("{}×{}", ed.doc.w, ed.doc.h)));
        });
    });
}

fn n_name(st: &EditorState, id: gex_core::ObjectId) -> String {
    st.tree.objects.get(id).map(|n| n.name.clone()).unwrap_or_default()
}

fn export_gif(st: &EditorState, res: &str, doc: &Doc) -> String {
    let out = if ext_of(res) == "gif" { format!("{}_animated.gif", stem_of(res)) } else { format!("{}.gif", stem_of(res)) };
    let Some(path) = st.project.res_to_path(&out) else { return "couldn't export".into() };
    let r = gif(doc).and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string()));
    match r {
        Ok(()) => format!("saved {}", out),
        Err(e) => format!("couldn't save {}: {}", out, e),
    }
}

/// The frames as an animated GIF that loops.
fn gif(doc: &Doc) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
        enc.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        let ms = (1000.0 / doc.fps.max(0.5)).round() as u32;
        let frames = (0..doc.frames()).filter_map(|i| {
            let img = image::RgbaImage::from_raw(doc.w, doc.h, doc.composite(i))?;
            Some(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(ms, 1)))
        });
        enc.encode_frames(frames).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The picture with zoom and pan, and drawing on it. True while the mouse is over it.
fn canvas_ui(ui: &mut egui::Ui, rect: Rect, kit: &mut Kit, ed: &mut Ed, typing: bool) -> bool {
    let ctx = ui.ctx().clone();
    let resp = ui.interact(rect, ui.id().with("pixel canvas"), Sense::click_and_drag());
    let (w, h) = (ed.doc.w as f32, ed.doc.h as f32);
    if !ed.user_zoom && ed.drag.is_none() && (rect.size() - ed.view_size).length() > 2.0 {
        ed.fitted = false;
    }
    ed.view_size = rect.size();
    if !ed.fitted && rect.width() > 10.0 {
        let z = ((rect.width() - 24.0) / w).min((rect.height() - 24.0) / h).max(0.25);
        ed.zoom = if z >= 1.0 { z.floor() } else { z };
        ed.pan = Vec2::ZERO;
        ed.fitted = true;
    }
    // Zoom at the mouse, in steps that keep pixels square.
    if resp.hovered() {
        let scroll: f32 = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).sum());
        if scroll != 0.0 {
            zoom_step(ed, rect.center(), resp.hover_pos(), if scroll > 0.0 { 1 } else { -1 });
        }
    }
    let size = Vec2::new(w, h) * ed.zoom;
    let origin = (rect.center() + ed.pan - size / 2.0).round();
    let img_rect = Rect::from_min_size(origin, size);
    let zoom = ed.zoom;
    let to_px = move |p: Pos2| -> (i32, i32) {
        let v = (p - origin) / zoom;
        (v.x.floor() as i32, v.y.floor() as i32)
    };
    // Pan: the hand, the middle button, or Space held.
    let space = !typing && ui.input(|i| i.key_down(egui::Key::Space));
    let panning = resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Primary) && (kit.tool == Tool::Hand || space));
    if panning {
        ed.pan += resp.drag_delta();
    }
    let pointer = resp.hover_pos().or(ui.input(|i| i.pointer.interact_pos()));
    let (pressed, down, alt, shift, ctrl, which) = ui.input(|i| {
        let which = if i.pointer.button_down(egui::PointerButton::Secondary) { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
        (
            i.pointer.button_pressed(egui::PointerButton::Primary) || i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.button_down(egui::PointerButton::Primary) || i.pointer.button_down(egui::PointerButton::Secondary),
            i.modifiers.alt,
            i.modifiers.shift,
            i.modifiers.command,
            which,
        )
    });
    let playing = ed.playing.is_some();
    if pressed && resp.hovered() && !panning && kit.tool != Tool::Hand && !space && !playing {
        if let Some(p) = pointer {
            let at = to_px(p);
            if kit.tool == Tool::Zoom {
                let out = alt || which == egui::PointerButton::Secondary;
                zoom_step(ed, rect.center(), Some(p), if out { -1 } else { 1 });
            } else if matches!(kit.tool, Tool::Polygon | Tool::PolyLasso) && !ctrl {
                // A corner; the first one again, or a double-click, closes it.
                let close = ed.poly.len() >= 3 && (ed.poly[0] == at || resp.double_clicked());
                if close {
                    let mode = match (shift, alt) {
                        (true, true) => SelMode::Intersect,
                        (true, false) => SelMode::Add,
                        (false, true) => SelMode::Subtract,
                        _ => kit.sel_mode,
                    };
                    finish_poly(kit, ed, mode);
                } else if ed.poly.last() != Some(&at) {
                    ed.poly.push(at);
                }
            } else if kit.tool == Tool::Text && !ctrl {
                ed.text_at = Some((at, p));
            } else if ctrl && ed.drag.is_none() {
                // Ctrl held: the Move tool for this drag (as in Aseprite).
                kit.back = Some(kit.tool);
                kit.tool = Tool::Move;
                start_drag(kit, ed, at, which, false, SelMode::Replace);
            } else if (alt && !kit.tool.selects()) || kit.tool == Tool::Picker {
                if let Some(c) = ed.pixel(ed.frame, at.0, at.1) {
                    if which == egui::PointerButton::Secondary {
                        kit.color2 = c;
                    } else {
                        kit.color = c;
                    }
                }
            } else {
                let mode = match (shift, alt) {
                    (true, true) => SelMode::Intersect,
                    (true, false) if kit.tool.selects() => SelMode::Add,
                    (false, true) => SelMode::Subtract,
                    _ => kit.sel_mode,
                };
                start_drag(kit, ed, at, which, shift, mode);
            }
        }
    }
    if let (Some(_), Some(p)) = (&ed.drag, pointer) {
        let at = to_px(p);
        if down {
            continue_drag(kit, ed, at, shift);
            if kit.tool == Tool::Spray {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        } else {
            end_drag(kit, ed);
        }
    } else if ed.drag.is_some() && !down {
        end_drag(kit, ed);
    }
    // Pictures: the frame (rebuilt when it changes) and onion skin.
    if let Some(t0) = ed.playing {
        let now = ui.input(|i| i.time);
        let (a, b) = play_range(ed);
        let n = b - a + 1;
        let k = ((now - t0) * ed.doc.fps.max(0.5) as f64) as usize % n;
        ed.frame = a + k;
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(1.0 / ed.doc.fps.max(0.5)));
    }
    let key = (ed.frame, ed.version);
    if ed.shown != Some(key) || ed.tex.is_none() {
        let img = egui::ColorImage::from_rgba_unmultiplied([ed.doc.w as usize, ed.doc.h as usize], &ed.doc.composite(ed.frame));
        match &mut ed.tex {
            Some(t) => t.set(img, egui::TextureOptions::NEAREST),
            None => ed.tex = Some(ctx.load_texture("pixel sprite", img, egui::TextureOptions::NEAREST)),
        }
        ed.onion_tex = None;
        ed.shown = Some(key);
    }
    if kit.onion && ed.onion_tex.is_none() && ed.doc.frames() > 1 && !playing {
        let mut px = ed.doc.blank();
        for (f, tint) in [(ed.frame.checked_sub(1), [255u8, 60, 60]), (Some(ed.frame + 1).filter(|f| *f < ed.doc.frames()), [60, 120, 255])] {
            let Some(f) = f else { continue };
            for (d, s) in px.as_chunks_mut::<4>().0.iter_mut().zip(ed.doc.composite(f).as_chunks::<4>().0.iter()) {
                if s[3] > 0 {
                    blend(d, [((s[0] as u16 + tint[0] as u16) / 2) as u8, ((s[1] as u16 + tint[1] as u16) / 2) as u8, ((s[2] as u16 + tint[2] as u16) / 2) as u8, (s[3] as u16 * 80 / 255) as u8]);
                }
            }
        }
        let img = egui::ColorImage::from_rgba_unmultiplied([ed.doc.w as usize, ed.doc.h as usize], &px);
        ed.onion_tex = Some(ctx.load_texture("pixel onion", img, egui::TextureOptions::NEAREST));
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::bg_deep());
    let shown = img_rect.intersect(rect);
    // See-through shows as a checkerboard, its squares a whole number of pixels.
    let cell = ed.zoom * (8.0 / ed.zoom).ceil().max(1.0);
    let board = kit.board.get_or_insert_with(|| {
        let img = egui::ColorImage::new([2, 2], vec![Color32::from_gray(200), Color32::from_gray(150), Color32::from_gray(150), Color32::from_gray(200)]);
        ctx.load_texture("pixel checker", img, egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::NEAREST })
    });
    let a = (shown.min - img_rect.min) / (cell * 2.0);
    let b = (shown.max - img_rect.min) / (cell * 2.0);
    p.image(board.id(), shown, Rect::from_min_max(a.to_pos2(), b.to_pos2()), Color32::WHITE);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if kit.onion && !playing {
        if let Some(t) = &ed.onion_tex {
            p.image(t.id(), img_rect, uv, Color32::WHITE);
        }
    }
    if let Some(t) = &ed.tex {
        if kit.tiled {
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let r = img_rect.translate(Vec2::new(dx as f32 * img_rect.width(), dy as f32 * img_rect.height()));
                p.image(t.id(), r, uv, Color32::from_white_alpha(150));
            }
        }
        p.image(t.id(), img_rect, uv, Color32::WHITE);
    }
    // The pixel grid, only where it's on screen and the pixels are big enough.
    if kit.grid && ed.zoom >= 6.0 {
        let line = Stroke::new(1.0, Color32::from_black_alpha(70));
        let (x0, x1) = (((shown.min.x - origin.x) / ed.zoom).floor() as i32, ((shown.max.x - origin.x) / ed.zoom).ceil() as i32);
        let (y0, y1) = (((shown.min.y - origin.y) / ed.zoom).floor() as i32, ((shown.max.y - origin.y) / ed.zoom).ceil() as i32);
        for x in x0.max(0)..=x1.min(ed.doc.w as i32) {
            let sx = origin.x + x as f32 * ed.zoom;
            p.line_segment([Pos2::new(sx, shown.min.y), Pos2::new(sx, shown.max.y)], line);
        }
        for y in y0.max(0)..=y1.min(ed.doc.h as i32) {
            let sy = origin.y + y as f32 * ed.zoom;
            p.line_segment([Pos2::new(shown.min.x, sy), Pos2::new(shown.max.x, sy)], line);
        }
    }
    p.rect_stroke(img_rect, 0.0, Stroke::new(1.0, theme::gray()), egui::StrokeKind::Outside);
    // A polygon being clicked: its corners so far, and on to the mouse.
    if !ed.poly.is_empty() {
        let c = |q: (i32, i32)| origin + (Vec2::new(q.0 as f32, q.1 as f32) + Vec2::splat(0.5)) * ed.zoom;
        let mut pts: Vec<Pos2> = ed.poly.iter().map(|q| c(*q)).collect();
        if let Some(m) = pointer.filter(|_| resp.hovered()) {
            pts.push(m);
        }
        p.add(egui::Shape::line(pts.clone(), Stroke::new(3.0, Color32::BLACK)));
        p.add(egui::Shape::line(pts, Stroke::new(1.0, Color32::WHITE)));
        p.circle_stroke(c(ed.poly[0]), 4.0, Stroke::new(1.5, Color32::WHITE));
        if kit.tool != Tool::Polygon && kit.tool != Tool::PolyLasso {
            ed.poly.clear();
        }
    }
    if let Some((sx, sy, sw, sh)) = ed.sel {
        let r = Rect::from_min_size(origin + Vec2::new(sx as f32, sy as f32) * ed.zoom, Vec2::new(sw as f32, sh as f32) * ed.zoom);
        // A shaped selection: its edge, pixel by pixel (a box around it when that's too many).
        let mut edges = Vec::new();
        if ed.mask.is_some() && sw * sh <= 512 * 512 {
            let z = ed.zoom;
            let at = |x: i32, y: i32| origin + Vec2::new(x as f32, y as f32) * z;
            'out: for y in sy..sy + sh {
                for x in sx..sx + sw {
                    if !ed.in_sel(x, y) {
                        continue;
                    }
                    for (dx, dy, a, b) in [(-1, 0, (x, y), (x, y + 1)), (1, 0, (x + 1, y), (x + 1, y + 1)), (0, -1, (x, y), (x + 1, y)), (0, 1, (x, y + 1), (x + 1, y + 1))] {
                        if !ed.in_sel(x + dx, y + dy) {
                            edges.push([at(a.0, a.1), at(b.0, b.1)]);
                        }
                    }
                    if edges.len() > 40_000 {
                        edges.clear();
                        break 'out;
                    }
                }
            }
        }
        if edges.is_empty() {
            p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
            p.add(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, Color32::WHITE), 4.0, 4.0));
        } else {
            for e in &edges {
                p.line_segment(*e, Stroke::new(3.0, Color32::BLACK));
            }
            for e in &edges {
                p.line_segment(*e, Stroke::new(1.0, Color32::WHITE));
            }
        }
    }
    // Where the brush lands.
    if let Some(m) = resp.hover_pos() {
        let (x, y) = to_px(m);
        let s = match kit.tool {
            Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Curve | Tool::Blur | Tool::Jumble => kit.size.max(1),
            Tool::Spray => kit.size.max(1) * 4 + 3,
            _ => 1,
        };
        let o = s / 2;
        let r = Rect::from_min_size(origin + Vec2::new((x - o) as f32, (y - o) as f32) * ed.zoom, Vec2::splat(s as f32 * ed.zoom));
        p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
        p.rect_stroke(r.expand(1.0), 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
        ed.hover = (x >= 0 && y >= 0 && x < ed.doc.w as i32 && y < ed.doc.h as i32).then_some((x, y));
        let icon = match kit.tool {
            Tool::Hand => egui::CursorIcon::Grab,
            Tool::Move => egui::CursorIcon::Move,
            Tool::Zoom => egui::CursorIcon::ZoomIn,
            _ if space => egui::CursorIcon::Grab,
            _ => egui::CursorIcon::Crosshair,
        };
        ctx.set_cursor_icon(icon);
    }
    if !resp.hovered() {
        ed.hover = None;
    }
    resp.hovered() || ed.drag.is_some()
}

fn play_range(ed: &Ed) -> (usize, usize) {
    // A tag the current frame is in plays alone; otherwise every frame.
    ed.doc
        .tags
        .iter()
        .find(|t| ed.frame >= t.from.min(t.to) && ed.frame <= t.to.max(t.from))
        .map(|t| (t.from.min(t.to), t.to.max(t.from).min(ed.doc.frames() - 1)))
        .unwrap_or((0, ed.doc.frames() - 1))
}

fn start_drag(kit: &mut Kit, ed: &mut Ed, at: (i32, i32), button: egui::PointerButton, shift: bool, mode: SelMode) {
    ed.checkpoint();
    let base = ed.doc.cels[ed.frame][ed.layer].clone();
    let start = if shift && kit.tool == Tool::Pencil { ed.last_point.unwrap_or(at) } else { at };
    let before = if kit.tool.selects() { ed.sel_mask() } else { Vec::new() };
    ed.drag = Some(Drag { button, start, last: start, base, points: vec![start], sel: ed.sel, mask: ed.mask.clone(), mode, before });
    if kit.tool == Tool::Curve && ed.curve.is_some() {
        // Bending: one undo step with the line it bends.
        ed.undo.pop();
    }
    match kit.tool {
        Tool::Fill => {
            let c = if button == egui::PointerButton::Secondary { kit.color2 } else { kit.color };
            let cel = ed.doc.cels[ed.frame][ed.layer].clone();
            for (x, y) in fill_points(&cel, ed.doc.w, ed.doc.h, at, kit.fill_all) {
                ed.put(x, y, c);
            }
            ed.touched();
        }
        Tool::Wand => {
            let (w, h) = (ed.doc.w, ed.doc.h);
            let mut shape = vec![false; (w * h) as usize];
            if at.0 >= 0 && at.1 >= 0 && at.0 < w as i32 && at.1 < h as i32 {
                for (x, y) in fill_points(&ed.doc.cels[ed.frame][ed.layer], w, h, at, kit.fill_all) {
                    shape[(y * w as i32 + x) as usize] = true;
                }
            }
            let before = ed.drag.as_ref().map(|d| d.before.clone()).unwrap_or_default();
            let m = combine(&before, &shape, mode);
            if mode == SelMode::Replace {
                ed.deselect();
            }
            ed.set_mask(m);
        }
        _ => continue_drag(kit, ed, at, shift),
    }
}

fn constrain(a: (i32, i32), b: (i32, i32), tool: Tool) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    match tool {
        Tool::Line => {
            let (ax, ay) = (dx.abs(), dy.abs());
            if ax > ay * 2 {
                (b.0, a.1)
            } else if ay > ax * 2 {
                (a.0, b.1)
            } else {
                let m = ax.max(ay);
                (a.0 + m * dx.signum(), a.1 + m * dy.signum())
            }
        }
        _ => {
            let m = dx.abs().max(dy.abs());
            (a.0 + m * dx.signum(), a.1 + m * dy.signum())
        }
    }
}

fn continue_drag(kit: &mut Kit, ed: &mut Ed, at: (i32, i32), shift: bool) {
    let Some(d) = &mut ed.drag else { return };
    let color = match (kit.tool, d.button) {
        (Tool::Eraser, _) => [0, 0, 0, 0],
        (_, egui::PointerButton::Secondary) => kit.color2,
        _ => kit.color,
    };
    let (start, last) = (d.start, d.last);
    match kit.tool {
        Tool::Pencil if kit.ink == Ink::Shading => {
            // Each pixel moves once per stroke, however often the brush passes over it.
            let dir: i32 = if d.button == egui::PointerButton::Secondary { -1 } else { 1 };
            let pts = if d.points.len() > 1 { line(last, at) } else { vec![at] };
            d.last = at;
            d.points.push(at);
            let base = d.base.clone();
            let pal = ed.doc.palette.clone();
            let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
            let s = kit.size.max(1);
            let o = s / 2;
            for (px, py) in pts {
                for dy in 0..s {
                    for dx in 0..s {
                        let (x, y) = (px + dx - o, py + dy - o);
                        if x < 0 || y < 0 || x >= w || y >= h || !ed.in_sel(x, y) {
                            continue;
                        }
                        let i = ((y * w + x) * 4) as usize;
                        let was: [u8; 4] = base[i..i + 4].try_into().unwrap_or([0; 4]);
                        let now: [u8; 4] = ed.doc.cels[ed.frame][ed.layer][i..i + 4].try_into().unwrap_or([0; 4]);
                        if was != now || was[3] == 0 {
                            continue;
                        }
                        if let Some(k) = pal.iter().position(|c| *c == was) {
                            let n = (k as i32 + dir).clamp(0, pal.len() as i32 - 1) as usize;
                            ed.put(x, y, pal[n]);
                        }
                    }
                }
            }
            ed.touched();
        }
        Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso => {
            let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
            if d.points.last() != Some(&at) {
                d.points.push(at);
            }
            d.last = at;
            let shape = match kit.tool {
                Tool::Lasso => polygon_mask(&d.points, w, h),
                t => {
                    let mut m = vec![false; (w * h) as usize];
                    let pts = if t == Tool::Marquee { rect_points(start, at, true) } else { ellipse_points(start, at, true) };
                    for (x, y) in pts {
                        if x >= 0 && y >= 0 && x < w && y < h {
                            m[(y * w + x) as usize] = true;
                        }
                    }
                    m
                }
            };
            let m = combine(&d.before, &shape, d.mode);
            ed.set_mask(m);
        }
        Tool::Contour => {
            if d.points.last() != Some(&at) {
                d.points.push(at);
            }
            d.last = at;
            let base = d.base.clone();
            let shape = polygon_mask(&d.points, ed.doc.w as i32, ed.doc.h as i32);
            ed.doc.cels[ed.frame][ed.layer] = base;
            let w = ed.doc.w as i32;
            for (i, on) in shape.iter().enumerate() {
                if *on {
                    ed.ink_put(kit, i as i32 % w, i as i32 / w, color);
                }
            }
            ed.touched();
        }
        Tool::Pencil | Tool::Eraser => {
            if at == last && d.points.len() > 1 {
                return;
            }
            let pts = line(last, at);
            let base = std::mem::take(&mut d.base);
            for p in pts.into_iter().skip(usize::from(d.points.len() > 1)) {
                let Some(d) = &mut ed.drag else { break };
                if d.points.last() != Some(&p) {
                    d.points.push(p);
                }
                let n = d.points.len();
                // Pixel-perfect: put the L's corner back as it was.
                let corner = (kit.perfect && kit.size == 1 && kit.tool == Tool::Pencil && n >= 3 && is_corner(d.points[n - 3], d.points[n - 2], d.points[n - 1])).then(|| d.points.remove(n - 2));
                if let Some((cx, cy)) = corner {
                    if cx >= 0 && cy >= 0 && cx < ed.doc.w as i32 && cy < ed.doc.h as i32 && ed.in_sel(cx, cy) {
                        let i = ((cy as u32 * ed.doc.w + cx as u32) * 4) as usize;
                        let old: [u8; 4] = base[i..i + 4].try_into().unwrap_or([0; 4]);
                        ed.dab(kit, cx, cy, old);
                    }
                }
                ed.dab(kit, p.0, p.1, color);
            }
            if let Some(d) = &mut ed.drag {
                d.base = base;
                d.last = at;
            }
            ed.last_point = Some(at);
            ed.touched();
        }
        Tool::Curve if ed.curve.is_some() => {
            // Bending the line drawn: a curve from its start to its end through the mouse.
            let Some((a, b, base)) = ed.curve.clone() else { return };
            if let Some(d) = &mut ed.drag {
                d.last = at;
            }
            ed.doc.cels[ed.frame][ed.layer] = base;
            for (x, y) in curve_points(a, at, b) {
                ed.dab(kit, x, y, color);
            }
            ed.touched();
        }
        Tool::Blur | Tool::Jumble => {
            let pts = if d.points.len() > 1 { line(last, at) } else { vec![at] };
            d.last = at;
            d.points.push(at);
            let jumble = kit.tool == Tool::Jumble;
            for (x, y) in pts {
                ed.soften(kit, x, y, jumble);
            }
            ed.touched();
        }
        Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Curve => {
            let end = if shift { constrain(start, at, kit.tool) } else { at };
            let base = d.base.clone();
            d.last = end;
            ed.doc.cels[ed.frame][ed.layer] = base;
            let pts = match kit.tool {
                Tool::Line | Tool::Curve => line(start, end),
                Tool::Rect => rect_points(start, end, kit.filled),
                _ => ellipse_points(start, end, kit.filled),
            };
            if kit.filled && kit.tool != Tool::Line {
                // A filled shape is the shape itself, not dabs of the brush.
                for (x, y) in pts {
                    ed.ink_put(kit, x, y, color);
                }
            } else {
                for (x, y) in pts {
                    ed.dab(kit, x, y, color);
                }
            }
            ed.last_point = Some(end);
            ed.touched();
        }
        Tool::Move => {
            let (dx, dy) = (at.0 - start.0, at.1 - start.1);
            if (dx, dy) == (last.0 - start.0, last.1 - start.1) && d.points.len() > 1 {
                return;
            }
            d.points.push(at);
            d.last = at;
            let base = d.base.clone();
            let (sel0, mask0) = (d.sel, d.mask.clone());
            // Lift the pixels from where they were and lay them down moved.
            ed.doc.cels[ed.frame][ed.layer] = base;
            ed.sel = sel0;
            ed.mask = mask0.clone();
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let (cw, chh, px) = ed.copy();
            ed.clear_sel();
            ed.sel = None;
            ed.mask = None;
            ed.stamp(sx + dx, sy + dy, cw, chh, &px);
            ed.sel = sel0.map(|_| (sx + dx, sy + dy, sw, sh));
            // A shaped selection goes along (the part still on the canvas).
            if let Some(m) = mask0 {
                let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
                let mut nm = vec![false; m.len()];
                for y in 0..h {
                    for x in 0..w {
                        let (tx, ty) = (x + dx, y + dy);
                        if m[(y * w + x) as usize] && tx >= 0 && ty >= 0 && tx < w && ty < h {
                            nm[(ty * w + tx) as usize] = true;
                        }
                    }
                }
                ed.mask = Some(nm);
            }
            ed.touched();
        }
        Tool::Spray => {
            d.last = at;
            let r = (kit.size.max(1) * 2 + 1) as f32;
            let n = (r * r / 6.0).ceil() as usize;
            for _ in 0..n {
                let (a, b) = (rand01(&mut kit.seed), rand01(&mut kit.seed));
                let (ang, dist) = (a * std::f32::consts::TAU, b.sqrt() * r);
                ed.put(at.0 + (ang.cos() * dist).round() as i32, at.1 + (ang.sin() * dist).round() as i32, color);
            }
            ed.touched();
        }
        Tool::Gradient => {
            let end = if shift { constrain(start, at, Tool::Line) } else { at };
            d.last = end;
            let base = d.base.clone();
            ed.doc.cels[ed.frame][ed.layer] = base;
            let (c0, c1) = if d.button == egui::PointerButton::Secondary { (kit.color2, kit.color) } else { (kit.color, kit.color2) };
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let (dx, dy) = ((end.0 - start.0) as f32, (end.1 - start.1) as f32);
            let len2 = (dx * dx + dy * dy).max(1.0);
            for y in sy..sy + sh {
                for x in sx..sx + sw {
                    let t = (((x - start.0) as f32 * dx + (y - start.1) as f32 * dy) / len2).clamp(0.0, 1.0);
                    let c = if kit.dither {
                        if t > bayer(x, y) { c1 } else { c0 }
                    } else {
                        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
                        [l(c0[0], c1[0]), l(c0[1], c1[1]), l(c0[2], c1[2]), l(c0[3], c1[3])]
                    };
                    ed.put(x, y, c);
                }
            }
            ed.touched();
        }
        Tool::Fill | Tool::Picker | Tool::Hand | Tool::Zoom | Tool::Wand | Tool::PolyLasso | Tool::Polygon | Tool::Text => {}
    }
}

/// A number from 0 to 1 (xorshift).
/// A curve from a to b pulled toward c (it passes through c halfway).
fn curve_points(a: (i32, i32), c: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    // The control point that makes the curve pass through c.
    let ctrl = (2.0 * c.0 as f32 - (a.0 + b.0) as f32 / 2.0, 2.0 * c.1 as f32 - (a.1 + b.1) as f32 / 2.0);
    let n = ((a.0 - c.0).abs() + (a.1 - c.1).abs() + (c.0 - b.0).abs() + (c.1 - b.1).abs()).max(2) as usize;
    let at = |t: f32| {
        let u = 1.0 - t;
        let x = u * u * a.0 as f32 + 2.0 * u * t * ctrl.0 + t * t * b.0 as f32;
        let y = u * u * a.1 as f32 + 2.0 * u * t * ctrl.1 + t * t * b.1 as f32;
        (x.round() as i32, y.round() as i32)
    };
    let mut out: Vec<(i32, i32)> = Vec::new();
    let mut prev = a;
    for k in 1..=n {
        let p = at(k as f32 / n as f32);
        for q in line(prev, p) {
            if out.last() != Some(&q) {
                out.push(q);
            }
        }
        prev = p;
    }
    out
}

/// Polygon and polygonal lasso: the shape clicked, filled (or selected).
fn finish_poly(kit: &Kit, ed: &mut Ed, mode: SelMode) {
    let pts = std::mem::take(&mut ed.poly);
    if pts.len() < 2 {
        return;
    }
    let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
    let shape = polygon_mask(&pts, w, h);
    if kit.tool == Tool::PolyLasso {
        let before = ed.sel_mask();
        if mode == SelMode::Replace {
            ed.deselect();
        }
        ed.set_mask(combine(&before, &shape, mode));
    } else {
        ed.checkpoint();
        for (i, on) in shape.iter().enumerate() {
            if *on {
                ed.ink_put(kit, i as i32 % w, i as i32 / w, kit.color);
            }
        }
        ed.touched();
    }
}

/// The Text tool's words, drawn in the foreground color where it was clicked (crisp: no
/// half-see-through pixels).
fn put_text(kit: &Kit, ed: &mut Ed, vfs: &gex_assets::Vfs, at: (i32, i32)) {
    let mut fonts = gex_assets::text::Fonts::default();
    let style = gex_assets::text::Style { font: "", size: kit.text_size, scale: 1.0, color: [255; 4], align: 0.0, wrap: 0.0, outline: 0.0, outline_color: [0; 4] };
    let img = gex_assets::text::rasterize(&mut fonts, vfs, &kit.text, &style, &mut Vec::new());
    let pad = img.pad.round() as i32;
    ed.checkpoint();
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            if img.rgba[((y * img.w as i32 + x) * 4 + 3) as usize] >= 128 {
                ed.ink_put(kit, at.0 + x - pad, at.1 + y - pad, kit.color);
            }
        }
    }
    ed.touched();
}

fn rand01(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

/// The 4×4 ordered-dither threshold at a pixel (0 to 1).
fn bayer(x: i32, y: i32) -> f32 {
    const M: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (M[y.rem_euclid(4) as usize][x.rem_euclid(4) as usize] as f32 + 0.5) / 16.0
}

fn end_drag(kit: &mut Kit, ed: &mut Ed) {
    let Some(d) = ed.drag.take() else { return };
    if kit.tool == Tool::Curve {
        if ed.curve.take().is_none() && d.last != d.start {
            // The line's down; the next drag bends it.
            ed.curve = Some((d.start, d.last, d.base.clone()));
        }
        return;
    }
    // Nothing changed (a click with a selection tool, say): no undo step.
    if ed.doc.cels[ed.frame][ed.layer] == d.base && kit.tool != Tool::Fill {
        ed.undo.pop();
        // A click (no drag) with a selection tool: deselect.
        if matches!(kit.tool, Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso) && d.last == d.start && d.points.len() <= 1 && d.mode == SelMode::Replace {
            ed.sel = d.sel;
            ed.mask = d.mask.clone();
            ed.deselect();
        } else if kit.tool.selects() && d.mode == SelMode::Replace && d.sel.is_some() {
            ed.last_sel = Some((d.sel, d.mask.clone()));
        }
    }
    // A selection that's all off the canvas goes.
    if let Some((x, y, w, h)) = ed.sel {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(ed.doc.w as i32), (y + h).min(ed.doc.h as i32));
        ed.sel = (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0));
        if ed.sel.is_none() {
            ed.mask = None;
        }
    }
    if let Some(t) = kit.back.take() {
        kit.tool = t;
    }
}

fn timeline_ui(ui: &mut egui::Ui, ed: &mut Ed) {
    let frames = ed.doc.frames();
    ui.horizontal(|ui| {
        let playing = ed.playing.is_some();
        if ui.button(if playing { "■ Stop" } else { "▶ Play" }).tip("Plays the frames, or the tag the current frame is in (Enter)").clicked() {
            ed.playing = if playing { None } else { Some(ui.input(|i| i.time)) };
        }
        let r = ui.add(egui::DragValue::new(&mut ed.doc.fps).range(0.5..=60.0).speed(0.1).suffix(" fps")).tip("Frames a second (every frame the same; written to the picture's sprite settings, or into an Aseprite file)");
        if r.changed() {
            ed.doc.durations.clear();
        }
        if r.changed() {
            ed.version += 1;
        }
        // Written when the drag or typing ends, not on every step.
        if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus()) {
            ed.touched();
        }
        ui.separator();
        if ui.button("+ Frame").tip("A new empty frame after this one").clicked() {
            ed.checkpoint();
            let blank: Vec<Vec<u8>> = ed.doc.layers.iter().map(|_| ed.doc.blank()).collect();
            ed.doc.insert_frame(ed.frame + 1, blank, None);
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.button("Copy frame").tip("A copy of this frame after it").clicked() {
            ed.checkpoint();
            let c = ed.doc.cels[ed.frame].clone();
            ed.doc.insert_frame(ed.frame + 1, c, Some(ed.frame));
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(frames > 1, egui::Button::new("Delete frame")).clicked() {
            ed.checkpoint();
            ed.doc.remove_frame(ed.frame);
            ed.fix_indexes();
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(ed.frame > 0, egui::Button::new("◀")).tip("Moves this frame earlier").clicked() {
            ed.checkpoint();
            ed.doc.swap_frames(ed.frame, ed.frame - 1);
            ed.frame -= 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(ed.frame + 1 < frames, egui::Button::new("▶")).tip("Moves this frame later").clicked() {
            ed.checkpoint();
            ed.doc.swap_frames(ed.frame, ed.frame + 1);
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        ui.separator();
        let (a, b) = (ed.frame.min(ed.range_end), ed.frame.max(ed.range_end));
        if ui.button("+ Tag").tip(format!("Names frames {}-{} as an animation (Shift+click frame numbers to pick several)", a, b)).clicked() {
            ed.checkpoint();
            let n = ed.doc.tags.len() + 1;
            ed.doc.tags.push(Tag { name: format!("anim{}", n), from: a, to: b });
            ed.tag_edit = Some((ed.doc.tags.len() - 1, format!("anim{}", n)));
            ed.touched();
        }
    });
    ui.horizontal(|ui| {
        if ui.button("+ Layer").clicked() {
            ed.checkpoint();
            let n = ed.doc.layers.len() + 1;
            ed.doc.layers.insert(ed.layer + 1, Layer { name: format!("Layer {}", n), visible: true, opacity: 255, blend: 0 });
            let blank = ed.doc.blank();
            for row in &mut ed.doc.cels {
                row.insert(ed.layer + 1, blank.clone());
            }
            ed.layer += 1;
            ed.touched();
        }
        if ui.button("Copy layer").clicked() {
            ed.checkpoint();
            let mut l = ed.doc.layers[ed.layer].clone();
            l.name = format!("{} copy", l.name);
            ed.doc.layers.insert(ed.layer + 1, l);
            for row in &mut ed.doc.cels {
                let c = row[ed.layer].clone();
                row.insert(ed.layer + 1, c);
            }
            ed.layer += 1;
            ed.touched();
        }
        let many = ed.doc.layers.len() > 1;
        if ui.add_enabled(many, egui::Button::new("Delete layer")).clicked() {
            ed.checkpoint();
            ed.doc.layers.remove(ed.layer);
            for row in &mut ed.doc.cels {
                row.remove(ed.layer);
            }
            ed.fix_indexes();
            ed.touched();
        }
        if ui.add_enabled(ed.layer + 1 < ed.doc.layers.len(), egui::Button::new("Up")).tip("Moves the layer up (in front)").clicked() {
            ed.checkpoint();
            ed.doc.layers.swap(ed.layer, ed.layer + 1);
            for row in &mut ed.doc.cels {
                row.swap(ed.layer, ed.layer + 1);
            }
            ed.layer += 1;
            ed.touched();
        }
        if ui.add_enabled(ed.layer > 0, egui::Button::new("Down")).tip("Moves the layer down (behind)").clicked() {
            ed.checkpoint();
            ed.doc.layers.swap(ed.layer, ed.layer - 1);
            for row in &mut ed.doc.cels {
                row.swap(ed.layer, ed.layer - 1);
            }
            ed.layer -= 1;
            ed.touched();
        }
        if ui.add_enabled(ed.layer > 0, egui::Button::new("Merge down")).tip("Puts this layer onto the one below, in every frame").clicked() {
            ed.checkpoint();
            let (l, op) = (ed.layer, ed.doc.layers[ed.layer].opacity);
            for row in &mut ed.doc.cels {
                let top = row.remove(l);
                for (d, s) in row[l - 1].as_chunks_mut::<4>().0.iter_mut().zip(top.as_chunks::<4>().0.iter()) {
                    let a = s[3] as u32 * op as u32 / 255;
                    if a > 0 {
                        blend(d, [s[0], s[1], s[2], a as u8]);
                    }
                }
            }
            ed.doc.layers.remove(l);
            ed.layer = l - 1;
            ed.touched();
        }
        let r = ui.add(egui::Slider::new(&mut ed.doc.layers[ed.layer].opacity, 0..=255).text("opacity")).tip("How see-through this layer is");
        if r.changed() {
            ed.version += 1;
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            ed.touched();
        }
    });
    // Tags, frame numbers, then a row of cels for each layer (the top layer first). (Counted
    // again: the buttons above may have added or deleted a frame.)
    let frames = ed.doc.frames();
    egui::ScrollArea::both().id_salt("pixel timeline").auto_shrink([false, false]).show(ui, |ui| {
        let cell = 22.0;
        let name_w = 150.0;
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        let (row, _) = ui.allocate_exact_size(Vec2::new(name_w + frames as f32 * (cell + 2.0), 16.0), Sense::hover());
        let p = ui.painter().clone();
        let mut edit_tag = None;
        for (i, t) in ed.doc.tags.iter().enumerate() {
            let (a, b) = (t.from.min(t.to), t.to.max(t.from));
            let r = Rect::from_min_max(Pos2::new(row.min.x + name_w + a as f32 * (cell + 2.0), row.min.y), Pos2::new(row.min.x + name_w + (b + 1) as f32 * (cell + 2.0) - 2.0, row.max.y));
            let hue = [theme::purple(), theme::cyan(), theme::orange(), theme::green(), theme::pink(), theme::yellow()][i % 6];
            p.rect_filled(r, 3.0, theme::alpha(hue, 120));
            p.text(r.left_center() + Vec2::new(3.0, 0.0), egui::Align2::LEFT_CENTER, &t.name, egui::FontId::proportional(11.0), theme::text());
            let resp = ui.interact(r, ui.id().with(("tag", i)), Sense::click()).tip("A tag: an animation of these frames. Double-click to rename, right-click to delete");
            if resp.double_clicked() {
                edit_tag = Some((i, t.name.clone()));
            }
            if resp.clicked() {
                ed.frame = a;
                ed.range_end = b;
            }
            resp.context_menu(|ui| {
                if ui.button("Rename").clicked() {
                    edit_tag = Some((i, ed.doc.tags[i].name.clone()));
                    ui.close();
                }
                if ui.button("Delete tag").clicked() {
                    edit_tag = Some((usize::MAX - i, String::new()));
                    ui.close();
                }
            });
        }
        match edit_tag {
            Some((i, _)) if i > usize::MAX / 2 => {
                ed.checkpoint();
                ed.doc.tags.remove(usize::MAX - i);
                ed.touched();
            }
            Some(e) => ed.tag_edit = Some(e),
            None => {}
        }
        if let Some((i, name)) = &mut ed.tag_edit {
            let mut done = false;
            ui.horizontal(|ui| {
                ui.label("Tag name");
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(140.0));
                focus_once(ui, &r);
                done = r.lost_focus() || ui.button("OK").clicked();
            });
            if done {
                let (i, name) = (*i, name.trim().replace([' ', ';', '=', ','], "_"));
                if let Some(t) = ed.doc.tags.get_mut(i) {
                    if !name.is_empty() && t.name != name {
                        t.name = name;
                    }
                }
                ed.tag_edit = None;
                ed.touched();
            }
        }
        ui.horizontal(|ui| {
            ui.add_space(name_w - 2.0);
            let (a, b) = (ed.frame.min(ed.range_end), ed.frame.max(ed.range_end));
            for f in 0..frames {
                let on = f >= a && f <= b;
                let r = ui.add_sized([cell, 16.0], egui::Button::selectable(on, RichText::new(f.to_string()).small()));
                if r.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        ed.range_end = f;
                    } else {
                        ed.frame = f;
                        ed.range_end = f;
                        ed.playing = None;
                    }
                }
            }
        });
        let mut rename_done = None;
        for l in (0..ed.doc.layers.len()).rev() {
            ui.horizontal(|ui| {
                let mut vis = ed.doc.layers[l].visible;
                if ui.checkbox(&mut vis, "").tip("Shown").changed() {
                    ed.doc.layers[l].visible = vis;
                    ed.touched();
                }
                let w = name_w - 30.0;
                if let Some((rl, name)) = &mut ed.renaming {
                    if *rl == l {
                        let r = ui.add_sized([w, 18.0], egui::TextEdit::singleline(name));
                        focus_once(ui, &r);
                        if r.lost_focus() {
                            rename_done = Some((l, name.clone()));
                        }
                    }
                }
                if ed.renaming.as_ref().is_none_or(|(rl, _)| *rl != l) {
                    let r = ui.add_sized([w, 18.0], egui::Button::selectable(l == ed.layer, &ed.doc.layers[l].name)).tip("Double-click to rename");
                    if r.clicked() {
                        ed.layer = l;
                    }
                    if r.double_clicked() {
                        ed.renaming = Some((l, ed.doc.layers[l].name.clone()));
                    }
                }
                for f in 0..frames {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                    let here = f == ed.frame && l == ed.layer;
                    let p = ui.painter();
                    let fill = if here { theme::accent_dim() } else if f == ed.frame || l == ed.layer { theme::alpha(theme::gray(), 70) } else { theme::alpha(theme::gray(), 35) };
                    p.rect_filled(rect, 2.0, fill);
                    if ed.doc.cels[f][l].iter().skip(3).step_by(4).any(|a| *a > 0) {
                        p.circle_filled(rect.center(), 3.5, theme::text());
                    } else {
                        p.circle_stroke(rect.center(), 3.0, Stroke::new(1.0, theme::text_dim()));
                    }
                    if r.clicked() {
                        ed.frame = f;
                        ed.layer = l;
                        ed.range_end = f;
                        ed.playing = None;
                    }
                }
            });
        }
        if let Some((l, name)) = rename_done {
            let name = name.trim().to_string();
            if !name.is_empty() && ed.doc.layers[l].name != name {
                ed.checkpoint();
                ed.doc.layers[l].name = name;
                ed.touched();
            }
            ed.renaming = None;
        }
    });
}

/// A name box takes the keys when it first shows (and lets go on Enter, unlike asking for
/// them every frame).
fn focus_once(ui: &egui::Ui, r: &egui::Response) {
    let asked = r.id.with("asked focus");
    if !ui.data(|d| d.get_temp::<bool>(asked).unwrap_or(false)) {
        r.request_focus();
        ui.data_mut(|d| d.insert_temp(asked, true));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<bool>(asked));
    }
}

/// Tags after a frame put in (+1) or taken out (-1) at `at` move with their frames.
fn shift_tags(tags: &mut [Tag], at: usize, by: i32) {
    for t in tags {
        let mv = |v: &mut usize| {
            if *v >= at {
                *v = (*v as i64 + by as i64).max(0) as usize;
            }
        };
        mv(&mut t.from);
        mv(&mut t.to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_keep_everything() {
        let mut d = Doc::new(4, 3);
        d.cels[0][0][0..4].copy_from_slice(&[255, 0, 0, 255]);
        d.layers.push(Layer { name: "top".into(), visible: false, opacity: 128, blend: 0 });
        for row in &mut d.cels {
            row.push(vec![7; 48]);
        }
        d.cels.push(d.cels[0].clone());
        d.tags.push(Tag { name: "walk".into(), from: 0, to: 1 });
        d.fps = 12.0;
        let back = Doc::parse(&d.to_text()).unwrap();
        assert_eq!(back, d);
        assert_eq!(back.animations(), "walk=0,1");
    }

    #[test]
    fn layers_stack_and_sheets_lay_out() {
        let mut d = Doc::new(2, 1);
        d.layers.push(Layer { name: "b".into(), visible: true, opacity: 255, blend: 0 });
        d.cels[0].push(vec![0; 8]);
        d.cels[0][0][0..4].copy_from_slice(&[0, 0, 255, 255]);
        d.cels[0][1][0..4].copy_from_slice(&[255, 0, 0, 255]);
        d.cels[0][1][4..8].copy_from_slice(&[0, 255, 0, 0]);
        let c = d.composite(0);
        assert_eq!(&c[0..4], &[255, 0, 0, 255], "the top layer covers the bottom");
        assert_eq!(c[7], 0, "nothing under a clear pixel");
        d.cels.push(d.cels[0].clone());
        d.cels.push(d.cels[0].clone());
        assert_eq!(d.sheet_grid(), (3, 1));
        let s = d.sheet();
        assert_eq!((s.width(), s.height()), (6, 1));
        let wide = Doc { w: 4000, ..d.clone() };
        assert_eq!(wide.sheet_grid(), (2, 2));
        let back = Doc::from_picture(&s, 3, 1, 0);
        assert_eq!((back.w, back.frames()), (2, 3));
        assert_eq!(&back.cels[2][0][0..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn shapes_and_fills() {
        assert_eq!(line((0, 0), (3, 1)).len(), 4);
        assert_eq!(rect_points((0, 0), (2, 2), false).len(), 8);
        assert_eq!(rect_points((0, 0), (2, 2), true).len(), 9);
        let e = ellipse_points((0, 0), (6, 6), false);
        assert!(e.contains(&(3, 0)) && e.contains(&(0, 3)) && !e.contains(&(3, 3)));
        // A 4×4 canvas split by a wall down x = 2.
        let mut px = vec![0u8; 64];
        for y in 0..4 {
            px[(y * 4 + 2) * 4 + 3] = 255;
        }
        assert_eq!(fill_points(&px, 4, 4, (0, 0), false).len(), 8);
        assert_eq!(fill_points(&px, 4, 4, (0, 0), true).len(), 12);
        assert!(is_corner((0, 0), (1, 0), (1, 1)) && !is_corner((0, 0), (1, 0), (2, 0)));
    }

    #[test]
    fn resize_and_scale() {
        let mut d = Doc::new(2, 2);
        d.cels[0][0][0..4].copy_from_slice(&[1, 2, 3, 255]);
        d.scale(2);
        assert_eq!((d.w, d.h), (4, 4));
        assert_eq!(&d.cels[0][0][4..8], &[1, 2, 3, 255]);
        d.resize(6, 6, true);
        assert_eq!(&d.cels[0][0][((6 + 1) * 4) as usize..((6 + 1) * 4 + 4) as usize], &[1, 2, 3, 255]);
        d.scale(-2);
        assert_eq!((d.w, d.h), (3, 3));
    }

    #[test]
    fn gifs_have_every_frame() {
        let mut d = Doc::new(3, 3);
        d.cels[0][0][0..4].copy_from_slice(&[9, 9, 9, 255]);
        d.cels.push(d.cels[0].clone());
        let bytes = gif(&d).unwrap();
        use image::AnimationDecoder as _;
        let frames = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap().into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 2);
    }

    #[test]
    fn aseprite_files_come_in() {
        // A small file made to Aseprite's published format: 2×2, two layers, two frames, a tag.
        let d = Doc::from_aseprite(include_bytes!("../testdata/tiny.aseprite")).unwrap();
        assert_eq!((d.w, d.h, d.frames(), d.layers.len()), (2, 2, 2, 2));
        assert_eq!(d.layers[1].opacity, 128);
        assert_eq!(&d.cels[0][0][0..4], &[255, 0, 0, 255]);
        assert_eq!(&d.cels[1][0][12..16], &[0, 0, 255, 255]);
        assert_eq!(d.tags, vec![Tag { name: "walk".into(), from: 0, to: 1 }]);
        assert_eq!(d.fps, 10.0);
    }

    /// An Aseprite file is opened and saved as one: layers, tags and frame times kept, and
    /// the engine sees the new pixels (as a sheet, with its tags as animations).
    #[test]
    fn aseprite_files_stay_aseprite_files() {
        let dir = std::env::temp_dir().join(format!("gex-sprite-ase-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(p);
        std::fs::write(dir.join("hero.aseprite"), include_bytes!("../testdata/tiny.aseprite")).unwrap();
        st.open_script("res://hero.aseprite", None);
        let mut d = Doc::parse(&st.scripts["res://hero.aseprite"].text).unwrap();
        d.cels[1][1][0..4].copy_from_slice(&[0, 200, 0, 255]);
        d.durations = vec![100, 300];
        st.scripts.get_mut("res://hero.aseprite").unwrap().text = d.to_text();
        st.save_script("res://hero.aseprite");
        assert!(!st.scripts["res://hero.aseprite"].dirty());
        let bytes = std::fs::read(dir.join("hero.aseprite")).unwrap();
        assert_eq!(&bytes[4..6], &[0xE0, 0xA5], "still an Aseprite file");
        assert!(!dir.join("hero.png").exists() && !dir.join("hero.aseprite.sprite").exists(), "nothing beside it");
        let back = Doc::from_aseprite(&bytes).unwrap();
        assert_eq!(back.layers, d.layers);
        assert_eq!(back.cels, d.cels);
        assert_eq!(back.tags, d.tags);
        assert_eq!(back.durations, vec![100, 300]);
        // The engine: a sheet of the two frames, with the tag as an animation.
        let img = gex_assets::load_image(&st.vfs, "res://hero.aseprite").unwrap();
        assert_eq!((img.width, img.height), (4, 2));
        let s = gex_assets::picture_settings(&st.vfs, "res://hero.aseprite").unwrap();
        assert_eq!((s.hframes, s.vframes), (2, 1));
        assert_eq!(gex_core::tiles::animation_frames(&s.animations, "walk"), Some(vec![0, 1]));
        assert!(gex_assets::formats::is_image("res://hero.aseprite"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn turns_outlines_and_colors() {
        let mut d = Doc::new(3, 2);
        d.cels[0][0][0..4].copy_from_slice(&[1, 2, 3, 255]);
        d.rotate(true);
        assert_eq!((d.w, d.h), (2, 3));
        assert_eq!(&d.cels[0][0][4..8], &[1, 2, 3, 255], "top-left goes to top-right");
        d.rotate(false);
        assert_eq!(&d.cels[0][0][0..4], &[1, 2, 3, 255]);
        let mut o = Doc::new(3, 3);
        o.cels[0][0][16..20].copy_from_slice(&[9, 9, 9, 255]);
        o.outline(0, [0, 0, 0, 255], false);
        let solid = o.cels[0][0].chunks(4).filter(|p| p[3] > 0).count();
        assert_eq!(solid, 5, "the middle and its four sides");
        assert_eq!(o.replace(0, [0, 0, 0, 255], [5, 5, 5, 255]), 4);
        assert_eq!(adjust_color([255, 0, 0, 255], 120.0, 0.0, 0.0), [0, 255, 0, 255]);
        assert_eq!(adjust_color([100, 100, 100, 200], 0.0, 0.0, -1.0), [0, 0, 0, 200]);
        assert!(bayer(0, 0) < bayer(1, 1) && (0..4).all(|x| bayer(x, 0) > 0.0 && bayer(x, 0) < 1.0));
        let mut seed = 7;
        assert!((0..100).map(|_| rand01(&mut seed)).all(|v| (0.0..1.0).contains(&v)));
    }

    #[test]
    fn tags_follow_frames() {
        let mut t = vec![Tag { name: "a".into(), from: 2, to: 4 }];
        shift_tags(&mut t, 1, 1);
        assert_eq!((t[0].from, t[0].to), (3, 5));
        let mut d = Doc::new(2, 2);
        d.tags = t;
        for _ in 0..6 {
            d.cels.push(d.cels[0].clone());
        }
        // Frame 3 (in the tag) goes: the tag closes up.
        d.remove_frame(3);
        assert_eq!((d.tags[0].from, d.tags[0].to), (3, 4));
        // The last frame of a tag goes: it ends one sooner; a tag only on a frame goes with it.
        d.remove_frame(4);
        assert_eq!((d.tags[0].from, d.tags[0].to), (3, 3));
        d.remove_frame(3);
        assert!(d.tags.is_empty());
    }

    /// Pictures are opened and saved as themselves: frames as a sheet with its sprite settings
    /// (tags as animations), layers merged, other formats written in their own format.
    #[test]
    fn pictures_open_and_save_as_themselves() {
        let dir = std::env::temp_dir().join(format!("gex-sprite-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(p);
        // A 4×2 picture cut into two 2×2 frames, with a tag.
        let mut img = image::RgbaImage::new(4, 2);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(3, 1, image::Rgba([0, 0, 255, 255]));
        img.save(dir.join("hero.png")).unwrap();
        let s = gex_core::render::PictureSettings { hframes: 2, animations: "walk=0-1".into(), ..Default::default() };
        std::fs::write(dir.join("hero.png.sprite"), s.to_text()).unwrap();
        st.open_script("res://hero.png", None);
        let doc = Doc::parse(&st.scripts["res://hero.png"].text).unwrap();
        assert_eq!((doc.w, doc.h, doc.frames()), (2, 2, 2));
        assert_eq!(doc.tags, vec![Tag { name: "walk".into(), from: 0, to: 1 }]);
        // A second layer and a third frame, then saved: the picture and its settings.
        let mut d = doc.clone();
        d.layers.push(Layer { name: "top".into(), visible: true, opacity: 255, blend: 0 });
        for row in &mut d.cels {
            let mut px = vec![0; 16];
            px[4..8].copy_from_slice(&[0, 255, 0, 255]);
            row.push(px);
        }
        d.cels.push(vec![vec![255; 16], vec![0; 16]]);
        st.scripts.get_mut("res://hero.png").unwrap().text = d.to_text();
        st.save_script("res://hero.png");
        assert!(!st.scripts["res://hero.png"].dirty());
        let back = image::open(dir.join("hero.png")).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (6, 2), "three frames across");
        assert_eq!(back.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(back.get_pixel(1, 0).0, [0, 255, 0, 255], "layers merged");
        assert_eq!(back.get_pixel(5, 1).0, [255; 4]);
        let s = gex_core::render::PictureSettings::parse(&std::fs::read_to_string(dir.join("hero.png.sprite")).unwrap()).unwrap();
        assert_eq!((s.hframes, s.vframes), (3, 1));
        assert_eq!(gex_core::tiles::animation_frames(&s.animations, "walk"), Some(vec![0, 1]));
        // Another format stays that format; no sprite file of its own appears beside it.
        image::RgbaImage::from_pixel(3, 3, image::Rgba([10, 20, 30, 255])).save(dir.join("tile.bmp")).unwrap();
        st.open_script("res://tile.bmp", None);
        let mut d = Doc::parse(&st.scripts["res://tile.bmp"].text).unwrap();
        d.cels[0][0][0..4].copy_from_slice(&[200, 100, 50, 255]);
        st.scripts.get_mut("res://tile.bmp").unwrap().text = d.to_text();
        st.save_script("res://tile.bmp");
        let back = image::open(dir.join("tile.bmp")).unwrap().to_rgba8();
        assert_eq!(back.get_pixel(0, 0).0, [200, 100, 50, 255]);
        assert!(!dir.join("tile.bmp.sprite").exists());
        // A new sprite is a .png.
        let r = st.new_pixel_file("res://").unwrap();
        assert!(r.ends_with(".png") && image::open(dir.join(r.trim_start_matches("res://"))).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
