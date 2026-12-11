//! Theme effects: what a theme draws on a surface (a button, a window, the backdrop...) on top
//! of, or instead of, its plain color. Effects stack in order, each only in the states it's for
//! (pointed at, pressed...), and can be custom: a JLB drawing script or a WGSL shader.
//!
//! egui's own surfaces are tagged with what they are (see `epaint::surface` in GEX's copy of
//! egui); at the end of each frame `apply` finds them and draws them the theme's way. GEX's
//! own surfaces (backdrop, bars, tabs, Play/Build, switches) call `paint` directly. A theme
//! with no effects changes nothing (and costs nothing).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use eframe::egui::{self, epaint, Color32, CornerRadius, Mesh, Pos2, Rect, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::themes::Col;

/// The surfaces a theme can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Kind {
    Backdrop,
    Start,
    Bar,
    Panel,
    Window,
    Menu,
    Group,
    Button,
    Primary,
    Field,
    Check,
    Switch,
    Scroll,
    Tab,
}

impl Kind {
    pub const ALL: [Kind; 14] = [Kind::Backdrop, Kind::Start, Kind::Bar, Kind::Panel, Kind::Window, Kind::Menu, Kind::Group, Kind::Button, Kind::Primary, Kind::Field, Kind::Check, Kind::Switch, Kind::Scroll, Kind::Tab];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Backdrop => "Backdrop",
            Kind::Start => "Empty view",
            Kind::Bar => "Menu and status bars",
            Kind::Panel => "Panels",
            Kind::Window => "Windows",
            Kind::Menu => "Menus and tips",
            Kind::Group => "Boxes",
            Kind::Button => "Buttons",
            Kind::Primary => "Play, Build and main buttons",
            Kind::Field => "Text fields",
            Kind::Check => "Check boxes",
            Kind::Switch => "Switches",
            Kind::Scroll => "Scroll bars",
            Kind::Tab => "Tabs",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Kind::Backdrop => "Behind everything while a project is open",
            Kind::Start => "Behind the view when no blueprint is open",
            Kind::Bar => "The bar at the top (menus, Play) and the status bar",
            Kind::Panel => "Blueprint, Assets and Console panels, and the start screen's boxes",
            Kind::Window => "Windows: Project settings, Export, scripts...",
            Kind::Menu => "Menus that open, lists of choices, and tips",
            Kind::Group => "Boxes drawn around groups of things",
            Kind::Button => "Ordinary buttons, menu entries and lists of choices",
            Kind::Primary => "The colored buttons (Play, Stop, Build, Create, Save...)",
            Kind::Field => "Places to type",
            Kind::Check => "The boxes of check boxes",
            Kind::Switch => "On/off switches (2D/3D)",
            Kind::Scroll => "The handle of a scroll bar",
            Kind::Tab => "Tabs (blueprints, scripts, windows' pages)",
        }
    }

    pub(crate) fn from_tag(tag: u16) -> Option<Kind> {
        use epaint::surface as s;
        Some(match tag & s::KIND {
            s::WINDOW => Kind::Window,
            s::MENU => Kind::Menu,
            s::PANEL => Kind::Panel,
            s::BUTTON => Kind::Button,
            s::FIELD => Kind::Field,
            s::CHECK => Kind::Check,
            s::SCROLL => Kind::Scroll,
            s::GROUP => Kind::Group,
            _ => return None,
        })
    }

    /// Drawn by GEX itself (not found among egui's shapes).
    fn own(self) -> bool {
        matches!(self, Kind::Backdrop | Kind::Start | Kind::Bar | Kind::Primary | Kind::Switch | Kind::Tab)
    }
}

/// When an effect shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum When {
    #[default]
    Always,
    /// Not pointed at, pressed or on.
    Resting,
    Hovered,
    Pressed,
    /// Picked: the showing tab, a selected entry, an open menu's button.
    On,
    /// A field being typed in.
    Focused,
}

