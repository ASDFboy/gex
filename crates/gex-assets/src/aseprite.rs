//! Aseprite's own files (.aseprite / .ase), as pictures for the engine and as layered sprites for
//! the Sprite editor.
//!
//! For the engine a file is a sprite sheet: every frame (its layers merged the way Aseprite
//! shows them) in rows, with sprite settings to match: the frames, their speed, and the tags as
//! animations. Reading uses the asefile crate; writing follows Aseprite's published file format
//! (github.com/aseprite/aseprite/blob/main/docs/ase-file-specs.md), in RGBA.

use gex_core::render::{Part, PictureSettings};

use crate::Rgba;

pub fn is_aseprite(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".aseprite") || p.ends_with(".ase")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    /// Aseprite's blend mode number (0: normal).
    pub blend: u16,
    /// A tilemap layer's tile size and tileset (each tile w × h RGBA; Aseprite's empty tile 0
    /// left out, so the first here is tile 1). Its cels are still whole pictures: the tiles
    /// they show are worked out from them when it's written.
    pub tiles: Option<Tiles>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tiles {
    pub w: u32,
    pub h: u32,
    pub set: Vec<Vec<u8>>,
}

impl Tiles {
    /// The grid a canvas this size is cut into: (columns, rows).
    pub fn grid(&self, cw: u32, ch: u32) -> (u32, u32) {
        (cw.div_ceil(self.w.max(1)), ch.div_ceil(self.h.max(1)))
    }

    /// One cell of a canvas's pixels (see-through where it runs past the edge).
    pub fn cell(&self, px: &[u8], cw: u32, ch: u32, cx: u32, cy: u32) -> Vec<u8> {
        let (tw, th) = (self.w, self.h);
        let mut out = vec![0u8; (tw * th * 4) as usize];
        for y in 0..th {
            let sy = cy * th + y;
            if sy >= ch {
                break;
            }
            let x0 = cx * tw;
            if x0 >= cw {
                break;
            }
            let n = tw.min(cw - x0);
            let s = ((sy * cw + x0) * 4) as usize;
            let d = ((y * tw) * 4) as usize;
            out[d..d + (n * 4) as usize].copy_from_slice(&px[s..s + (n * 4) as usize]);
        }
        out
    }

    /// A cell of a canvas's pixels set to a tile (what runs past the edge is left off).
    pub fn put_cell(&self, px: &mut [u8], cw: u32, ch: u32, cx: u32, cy: u32, tile: &[u8]) {
        let (tw, th) = (self.w, self.h);
        for y in 0..th {
            let sy = cy * th + y;
            let x0 = cx * tw;
            if sy >= ch || x0 >= cw {
                break;
            }
            let n = tw.min(cw - x0);
            let d = ((sy * cw + x0) * 4) as usize;
            let s = ((y * tw) * 4) as usize;
            px[d..d + (n * 4) as usize].copy_from_slice(&tile[s..s + (n * 4) as usize]);
        }
    }
}

/// Whether a tile (or any pixels) has nothing in it.
pub fn empty(px: &[u8]) -> bool {
    px.iter().skip(3).step_by(4).all(|a| *a == 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// How long it shows, in milliseconds.
    pub ms: u16,
    /// Each layer's pixels, the whole canvas in RGBA (None: nothing on it).
    pub cels: Vec<Option<Vec<u8>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub from: u16,
    pub to: u16,
}

/// A sprite as Aseprite keeps it: layers (bottom first), frames, tags and a palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub w: u32,
    pub h: u32,
    pub layers: Vec<Layer>,
    pub frames: Vec<Frame>,
    pub tags: Vec<Tag>,
    pub palette: Vec<[u8; 4]>,
    /// Its slices (named boxes, with nine-slice edges and a pivot if set), as GEX's parts.
    pub slices: Vec<Part>,
}

const MAX_SIDE: u32 = 4096;

