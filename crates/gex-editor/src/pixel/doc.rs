//! The Sprite editor's document: layers, cels, frames, tags and slices, blending, and colours as hex.

use super::*;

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
    /// A tilemap layer: its tile size and tileset (Aseprite's tilemap layers). Its cels are
    /// pictures like any layer's, kept made of its tiles (see `Doc::retile`).
    #[serde(default, skip_serializing_if = "Option::is_none", with = "tiles_text")]
    pub tiles: Option<Tiles>,
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Layer {
        Layer { name: name.into(), visible: true, opacity: 255, blend: 0, tiles: None }
    }
}

/// A tileset kept as text: its size and its tiles as one PNG strip (in base64).
pub(super) mod tiles_text {
    use super::Tiles;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct T {
        w: u32,
        h: u32,
        tiles: String,
    }

    pub fn serialize<S: Serializer>(t: &Option<Tiles>, s: S) -> Result<S::Ok, S::Error> {
        t.as_ref()
            .map(|t| {
                let px: Vec<u8> = t.set.concat();
                let tiles = if t.set.is_empty() { String::new() } else { crate::themes::b64::encode(&super::png(t.w, t.h * t.set.len() as u32, &px)) };
                T { w: t.w, h: t.h, tiles }
            })
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Tiles>, D::Error> {
        let Some(t) = Option::<T>::deserialize(d)? else { return Ok(None) };
        let (w, h) = (t.w.clamp(1, 1024), t.h.clamp(1, 1024));
        let mut set = Vec::new();
        if !t.tiles.is_empty() {
            let img = crate::themes::b64::decode(&t.tiles).and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgba8()).ok_or_else(|| serde::de::Error::custom("a tileset isn't a picture"))?;
            let n = (w * h * 4) as usize;
            set = img.into_raw().chunks_exact(n).map(|c| c.to_vec()).collect();
        }
        Ok(Some(Tiles { w, h, set }))
    }
}

pub(super) fn is_zero(v: &u16) -> bool {
    *v == 0
}

pub(super) fn yes() -> bool {
    true
}
pub(super) fn full() -> u8 {
    255
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    pub to: usize,
    /// An animation that isn't every frame from `from` to `to` once ("0,2,0,3", "3,1"): its
    /// frames in order, counted from `from`. It stays that while the tag covers as many frames.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<u32>,
}

impl Tag {
    /// Its frames, in the order they play.
    pub fn frames(&self) -> Vec<u32> {
        let (a, b) = (self.from.min(self.to) as u32, self.from.max(self.to) as u32);
        if self.order.iter().max() == Some(&(b - a)) {
            return self.order.iter().map(|o| a + o).collect();
        }
        (a..=b).collect()
    }
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct FileData {
    pub(super) width: u32,
    pub(super) height: u32,
    #[serde(default)]
    pub(super) fps: f32,
    pub(super) layers: Vec<Layer>,
    /// [frame][layer]: a PNG in base64, or "" for an empty cel.
    pub(super) cels: Vec<Vec<String>>,
    #[serde(default)]
    pub(super) tags: Vec<Tag>,
    #[serde(default)]
    pub(super) palette: Vec<String>,
    /// Each frame's own time in milliseconds (an Aseprite file's), when they differ.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) durations: Vec<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) slices: Vec<Part>,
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
    /// Slices (the Slice tool): named boxes, the same in every frame.
    pub slices: Vec<Part>,
}

/// A starting palette: PICO-8's sixteen colors and a few grays.
pub(super) const DEFAULT_PALETTE: &[u32] = &[
    0x000000, 0x1d2b53, 0x7e2553, 0x008751, 0xab5236, 0x5f574f, 0xc2c3c7, 0xfff1e8, 0xff004d, 0xffa300, 0xffec27, 0x00e436, 0x29adff, 0x83769c, 0xff77a8, 0xffccaa, 0x222222, 0x444444, 0x888888, 0xbbbbbb, 0xffffff,
];

impl Doc {
    /// A frame put in at `at` (its own time copied from the frame it copies, if frames have
    /// their own times; tags after it move along).
    pub(super) fn insert_frame(&mut self, at: usize, row: Vec<Vec<u8>>, like: Option<usize>) {
        let own = self.durations.len() == self.frames();
        self.cels.insert(at, row);
        if own {
            let ms = like.and_then(|f| self.durations.get(f).copied()).unwrap_or((1000.0 / self.fps.max(0.5)).round() as u16);
            self.durations.insert(at.min(self.durations.len()), ms);
        }
        shift_tags(&mut self.tags, at, 1);
    }

    /// Frame `f` taken out (and its time; a tag only on it goes, others close up).
    pub(super) fn remove_frame(&mut self, f: usize) {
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

    pub(super) fn swap_frames(&mut self, a: usize, b: usize) {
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
            layers: vec![Layer::new("Layer 1")],
            cels: vec![vec![vec![0; (w * h * 4) as usize]]],
            tags: Vec::new(),
            palette: DEFAULT_PALETTE.iter().map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect(),
            durations: Vec::new(),
            slices: Vec::new(),
        }
    }