impl When {
    pub const ALL: [(When, &'static str); 6] = [(When::Always, "Always"), (When::Resting, "When resting"), (When::Hovered, "When pointed at"), (When::Pressed, "When pressed"), (When::On, "When picked or showing"), (When::Focused, "When typing in it")];

    fn shows(self, flags: u16) -> bool {
        use epaint::surface as s;
        match self {
            When::Always => true,
            When::Resting => flags & (s::HOVERED | s::PRESSED | s::ON | s::FOCUSED) == 0,
            When::Hovered => flags & s::HOVERED != 0,
            When::Pressed => flags & s::PRESSED != 0,
            When::On => flags & s::ON != 0,
            When::Focused => flags & s::FOCUSED != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Fit {
    #[default]
    Stretch,
    /// Fills it, keeping the picture's shape (some is cut off).
    Cover,
    /// Repeated at its own size.
    Tile,
}

/// One effect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fx {
    /// A plain color over it.
    Fill { color: Col },
    /// Colors blending in a direction (angle in degrees, 90 = top to bottom). Each stop is
    /// (place 0..1, color).
    Gradient { angle: f32, stops: Vec<(f32, Col)> },
    /// Colors blending out from a point (0..1 across and down) to `size` (1 = the far corner).
    Radial { center: [f32; 2], size: f32, stops: Vec<(f32, Col)> },
    /// A shine over the top part, like glass (Aero): `height` of it (0..1), `curve` bends its
    /// lower edge.
    Gloss { color: Col, height: f32, curve: f32 },
    /// Raised edges: light along the top and left, dark along the bottom and right.
    Bevel { light: Col, dark: Col, width: f32 },
    /// A shadow inside its edges, as if sunk in.
    InnerShadow { color: Col, size: f32, offset: [f32; 2] },
    /// A soft shadow under it.
    Shadow { color: Col, blur: f32, offset: [f32; 2], spread: f32 },
    /// A soft light around it.
    Glow { color: Col, size: f32 },
    /// A line around it (`inset` moves it inwards).
    Outline { color: Col, width: f32, inset: f32 },
    /// Fine grain.
    Noise { amount: f32, scale: f32 },
    /// Brushed metal: fine streaks (angle in degrees).
    Brushed { amount: f32, angle: f32, scale: f32 },
    /// A band of light across it (angle in degrees, place 0..1, width 0..1).
    Sheen { color: Col, angle: f32, place: f32, width: f32 },
    /// Stripes (angle in degrees, widths in points).
    Stripes { color: Col, angle: f32, width: f32, gap: f32 },
    /// Glassy bubbles (seeded, so they stay put).
    Bubbles { color: Col, count: u32, size: f32, seed: u32 },
    /// Soft waves along the bottom.
    Waves { color: Col, count: u32, height: f32, length: f32 },
    /// A picture (a .png or .jpg on this computer, or inside the theme).
    Image { path: String, fit: Fit, tint: Col },
    /// What's behind it, blurred (real blur, worked out by the graphics card), then tinted.
    Blur { radius: f32, tint: Col, saturation: f32 },
    /// A JLB drawing script: its `draw(w, h, state)` draws with DRAW_RECT, DRAW_GRADIENT,
    /// DRAW_LINE, DRAW_CIRCLE and DRAW_TEXT.
    Script { path: String },
    /// A WGSL shader: its `effect(uv, size)` gives the color at each point.
    Shader { path: String, params: [f32; 4] },
}

impl Fx {
    /// Drawn under the surface's own color.
    fn below(&self) -> bool {
        matches!(self, Fx::Shadow { .. } | Fx::Glow { .. } | Fx::Blur { .. })
    }

    /// Every kind of effect, as it starts when added (name, help, effect).
    pub fn catalog() -> Vec<(&'static str, &'static str, Fx)> {
        let w = |a: u8| Col::rgba(255, 255, 255, a);
        let b = |a: u8| Col::rgba(0, 0, 0, a);
        vec![
            ("Color", "A plain color over it", Fx::Fill { color: w(30) }),
            ("Gradient", "Colors blending in a direction", Fx::Gradient { angle: 90.0, stops: vec![(0.0, w(40)), (1.0, b(40))] }),
            ("Round gradient", "Colors blending out from a point", Fx::Radial { center: [0.5, 0.0], size: 1.0, stops: vec![(0.0, w(60)), (1.0, w(0))] }),
            ("Gloss", "A glassy shine over the top half", Fx::Gloss { color: w(110), height: 0.5, curve: 0.15 }),
            ("Bevel", "Raised edges, lit from the top left", Fx::Bevel { light: w(70), dark: b(90), width: 2.0 }),
            ("Inner shadow", "Looks sunk in", Fx::InnerShadow { color: b(120), size: 4.0, offset: [0.0, 1.0] }),
            ("Shadow", "A soft shadow under it", Fx::Shadow { color: b(110), blur: 10.0, offset: [0.0, 3.0], spread: 0.0 }),
            ("Glow", "A soft light around it", Fx::Glow { color: Col::rgba(0x66, 0xd9, 0xef, 120), size: 8.0 }),
            ("Outline", "A line around it", Fx::Outline { color: w(60), width: 1.0, inset: 1.0 }),
            ("Grain", "Fine noise", Fx::Noise { amount: 0.08, scale: 1.0 }),
            ("Brushed metal", "Fine streaks", Fx::Brushed { amount: 0.12, angle: 0.0, scale: 1.0 }),
            ("Sheen", "A band of light across it", Fx::Sheen { color: w(60), angle: 30.0, place: 0.35, width: 0.18 }),
            ("Stripes", "Stripes", Fx::Stripes { color: w(12), angle: 45.0, width: 6.0, gap: 6.0 }),
            ("Bubbles", "Glassy bubbles", Fx::Bubbles { color: Col::rgba(0xbf, 0xec, 0xff, 90), count: 12, size: 40.0, seed: 1 }),
            ("Waves", "Soft waves along the bottom", Fx::Waves { color: Col::rgba(0x9b, 0xe7, 0xff, 40), count: 3, height: 0.25, length: 1.0 }),
            ("Picture", "An image from a file", Fx::Image { path: String::new(), fit: Fit::Cover, tint: Col::rgb(255, 255, 255) }),
            ("Blur behind", "What's behind it, blurred (frosted glass)", Fx::Blur { radius: 12.0, tint: Col::rgba(255, 255, 255, 30), saturation: 1.2 }),
            ("JLB script", "Draw it yourself with a JLB script", Fx::Script { path: String::new() }),
            ("WGSL shader", "Draw it yourself with a shader", Fx::Shader { path: String::new(), params: [0.0; 4] }),
        ]
    }

    pub fn name(&self) -> &'static str {
        let d = std::mem::discriminant(self);
        Fx::catalog().into_iter().find(|(_, _, f)| std::mem::discriminant(f) == d).map(|(n, _, _)| n).unwrap_or("Effect")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    pub fx: Fx,
    pub on: bool,
    pub when: When,
    /// 0..1, how strongly it shows.
    pub opacity: f32,
}

impl Default for Effect {
    fn default() -> Self {
        Effect { fx: Fx::Fill { color: Col::CLEAR }, on: true, when: When::Always, opacity: 1.0 }
    }
}

/// How a theme draws one kind of surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub effects: Vec<Effect>,
    /// Its own corner roundness (instead of the Shapes setting).
    pub radius: Option<f32>,
    /// Leave out its plain color and outline (only the effects show).
    pub hide_base: bool,
}

impl Look {
    fn active(&self) -> bool {
        self.radius.is_some() || self.hide_base || self.effects.iter().any(|e| e.on)
    }
}

pub type Surfaces = BTreeMap<Kind, Look>;

/// The look for a kind of surface, if the theme in use changes it.
pub fn look(kind: Kind) -> Option<Look> {
    let t = crate::themes::current();
    t.surfaces.get(&kind).filter(|l| l.active()).cloned()
}

// ---------- shapes ----------

#[derive(Clone, Copy)]
struct Corners {
    nw: f32,
    ne: f32,
    sw: f32,
    se: f32,
}

impl Corners {
    fn from(cr: CornerRadius) -> Corners {
        Corners { nw: cr.nw as f32, ne: cr.ne as f32, sw: cr.sw as f32, se: cr.se as f32 }
    }
    fn same(r: f32) -> Corners {
        Corners { nw: r, ne: r, sw: r, se: r }
    }
    fn cr(self) -> CornerRadius {
        let c = |x: f32| x.round().clamp(0.0, 255.0) as u8;
        CornerRadius { nw: c(self.nw), ne: c(self.ne), sw: c(self.sw), se: c(self.se) }
    }
    fn shrink(self, d: f32) -> Corners {
        Corners { nw: (self.nw - d).max(0.0), ne: (self.ne - d).max(0.0), sw: (self.sw - d).max(0.0), se: (self.se - d).max(0.0) }
    }
}

/// The edge of a rounded rectangle, clockwise from the top left, with points at most `step`
/// apart (so colors can change along long edges).
fn outline(rect: Rect, c: Corners, step: f32) -> Vec<Pos2> {
    let mut pts = Vec::new();
    let half = rect.width().min(rect.height()) / 2.0;
    let (nw, ne, se, sw) = (c.nw.min(half), c.ne.min(half), c.se.min(half), c.sw.min(half));
    let mut arc = |center: Pos2, r: f32, from: f32| {
        if r <= 0.5 {
            pts.push(center);
            return;
        }
        let n = ((r * 0.6) as usize).clamp(3, 16);
        for i in 0..=n {
            let a = from + std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
            pts.push(center + r * Vec2::angled(a));
        }
    };
    use std::f32::consts::PI;
    arc(Pos2::new(rect.left() + nw, rect.top() + nw), nw, PI);
    arc(Pos2::new(rect.right() - ne, rect.top() + ne), ne, -PI / 2.0);
    arc(Pos2::new(rect.right() - se, rect.bottom() - se), se, 0.0);
    arc(Pos2::new(rect.left() + sw, rect.bottom() - sw), sw, PI / 2.0);
    // Long edges split up.
    let mut out = Vec::with_capacity(pts.len() * 2);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        out.push(a);
        let d = a.distance(b);
        if d > step {
            let n = (d / step).ceil() as usize;
            for k in 1..n {
                out.push(a.lerp(b, k as f32 / n as f32));
            }
        }
    }
    out.dedup_by(|a, b| a.distance(*b) < 0.01);
    out
}

/// Outward normals of a closed clockwise outline (screen coordinates).
fn normals(pts: &[Pos2]) -> Vec<Vec2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let prev = pts[(i + n - 1) % n];
            let next = pts[(i + 1) % n];
            let t = (next - prev).normalized();
            Vec2::new(-t.y, t.x) * -1.0
        })
        .map(|v| if v.x.is_finite() { v } else { Vec2::ZERO })
        .collect()
}

