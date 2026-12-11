//! Editing state: tools, inks, the brush kit, selection modes and the open picture's editor (Ed).

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tool {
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
    Slice,
}

impl Tool {
    /// A tool that picks pixels to work in.
    pub(super) fn selects(self) -> bool {
        matches!(self, Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso | Tool::PolyLasso | Tool::Wand)
    }

    pub(super) fn name(self) -> &'static str {
        TOOLS.iter().find(|t| t.0 == self).map(|t| t.1).unwrap_or("")
    }
}

/// The tools as Aseprite has them: (tool, name, what it does, its shortcut).
pub(super) const TOOLS: &[(Tool, &str, &str, &str)] = &[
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
    (Tool::Slice, "Slice", "Drag a box to make a slice: a named part of the picture, which a Sprite2D can show by itself (its Part). Click one to pick it (its name, nine-slice edges and origin are above the canvas); drag it to move it, or its corner to size it. Delete takes it away", "sprite.slice"),
];

/// The tool bar's buttons, as in Aseprite: tools that share a button (right click it for the others).
pub(super) const GROUPS: &[&[Tool]] = &[
    &[Tool::Marquee, Tool::EllipseMarquee, Tool::Lasso, Tool::PolyLasso, Tool::Wand],
    &[Tool::Pencil, Tool::Spray],
    &[Tool::Eraser],
    &[Tool::Picker],
    &[Tool::Zoom],
    &[Tool::Hand],
    &[Tool::Move],
    &[Tool::Slice],
    &[Tool::Fill, Tool::Gradient],
    &[Tool::Line, Tool::Curve],
    &[Tool::Rect],
    &[Tool::Ellipse],
    &[Tool::Contour, Tool::Polygon],
    &[Tool::Blur, Tool::Jumble],
    &[Tool::Text],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ink {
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
    pub(super) const ALL: [(Ink, &'static str, &'static str); 5] = [
        (Ink::Simple, "Simple", "The color as it is: a see-through color mixes in, a fully clear one erases"),
        (Ink::Alpha, "Alpha compositing", "The color laid over what's there"),
        (Ink::Copy, "Copy alpha+color", "The color, alpha and all, replaces what's there"),
        (Ink::Lock, "Lock alpha", "Paints only over pixels already there, keeping their alpha"),
        (Ink::Shading, "Shading", "Moves pixels one color along the palette: left button on, right button back. Lay a ramp of colors next to each other in the palette"),
    ];
}

/// `c` over `o` (straight alpha).
pub(super) fn over(o: [u8; 4], c: [u8; 4]) -> [u8; 4] {
    let (ca, oa) = (c[3] as f32 / 255.0, o[3] as f32 / 255.0);
    let a = ca + oa * (1.0 - ca);
    if a <= 0.0 {
        return [0; 4];
    }
    let ch = |k: usize| ((c[k] as f32 * ca + o[k] as f32 * oa * (1.0 - ca)) / a).round().clamp(0.0, 255.0) as u8;
    [ch(0), ch(1), ch(2), (a * 255.0).round() as u8]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SelMode {
    Replace,
    Add,
    Subtract,
    Intersect,
}

/// What every sprite tab shares: the tool, colors and brush.
pub(super) struct Kit {
    pub(super) tool: Tool,
    pub(super) color: [u8; 4],
    pub(super) color2: [u8; 4],
    pub(super) size: i32,
    pub(super) mirror_x: bool,
    pub(super) mirror_y: bool,
    pub(super) perfect: bool,
    pub(super) filled: bool,
    pub(super) fill_all: bool,
    pub(super) onion: bool,
    pub(super) grid: bool,
    pub(super) clip: Option<(u32, u32, Vec<u8>)>,
    pub(super) lospec: String,
    pub(super) lospec_note: String,
    pub(super) tx: Sender<(String, Result<Vec<[u8; 4]>, String>)>,
    pub(super) rx: Receiver<(String, Result<Vec<[u8; 4]>, String>)>,
    pub(super) board: Option<egui::TextureHandle>,
    /// Gradients in two colors with a checker pattern, not blended.
    pub(super) dither: bool,
    /// The sprite shown repeated around itself (for tiles).
    pub(super) tiled: bool,
    pub(super) seed: u64,
    pub(super) ink: Ink,
    pub(super) sel_mode: SelMode,
    pub(super) timeline: bool,
    /// The tool each tool bar button shows (the one of its tools used last).
    pub(super) shown: [Tool; 15],
    /// Round brushes (off: square), like Aseprite's brush type.
    pub(super) round: bool,
    /// The Text tool's words and size.
    pub(super) text: String,
    pub(super) text_size: f32,
    /// The tool to go back to after a drag with Ctrl held (Move for a moment).
    pub(super) back: Option<Tool>,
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
            shown: [Tool::Marquee, Tool::Pencil, Tool::Eraser, Tool::Picker, Tool::Zoom, Tool::Hand, Tool::Move, Tool::Slice, Tool::Fill, Tool::Line, Tool::Rect, Tool::Ellipse, Tool::Contour, Tool::Blur, Tool::Text],
            round: true,
            text: "Text".into(),
            text_size: 12.0,
            back: None,
        }
    }
}