    pub(super) fn blank(&self) -> Vec<u8> {
        vec![0; (self.w * self.h * 4) as usize]
    }

    pub fn frames(&self) -> usize {
        self.cels.len()
    }

    pub(super) fn bytes(&self) -> usize {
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
        Ok(Doc { w: f.width, h: f.height, fps: f.fps, layers: f.layers, cels, tags: f.tags, palette, durations: f.durations, slices: f.slices })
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
            slices: self.slices.clone(),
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
        d.layers = a.layers.iter().map(|l| Layer { name: l.name.clone(), visible: l.visible, opacity: l.opacity, blend: l.blend, tiles: l.tiles.clone() }).collect();
        d.cels = a.frames.iter().map(|f| f.cels.iter().map(|c| c.clone().unwrap_or_else(|| vec![0; n])).collect()).collect();
        d.tags = a.tags.iter().map(|t| Tag { name: t.name.replace([' ', ';', '=', ','], "_"), from: t.from as usize, to: t.to as usize, order: Vec::new() }).collect();
        let ms: Vec<u16> = a.frames.iter().map(|f| f.ms).collect();
        let avg = ms.iter().map(|m| *m as u32).sum::<u32>() / ms.len().max(1) as u32;
        d.fps = if avg > 0 { (1000.0 / avg as f32).clamp(0.5, 60.0) } else { 8.0 };
        // Frames with times of their own keep them.
        if ms.iter().any(|m| *m != ms[0]) {
            d.durations = ms;
        }
        d.slices = a.slices.clone();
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
            layers: self.layers.iter().map(|l| ase::Layer { name: l.name.clone(), visible: l.visible, opacity: l.opacity, blend: l.blend, tiles: l.tiles.clone() }).collect(),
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
            slices: self.slices.clone(),
        };
        ase::write(&s)
    }