fn centroid(pts: &[Pos2]) -> Pos2 {
    let s = pts.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2());
    (s / pts.len().max(1) as f32).to_pos2()
}

/// Fills a (convex or star-shaped) outline with a color worked out at each point, in rings
/// from its middle so the color can change inside, with a soft one-pixel edge.
fn fill_with(pts: &[Pos2], rings: usize, color: impl Fn(Pos2) -> Color32, uv: Option<&dyn Fn(Pos2) -> Pos2>, texture: egui::TextureId) -> Mesh {
    let mut m = Mesh::with_texture(texture);
    if pts.len() < 3 {
        return m;
    }
    let c = centroid(pts);
    let ns = normals(pts);
    let uvf = |p: Pos2| uv.map(|f| f(p)).unwrap_or(epaint::WHITE_UV);
    let n = pts.len() as u32;
    m.vertices.push(epaint::Vertex { pos: c, uv: uvf(c), color: color(c) });
    let rings = rings.max(1);
    for k in 1..=rings {
        let t = k as f32 / rings as f32;
        for p in pts {
            let q = c.lerp(*p, t);
            m.vertices.push(epaint::Vertex { pos: q, uv: uvf(q), color: color(q) });
        }
    }
    // Feather.
    for (p, nn) in pts.iter().zip(&ns) {
        let q = *p + *nn * 0.8;
        m.vertices.push(epaint::Vertex { pos: q, uv: uvf(q), color: Color32::TRANSPARENT });
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + j);
    }
    for k in 1..=rings as u32 {
        let (a, b) = (1 + (k - 1) * n, 1 + k * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(a + i, b + i, b + j);
            m.add_triangle(a + i, b + j, a + j);
        }
    }
    m
}