pub(super) struct Drag {
    pub(super) button: egui::PointerButton,
    pub(super) start: (i32, i32),
    pub(super) last: (i32, i32),
    /// The cel as it was when the drag started.
    pub(super) base: Vec<u8>,
    pub(super) points: Vec<(i32, i32)>,
    /// Move: the selection when it started.
    pub(super) sel: Option<(i32, i32, i32, i32)>,
    pub(super) mask: Option<Vec<bool>>,
    /// Selecting: how the new shape joins the selection, and the selection before.
    pub(super) mode: SelMode,
    pub(super) before: Vec<bool>,
}

/// One open sprite.
pub(super) struct Ed {
    pub(super) doc: Doc,
    /// The text last read or written: anything else in the tab came from outside.
    pub(super) synced: String,
    pub(super) frame: usize,
    pub(super) layer: usize,
    /// Frames picked for a tag: frame..=range_end.
    pub(super) range_end: usize,
    pub(super) undo: Vec<Doc>,
    pub(super) redo: Vec<Doc>,
    pub(super) changed: bool,
    pub(super) tex: Option<egui::TextureHandle>,
    pub(super) onion_tex: Option<egui::TextureHandle>,
    pub(super) shown: Option<(usize, u64)>,
    pub(super) zoom: f32,
    pub(super) pan: Vec2,
    pub(super) fitted: bool,
    /// Zoomed by hand: the view isn't fitted again when the tab changes size.
    pub(super) user_zoom: bool,
    pub(super) view_size: Vec2,
    pub(super) drag: Option<Drag>,
    pub(super) last_point: Option<(i32, i32)>,
    /// x, y, w, h
    pub(super) sel: Option<(i32, i32, i32, i32)>,
    /// Which pixels of the canvas are selected, when it isn't the whole box.
    pub(super) mask: Option<Vec<bool>>,
    /// The selection before Deselect (Reselect).
    pub(super) last_sel: Option<(Option<(i32, i32, i32, i32)>, Option<Vec<bool>>)>,
    /// The pixel under the mouse.
    pub(super) hover: Option<(i32, i32)>,
    /// Polygon and polygonal lasso: the corners clicked so far.
    pub(super) poly: Vec<(i32, i32)>,
    /// Curve: the line drawn (its ends, and the layer before it), waiting to be bent.
    pub(super) curve: Option<((i32, i32), (i32, i32), Vec<u8>)>,
    /// Text: where it goes (and where that is on screen, for the box to type in).
    pub(super) text_at: Option<((i32, i32), Pos2)>,
    pub(super) playing: Option<f64>,
    pub(super) renaming: Option<(usize, String)>,
    pub(super) tag_edit: Option<(usize, String)>,
    pub(super) resize: Option<(u32, u32, bool)>,
    /// Adjust colors: hue (degrees), saturation and brightness (-1 to 1), and the cel before.
    /// Adjust colors: hue, saturation, brightness, the cel as it was, and which cel (frame,
    /// layer) it's for.
    pub(super) adjust: Option<([f32; 3], Vec<u8>, usize, usize)>,
    pub(super) version: u64,
    /// The slice picked with the Slice tool.
    pub(super) slice: Option<usize>,
    /// A slice being dragged: what the drag does, where it started and the box before.
    pub(super) slice_drag: Option<(SliceDrag, (i32, i32), [u32; 4])>,
    /// Tilemap layers: placing whole tiles (on) or drawing pixels; Manual: drawing changes the
    /// tile itself, everywhere; the tile to place (0: empty); a drag placing tiles.
    pub(super) tiles_mode: bool,
    pub(super) tile_manual: bool,
    pub(super) tile_pick: u32,
    pub(super) tile_drag: Option<egui::PointerButton>,
    /// The version its tiles were last worked out at.
    pub(super) tiled_version: u64,
    /// New tilemap layer / convert one: tile width and height, and whether it converts.
    pub(super) tile_size_edit: Option<(u32, u32, bool)>,
    /// The tileset's picture, for the tiles panel: (layer, version, texture).
    pub(super) tiles_tex: Option<(usize, u64, egui::TextureHandle)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum SliceDrag {
    New,
    Move,
    Size,
}

impl Ed {
    pub(super) fn new(doc: Doc, text: String) -> Ed {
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
            slice: None,
            slice_drag: None,
            tiles_mode: false,
            tile_manual: false,
            tile_pick: 1,
            tile_drag: None,
            tiled_version: 0,
            tile_size_edit: None,
            tiles_tex: None,
        }
    }