fn open(bytes: &[u8]) -> Result<asefile::AsepriteFile, String> {
    let a = asefile::AsepriteFile::read(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let (w, h) = (a.width() as u32, a.height() as u32);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || a.num_frames() == 0 {
        return Err(format!("an Aseprite file of {}×{} with {} frames", w, h, a.num_frames()));
    }
    Ok(a)
}

/// Its layers (image layers only: groups are left out, their layers kept), frames, tags and
/// palette.
pub fn read(bytes: &[u8]) -> Result<Sprite, String> {
    let a = open(bytes)?;
    let ids: Vec<u32> = (0..a.num_layers()).filter(|i| matches!(a.layer(*i).layer_type(), asefile::LayerType::Image | asefile::LayerType::Tilemap(_))).collect();
    if ids.is_empty() {
        return Err("no layers".into());
    }
    let layers = ids
        .iter()
        .map(|i| {
            let l = a.layer(*i);
            let tiles = match l.layer_type() {
                asefile::LayerType::Tilemap(id) => a.tilesets().get(id).map(|t| {
                    let (w, h) = (t.tile_size().width() as u32, t.tile_size().height() as u32);
                    Tiles { w, h, set: (1..t.tile_count()).map(|i| t.tile_image(i).into_raw()).collect() }
                }),
                _ => None,
            };
            Layer { name: l.name().to_string(), visible: l.is_visible(), opacity: l.opacity(), blend: blend_number(l.blend_mode()), tiles }
        })
        .collect();
    let frames = (0..a.num_frames())
        .map(|f| {
            let fr = a.frame(f);
            let cels = ids
                .iter()
                .map(|l| {
                    let mut px = fr.layer(*l).image().into_raw();
                    // The reader gives a layer's pixels with its opacity applied: taken back
                    // off, so the layer keeps its own opacity (and saving doesn't fade it more).
                    let op = a.layer(*l).opacity() as u32;
                    if op > 0 && op < 255 {
                        for p in px.as_chunks_mut::<4>().0.iter_mut() {
                            p[3] = ((p[3] as u32 * 255 + op / 2) / op).min(255) as u8;
                        }
                    }
                    px.as_chunks::<4>().0.iter().any(|p| p[3] > 0).then_some(px)
                })
                .collect();
            Frame { ms: fr.duration().min(u16::MAX as u32) as u16, cels }
        })
        .collect();
    let tags = (0..a.num_tags())
        .map(|t| {
            let t = a.tag(t);
            Tag { name: t.name().to_string(), from: t.from_frame() as u16, to: t.to_frame() as u16 }
        })
        .collect();
    let palette = a.palette().map(|p| (0..p.num_colors()).filter_map(|i| p.color(i)).map(|c| c.raw_rgba8()).collect()).unwrap_or_default();
    Ok(Sprite { w: a.width() as u32, h: a.height() as u32, layers, frames, tags, palette, slices: parts_of(&a) })
}

/// The file's slices as parts (each as its first key has it: GEX's parts don't change by frame).
fn parts_of(a: &asefile::AsepriteFile) -> Vec<Part> {
    a.slices()
        .iter()
        .filter_map(|sl| {
            let k = sl.keys.first()?;
            let (x, y) = (k.origin.0.max(0) as u32, k.origin.1.max(0) as u32);
            let (w, h) = k.size;
            let edges = k.slice9.as_ref().map_or([0; 4], |c| {
                let (cx, cy) = (c.center_x.max(0) as u32, c.center_y.max(0) as u32);
                [cx, cy, w.saturating_sub(cx + c.center_width), h.saturating_sub(cy + c.center_height)]
            });
            Some(Part { name: sl.name.clone(), rect: [x, y, w, h], edges, origin: k.pivot.map(|p| [p.0, p.1]) })
        })
        .collect()
}

fn blend_number(b: asefile::BlendMode) -> u16 {
    use asefile::BlendMode as B;
    match b {
        B::Normal => 0,
        B::Multiply => 1,
        B::Screen => 2,
        B::Overlay => 3,
        B::Darken => 4,
        B::Lighten => 5,
        B::ColorDodge => 6,
        B::ColorBurn => 7,
        B::HardLight => 8,
        B::SoftLight => 9,
        B::Difference => 10,
        B::Exclusion => 11,
        B::Hue => 12,
        B::Saturation => 13,
        B::Color => 14,
        B::Luminosity => 15,
        B::Addition => 16,
        B::Subtract => 17,
        B::Divide => 18,
    }
}

/// How a sheet of `frames` frames, each `w` wide, is laid out: (across, down). Rows stay
/// under 8192 pixels wide (the Sprite editor lays sheets out the same way).
pub fn grid(frames: usize, w: u32) -> (u32, u32) {
    let n = frames.max(1) as u32;
    let across = n.min((8192 / w.max(1)).max(1));
    (across, n.div_ceil(across))
}

/// The sprite settings an Aseprite file means: its frames, their speed (when it has no tags:
/// with tags, ANIMATE plays them) and its tags as animations.
fn settings_of(frames: usize, w: u32, ms: &[u32], tags: &[(String, u32, u32)], parts: Vec<Part>) -> PictureSettings {
    let (across, down) = grid(frames, w);
    let avg = ms.iter().sum::<u32>() as f32 / ms.len().max(1) as f32;
    let fps = if avg > 0.0 { (1000.0 / avg).clamp(0.5, 60.0) } else { 8.0 };
    let animations = tags
        .iter()
        .map(|(name, a, b)| {
            let name: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
            if a == b { format!("{}={}", name, a) } else { format!("{}={}-{}", name, a.min(b), a.max(b)) }
        })
        .collect::<Vec<_>>()
        .join("; ");
    PictureSettings {
        hframes: across,
        vframes: down,
        frames: if (across * down) as usize == frames { 0 } else { frames as u32 },
        fps: if frames > 1 && tags.is_empty() { fps } else { 0.0 },
        animations,
        parts,
        ..Default::default()
    }
}

/// The file as a picture: its frames (layers merged as Aseprite shows them) as a sheet, and
/// the sprite settings that go with it.
pub fn sheet(bytes: &[u8]) -> Result<(Rgba, PictureSettings), String> {
    let a = open(bytes)?;
    let (w, h) = (a.width() as u32, a.height() as u32);
    let n = a.num_frames() as usize;
    let (across, down) = grid(n, w);
    let mut img = image::RgbaImage::new(w * across, h * down);
    for f in 0..n {
        let frame = a.frame(f as u32).image();
        image::imageops::replace(&mut img, &frame, ((f as u32 % across) * w) as i64, ((f as u32 / across) * h) as i64);
    }
    let ms: Vec<u32> = (0..n).map(|f| a.frame(f as u32).duration()).collect();
    let tags: Vec<(String, u32, u32)> = (0..a.num_tags()).map(|t| a.tag(t)).map(|t| (t.name().to_string(), t.from_frame(), t.to_frame())).collect();
    let s = settings_of(n, w, &ms, &tags, parts_of(&a));
    Ok((Rgba { width: img.width(), height: img.height(), pixels: img.into_raw() }, s))
}

/// Just the settings (frames, speed, tags), for a file the engine shows as a picture.
pub fn settings(bytes: &[u8]) -> Option<PictureSettings> {
    let a = open(bytes).ok()?;
    let n = a.num_frames() as usize;
    let ms: Vec<u32> = (0..n).map(|f| a.frame(f as u32).duration()).collect();
    let tags: Vec<(String, u32, u32)> = (0..a.num_tags()).map(|t| a.tag(t)).map(|t| (t.name().to_string(), t.from_frame(), t.to_frame())).collect();
    Some(settings_of(n, a.width() as u32, &ms, &tags, parts_of(&a)))
}

// ------------------------------------------------------------------------------- writing

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn zeros(&mut self, n: usize) {
        self.0.extend(std::iter::repeat_n(0, n));
    }
    fn string(&mut self, s: &str) {
        let b = &s.as_bytes()[..s.len().min(u16::MAX as usize)];
        self.u16(b.len() as u16);
        self.0.extend_from_slice(b);
    }
}