/// A strip along the inside of an outline: `edge` colors at the outline fading to nothing
/// `width` in.
fn edge_strip(pts: &[Pos2], width: f32, edge: impl Fn(usize, Vec2) -> Color32) -> Mesh {
    let mut m = Mesh::default();
    let ns = normals(pts);
    let n = pts.len() as u32;
    for (i, (p, nn)) in pts.iter().zip(&ns).enumerate() {
        m.colored_vertex(*p, edge(i, *nn));
        m.colored_vertex(*p - *nn * width, Color32::TRANSPARENT);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * j, 2 * j + 1);
        m.add_triangle(a, b, d);
        m.add_triangle(a, d, c);
    }
    m
}

/// Cuts a polygon to a convex window (Sutherland-Hodgman).
fn clip_to(poly: &[Pos2], window: &[Pos2]) -> Vec<Pos2> {
    let mut out = poly.to_vec();
    let n = window.len();
    for i in 0..n {
        let (a, b) = (window[i], window[(i + 1) % n]);
        // Clockwise window in screen space: inside is to the right of a→b.
        let inside = |p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0.0;
        let cross = |p: Pos2, q: Pos2| {
            let (d1, d2) = ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x), (b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x));
            p.lerp(q, d1 / (d1 - d2))
        };
        let input = std::mem::take(&mut out);
        for k in 0..input.len() {
            let (p, q) = (input[k], input[(k + 1) % input.len()]);
            match (inside(p), inside(q)) {
                (true, true) => out.push(q),
                (true, false) => out.push(cross(p, q)),
                (false, true) => {
                    out.push(cross(p, q));
                    out.push(q);
                }
                _ => {}
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

fn premul(c: Col, opacity: f32) -> Color32 {
    c.c().gamma_multiply(opacity.clamp(0.0, 1.0))
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    crate::theme::mix(a, b, t.clamp(0.0, 1.0))
}

fn stops_at(stops: &[(f32, Col)], t: f32, opacity: f32) -> Color32 {
    if stops.is_empty() {
        return Color32::TRANSPARENT;
    }
    let t = t.clamp(0.0, 1.0);
    let mut prev = stops[0];
    if t <= prev.0 {
        return premul(prev.1, opacity);
    }
    for s in &stops[1..] {
        if t <= s.0 {
            let f = if s.0 > prev.0 { (t - prev.0) / (s.0 - prev.0) } else { 1.0 };
            return mix(premul(prev.1, opacity), premul(s.1, opacity), f);
        }
        prev = *s;
    }
    premul(prev.1, opacity)
}

/// A random number 0..1 from a seed (the same every time).
fn hash01(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    (x & 0xffffff) as f32 / 0xffffff as f32
}

// ---------- textures (grain, brushed metal, pictures) ----------

#[derive(Default)]
struct Textures {
    noise: Option<egui::TextureHandle>,
    brushed: Option<egui::TextureHandle>,
    /// Picture path -> its texture and size (None: couldn't be read).
    images: HashMap<String, Option<(egui::TextureHandle, Vec2)>>,
}

thread_local! {
    static TEX: RefCell<Textures> = RefCell::new(Textures::default());
}

fn repeat() -> egui::TextureOptions {
    egui::TextureOptions { magnification: egui::TextureFilter::Linear, minification: egui::TextureFilter::Linear, wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: None }
}

/// Lightens or darkens by `v` (-1..1) as a premultiplied white or black.
fn signed(v: f32) -> Color32 {
    let a = (v.abs().min(1.0) * 255.0) as u8;
    if v >= 0.0 { Color32::from_rgba_premultiplied(a, a, a, a) } else { Color32::from_rgba_premultiplied(0, 0, 0, a) }
}

fn noise_image() -> egui::ColorImage {
    let n = 128;
    let mut px = Vec::with_capacity(n * n);
    for i in 0..(n * n) as u32 {
        px.push(signed(hash01(i.wrapping_mul(2654435761)) * 2.0 - 1.0));
    }
    egui::ColorImage::new([n, n], px)
}

fn brushed_image() -> egui::ColorImage {
    let (w, h) = (256usize, 256usize);
    let mut px = vec![Color32::TRANSPARENT; w * h];
    for y in 0..h {
        let row = hash01(y as u32 * 7919) * 2.0 - 1.0;
        let mut v = 0.0;
        for x in 0..w {
            // Streaks: each row its own shade, smeared along with a little fine noise.
            let fine = hash01((y * w + x) as u32 ^ 0x9e3779b9) * 2.0 - 1.0;
            v = v * 0.92 + fine * 0.08;
            px[y * w + x] = signed(row * 0.7 + v * 1.6);
        }
    }
    egui::ColorImage::new([w, h], px)
}

/// Theme files kept inside the theme's folder are written "theme:name".
pub fn resolve(path: &str) -> std::path::PathBuf {
    resolve_in(&crate::themes::files_dir(&crate::themes::current().name), path)
}

pub fn resolve_in(dir: &std::path::Path, path: &str) -> std::path::PathBuf {
    match path.strip_prefix("theme:") {
        Some(n) => dir.join(std::path::Path::new(n).file_name().unwrap_or_default()),
        None => std::path::PathBuf::from(path),
    }
}

/// Loads what the theme in use draws with (done before shapes are changed, while egui can
/// still take new textures).
fn prepare_textures(ctx: &egui::Context, t: &crate::themes::Theme) {
    TEX.with(|tex| {
        let mut tex = tex.borrow_mut();
        for look in t.surfaces.values() {
            for e in look.effects.iter().filter(|e| e.on) {
                match &e.fx {
                    Fx::Noise { .. } if tex.noise.is_none() => tex.noise = Some(ctx.load_texture("gex theme noise", noise_image(), repeat())),
                    Fx::Brushed { .. } if tex.brushed.is_none() => tex.brushed = Some(ctx.load_texture("gex theme brushed", brushed_image(), repeat())),
                    Fx::Image { path, .. } if !path.is_empty() && !tex.images.contains_key(path) => {
                        let loaded = image::open(resolve(path)).ok().map(|i| {
                            let i = i.to_rgba8();
                            let size = Vec2::new(i.width() as f32, i.height() as f32);
                            let ci = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i);
                            (ctx.load_texture(format!("gex theme {}", path), ci, repeat()), size)
                        });
                        tex.images.insert(path.clone(), loaded);
                    }
                    _ => {}
                }
            }
        }
    });
}

// ---------- drawing ----------

/// A surface to draw.
pub struct Surf {
    pub rect: Rect,
    pub corners: CornerRadius,
    pub fill: Color32,
    pub stroke: Stroke,
    pub flags: u16,
}

/// Adds the theme's drawing of a surface to `out` (the plain color and outline included unless
/// the look hides them). `animated` is set when it changes over time.
fn draw(look: &Look, s: &Surf, base: Option<Shape>, time: f64, out: &mut Vec<Shape>, animated: &mut bool) {
    let corners = look.radius.map(Corners::same).unwrap_or(Corners::from(s.corners));
    let rect = s.rect;
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let shows: Vec<&Effect> = look.effects.iter().filter(|e| e.on && e.opacity > 0.0 && e.when.shows(s.flags)).collect();
    for e in shows.iter().filter(|e| e.fx.below()) {
        one(e, rect, corners, s, time, out, animated);
    }
    let own = base.is_some();
    if let Some(b) = base.filter(|_| !look.hide_base) {
        out.push(b);
    } else if !look.hide_base && s.fill.a() > 0 {
        out.push(Shape::Rect(epaint::RectShape::filled(rect, corners.cr(), s.fill)));
    }
    let outlines = |e: &&&Effect| matches!(e.fx, Fx::Outline { .. });
    for e in shows.iter().filter(|e| !e.fx.below() && !outlines(e)) {
        one(e, rect, corners, s, time, out, animated);
    }
    if !own && !look.hide_base && s.stroke.width > 0.0 && s.stroke.color.a() > 0 {
        out.push(Shape::Rect(epaint::RectShape::stroke(rect, corners.cr(), s.stroke, egui::StrokeKind::Inside)));
    }
    for e in shows.iter().filter(|e| outlines(e)) {
        one(e, rect, corners, s, time, out, animated);
    }
}

fn one(e: &Effect, rect: Rect, corners: Corners, s: &Surf, time: f64, out: &mut Vec<Shape>, animated: &mut bool) {
    let op = e.opacity;
    let step = 12.0;
    match &e.fx {
        Fx::Fill { color } => out.push(Shape::Rect(epaint::RectShape::filled(rect, corners.cr(), premul(*color, op)))),
        Fx::Gradient { angle, stops } => {
            let pts = outline(rect, corners, step);
            let dir = Vec2::angled(angle.to_radians());
            let half = (rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0;
            let c = rect.center();
            out.push(Shape::mesh(fill_with(&pts, 6, |p| stops_at(stops, 0.5 + (p - c).dot(dir) / (2.0 * half.max(0.5)), op), None, egui::TextureId::default())));
        }
        Fx::Radial { center, size, stops } => {
            let pts = outline(rect, corners, step);
            let c = rect.min + Vec2::new(center[0] * rect.width(), center[1] * rect.height());
            let far = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()].iter().map(|q| q.distance(c)).fold(1.0, f32::max) * size.max(0.01);
            out.push(Shape::mesh(fill_with(&pts, 10, |p| stops_at(stops, p.distance(c) / far, op), None, egui::TextureId::default())));
        }
        Fx::Gloss { color, height, curve } => {
            let inner = rect.shrink(1.0);
            let pts = outline(inner, corners.shrink(1.0), 6.0);
            let h = inner.height() * height.clamp(0.05, 1.0);
            let cut = |x: f32| {
                let u = (x - inner.center().x) / (inner.width() / 2.0).max(1.0);
                inner.top() + h + curve * inner.height() * (u * u - 0.5)
            };
            let top: Vec<Pos2> = pts.iter().map(|p| Pos2::new(p.x, p.y.min(cut(p.x)))).collect();
            let full = premul(*color, op);
            out.push(Shape::mesh(fill_with(&top, 4, |p| mix(full, full.gamma_multiply(0.15), (p.y - inner.top()) / h.max(1.0)), None, egui::TextureId::default())));
        }
        Fx::Bevel { light, dark, width } => {
            let pts = outline(rect, corners, 6.0);
            let l = Vec2::new(-1.0, -1.0).normalized();
            let (lc, dc) = (premul(*light, op), premul(*dark, op));
            out.push(Shape::mesh(edge_strip(&pts, *width, |_, n| {
                let k = n.dot(l);
                if k >= 0.0 { lc.gamma_multiply(k) } else { dc.gamma_multiply(-k) }
            })));
        }
        Fx::InnerShadow { color, size, offset } => {
            let pts = outline(rect, corners, 6.0);
            let off = Vec2::new(offset[0], offset[1]);
            let dir = if off.length() > 0.01 { off.normalized() } else { Vec2::ZERO };
            let c = premul(*color, op);
            out.push(Shape::mesh(edge_strip(&pts, size.max(0.5), |_, n| {
                // Thicker on the side the light comes from (opposite the offset).
                let k = if dir == Vec2::ZERO { 1.0 } else { (0.5 - 0.5 * n.dot(dir)).clamp(0.0, 1.0) * 1.3 };
                c.gamma_multiply(k.min(1.0))
            })));
        }
        Fx::Shadow { color, blur, offset, spread } => {
            let r = rect.translate(Vec2::new(offset[0], offset[1])).expand(*spread);
            out.push(Shape::Rect(epaint::RectShape::filled(r, corners.cr(), premul(*color, op)).with_blur_width(*blur)));
        }
        Fx::Glow { color, size } => {
            out.push(Shape::Rect(epaint::RectShape::filled(rect.expand(size / 2.0), corners.cr(), premul(*color, op)).with_blur_width(*size)));
        }
        Fx::Outline { color, width, inset } => {
            let r = rect.shrink(*inset);
            out.push(Shape::Rect(epaint::RectShape::stroke(r, corners.shrink(*inset).cr(), Stroke::new(*width, premul(*color, op)), egui::StrokeKind::Inside)));
        }
        Fx::Noise { amount, scale } => {
            let Some(id) = TEX.with(|t| t.borrow().noise.as_ref().map(|h| h.id())) else { return };
            let pts = outline(rect, corners, 64.0);
            let s = 128.0 * scale.max(0.05);
            let uv = |p: Pos2| Pos2::new(p.x / s, p.y / s);
            let c = Color32::WHITE.gamma_multiply((amount * op).clamp(0.0, 1.0));
            out.push(Shape::mesh(fill_with(&pts, 1, |_| c, Some(&uv), id)));
        }
        Fx::Brushed { amount, angle, scale } => {
            let Some(id) = TEX.with(|t| t.borrow().brushed.as_ref().map(|h| h.id())) else { return };
            let pts = outline(rect, corners, 64.0);
            let s = 256.0 * scale.max(0.05);
            let (sn, cs) = angle.to_radians().sin_cos();
            let uv = |p: Pos2| Pos2::new((p.x * cs + p.y * sn) / (s * 2.5), (-p.x * sn + p.y * cs) / s);
            let c = Color32::WHITE.gamma_multiply((amount * op).clamp(0.0, 1.0));
            out.push(Shape::mesh(fill_with(&pts, 1, |_| c, Some(&uv), id)));
        }
        Fx::Sheen { color, angle, place, width } => {
            let pts = outline(rect, corners, 8.0);
            let dir = Vec2::angled(angle.to_radians());
            let span = rect.width() * dir.x.abs() + rect.height() * dir.y.abs();
            let base = if dir.x >= 0.0 { if dir.y >= 0.0 { rect.left_top() } else { rect.left_bottom() } } else if dir.y >= 0.0 { rect.right_top() } else { rect.right_bottom() };
            let c = premul(*color, op);
            let w = width.max(0.01);
            out.push(Shape::mesh(fill_with(&pts, 12, |p| {
                let d = (p - base).dot(dir) / span.max(1.0) - place;
                c.gamma_multiply((-(d / w) * (d / w)).exp())
            }, None, egui::TextureId::default())));
        }
        Fx::Stripes { color, angle, width, gap } => {
            let window = outline(rect, corners, 1000.0);
            let dir = Vec2::angled(angle.to_radians());
            let across = Vec2::new(-dir.y, dir.x);
            let c = rect.center();
            let reach = rect.size().length() / 2.0 + 1.0;
            let period = (width + gap).max(1.0);
            let col = premul(*color, op);
            let mut k = -reach;
            while k < reach {
                let a = c + across * k;
                let b = c + across * (k + width);
                let quad = [a - dir * reach, a + dir * reach, b + dir * reach, b - dir * reach];
                let cut = clip_to(&quad, &window);
                if cut.len() >= 3 {
                    out.push(Shape::convex_polygon(cut, col, Stroke::NONE));
                }
                k += period;
            }
        }
        Fx::Bubbles { color, count, size, seed } => {
            let window = outline(rect, corners, 1000.0);
            let col = premul(*color, op);
            for i in 0..(*count).min(200) {
                let h = |k: u32| hash01(seed.wrapping_mul(7349).wrapping_add(i * 31 + k));
                let r = size * (0.35 + 0.65 * h(1));
                let cpos = rect.min + Vec2::new(h(2) * rect.width(), h(3) * rect.height());
                let n = 28;
                let circle: Vec<Pos2> = (0..n).map(|j| cpos + r * Vec2::angled(std::f32::consts::TAU * j as f32 / n as f32)).collect();
                let cut = clip_to(&circle, &window);
                if cut.len() < 3 {
                    continue;
                }
                // Clear in the middle, brighter toward the rim, with a highlight up and left.
                let hl = cpos + Vec2::new(-0.35, -0.4) * r;
                out.push(Shape::mesh(fill_with(&cut, 5, |p| {
                    let d = p.distance(cpos) / r;
                    let rim = col.gamma_multiply(0.25 + 0.75 * d.powi(3));
                    let spot = (1.0 - p.distance(hl) / (r * 0.45)).clamp(0.0, 1.0);
                    mix(rim, Color32::WHITE.gamma_multiply(col.a() as f32 / 255.0), spot * 0.9)
                }, None, egui::TextureId::default())));
            }
        }
        Fx::Waves { color, count, height, length } => {
            let window = outline(rect, corners, 1000.0);
            let col = premul(*color, op);
            let amp = rect.height() * height.clamp(0.01, 1.0) * 0.25;
            // (Still: moving waves would keep the editor drawing all the time.)
            for w in 0..(*count).min(12) {
                let phase = w as f32 * 1.7;
                let base_y = rect.bottom() - rect.height() * height.clamp(0.01, 1.0) * (1.0 - w as f32 * 0.18);
                let wl = rect.width() * length.max(0.05) / (1.0 + w as f32 * 0.4);
                let steps = (rect.width() / 8.0).ceil().max(1.0) as usize;
                for i in 0..steps {
                    let x0 = rect.left() + rect.width() * i as f32 / steps as f32;
                    let x1 = rect.left() + rect.width() * (i + 1) as f32 / steps as f32;
                    let y = |x: f32| base_y + amp * ((x - rect.left()) / wl * std::f32::consts::TAU + phase).sin();
                    let quad = [Pos2::new(x0, y(x0)), Pos2::new(x1, y(x1)), Pos2::new(x1, rect.bottom()), Pos2::new(x0, rect.bottom())];
                    let cut = clip_to(&quad, &window);
                    if cut.len() >= 3 {
                        out.push(Shape::convex_polygon(cut, col, Stroke::NONE));
                    }
                }
            }
        }
        Fx::Image { path, fit, tint } => {
            let Some(Some((id, size))) = TEX.with(|t| t.borrow().images.get(path).map(|o| o.as_ref().map(|(h, s)| (h.id(), *s)))) else { return };
            let pts = outline(rect, corners, 64.0);
            let r = rect;
            let uv: Box<dyn Fn(Pos2) -> Pos2> = match fit {
                Fit::Stretch => Box::new(move |p: Pos2| Pos2::new((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height())),
                Fit::Tile => Box::new(move |p: Pos2| Pos2::new((p.x - r.left()) / size.x.max(1.0), (p.y - r.top()) / size.y.max(1.0))),
                Fit::Cover => {
                    let k = (r.width() / size.x.max(1.0)).max(r.height() / size.y.max(1.0));
                    let shown = size * k;
                    let off = (shown - r.size()) / 2.0;
                    Box::new(move |p: Pos2| Pos2::new((p.x - r.left() + off.x) / shown.x, (p.y - r.top() + off.y) / shown.y))
                }
            };
            let c = premul(*tint, op);
            out.push(Shape::mesh(fill_with(&pts, 1, |_| c, Some(&*uv), id)));
        }
        Fx::Blur { radius, tint, saturation } => {
            out.push(Shape::Callback(egui_wgpu::Backdrop::new_paint_callback(
                rect,
                crate::backdrop::Blur { rect, corners: [corners.nw, corners.ne, corners.se, corners.sw], radius: *radius, tint: premul(*tint, 1.0).to_normalized_gamma_f32(), saturation: *saturation, opacity: op },
            )));
        }
        Fx::Script { path } => {
            if !path.is_empty() {
                crate::fx_script::draw(&resolve(path), rect, s.flags, time, op, out, animated);
            }
        }
        Fx::Shader { path, params } => {
            if path.is_empty() {
                return;
            }
            if let Some(src) = crate::backdrop::shader_source(&resolve(path)) {
                *animated |= src.contains("gex.time");
                out.push(Shape::Callback(egui_wgpu::Backdrop::new_paint_callback(
                    rect,
                    crate::backdrop::Custom { rect, corners: [corners.nw, corners.ne, corners.se, corners.sw], source: src, params: *params, time: time as f32, flags: s.flags as u32, opacity: op, base: s.fill.to_array() },
                )));
            }
        }
    }
}

/// Draws a look over a rectangle (no plain color or outline): for theme scripts.
pub fn draw_look(look: &Look, rect: Rect, out: &mut Vec<Shape>) {
    let s = Surf { rect, corners: CornerRadius::ZERO, fill: Color32::TRANSPARENT, stroke: Stroke::NONE, flags: 0 };
    let mut animated = false;
    draw(look, &s, None, 0.0, out, &mut animated);
}

/// Every file a look uses (pictures, scripts, shaders), to change.
pub fn paths_mut(s: &mut Surfaces) -> Vec<&mut String> {
    let mut out = Vec::new();
    for look in s.values_mut() {
        for e in look.effects.iter_mut() {
            match &mut e.fx {
                Fx::Image { path, .. } | Fx::Script { path } | Fx::Shader { path, .. } => out.push(path),
                _ => {}
            }
        }
    }
    out
}

/// Draws one of GEX's own surfaces (backdrop, bar, tab, Play/Build, switch): `base` as GEX
/// draws it, with the theme's effects if it has any for this kind.
pub fn paint(ctx: &egui::Context, kind: Kind, s: Surf, base: Shape) -> Shape {
    crate::theme_pick::note_own(kind, s.rect);
    let Some(look) = look(kind) else { return base };
    prepare_textures(ctx, &crate::themes::current());
    let mut out = Vec::new();
    let mut animated = false;
    draw(&look, &s, Some(base), ctx.input(|i| i.time), &mut out, &mut animated);
    if animated {
        ctx.request_repaint();
    }
    Shape::Vec(out)
}

/// The flags of a surface's state.
pub fn flags(hovered: bool, pressed: bool, on: bool) -> u16 {
    use epaint::surface as s;
    (if hovered { s::HOVERED } else { 0 }) | (if pressed { s::PRESSED } else { 0 }) | (if on { s::ON } else { 0 })
}

/// A surface with no plain color of its own (GEX draws it).
pub fn surf(rect: Rect, radius: f32, flags: u16) -> Surf {
    Surf { rect, corners: CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8), fill: Color32::TRANSPARENT, stroke: Stroke::NONE, flags }
}

/// Calls `apply` when dropped (at the end of the frame's drawing).
pub struct AtEnd(pub egui::Context);

impl Drop for AtEnd {
    fn drop(&mut self) {
        crate::theme_pick::at_end(&self.0);
        apply(&self.0);
    }
}

/// Whether the theme changes any of egui's own surfaces (so `apply` has work).
fn needs_apply(t: &crate::themes::Theme) -> bool {
    t.surfaces.iter().any(|(k, l)| !k.own() && l.active())
}

/// At the end of a frame: draws every tagged surface the theme's way.
pub fn apply(ctx: &egui::Context) {
    let t = crate::themes::current();
    if !needs_apply(&t) {
        return;
    }
    prepare_textures(ctx, &t);
    let looks: HashMap<Kind, Look> = t.surfaces.iter().filter(|(k, l)| !k.own() && l.active()).map(|(k, l)| (*k, l.clone())).collect();
    let time = ctx.input(|i| i.time);
    let mut animated = false;
    ctx.graphics_mut(|g| {
        g.for_each_mut(|_, list| {
            for cs in list.shapes_mut().iter_mut() {
                restyle(&mut cs.shape, &looks, time, &mut animated);
            }
        });
    });
    if animated {
        ctx.request_repaint();
    }
}

fn restyle(shape: &mut Shape, looks: &HashMap<Kind, Look>, time: f64, animated: &mut bool) {
    match shape {
        Shape::Vec(v) => {
            for s in v.iter_mut() {
                restyle(s, looks, time, animated);
            }
        }
        Shape::Rect(r) if r.surface != 0 => {
            let Some(look) = Kind::from_tag(r.surface).and_then(|k| looks.get(&k)) else { return };
            if r.fill.a() == 0 && (r.stroke.width <= 0.0 || r.stroke.color.a() == 0) {
                return;
            }
            let s = Surf { rect: r.rect, corners: r.corner_radius, fill: r.fill, stroke: r.stroke, flags: r.surface & !epaint::surface::KIND };
            let mut out = Vec::new();
            draw(look, &s, None, time, &mut out, animated);
            *shape = Shape::Vec(out);
        }
        _ => {}
    }
}