    /// Call before a change, for undo.
    pub(super) fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        let keep = (64 << 20) / self.doc.bytes().max(1);
        let keep = keep.clamp(10, 200);
        if self.undo.len() > keep {
            let n = self.undo.len() - keep;
            self.undo.drain(..n);
        }
        self.redo.clear();
    }

    pub(super) fn touched(&mut self) {
        self.changed = true;
        self.version += 1;
    }

    pub(super) fn fix_indexes(&mut self) {
        self.frame = self.frame.min(self.doc.frames() - 1);
        self.layer = self.layer.min(self.doc.layers.len() - 1);
        self.range_end = self.range_end.min(self.doc.frames() - 1);
        let n = self.doc.frames();
        self.doc.tags.retain(|t| t.from < n);
        for t in &mut self.doc.tags {
            t.to = t.to.min(n - 1);
        }
    }

    pub(super) fn cel(&mut self) -> &mut Vec<u8> {
        &mut self.doc.cels[self.frame][self.layer]
    }

    pub(super) fn in_sel(&self, x: i32, y: i32) -> bool {
        self.sel.is_none_or(|(sx, sy, sw, sh)| {
            x >= sx && y >= sy && x < sx + sw && y < sy + sh && self.mask.as_ref().is_none_or(|m| m.get((y * self.doc.w as i32 + x) as usize).copied().unwrap_or(false))
        })
    }

    /// The selection as one flag per pixel (all off when nothing is selected).
    pub(super) fn sel_mask(&self) -> Vec<bool> {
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
    pub(super) fn set_mask(&mut self, m: Vec<bool>) {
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

    pub(super) fn deselect(&mut self) {
        if self.sel.is_some() {
            self.last_sel = Some((self.sel, self.mask.clone()));
        }
        self.sel = None;
        self.mask = None;
    }

    pub(super) fn undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    pub(super) fn redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    /// After undo or redo: the doc may be another size, so a selection made for the other
    /// size goes, and half-done tools (a curve to bend, colors being adjusted) end.
    pub(super) fn after_history(&mut self) {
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
        // (Undo and redo bring back tiles as they were: nothing to work out.)
        self.tiled_version = self.version;
    }

    /// The current layer's tiles, when it's a tilemap layer.
    pub(super) fn tiles(&self) -> Option<&Tiles> {
        self.doc.layers.get(self.layer).and_then(|l| l.tiles.as_ref())
    }

    /// After an edit, tilemap layers' tiles follow it (see `Doc::retile`).
    pub(super) fn keep_tiles(&mut self) {
        if self.version == self.tiled_version || self.drag.is_some() || self.tile_drag.is_some() || self.slice_drag.is_some() {
            return;
        }
        if self.doc.layers.iter().any(|l| l.tiles.is_some()) {
            let before = self.undo.last().cloned();
            let was = self.doc.clone();
            self.doc.retile(before.as_ref(), self.tile_manual && !self.tiles_mode);
            if self.doc != was {
                self.touched();
            }
        }
        self.tiled_version = self.version;
    }

    pub(super) fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        let (w, h) = (self.doc.w as i32, self.doc.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h || !self.in_sel(x, y) {
            return;
        }
        let i = ((y * w + x) * 4) as usize;
        self.cel()[i..i + 4].copy_from_slice(&c);
    }

    /// A pixel painted with the ink (the eraser always clears).
    pub(super) fn ink_put(&mut self, kit: &Kit, x: i32, y: i32, c: [u8; 4]) {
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
    pub(super) fn soften(&mut self, kit: &mut Kit, x: i32, y: i32, jumble: bool) {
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
    pub(super) fn dab(&mut self, kit: &Kit, x: i32, y: i32, c: [u8; 4]) {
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

    pub(super) fn pixel(&self, f: usize, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.doc.w as i32 || y >= self.doc.h as i32 {
            return None;
        }
        let c = self.doc.composite(f);
        let i = ((y as u32 * self.doc.w + x as u32) * 4) as usize;
        Some([c[i], c[i + 1], c[i + 2], c[i + 3]])
    }

    pub(super) fn sel_or_all(&self) -> (i32, i32, i32, i32) {
        self.sel.unwrap_or((0, 0, self.doc.w as i32, self.doc.h as i32))
    }

    pub(super) fn copy(&self) -> (u32, u32, Vec<u8>) {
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

    pub(super) fn clear_sel(&mut self) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                self.put(x, y, [0; 4]);
            }
        }
    }

    /// Pixels laid on the current cel at x, y (over what's there).
    pub(super) fn stamp(&mut self, x0: i32, y0: i32, w: u32, h: u32, px: &[u8]) {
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

    pub(super) fn flip(&mut self, across: bool) {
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
    pub(super) fn stroke(&mut self, c: [u8; 4]) {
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

    pub(super) fn fill_sel(&mut self, c: [u8; 4]) {
        let (sx, sy, sw, sh) = self.sel_or_all();
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                self.put(x, y, c);
            }
        }
    }
}

/// The new shape joined to the selection before.
pub(super) fn combine(before: &[bool], shape: &[bool], mode: SelMode) -> Vec<bool> {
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
pub(super) fn polygon_mask(points: &[(i32, i32)], w: i32, h: i32) -> Vec<bool> {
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
    pub(super) static KIT: RefCell<Kit> = RefCell::new(Kit::default());
    pub(super) static EDS: RefCell<HashMap<String, Ed>> = RefCell::new(HashMap::new());
}

thread_local! {
    /// The palette last used: new sprites start with it.
    pub(super) static LAST_PALETTE: RefCell<Option<Vec<[u8; 4]>>> = const { RefCell::new(None) };
}