/// One chunk: its size and type, then what's in it.
fn chunk(kind: u16, body: Out) -> Vec<u8> {
    let mut o = Out(Vec::with_capacity(body.0.len() + 6));
    o.u32(body.0.len() as u32 + 6);
    o.u16(kind);
    o.0.extend(body.0);
    o.0
}

/// The sprite as an Aseprite file (RGBA), which Aseprite (and GEX) open with its layers,
/// frames, timings, tags and palette.
pub fn write(s: &Sprite) -> Result<Vec<u8>, String> {
    if s.w == 0 || s.h == 0 || s.w > u16::MAX as u32 || s.h > u16::MAX as u32 || s.frames.is_empty() || s.frames.len() > u16::MAX as usize || s.layers.is_empty() {
        return Err("nothing to write".into());
    }
    let size = (s.w * s.h * 4) as usize;
    // Tilemap layers: their tilesets (with any cell that isn't one of its tiles yet added), and
    // each cel as the tiles it shows (1 on; 0: empty).
    let mut sets: Vec<Option<Tiles>> = s.layers.iter().map(|l| l.tiles.clone().filter(|t| t.w > 0 && t.h > 0 && t.w <= 1024 && t.h <= 1024)).collect();
    let mut grids: Vec<Vec<Option<Vec<u32>>>> = Vec::new();
    for f in &s.frames {
        let mut row = Vec::new();
        for (li, set) in sets.iter_mut().enumerate() {
            let (Some(t), Some(Some(px))) = (set.as_mut(), f.cels.get(li)) else {
                row.push(None);
                continue;
            };
            let (cols, rows) = t.grid(s.w, s.h);
            let mut g = Vec::with_capacity((cols * rows) as usize);
            for cy in 0..rows {
                for cx in 0..cols {
                    let c = t.cell(px, s.w, s.h, cx, cy);
                    if empty(&c) {
                        g.push(0);
                    } else if let Some(i) = t.set.iter().position(|x| *x == c) {
                        g.push(i as u32 + 1);
                    } else {
                        t.set.push(c);
                        g.push(t.set.len() as u32);
                    }
                }
            }
            row.push(Some(g));
        }
        grids.push(row);
    }
    let mut frames: Vec<u8> = Vec::new();
    for (fi, f) in s.frames.iter().enumerate() {
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        if fi == 0 {
            // The color profile (sRGB), the palette, the layers and the tags come first.
            let mut c = Out(Vec::new());
            c.u16(1);
            c.u16(0);
            c.u32(0);
            c.zeros(8);
            chunks.push(chunk(0x2007, c));
            if !s.palette.is_empty() {
                let n = s.palette.len().min(256) as u32;
                let mut c = Out(Vec::new());
                c.u32(n);
                c.u32(0);
                c.u32(n - 1);
                c.zeros(8);
                for p in s.palette.iter().take(256) {
                    c.u16(0);
                    c.0.extend_from_slice(p);
                }
                chunks.push(chunk(0x2019, c));
            }
            // Tilesets (numbered in layer order): tile 0 empty, then the layer's tiles.
            let mut tileset_of = vec![None; s.layers.len()];
            for (li, t) in sets.iter().enumerate() {
                let Some(t) = t else { continue };
                let id = tileset_of.iter().flatten().count() as u32;
                tileset_of[li] = Some(id);
                let mut c = Out(Vec::new());
                c.u32(id);
                c.u32(2 | 4);
                c.u32(t.set.len() as u32 + 1);
                c.u16(t.w as u16);
                c.u16(t.h as u16);
                c.i16(1);
                c.zeros(14);
                c.string(&format!("Tileset {}", id + 1));
                let mut raw = vec![0u8; (t.w * t.h * 4) as usize];
                for tile in &t.set {
                    raw.extend_from_slice(tile);
                }
                let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
                c.u32(z.len() as u32);
                c.0.extend(z);
                chunks.push(chunk(0x2023, c));
            }
            for (li, l) in s.layers.iter().enumerate() {
                let mut c = Out(Vec::new());
                c.u16(if l.visible { 1 | 2 } else { 2 });
                c.u16(if tileset_of[li].is_some() { 2 } else { 0 });
                c.u16(0);
                c.u16(0);
                c.u16(0);
                c.u16(l.blend);
                c.u8(l.opacity);
                c.zeros(3);
                c.string(&l.name);
                if let Some(id) = tileset_of[li] {
                    c.u32(id);
                }
                chunks.push(chunk(0x2004, c));
            }
            if !s.tags.is_empty() {
                let mut c = Out(Vec::new());
                c.u16(s.tags.len().min(u16::MAX as usize) as u16);
                c.zeros(8);
                for t in s.tags.iter().take(u16::MAX as usize) {
                    c.u16(t.from.min(t.to));
                    c.u16(t.to.max(t.from).min(s.frames.len() as u16 - 1));
                    c.u8(0);
                    c.u16(0);
                    c.zeros(6);
                    c.0.extend_from_slice(&[0, 0, 0]);
                    c.u8(0);
                    c.string(&t.name);
                }
                chunks.push(chunk(0x2018, c));
            }
            // Slices: one key each (from the first frame), with nine-slice edges and a pivot.
            for p in &s.slices {
                let nine = p.edges != [0; 4];
                let mut c = Out(Vec::new());
                c.u32(1);
                c.u32(nine as u32 | if p.origin.is_some() { 2 } else { 0 });
                c.u32(0);
                c.string(&p.name);
                c.u32(0);
                c.i32(p.rect[0] as i32);
                c.i32(p.rect[1] as i32);
                c.u32(p.rect[2]);
                c.u32(p.rect[3]);
                if nine {
                    let [l, t, r, b] = p.edges;
                    c.i32(l as i32);
                    c.i32(t as i32);
                    c.u32(p.rect[2].saturating_sub(l + r));
                    c.u32(p.rect[3].saturating_sub(t + b));
                }
                if let Some([x, y]) = p.origin {
                    c.i32(x);
                    c.i32(y);
                }
                chunks.push(chunk(0x2022, c));
            }
        }
        // Tilemap layers' cels: the tiles they show, compressed.
        for (li, g) in grids[fi].iter().enumerate() {
            let (Some(g), Some(t)) = (g, &sets[li]) else { continue };
            if g.iter().all(|i| *i == 0) {
                continue;
            }
            let (cols, rows) = t.grid(s.w, s.h);
            let mut c = Out(Vec::new());
            c.u16(li as u16);
            c.i16(0);
            c.i16(0);
            c.u8(255);
            c.u16(3);
            c.i16(0);
            c.zeros(5);
            c.u16(cols as u16);
            c.u16(rows as u16);
            c.u16(32);
            c.u32(0x1fff_ffff);
            c.u32(0x2000_0000);
            c.u32(0x4000_0000);
            c.u32(0x8000_0000);
            c.zeros(10);
            let raw: Vec<u8> = g.iter().flat_map(|i| i.to_le_bytes()).collect();
            c.0.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
            chunks.push(chunk(0x2005, c));
        }
        // Each layer's pixels, cut to the part that has any, compressed.
        for (li, cel) in f.cels.iter().enumerate().take(s.layers.len()) {
            if sets[li].is_some() {
                continue;
            }
            let Some(px) = cel.as_ref().filter(|p| p.len() == size) else { continue };
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            for y in 0..s.h {
                for x in 0..s.w {
                    if px[((y * s.w + x) * 4 + 3) as usize] > 0 {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                    }
                }
            }
            if x0 == u32::MAX {
                continue;
            }
            let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
            let mut raw = Vec::with_capacity((cw * ch * 4) as usize);
            for y in y0..=y1 {
                let a = ((y * s.w + x0) * 4) as usize;
                raw.extend_from_slice(&px[a..a + (cw * 4) as usize]);
            }
            let mut c = Out(Vec::new());
            c.u16(li as u16);
            c.i16(x0 as i16);
            c.i16(y0 as i16);
            c.u8(255);
            c.u16(2);
            c.i16(0);
            c.zeros(5);
            c.u16(cw as u16);
            c.u16(ch as u16);
            c.0.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
            chunks.push(chunk(0x2005, c));
        }
        let body: usize = chunks.iter().map(|c| c.len()).sum();
        let mut h = Out(Vec::with_capacity(16 + body));
        h.u32((16 + body) as u32);
        h.u16(0xF1FA);
        h.u16(chunks.len().min(0xFFFF) as u16);
        h.u16(f.ms.max(1));
        h.zeros(2);
        h.u32(chunks.len() as u32);
        frames.extend(h.0);
        for c in chunks {
            frames.extend(c);
        }
    }
    let mut o = Out(Vec::with_capacity(128 + frames.len()));
    o.u32((128 + frames.len()) as u32);
    o.u16(0xA5E0);
    o.u16(s.frames.len() as u16);
    o.u16(s.w as u16);
    o.u16(s.h as u16);
    o.u16(32);
    o.u32(1);
    o.u16(s.frames[0].ms.max(1));
    o.u32(0);
    o.u32(0);
    o.u8(0);
    o.zeros(3);
    o.u16(s.palette.len().min(256) as u16);
    o.u8(1);
    o.u8(1);
    o.i16(0);
    o.i16(0);
    o.u16(16);
    o.u16(16);
    o.zeros(84);
    debug_assert_eq!(o.0.len(), 128);
    o.0.extend(frames);
    Ok(o.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Sprite {
        // 3×2, two layers (the top one half see-through, multiplied), three frames (the last
        // empty and longer), two tags, a palette.
        let px = |c: [u8; 4], at: &[(u32, u32)]| {
            let mut v = vec![0u8; 3 * 2 * 4];
            for (x, y) in at {
                let i = ((y * 3 + x) * 4) as usize;
                v[i..i + 4].copy_from_slice(&c);
            }
            Some(v)
        };
        Sprite {
            w: 3,
            h: 2,
            layers: vec![
                Layer { name: "body".into(), visible: true, opacity: 255, blend: 0, tiles: None },
                Layer { name: "hat".into(), visible: true, opacity: 128, blend: 1, tiles: None },
            ],
            frames: vec![
                Frame { ms: 100, cels: vec![px([255, 0, 0, 255], &[(0, 0), (2, 1)]), px([0, 0, 255, 255], &[(1, 0)])] },
                Frame { ms: 100, cels: vec![px([0, 255, 0, 255], &[(1, 1)]), None] },
                Frame { ms: 250, cels: vec![None, None] },
            ],
            tags: vec![Tag { name: "walk".into(), from: 0, to: 1 }, Tag { name: "idle".into(), from: 2, to: 2 }],
            palette: vec![[0, 0, 0, 255], [255, 0, 0, 255], [10, 20, 30, 255]],
            slices: vec![
                Part { name: "head".into(), rect: [1, 0, 2, 1], ..Default::default() },
                Part { name: "panel".into(), rect: [0, 0, 3, 2], edges: [1, 1, 1, 0], origin: Some([1, 2]) },
            ],
        }
    }

    /// Written and read back (by the same reader the engine uses), nothing is lost.
    #[test]
    fn writes_what_it_reads() {
        let s = sample();
        let bytes = write(&s).unwrap();
        assert_eq!(&bytes[4..6], &[0xE0, 0xA5], "Aseprite's magic number");
        let back = read(&bytes).unwrap();
        assert_eq!(back, s);
    }

    /// The engine sees a sheet: frames in a row (layers merged), and settings with the tags.
    #[test]
    fn the_engine_sees_a_sheet() {
        let bytes = write(&sample()).unwrap();
        let (img, set) = sheet(&bytes).unwrap();
        assert_eq!((img.width, img.height), (9, 2));
        let at = |x: u32, y: u32| &img.pixels[((y * 9 + x) * 4) as usize..((y * 9 + x) * 4 + 4) as usize];
        assert_eq!(at(0, 0), &[255, 0, 0, 255]);
        assert_eq!(at(3 + 1, 1), &[0, 255, 0, 255], "frame 2");
        assert!(at(1, 0)[3] > 0 && at(1, 0)[2] > 0, "the hat, merged in");
        assert_eq!((set.hframes, set.vframes, set.frames), (3, 1, 0));
        assert_eq!(set.animations, "walk=0-1; idle=2");
        assert_eq!(set.parts, sample().slices, "slices are the picture's parts");
        assert_eq!(set.fps, 0.0, "with tags, ANIMATE plays them");
        assert_eq!(crate::aseprite::settings(&bytes).unwrap(), set);
        // And through the usual picture loading.
        let via = crate::image_load::decode_image("res://hero.aseprite", &bytes).unwrap();
        assert_eq!((via.width, via.height), (9, 2));
    }

    /// A tilemap layer is written as Aseprite's tilemaps (a tileset, and cels of tiles), and
    /// read back the same: its tiles, and its cels' pixels.
    #[test]
    fn tilemap_layers() {
        let mut s = sample();
        s.w = 4;
        s.h = 3;
        let red = vec![255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255];
        let blue = vec![0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255];
        s.layers = vec![Layer { name: "map".into(), visible: true, opacity: 255, blend: 0, tiles: Some(Tiles { w: 2, h: 2, set: vec![red.clone()] }) }];
        let t = s.layers[0].tiles.clone().unwrap();
        let mut px = vec![0u8; 4 * 3 * 4];
        t.put_cell(&mut px, 4, 3, 0, 0, &red);
        t.put_cell(&mut px, 4, 3, 1, 1, &blue);
        t.put_cell(&mut px, 4, 3, 1, 0, &red);
        s.frames = vec![Frame { ms: 100, cels: vec![Some(px.clone())] }, Frame { ms: 100, cels: vec![None] }];
        s.tags.clear();
        s.slices.clear();
        let back = read(&write(&s).unwrap()).unwrap();
        let bt = back.layers[0].tiles.clone().expect("still a tilemap layer");
        assert_eq!((bt.w, bt.h), (2, 2));
        // The blue tile (only partly on the canvas) was added to the set.
        let mut blue_on = vec![0u8; 16];
        blue_on[0..4].copy_from_slice(&[0, 0, 255, 255]);
        assert_eq!(bt.set, vec![red.clone(), blue_on]);
        assert_eq!(back.frames[0].cels[0].as_ref(), Some(&px), "the cel shows its tiles");
        assert_eq!(back.frames[1].cels[0], None);
        let (img, _) = sheet(&write(&s).unwrap()).unwrap();
        assert_eq!(&img.pixels[0..4], &[255, 0, 0, 255], "the engine sees the tiles");
    }
}