    /// The `animations` text a Sprite2D takes ("idle=0-3; run=4-9").
    pub fn animations(&self) -> String {
        let a: Vec<(String, Vec<u32>)> = self.tags.iter().map(|t| (t.name.clone(), t.frames())).collect();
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
        for p in &mut self.slices {
            let x = (p.rect[0] as i64 + dx).clamp(0, w as i64 - 1) as u32;
            let y = (p.rect[1] as i64 + dy).clamp(0, h as i64 - 1) as u32;
            p.rect = [x, y, p.rect[2].min(w - x).max(1), p.rect[3].min(h - y).max(1)];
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
        for p in &mut self.slices {
            let [x, y, sw, sh] = p.rect;
            p.rect = if clockwise { [h - y - sh, x, sh, sw] } else { [y, w - x - sw, sh, sw] };
            let [l, t, r, b] = p.edges;
            p.edges = if clockwise { [b, l, t, r] } else { [t, r, b, l] };
            p.origin = None;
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
        let f = |v: u32| if k > 0 { v * k as u32 } else { v / (-k) as u32 };
        for p in &mut self.slices {
            p.rect = [f(p.rect[0]), f(p.rect[1]), f(p.rect[2]).max(1), f(p.rect[3]).max(1)];
            p.edges = p.edges.map(f);
            p.origin = p.origin.map(|o| o.map(|v| if k > 0 { v * k } else { v / -k }));
        }
        self.w = w;
        self.h = h;
    }

    /// The tile a cell of a tilemap layer shows: 0 empty, 1 on for its tileset's tiles (None:
    /// pixels that aren't one of its tiles, until `retile`).
    pub fn tile_at(&self, f: usize, l: usize, cx: u32, cy: u32) -> Option<u32> {
        let t = self.layers.get(l)?.tiles.as_ref()?;
        let c = t.cell(self.cels.get(f)?.get(l)?, self.w, self.h, cx, cy);
        if gex_assets::aseprite::empty(&c) {
            return Some(0);
        }
        t.set.iter().position(|x| *x == c).map(|i| i as u32 + 1)
    }

    /// A cell of a tilemap layer set to a tile (0: emptied).
    pub fn put_tile(&mut self, f: usize, l: usize, cx: u32, cy: u32, tile: u32) {
        let (w, h) = (self.w, self.h);
        let Some(t) = self.layers.get(l).and_then(|l| l.tiles.clone()) else { return };
        let px = if tile == 0 { vec![0; (t.w * t.h * 4) as usize] } else { t.set.get(tile as usize - 1).cloned().unwrap_or_default() };
        if let (Some(cel), false) = (self.cels.get_mut(f).and_then(|r| r.get_mut(l)), px.is_empty()) {
            t.put_cell(cel, w, h, cx, cy, &px);
        }
    }

    /// After pixels of a tilemap layer were drawn on (`before`: the sprite as it was), its
    /// tiles follow, as Aseprite's: in Manual mode a cell drawn on changes its tile everywhere it
    /// is; in Auto mode a tile used once changes, one used more often gets a new tile for the
    /// cell drawn on (a cell that matches a tile there is uses it). Anything else that isn't a
    /// tile yet (after resizing, say) becomes one.
    pub fn retile(&mut self, before: Option<&Doc>, manual: bool) {
        let (w, h) = (self.w, self.h);
        for l in 0..self.layers.len() {
            let Some(mut t) = self.layers[l].tiles.clone() else { continue };
            let (cols, rows) = t.grid(w, h);
            // The same layer, the same size, before: what changed, cell by cell.
            let prev = before.filter(|b| b.w == w && b.h == h && b.frames() == self.frames() && b.layers.len() == self.layers.len() && b.layers[l].tiles.as_ref().is_some_and(|bt| bt.w == t.w && bt.h == t.h));
            if let Some(b) = prev {
                let bt = b.layers[l].tiles.clone().unwrap_or_else(|| t.clone());
                // How often each tile was used.
                let mut uses: HashMap<Vec<u8>, usize> = HashMap::new();
                for row in &b.cels {
                    for cy in 0..rows {
                        for cx in 0..cols {
                            let c = bt.cell(&row[l], w, h, cx, cy);
                            if !gex_assets::aseprite::empty(&c) {
                                *uses.entry(c).or_default() += 1;
                            }
                        }
                    }
                }
                for f in 0..self.frames() {
                    for cy in 0..rows {
                        for cx in 0..cols {
                            let old = bt.cell(&b.cels[f][l], w, h, cx, cy);
                            let new = t.cell(&self.cels[f][l], w, h, cx, cy);
                            if old == new || gex_assets::aseprite::empty(&old) || gex_assets::aseprite::empty(&new) || t.set.contains(&new) {
                                continue;
                            }
                            let Some(i) = t.set.iter().position(|x| *x == old) else { continue };
                            if manual {
                                // The tile itself changes, and every cell showing it.
                                t.set[i] = new.clone();
                                for row in self.cels.iter_mut() {
                                    for y in 0..rows {
                                        for x in 0..cols {
                                            if t.cell(&row[l], w, h, x, y) == old {
                                                t.put_cell(&mut row[l], w, h, x, y, &new);
                                            }
                                        }
                                    }
                                }
                            } else if uses.get(&old).copied().unwrap_or(0) <= 1 {
                                t.set[i] = new.clone();
                                uses.remove(&old);
                            }
                        }
                    }
                }
            }
            // Cells that aren't tiles yet become new tiles.
            for row in &self.cels {
                for cy in 0..rows {
                    for cx in 0..cols {
                        let c = t.cell(&row[l], w, h, cx, cy);
                        if !gex_assets::aseprite::empty(&c) && !t.set.contains(&c) {
                            t.set.push(c);
                        }
                    }
                }
            }
            self.layers[l].tiles = Some(t);
        }
    }

    /// The tiles of a tilemap layer that no cell shows, taken out (how many).
    pub fn drop_unused_tiles(&mut self, l: usize) -> usize {
        let Some(t) = self.layers.get(l).and_then(|x| x.tiles.clone()) else { return 0 };
        let (cols, rows) = t.grid(self.w, self.h);
        let mut used = vec![false; t.set.len()];
        for row in &self.cels {
            for cy in 0..rows {
                for cx in 0..cols {
                    let c = t.cell(&row[l], self.w, self.h, cx, cy);
                    if let Some(i) = t.set.iter().position(|x| *x == c) {
                        used[i] = true;
                    }
                }
            }
        }
        let n = used.iter().filter(|u| !**u).count();
        let set = t.set.into_iter().zip(used).filter(|(_, u)| *u).map(|(x, _)| x).collect();
        if let Some(tt) = &mut self.layers[l].tiles {
            tt.set = set;
        }
        n
    }

    /// The slice at a pixel (the last made, when they overlap).
    pub(super) fn slice_at(&self, x: i32, y: i32) -> Option<usize> {
        self.slices.iter().rposition(|p| x >= p.rect[0] as i32 && y >= p.rect[1] as i32 && x < (p.rect[0] + p.rect[2]) as i32 && y < (p.rect[1] + p.rect[3]) as i32)
    }
}

/// A color with its hue turned (degrees) and saturation and brightness moved (-1 to 1).
pub(super) fn adjust_color(c: [u8; 4], hue: f32, sat: f32, light: f32) -> [u8; 4] {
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

pub(super) fn blend(d: &mut [u8], s: [u8; 4]) {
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

pub(super) fn png(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = image::codecs::png::PngEncoder::new(&mut out).write_image(px, w, h, image::ExtendedColorType::Rgba8);
    out
}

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
