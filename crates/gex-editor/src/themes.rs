//! Themes: everything about how the GEX editor looks, kept in a `.gextheme` file (RON) that
//! can be shared. Only the editor: exported games never use them.
//!
//! The built-in "GEX Dark" theme is exactly the look GEX always had. The one in use is read
//! through `theme::` (colors as functions), so a change shows at once.

use gex_core::disk::PathExt as _;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

/// A color, written "#rrggbb" or "#rrggbbaa" in theme files (kept as written, so a file read
/// back is exactly the same).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Col {
    u: [u8; 4],
    c: Color32,
}

impl Col {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Col {
        Col { u: [r, g, b, 255], c: Color32::from_rgb(r, g, b) }
    }
    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Col {
        Col { u: [r, g, b, a], c: Color32::from_rgba_unmultiplied(r, g, b, a) }
    }
    pub const CLEAR: Col = Col { u: [0, 0, 0, 0], c: Color32::TRANSPARENT };
    /// As egui draws it.
    pub fn c(self) -> Color32 {
        self.c
    }
    /// Red, green, blue and alpha (not premultiplied).
    pub fn rgba_u8(self) -> [u8; 4] {
        self.u
    }
    pub fn with_alpha(self, a: u8) -> Col {
        Col::rgba(self.u[0], self.u[1], self.u[2], a)
    }
    pub fn hex(&self) -> String {
        let [r, g, b, a] = self.u;
        if a == 255 { format!("#{:02x}{:02x}{:02x}", r, g, b) } else { format!("#{:02x}{:02x}{:02x}{:02x}", r, g, b, a) }
    }
    pub fn parse(s: &str) -> Option<Col> {
        let h = s.trim().trim_start_matches('#');
        let p = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        match h.len() {
            6 => Some(Col::rgb(p(0)?, p(2)?, p(4)?)),
            8 => Some(Col::rgba(p(0)?, p(2)?, p(4)?, p(6)?)),
            _ => None,
        }
    }
}

impl Serialize for Col {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Col {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Col, D::Error> {
        let s = String::deserialize(d)?;
        Col::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("not a color: {}", s)))
    }
}

fn white(a: u8) -> Col {
    Col::rgba(255, 255, 255, a)
}

/// The colors of the editor (everything but code).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    // Hues used for marks (who's editing, gizmo axes, highlights...).
    pub pink: Col,
    pub green: Col,
    pub orange: Col,
    pub yellow: Col,
    pub purple: Col,
    pub cyan: Col,
    // What colors mean.
    pub accent: Col,
    pub accent_dim: Col,
    pub text: Col,
    pub text_dim: Col,
    pub good: Col,
    pub warn: Col,
    pub bad: Col,
    pub gray: Col,
    pub gray_light: Col,
    pub bg_deep: Col,
    // Behind and around everything.
    pub backdrop_top: Col,
    pub backdrop_bottom: Col,
    pub start_top: Col,
    pub start_bottom: Col,
    pub panel: Col,
    pub edge: Col,
    pub window: Col,
    pub window_edge: Col,
    pub shadow: Col,
    pub header_top: Col,
    pub header_bottom: Col,
    pub header_line: Col,
    pub view_top: Col,
    pub view_bottom: Col,
    // Fields and selections.
    pub field: Col,
    pub faint: Col,
    pub code_bg: Col,
    pub selection: Col,
    pub selection_edge: Col,
    pub link: Col,
    // Buttons (and other controls).
    pub button: Col,
    pub button_weak: Col,
    pub button_edge: Col,
    pub button_hover: Col,
    pub button_hover_weak: Col,
    pub button_hover_edge: Col,
    pub button_down: Col,
    pub button_open: Col,
    // Tabs.
    pub tab: Col,
    pub tab_hover: Col,
    pub tab_active: Col,
    pub tab_edge: Col,
    // The rest.
    pub close_hover: Col,
    pub switch_track: Col,
    pub switch_track_hover: Col,
    pub switch_edge: Col,
    pub play: Col,
    pub stop: Col,
    pub build: Col,
}

impl Default for Palette {
    fn default() -> Self {
        let (pink, green, orange, yellow, purple, cyan) = (Col::rgb(0xf9, 0x26, 0x72), Col::rgb(0xa6, 0xe2, 0x2e), Col::rgb(0xfd, 0x97, 0x1f), Col::rgb(0xe6, 0xdb, 0x74), Col::rgb(0xae, 0x81, 0xff), Col::rgb(0x66, 0xd9, 0xef));
        let (gray, gray_light) = (Col::rgb(0x38, 0x38, 0x38), Col::rgb(0x4a, 0x4a, 0x4a));
        let a = |c: Col, a: u8| c.with_alpha(a);
        Palette {
            pink,
            green,
            orange,
            yellow,
            purple,
            cyan,
            accent: cyan,
            accent_dim: Col::rgb(0x2b, 0x8a, 0x9c),
            text: Col::rgb(0xf8, 0xf8, 0xf2),
            text_dim: Col::rgb(0x8c, 0x8c, 0x8c),
            good: green,
            warn: orange,
            bad: pink,
            gray,
            gray_light,
            bg_deep: Col::rgb(0, 0, 0),
            backdrop_top: Col::rgb(0x1e, 0x1e, 0x1e),
            backdrop_bottom: Col::rgb(0x04, 0x04, 0x04),
            start_top: Col::rgb(0x1e, 0x1e, 0x1e),
            start_bottom: Col::rgb(0x06, 0x06, 0x06),
            panel: Col::rgba(0x11, 0x11, 0x11, 215),
            edge: white(14),
            window: Col::rgb(0x1a, 0x1a, 0x1a),
            window_edge: white(22),
            shadow: Col::rgba(0, 0, 0, 100),
            header_top: Col::rgb(0x26, 0x26, 0x26),
            header_bottom: Col::rgb(0x17, 0x17, 0x17),
            header_line: white(14),
            view_top: Col::rgb(0x36, 0x36, 0x36),
            view_bottom: Col::rgb(0x1c, 0x1c, 0x1c),
            field: Col::rgba(0, 0, 0, 200),
            faint: white(6),
            code_bg: Col::rgba(0, 0, 0, 200),
            selection: a(gray_light, 230),
            selection_edge: cyan,
            link: cyan,
            button: a(gray, 170),
            button_weak: a(gray, 130),
            button_edge: white(12),
            button_hover: a(gray_light, 220),
            button_hover_weak: a(gray_light, 190),
            button_hover_edge: a(cyan, 110),
            button_down: Col::rgb(0x2b, 0x8a, 0x9c),
            button_open: a(gray_light, 190),
            tab: Col::rgb(0x2c, 0x2c, 0x2c),
            tab_hover: Col::rgb(0x36, 0x36, 0x36),
            tab_active: Col::rgb(0x12, 0x12, 0x12),
            tab_edge: Col::rgb(0x34, 0x34, 0x34),
            close_hover: Col::rgb(0xc8, 0x1e, 0x3c),
            switch_track: Col::rgb(0x22, 0x22, 0x22),
            switch_track_hover: Col::rgb(0x30, 0x30, 0x30),
            switch_edge: Col::rgb(0x44, 0x44, 0x44),
            play: Col::rgb(0x86, 0xb8, 0x22),
            stop: Col::rgb(0xc8, 0x1e, 0x5c),
            build: Col::rgb(0xe6, 0xc2, 0x1e),
        }
    }
}

impl Palette {
    /// Every color, to change them all the same way.
    pub fn all_mut(&mut self) -> Vec<&mut Col> {
        vec![&mut self.pink, &mut self.green, &mut self.orange, &mut self.yellow, &mut self.purple, &mut self.cyan, &mut self.accent, &mut self.accent_dim, &mut self.text, &mut self.text_dim, &mut self.good, &mut self.warn, &mut self.bad, &mut self.gray, &mut self.gray_light, &mut self.bg_deep, &mut self.backdrop_top, &mut self.backdrop_bottom, &mut self.start_top, &mut self.start_bottom, &mut self.panel, &mut self.edge, &mut self.window, &mut self.window_edge, &mut self.shadow, &mut self.header_top, &mut self.header_bottom, &mut self.header_line, &mut self.view_top, &mut self.view_bottom, &mut self.field, &mut self.faint, &mut self.code_bg, &mut self.selection, &mut self.selection_edge, &mut self.link, &mut self.button, &mut self.button_weak, &mut self.button_edge, &mut self.button_hover, &mut self.button_hover_weak, &mut self.button_hover_edge, &mut self.button_down, &mut self.button_open, &mut self.tab, &mut self.tab_hover, &mut self.tab_active, &mut self.tab_edge, &mut self.close_hover, &mut self.switch_track, &mut self.switch_track_hover, &mut self.switch_edge, &mut self.play, &mut self.stop, &mut self.build]
    }
}

impl CodeLook {
    /// Every color, to change them all the same way.
    pub fn all_mut(&mut self) -> Vec<&mut Col> {
        let mut v = vec![&mut self.keyword.color, &mut self.builtin.color, &mut self.engine.color, &mut self.event.color, &mut self.string.color, &mut self.number.color, &mut self.comment.color, &mut self.plain.color, &mut self.punctuation.color, &mut self.keyword.back, &mut self.builtin.back, &mut self.engine.back, &mut self.event.back, &mut self.string.back, &mut self.number.back, &mut self.comment.back, &mut self.plain.back, &mut self.punctuation.back, &mut self.background, &mut self.line_numbers, &mut self.gutter, &mut self.current_line, &mut self.indent_guide, &mut self.cursor, &mut self.selection, &mut self.row, &mut self.sub_row, &mut self.row_edge];
        if let Some(i) = &mut self.function {
            v.push(&mut i.color);
            v.push(&mut i.back);
        }
        if let Some(i) = &mut self.constant {
            v.push(&mut i.color);
            v.push(&mut i.back);
        }
        v
    }
}

/// How one kind of code word looks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ink {
    pub color: Col,
    pub italic: bool,
    pub underline: bool,
    /// Behind the word (fully see-through for none).
    pub back: Col,
}

impl Default for Ink {
    fn default() -> Self {
        Ink { color: Col::rgb(0xf8, 0xf8, 0xf2), italic: false, underline: false, back: Col::CLEAR }
    }
}

fn ink(c: Col) -> Ink {
    Ink { color: c, ..Default::default() }
}

/// How scripts look: code colors and the code editor (separate from the rest of the editor).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeLook {
    pub keyword: Ink,
    pub builtin: Ink,
    pub engine: Ink,
    pub event: Ink,
    pub string: Ink,
    pub number: Ink,
    pub comment: Ink,
    pub plain: Ink,
    pub punctuation: Ink,
    /// Names of functions (where they're made and called); None: like other names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<Ink>,
    /// TRUE, FALSE, NULL and backslash codes in text; None: like numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constant: Option<Ink>,
    /// The code font ("" for the built-in one) and its size.
    pub font: String,
    pub size: f32,
    /// Extra room between letters (points).
    pub letter_spacing: f32,
    /// Room between lines, times the font's own (1: as the font has it).
    pub line_spacing: f32,
    /// Behind the code (see-through for none).
    pub background: Col,
    pub line_numbers: Col,
    pub gutter: Col,
    /// The line the cursor is on (see-through for none).
    pub current_line: Col,
    /// Faint lines at each indent.
    pub indent_guides: bool,
    /// Each step of indenting marked in its own color (a thin line and a faint band).
    pub indent_colors: bool,
    pub indent_guide: Col,
    pub cursor: Col,
    pub cursor_width: f32,
    pub cursor_blink: bool,
    pub selection: Col,
    // neoScripts' rows.
    pub row: Col,
    pub sub_row: Col,
    pub row_edge: Col,
    pub row_radius: f32,
}

impl Default for CodeLook {
    fn default() -> Self {
        let p = Palette::default();
        let comment = Col::rgb(0x75, 0x71, 0x5e);
        CodeLook {
            keyword: ink(p.pink),
            builtin: ink(p.cyan),
            engine: ink(p.green),
            event: ink(p.orange),
            string: ink(p.yellow),
            number: ink(p.purple),
            comment: ink(comment),
            plain: ink(p.text),
            punctuation: ink(p.text_dim),
            function: None,
            constant: None,
            font: String::new(),
            size: 14.0,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            background: Col::CLEAR,
            line_numbers: comment,
            gutter: Col::CLEAR,
            current_line: Col::CLEAR,
            indent_guides: false,
            indent_colors: true,
            indent_guide: white(18),
            cursor: Col::rgb(192, 222, 255),
            cursor_width: 2.0,
            cursor_blink: true,
            selection: Col::rgba(0x4a, 0x4a, 0x4a, 230),
            row: Col::rgb(0x1c, 0x1c, 0x1c),
            sub_row: Col::rgb(0x21, 0x21, 0x21),
            row_edge: Col::rgb(0x34, 0x34, 0x34),
            row_radius: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TabStyle {
    /// Wider at the bottom (GEX's own).
    #[default]
    Slanted,
    Square,
    Rounded,
    Pill,
    /// Just the text, with a line under the open one.
    Underline,
}

/// Sizes and shapes: corners, spacing, tabs, shadows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    pub button_radius: f32,
    pub window_radius: f32,
    pub menu_radius: f32,
    pub tab_style: TabStyle,
    pub tab_height: f32,
    pub tab_slant: f32,
    pub tab_radius: f32,
    pub item_spacing: [f32; 2],
    pub button_padding: [f32; 2],
    pub edge_width: f32,
    pub shadow_blur: f32,
    pub shadow_offset: [f32; 2],
    pub shadow_spread: f32,
    pub switch_radius: f32,
    /// How long menus and windows take to fade in (seconds, 0 for at once).
    pub fade: f32,
    pub scroll_width: f32,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            button_radius: 0.0,
            window_radius: 0.0,
            menu_radius: 0.0,
            tab_style: TabStyle::Slanted,
            tab_height: 24.0,
            tab_slant: 9.0,
            tab_radius: 6.0,
            item_spacing: [6.0, 4.0],
            button_padding: [6.0, 3.0],
            edge_width: 1.0,
            shadow_blur: 14.0,
            shadow_offset: [0.0, 4.0],
            shadow_spread: 0.0,
            switch_radius: 0.0,
            fade: 0.11,
            scroll_width: 10.0,
        }
    }
}

/// Fonts: a file on this computer ("" for GEX's own) and how big text is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fonts {
    pub ui: String,
    pub heading: String,
    /// All text sizes are multiplied by this.
    pub scale: f32,
    /// Points, before `scale`: ordinary text (and buttons, and fixed-width text with it),
    /// small text, headings.
    pub text_size: f32,
    pub small_size: f32,
    pub heading_size: f32,
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts { ui: String::new(), heading: String::new(), scale: 1.0, text_size: 13.0, small_size: 10.5, heading_size: 18.0 }
    }
}

/// A panel whose colors a theme can set apart from the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PanelPart {
    Blueprint,
    Properties,
    Assets,
    Console,
}

impl PanelPart {
    pub const ALL: [(PanelPart, &'static str, &'static str); 4] = [
        (PanelPart::Blueprint, "Blueprint panel", "The list of the blueprint's objects"),
        (PanelPart::Properties, "Properties panel", "Properties and Events of the picked object"),
        (PanelPart::Assets, "Assets panel", "The project's files, and Data"),
        (PanelPart::Console, "Console", "What games print, and errors"),
    ];
}

/// A panel's own colors (None: the theme's usual ones).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelColors {
    pub back: Option<Col>,
    pub text: Option<Col>,
}

/// Where a panel goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Place {
    #[default]
    Left,
    Right,
    /// A window of its own, anywhere.
    Floating,
}

/// Where panels and bars go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The blueprint's objects and their properties.
    pub blueprint: Place,
    pub blueprint_width: f32,
    pub assets: Place,
    pub assets_width: f32,
    /// Properties and Events above the object list instead of below.
    pub properties_above: bool,
    /// The console along the top of the view instead of the bottom.
    pub console_top: bool,
    /// The menu bar at the bottom of the window.
    pub bar_bottom: bool,
    /// Play, Stop and Build at the right of the bar instead of after the menus.
    pub play_right: bool,
    pub show_project_name: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { blueprint: Place::Left, blueprint_width: 290.0, assets: Place::Right, assets_width: 300.0, properties_above: false, console_top: false, bar_bottom: false, play_right: false, show_project_name: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub author: String,
    /// Built on egui's light look (dark text on light controls) instead of the dark one.
    pub light: bool,
    pub colors: Palette,
    pub code: CodeLook,
    pub form: Form,
    pub fonts: Fonts,
    /// How surfaces are drawn: effects, by kind of surface.
    pub surfaces: crate::effects::Surfaces,
    /// Where panels and bars go.
    pub layout: Layout,
    /// Panels with colors of their own.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub panels: std::collections::BTreeMap<PanelPart, PanelColors>,
    /// Files the theme uses (fonts, pictures...), carried inside an exported theme: name ->
    /// base64. On this computer they're kept in the theme's own folder instead.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub files: std::collections::BTreeMap<String, String>,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { name: "GEX Dark".into(), author: "GEX".into(), light: false, files: Default::default(), surfaces: Default::default(), layout: Layout::default(), panels: Default::default(), colors: Palette::default(), code: CodeLook::default(), form: Form::default(), fonts: Fonts::default() }
    }
}

thread_local! {
    static PAL: Cell<Palette> = Cell::new(Palette::default());
    static CUR: RefCell<Rc<Theme>> = RefCell::new(Rc::new(Theme::default()));
}

/// The colors in use.
pub fn palette() -> Palette {
    PAL.with(|p| p.get())
}

/// The theme in use.
pub fn current() -> Rc<Theme> {
    CUR.with(|c| c.borrow().clone())
}

/// Puts a theme in use (shows from the next frame).
pub fn set(ctx: &egui::Context, t: Theme) {
    let old = current();
    let files_changed = (&old.fonts.ui, &old.fonts.heading, &old.code.font) != (&t.fonts.ui, &t.fonts.heading, &t.code.font);
    let sizes_changed = (old.fonts.scale, old.fonts.text_size, old.fonts.small_size, old.fonts.heading_size) != (t.fonts.scale, t.fonts.text_size, t.fonts.small_size, t.fonts.heading_size);
    PAL.with(|p| p.set(t.colors));
    CUR.with(|c| *c.borrow_mut() = Rc::new(t));
    crate::theme::apply_visuals(ctx);
    if files_changed {
        crate::theme::apply_fonts(ctx);
    } else if sizes_changed {
        crate::theme::apply_text_sizes(ctx);
    }
    ctx.request_repaint();
}

/// A font file's bytes (None if it can't be read).
fn font_file(path: &str) -> Option<egui::FontData> {
    gex_core::disk::read(path).ok().map(egui::FontData::from_owned)
}

/// egui's font set for a theme: its fonts first, GEX's own behind them for what they lack.
pub fn font_definitions(t: &Theme) -> egui::FontDefinitions {
    use egui::FontFamily;
    let mut defs = crate::text::builtin_fonts();
    let prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let front = |defs: &mut egui::FontDefinitions, family: FontFamily, key: &str, path: &str, behind: Vec<String>| {
        let mut list = behind;
        if let Some(d) = (!path.is_empty()).then(|| font_file(path)).flatten() {
            defs.font_data.insert(key.into(), std::sync::Arc::new(d));
            list.insert(0, key.into());
        }
        defs.families.insert(family, list);
    };
    front(&mut defs, FontFamily::Proportional, "gex theme ui", &t.fonts.ui, prop.clone());
    let prop_now = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    front(&mut defs, FontFamily::Name("gex heading".into()), "gex theme heading", &t.fonts.heading, prop_now);
    let mono = defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    front(&mut defs, FontFamily::Monospace, "gex theme code", &t.code.font, mono);
    defs
}

/// Font files on this computer (name, path), for picking one (a browser lists them itself).
#[cfg(not(target_arch = "wasm32"))]
pub fn system_fonts() -> Vec<(String, String)> {
    let mut dirs: Vec<std::path::PathBuf> = vec!["/usr/share/fonts".into(), "/usr/local/share/fonts".into(), "/Library/Fonts".into(), "/System/Library/Fonts".into(), "C:\\Windows\\Fonts".into()];
    if let Some(h) = std::env::var_os("HOME") {
        let h = std::path::PathBuf::from(h);
        dirs.push(h.join(".fonts"));
        dirs.push(h.join(".local/share/fonts"));
        dirs.push(h.join("Library/Fonts"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(std::path::PathBuf::from(l).join("Microsoft\\Windows\\Fonts"));
    }
    let mut out = Vec::new();
    fn walk(d: &std::path::Path, depth: u32, out: &mut Vec<(String, String)>) {
        let Ok(rd) = gex_core::disk::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.fs_is_dir() && depth < 4 {
                walk(&p, depth + 1, out);
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(), Some("ttf" | "otf")) {
                let name = p.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
                out.push((name, p.to_string_lossy().into_owned()));
            }
        }
    }
    for d in dirs {
        walk(&d, 0, &mut out);
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

impl Palette {
    /// A whole palette from three colors: the background, the text and the accent.
    pub fn from_three(bg: Col, text: Col, accent: Col) -> Palette {
        let d = Palette::default();
        let [r, g, b, _] = bg.rgba_u8();
        let lum = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        let light = lum > 128.0;
        // Toward the text color for "lighter than the background" in a dark theme, toward it
        // in a light one too (it's the contrast direction either way).
        let step = |t: f32| {
            let [tr, tg, tb, _] = text.rgba_u8();
            let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
            Col::rgb(m(r, tr), m(g, tg), m(b, tb))
        };
        let dim = |c: Col, t: f32| {
            let [cr, cg, cb, _] = c.rgba_u8();
            let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
            Col::rgb(m(cr, r), m(cg, g), m(cb, b))
        };
        let deep = if light { step(-0.06) } else { dim(Col::rgb(0, 0, 0), 0.5) };
        let gray = step(0.14);
        let gray_light = step(0.22);
        Palette {
            accent,
            accent_dim: dim(accent, 0.45),
            text,
            text_dim: dim(text, 0.45),
            gray,
            gray_light,
            bg_deep: deep,
            backdrop_top: step(0.06),
            backdrop_bottom: bg,
            start_top: step(0.06),
            start_bottom: bg,
            panel: step(0.03).with_alpha(215),
            edge: text.with_alpha(14),
            window: step(0.05),
            window_edge: text.with_alpha(22),
            shadow: Col::rgba(0, 0, 0, if light { 50 } else { 100 }),
            header_top: step(0.09),
            header_bottom: step(0.04),
            header_line: text.with_alpha(14),
            view_top: step(0.13),
            view_bottom: step(0.05),
            field: if light { Col::rgba(255, 255, 255, 220) } else { Col::rgba(0, 0, 0, 200) },
            faint: text.with_alpha(6),
            code_bg: if light { Col::rgba(255, 255, 255, 200) } else { Col::rgba(0, 0, 0, 200) },
            selection: accent.with_alpha(90),
            selection_edge: accent,
            link: accent,
            button: gray.with_alpha(170),
            button_weak: gray.with_alpha(130),
            button_edge: text.with_alpha(12),
            button_hover: gray_light.with_alpha(220),
            button_hover_weak: gray_light.with_alpha(190),
            button_hover_edge: accent.with_alpha(110),
            button_down: dim(accent, 0.45),
            button_open: gray_light.with_alpha(190),
            tab: step(0.11),
            tab_hover: step(0.14),
            tab_active: step(0.02),
            tab_edge: step(0.13),
            switch_track: step(0.08),
            switch_track_hover: step(0.12),
            switch_edge: step(0.18),
            ..d
        }
    }
}

impl CodeLook {
    /// Code colors that go with a palette (keeping the code font and options).
    pub fn matching(&self, p: &Palette) -> CodeLook {
        CodeLook {
            keyword: Ink { color: p.pink, ..self.keyword },
            builtin: Ink { color: p.cyan, ..self.builtin },
            engine: Ink { color: p.green, ..self.engine },
            event: Ink { color: p.orange, ..self.event },
            string: Ink { color: p.yellow, ..self.string },
            number: Ink { color: p.purple, ..self.number },
            plain: Ink { color: p.text, ..self.plain },
            punctuation: Ink { color: p.text_dim, ..self.punctuation },
            cursor: p.accent,
            function: None,
            constant: None,
            ..self.clone()
        }
    }
}

/// The built-in themes.
pub fn presets() -> Vec<Theme> {
    let base = Theme::default();
    let mk = |name: &str, light: bool, colors: Palette, form: Form| {
        let code = base.code.matching(&colors);
        Theme { name: name.into(), author: "GEX".into(), light, colors, code, form, ..base.clone() }
    };
    let rounded = Form { button_radius: 4.0, window_radius: 6.0, menu_radius: 4.0, tab_style: TabStyle::Rounded, ..Form::default() };
    let mut light = Palette::from_three(Col::rgb(0xec, 0xec, 0xec), Col::rgb(0x20, 0x20, 0x24), Col::rgb(0x1a, 0x73, 0xd9));
    light.panel = Col::rgba(0xf6, 0xf6, 0xf6, 235);
    light.window = Col::rgb(0xfa, 0xfa, 0xfa);
    light.tab_active = Col::rgb(0xfa, 0xfa, 0xfa);
    light.yellow = Col::rgb(0xa0, 0x7a, 0x00);
    light.green = Col::rgb(0x2e, 0x8b, 0x22);
    light.good = light.green;
    let mut midnight = Palette::from_three(Col::rgb(0x0b, 0x10, 0x1e), Col::rgb(0xe6, 0xea, 0xf5), Col::rgb(0x7a, 0xa2, 0xff));
    midnight.panel = Col::rgba(0x10, 0x16, 0x28, 215);
    let contrast = {
        let mut p = Palette::from_three(Col::rgb(0, 0, 0), Col::rgb(255, 255, 255), Col::rgb(0xff, 0xd8, 0x00));
        p.text_dim = Col::rgb(0xc8, 0xc8, 0xc8);
        p.edge = Col::rgba(255, 255, 255, 90);
        p.button_edge = Col::rgba(255, 255, 255, 120);
        p.window_edge = Col::rgba(255, 255, 255, 160);
        p.tab_edge = Col::rgb(0x90, 0x90, 0x90);
        p
    };
    vec![
        base.clone(),
        mk("GEX Light", true, light, rounded.clone()),
        mk("Midnight", false, midnight, rounded),
        mk("High contrast", false, contrast, Form { edge_width: 1.5, ..Form::default() }),
        frutiger_aero(&base),
        skeuomorphic(&base),
        metallic(&base),
        glass(&base),
    ]
}

use crate::effects::{Effect, Fx, Kind, Look, When};

fn fx(fx: Fx) -> Effect {
    Effect { fx, ..Default::default() }
}

fn when(w: When, fx: Fx) -> Effect {
    Effect { fx, when: w, ..Default::default() }
}

fn look(effects: Vec<Effect>) -> Look {
    Look { effects, ..Default::default() }
}

fn grad(angle: f32, stops: &[(f32, Col)]) -> Fx {
    Fx::Gradient { angle, stops: stops.to_vec() }
}

fn wa(a: u8) -> Col {
    Col::rgba(255, 255, 255, a)
}

fn ba(a: u8) -> Col {
    Col::rgba(0, 0, 0, a)
}

/// Sky, bubbles, glossy glass.
fn frutiger_aero(base: &Theme) -> Theme {
    let mut p = Palette::from_three(Col::rgb(0xd6, 0xee, 0xfb), Col::rgb(0x0b, 0x2b, 0x4a), Col::rgb(0x12, 0x8f, 0xe0));
    p.backdrop_top = Col::rgb(0x6c, 0xc8, 0xf5);
    p.backdrop_bottom = Col::rgb(0xd9, 0xf6, 0xe4);
    p.start_top = Col::rgb(0x8a, 0xd4, 0xf7);
    p.start_bottom = Col::rgb(0xe8, 0xfa, 0xef);
    p.panel = Col::rgba(0xff, 0xff, 0xff, 150);
    p.window = Col::rgba(0xf4, 0xfb, 0xff, 215);
    p.edge = wa(170);
    p.window_edge = wa(210);
    p.header_top = Col::rgb(0xfb, 0xfe, 0xff);
    p.header_bottom = Col::rgb(0xc5, 0xe6, 0xf8);
    p.header_line = Col::rgba(0x3c, 0x8d, 0xc4, 120);
    p.button = Col::rgba(0xe9, 0xf6, 0xff, 230);
    p.button_weak = Col::rgba(0xe1, 0xf2, 0xfe, 230);
    p.button_edge = Col::rgba(0x5b, 0xa4, 0xd6, 170);
    p.button_hover = Col::rgba(0xd2, 0xee, 0xff, 240);
    p.button_hover_weak = Col::rgba(0xcd, 0xec, 0xff, 240);
    p.button_hover_edge = Col::rgba(0x1d, 0x8b, 0xdc, 230);
    p.button_down = Col::rgb(0x7f, 0xc6, 0xf2);
    p.field = Col::rgba(0xff, 0xff, 0xff, 235);
    p.tab = Col::rgba(0xd9, 0xef, 0xfc, 220);
    p.tab_hover = Col::rgba(0xe9, 0xf7, 0xff, 240);
    p.tab_active = Col::rgba(0xff, 0xff, 0xff, 235);
    p.tab_edge = Col::rgba(0x6b, 0xae, 0xda, 200);
    p.green = Col::rgb(0x2e, 0x9e, 0x3a);
    p.good = p.green;
    p.yellow = Col::rgb(0x9a, 0x7a, 0x00);
    p.play = Col::rgb(0x3c, 0xb8, 0x4a);
    p.build = Col::rgb(0xf2, 0xb5, 0x1e);
    p.selection = Col::rgba(0x52, 0xb2, 0xf2, 110);
    let form = Form { button_radius: 6.0, window_radius: 10.0, menu_radius: 8.0, tab_style: TabStyle::Rounded, tab_radius: 8.0, switch_radius: 8.0, shadow_blur: 22.0, shadow_offset: [0.0, 6.0], shadow_spread: 0.0, ..Form::default() };
    let gloss = |a: u8| Fx::Gloss { color: wa(a), height: 0.5, curve: 0.12 };
    let mut surfaces = crate::effects::Surfaces::new();
    surfaces.insert(Kind::Backdrop, look(vec![
        fx(Fx::Radial { center: [0.2, 0.0], size: 0.9, stops: vec![(0.0, wa(150)), (1.0, wa(0))] }),
        fx(Fx::Waves { color: Col::rgba(0x7d, 0xe0, 0x9b, 60), count: 3, height: 0.3, length: 1.4 }),
        fx(Fx::Bubbles { color: Col::rgba(0xe6, 0xf8, 0xff, 110), count: 18, size: 70.0, seed: 3 }),
    ]));
    surfaces.insert(Kind::Start, look(vec![fx(Fx::Bubbles { color: Col::rgba(0xff, 0xff, 0xff, 120), count: 9, size: 60.0, seed: 8 })]));
    surfaces.insert(Kind::Panel, look(vec![fx(Fx::Blur { radius: 14.0, tint: wa(40), saturation: 1.3 }), fx(gloss(70)), fx(Fx::Outline { color: wa(200), width: 1.0, inset: 1.0 })]));
    surfaces.insert(Kind::Window, look(vec![fx(Fx::Blur { radius: 16.0, tint: wa(60), saturation: 1.3 }), fx(gloss(80)), fx(Fx::Outline { color: wa(220), width: 1.0, inset: 1.0 })]));
    surfaces.insert(Kind::Menu, look(vec![fx(Fx::Blur { radius: 12.0, tint: wa(80), saturation: 1.2 }), fx(gloss(60))]));
    surfaces.insert(Kind::Bar, look(vec![fx(gloss(150))]));
    let button = vec![
        fx(grad(90.0, &[(0.0, wa(120)), (0.5, wa(20)), (0.51, Col::rgba(0x9e, 0xd6, 0xf7, 60)), (1.0, Col::rgba(0x6f, 0xc1, 0xf2, 90))])),
        fx(Fx::Gloss { color: wa(150), height: 0.48, curve: 0.0 }),
        when(When::Hovered, Fx::Glow { color: Col::rgba(0x4f, 0xc3, 0xff, 140), size: 8.0 }),
        when(When::Pressed, Fx::InnerShadow { color: Col::rgba(0x0b, 0x4b, 0x7a, 110), size: 4.0, offset: [0.0, 1.0] }),
        fx(Fx::Outline { color: wa(170), width: 1.0, inset: 1.0 }),
    ];
    surfaces.insert(Kind::Button, look(button.clone()));
    surfaces.insert(Kind::Primary, look(vec![fx(gloss(160)), when(When::Hovered, Fx::Glow { color: wa(160), size: 8.0 }), fx(Fx::Outline { color: wa(120), width: 1.0, inset: 1.0 })]));
    surfaces.insert(Kind::Tab, look(vec![fx(gloss(130)), when(When::On, Fx::Glow { color: Col::rgba(0x7f, 0xd0, 0xff, 90), size: 6.0 })]));
    surfaces.insert(Kind::Field, look(vec![fx(Fx::InnerShadow { color: Col::rgba(0x2a, 0x6d, 0xa0, 70), size: 3.0, offset: [0.0, 1.0] }), when(When::Focused, Fx::Glow { color: Col::rgba(0x4f, 0xc3, 0xff, 120), size: 6.0 })]));
    surfaces.insert(Kind::Check, look(vec![fx(gloss(140))]));
    surfaces.insert(Kind::Switch, look(vec![fx(gloss(140))]));
    surfaces.insert(Kind::Scroll, look(vec![fx(gloss(120))]));
    let code = CodeLook { keyword: ink(Col::rgb(0x0b, 0x5c, 0xc4)), builtin: ink(Col::rgb(0x00, 0x7f, 0x9e)), engine: ink(Col::rgb(0x2e, 0x8b, 0x22)), event: ink(Col::rgb(0xc4, 0x5c, 0x00)), string: ink(Col::rgb(0xa3, 0x15, 0x15)), number: ink(Col::rgb(0x82, 0x3c, 0xc4)), comment: Ink { italic: true, ..ink(Col::rgb(0x5f, 0x8a, 0x9e)) }, plain: ink(p.text), punctuation: ink(Col::rgb(0x45, 0x6a, 0x88)), line_numbers: Col::rgb(0x6f, 0x9b, 0xbf), background: Col::rgba(0xff, 0xff, 0xff, 150), current_line: Col::rgba(0x8f, 0xd3, 0xff, 50), cursor: Col::rgb(0x0b, 0x5c, 0xc4), selection: Col::rgba(0x52, 0xb2, 0xf2, 90), row: Col::rgba(0xff, 0xff, 0xff, 170), sub_row: Col::rgba(0xf0, 0xf9, 0xff, 170), row_edge: Col::rgba(0x8b, 0xc4, 0xe8, 200), row_radius: 6.0, ..base.code.clone() };
    Theme { name: "Frutiger Aero".into(), author: "GEX".into(), light: true, colors: p, code, form, surfaces, ..base.clone() }
}

/// Leather, linen, stitches and raised buttons.
fn skeuomorphic(base: &Theme) -> Theme {
    let mut p = Palette::from_three(Col::rgb(0x2b, 0x1d, 0x14), Col::rgb(0x3a, 0x2a, 0x1c), Col::rgb(0x2f, 0x6e, 0xb5));
    p.backdrop_top = Col::rgb(0x4a, 0x31, 0x20);
    p.backdrop_bottom = Col::rgb(0x24, 0x17, 0x0e);
    p.start_top = Col::rgb(0x5a, 0x3d, 0x28);
    p.start_bottom = Col::rgb(0x2e, 0x1e, 0x13);
    p.panel = Col::rgb(0xe9, 0xe1, 0xcf);
    p.window = Col::rgb(0xef, 0xe8, 0xd8);
    p.edge = Col::rgba(0x5b, 0x41, 0x2a, 180);
    p.window_edge = Col::rgba(0x3d, 0x2a, 0x1a, 230);
    p.text_dim = Col::rgb(0x7a, 0x66, 0x52);
    // Tan leather, so the bar's dark text reads.
    p.header_top = Col::rgb(0xd6, 0xb8, 0x8c);
    p.header_bottom = Col::rgb(0xb0, 0x8b, 0x5e);
    p.header_line = Col::rgba(0x3d, 0x2a, 0x1a, 200);
    p.button = Col::rgb(0xf6, 0xf1, 0xe6);
    p.button_weak = Col::rgb(0xf3, 0xed, 0xdf);
    p.button_edge = Col::rgba(0x6b, 0x52, 0x3a, 200);
    p.button_hover = Col::rgb(0xfb, 0xf7, 0xee);
    p.button_hover_weak = Col::rgb(0xfa, 0xf6, 0xec);
    p.button_hover_edge = Col::rgba(0x2f, 0x6e, 0xb5, 220);
    p.button_down = Col::rgb(0xd8, 0xce, 0xb9);
    p.button_open = Col::rgb(0xe2, 0xd8, 0xc3);
    p.field = Col::rgb(0xff, 0xfd, 0xf6);
    p.faint = Col::rgba(0x5b, 0x41, 0x2a, 14);
    p.selection = Col::rgba(0x2f, 0x6e, 0xb5, 90);
    p.tab = Col::rgb(0xcf, 0xc4, 0xad);
    p.tab_hover = Col::rgb(0xdc, 0xd2, 0xbd);
    p.tab_active = Col::rgb(0xe9, 0xe1, 0xcf);
    p.tab_edge = Col::rgb(0x8b, 0x70, 0x52);
    p.switch_track = Col::rgb(0xcf, 0xc4, 0xad);
    p.switch_track_hover = Col::rgb(0xdc, 0xd2, 0xbd);
    p.switch_edge = Col::rgb(0x8b, 0x70, 0x52);
    p.green = Col::rgb(0x3d, 0x8a, 0x2e);
    p.good = p.green;
    p.yellow = Col::rgb(0x9a, 0x70, 0x00);
    p.view_top = Col::rgb(0x55, 0x55, 0x5a);
    p.view_bottom = Col::rgb(0x2c, 0x2c, 0x30);
    let form = Form { button_radius: 5.0, window_radius: 6.0, menu_radius: 5.0, tab_style: TabStyle::Rounded, tab_radius: 6.0, switch_radius: 8.0, shadow_blur: 16.0, shadow_offset: [0.0, 5.0], button_padding: [8.0, 4.0], ..Form::default() };
    let stitch = |c: Col| Fx::Outline { color: c, width: 1.0, inset: 4.0 };
    let mut surfaces = crate::effects::Surfaces::new();
    surfaces.insert(Kind::Backdrop, look(vec![fx(Fx::Noise { amount: 0.1, scale: 1.0 }), fx(Fx::Radial { center: [0.5, 0.35], size: 1.1, stops: vec![(0.0, wa(18)), (1.0, ba(60))] })]));
    surfaces.insert(Kind::Start, look(vec![fx(Fx::Noise { amount: 0.08, scale: 1.0 })]));
    surfaces.insert(Kind::Panel, look(vec![fx(Fx::Shadow { color: ba(140), blur: 10.0, offset: [0.0, 3.0], spread: 0.0 }), fx(Fx::Noise { amount: 0.05, scale: 1.0 }), fx(Fx::Stripes { color: Col::rgba(0x8b, 0x70, 0x52, 10), angle: 45.0, width: 1.0, gap: 3.0 }), fx(Fx::Bevel { light: wa(140), dark: ba(60), width: 2.0 }), fx(stitch(Col::rgba(0x8b, 0x70, 0x52, 110)))]));
    surfaces.insert(Kind::Window, look(vec![fx(Fx::Noise { amount: 0.04, scale: 1.0 }), fx(Fx::Bevel { light: wa(160), dark: ba(50), width: 2.0 })]));
    surfaces.insert(Kind::Menu, look(vec![fx(Fx::Bevel { light: wa(140), dark: ba(40), width: 1.5 })]));
    surfaces.insert(Kind::Bar, look(vec![fx(Fx::Noise { amount: 0.12, scale: 1.0 }), fx(stitch(Col::rgba(0x6b, 0x4a, 0x2a, 110))), fx(Fx::Gloss { color: wa(40), height: 0.5, curve: 0.0 })]));
    surfaces.insert(Kind::Button, look(vec![
        fx(Fx::Shadow { color: ba(90), blur: 3.0, offset: [0.0, 1.5], spread: 0.0 }),
        fx(grad(90.0, &[(0.0, wa(110)), (1.0, ba(30))])),
        fx(Fx::Bevel { light: wa(200), dark: ba(40), width: 1.5 }),
        when(When::Pressed, Fx::InnerShadow { color: ba(120), size: 5.0, offset: [0.0, 2.0] }),
    ]));
    surfaces.insert(Kind::Primary, look(vec![fx(Fx::Shadow { color: ba(120), blur: 4.0, offset: [0.0, 2.0], spread: 0.0 }), fx(Fx::Bevel { light: wa(120), dark: ba(70), width: 1.5 }), when(When::Pressed, Fx::InnerShadow { color: ba(140), size: 5.0, offset: [0.0, 2.0] })]));
    surfaces.insert(Kind::Field, look(vec![fx(Fx::InnerShadow { color: ba(90), size: 4.0, offset: [0.0, 1.5] })]));
    surfaces.insert(Kind::Check, look(vec![fx(Fx::InnerShadow { color: ba(90), size: 3.0, offset: [0.0, 1.0] })]));
    surfaces.insert(Kind::Switch, look(vec![fx(Fx::InnerShadow { color: ba(110), size: 4.0, offset: [0.0, 1.5] })]));
    surfaces.insert(Kind::Tab, look(vec![fx(Fx::Noise { amount: 0.05, scale: 1.0 }), fx(Fx::Bevel { light: wa(150), dark: ba(30), width: 1.5 })]));
    let code = CodeLook { keyword: ink(Col::rgb(0x9c, 0x2c, 0x5a)), builtin: ink(Col::rgb(0x1f, 0x6a, 0x8a)), engine: ink(Col::rgb(0x3d, 0x7a, 0x22)), event: ink(Col::rgb(0xb0, 0x5a, 0x00)), string: ink(Col::rgb(0x8a, 0x5a, 0x10)), number: ink(Col::rgb(0x6a, 0x3c, 0xa0)), comment: Ink { italic: true, ..ink(Col::rgb(0x8a, 0x78, 0x60)) }, plain: ink(p.text), punctuation: ink(Col::rgb(0x6b, 0x55, 0x40)), line_numbers: Col::rgb(0xa0, 0x8c, 0x70), background: Col::rgb(0xfb, 0xf6, 0xe8), gutter: Col::rgb(0xec, 0xe3, 0xcd), current_line: Col::rgba(0xe6, 0xd5, 0xa8, 90), cursor: Col::rgb(0x3a, 0x2a, 0x1c), selection: Col::rgba(0x2f, 0x6e, 0xb5, 70), row: Col::rgb(0xf7, 0xf1, 0xe2), sub_row: Col::rgb(0xef, 0xe7, 0xd4), row_edge: Col::rgb(0xbf, 0xa9, 0x88), row_radius: 5.0, ..base.code.clone() };
    Theme { name: "Skeuomorphic".into(), author: "GEX".into(), light: true, colors: p, code, form, surfaces, ..base.clone() }
}

/// Brushed aluminium and chrome.
fn metallic(base: &Theme) -> Theme {
    let mut p = Palette::from_three(Col::rgb(0x2a, 0x2d, 0x31), Col::rgb(0x16, 0x19, 0x1d), Col::rgb(0x1f, 0x7a, 0xd1));
    p.backdrop_top = Col::rgb(0x5c, 0x62, 0x6a);
    p.backdrop_bottom = Col::rgb(0x23, 0x26, 0x2a);
    p.start_top = Col::rgb(0x6a, 0x70, 0x78);
    p.start_bottom = Col::rgb(0x34, 0x38, 0x3d);
    p.panel = Col::rgb(0xc9, 0xcd, 0xd2);
    p.window = Col::rgb(0xd4, 0xd8, 0xdc);
    p.edge = Col::rgba(0x30, 0x34, 0x3a, 200);
    p.window_edge = Col::rgba(0x20, 0x24, 0x28, 230);
    p.text_dim = Col::rgb(0x4e, 0x55, 0x5e);
    p.header_top = Col::rgb(0xe6, 0xe9, 0xec);
    p.header_bottom = Col::rgb(0x9a, 0xa0, 0xa8);
    p.header_line = Col::rgba(0x20, 0x24, 0x28, 200);
    p.button = Col::rgb(0xdd, 0xe0, 0xe4);
    p.button_weak = Col::rgb(0xd5, 0xd9, 0xdd);
    p.button_edge = Col::rgba(0x40, 0x46, 0x4e, 210);
    p.button_hover = Col::rgb(0xea, 0xed, 0xf0);
    p.button_hover_weak = Col::rgb(0xe6, 0xe9, 0xec);
    p.button_hover_edge = Col::rgba(0x1f, 0x7a, 0xd1, 230);
    p.button_down = Col::rgb(0xa8, 0xae, 0xb5);
    p.button_open = Col::rgb(0xbf, 0xc4, 0xca);
    p.field = Col::rgb(0xf4, 0xf6, 0xf8);
    p.selection = Col::rgba(0x1f, 0x7a, 0xd1, 90);
    p.tab = Col::rgb(0xa9, 0xaf, 0xb6);
    p.tab_hover = Col::rgb(0xbb, 0xc0, 0xc6);
    p.tab_active = Col::rgb(0xc9, 0xcd, 0xd2);
    p.tab_edge = Col::rgb(0x5a, 0x60, 0x68);
    p.switch_track = Col::rgb(0xb0, 0xb5, 0xbb);
    p.switch_track_hover = Col::rgb(0xc0, 0xc5, 0xcb);
    p.switch_edge = Col::rgb(0x5a, 0x60, 0x68);
    p.green = Col::rgb(0x2e, 0x8a, 0x2e);
    p.good = p.green;
    p.yellow = Col::rgb(0x8a, 0x6a, 0x00);
    p.orange = Col::rgb(0xc0, 0x5a, 0x00);
    p.warn = p.orange;
    p.bad = Col::rgb(0xc8, 0x1e, 0x4c);
    let form = Form { button_radius: 3.0, window_radius: 4.0, menu_radius: 3.0, tab_style: TabStyle::Rounded, tab_radius: 4.0, switch_radius: 3.0, ..Form::default() };
    let chrome = grad(90.0, &[(0.0, wa(150)), (0.45, wa(20)), (0.5, ba(25)), (1.0, wa(40))]);
    let mut surfaces = crate::effects::Surfaces::new();
    surfaces.insert(Kind::Backdrop, look(vec![fx(Fx::Brushed { amount: 0.2, angle: 0.0, scale: 1.0 }), fx(Fx::Sheen { color: wa(30), angle: 25.0, place: 0.3, width: 0.25 })]));
    surfaces.insert(Kind::Start, look(vec![fx(Fx::Brushed { amount: 0.15, angle: 0.0, scale: 1.0 })]));
    surfaces.insert(Kind::Panel, look(vec![fx(Fx::Brushed { amount: 0.25, angle: 0.0, scale: 1.0 }), fx(grad(90.0, &[(0.0, wa(50)), (1.0, ba(20))])), fx(Fx::Bevel { light: wa(170), dark: ba(70), width: 2.0 })]));
    surfaces.insert(Kind::Window, look(vec![fx(Fx::Brushed { amount: 0.22, angle: 0.0, scale: 1.0 }), fx(Fx::Bevel { light: wa(180), dark: ba(70), width: 2.0 })]));
    surfaces.insert(Kind::Menu, look(vec![fx(Fx::Brushed { amount: 0.15, angle: 0.0, scale: 1.0 }), fx(Fx::Bevel { light: wa(150), dark: ba(50), width: 1.5 })]));
    surfaces.insert(Kind::Bar, look(vec![fx(Fx::Brushed { amount: 0.3, angle: 0.0, scale: 1.0 }), fx(Fx::Sheen { color: wa(50), angle: 0.0, place: 0.35, width: 0.2 })]));
    surfaces.insert(Kind::Button, look(vec![fx(chrome.clone()), fx(Fx::Brushed { amount: 0.18, angle: 0.0, scale: 0.6 }), fx(Fx::Bevel { light: wa(200), dark: ba(60), width: 1.0 }), when(When::Hovered, Fx::Sheen { color: wa(70), angle: 20.0, place: 0.5, width: 0.2 }), when(When::Pressed, Fx::InnerShadow { color: ba(110), size: 4.0, offset: [0.0, 1.5] })]));
    surfaces.insert(Kind::Primary, look(vec![fx(chrome), fx(Fx::Bevel { light: wa(160), dark: ba(80), width: 1.0 }), when(When::Pressed, Fx::InnerShadow { color: ba(130), size: 4.0, offset: [0.0, 1.5] })]));
    surfaces.insert(Kind::Tab, look(vec![fx(Fx::Brushed { amount: 0.2, angle: 0.0, scale: 0.8 }), fx(Fx::Bevel { light: wa(160), dark: ba(40), width: 1.0 })]));
    surfaces.insert(Kind::Field, look(vec![fx(Fx::InnerShadow { color: ba(100), size: 3.0, offset: [0.0, 1.0] })]));
    surfaces.insert(Kind::Check, look(vec![fx(Fx::Bevel { light: ba(60), dark: wa(150), width: 1.0 })]));
    surfaces.insert(Kind::Switch, look(vec![fx(Fx::InnerShadow { color: ba(100), size: 3.0, offset: [0.0, 1.0] })]));
    surfaces.insert(Kind::Scroll, look(vec![fx(Fx::Bevel { light: wa(150), dark: ba(60), width: 1.0 })]));
    let code = CodeLook { keyword: ink(Col::rgb(0x0b, 0x4f, 0x9c)), builtin: ink(Col::rgb(0x00, 0x6b, 0x7a)), engine: ink(Col::rgb(0x2a, 0x6e, 0x1a)), event: ink(Col::rgb(0xa8, 0x4a, 0x00)), string: ink(Col::rgb(0x8a, 0x1c, 0x3a)), number: ink(Col::rgb(0x5a, 0x2e, 0x9e)), comment: Ink { italic: true, ..ink(Col::rgb(0x5e, 0x66, 0x70)) }, plain: ink(p.text), punctuation: ink(Col::rgb(0x40, 0x46, 0x4e)), line_numbers: Col::rgb(0x6a, 0x72, 0x7c), background: Col::rgb(0xe9, 0xec, 0xef), gutter: Col::rgb(0xd2, 0xd6, 0xdb), current_line: Col::rgba(0xff, 0xff, 0xff, 120), cursor: Col::rgb(0x0b, 0x4f, 0x9c), selection: Col::rgba(0x1f, 0x7a, 0xd1, 70), row: Col::rgb(0xe2, 0xe5, 0xe9), sub_row: Col::rgb(0xd8, 0xdc, 0xe0), row_edge: Col::rgb(0x8a, 0x92, 0x9c), row_radius: 3.0, ..base.code.clone() };
    Theme { name: "Metallic".into(), author: "GEX".into(), light: true, colors: p, code, form, surfaces, ..base.clone() }
}

/// GEX Dark with frosted glass windows and menus.
fn glass(base: &Theme) -> Theme {
    let mut p = base.colors;
    p.window = Col::rgba(0x18, 0x1c, 0x22, 120);
    p.panel = Col::rgba(0x10, 0x12, 0x16, 150);
    let mut surfaces = crate::effects::Surfaces::new();
    let frosted = |a: u8| look(vec![fx(Fx::Blur { radius: 18.0, tint: Col::rgba(0x10, 0x14, 0x1a, a), saturation: 1.4 }), fx(Fx::Gloss { color: wa(18), height: 0.35, curve: 0.0 }), fx(Fx::Outline { color: wa(30), width: 1.0, inset: 1.0 })]);
    surfaces.insert(Kind::Window, frosted(90));
    surfaces.insert(Kind::Menu, frosted(110));
    surfaces.insert(Kind::Backdrop, look(vec![fx(Fx::Radial { center: [0.15, 0.1], size: 0.8, stops: vec![(0.0, Col::rgba(0x2b, 0x8a, 0x9c, 70)), (1.0, Col::CLEAR)] }), fx(Fx::Radial { center: [0.9, 0.9], size: 0.7, stops: vec![(0.0, Col::rgba(0xae, 0x81, 0xff, 50)), (1.0, Col::CLEAR)] })]));
    let form = Form { window_radius: 10.0, menu_radius: 8.0, button_radius: 4.0, ..base.form.clone() };
    Theme { name: "Glass".into(), author: "GEX".into(), colors: p, form, surfaces, ..base.clone() }
}

/// Themes saved on this computer.
pub fn saved() -> Vec<Theme> {
    let mut out: Vec<Theme> = gex_core::disk::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == EXT))
        .filter_map(|e| parse(&gex_core::disk::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn is_preset(name: &str) -> bool {
    presets().iter().any(|p| p.name == name)
}

fn file_for(name: &str) -> std::path::PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    dir().join(format!("{}.{}", safe.trim(), EXT))
}

/// The folder a saved theme keeps its files in (fonts, pictures...).
pub fn files_dir(name: &str) -> std::path::PathBuf {
    file_for(name).with_extension("files")
}

/// Saves a theme on this computer (a built-in one's name is never saved over).
pub fn save(t: &Theme) -> Result<(), String> {
    if is_preset(&t.name) {
        return Err("That's the name of a built-in theme.".into());
    }
    gex_core::disk::create_dir_all(dir()).map_err(|e| e.to_string())?;
    gex_core::disk::write(file_for(&t.name), to_text(t)).map_err(|e| e.to_string())
}

/// A saved theme under a new name (its files go with it).
pub fn rename(old: &str, new: &str) {
    let _ = gex_core::disk::rename(files_dir(old), files_dir(new));
    let _ = gex_core::disk::remove_file(file_for(old));
}

/// Copies a theme's own files (pictures, scripts...) for a copy of it.
pub fn copy_files(from: &str, to: &str) {
    let (a, b) = (files_dir(from), files_dir(to));
    let Ok(rd) = gex_core::disk::read_dir(&a) else { return };
    let _ = gex_core::disk::create_dir_all(&b);
    for e in rd.flatten() {
        let _ = gex_core::disk::copy(e.path(), b.join(e.file_name()));
    }
}

pub fn delete(name: &str) {
    let _ = gex_core::disk::remove_file(file_for(name));
    let _ = gex_core::disk::remove_dir_all(files_dir(name));
}

/// A name not used by any theme yet, like "Midnight (2)".
pub fn free_name(want: &str) -> String {
    let taken = |n: &str| is_preset(n) || file_for(n).fs_exists();
    if !taken(want) {
        return want.to_string();
    }
    (2..).map(|i| format!("{} ({})", want, i)).find(|n| !taken(n)).unwrap()
}

/// Finds a theme by name (built-in first).
pub fn find(name: &str) -> Option<Theme> {
    presets().into_iter().find(|p| p.name == name).or_else(|| parse(&gex_core::disk::read_to_string(file_for(name)).ok()?).ok())
}

fn chosen_file() -> std::path::PathBuf {
    crate::state::config_dir().join("appearance.ron")
}

/// Remembers which theme is in use.
pub fn choose(name: &str) {
    let _ = gex_core::disk::write(chosen_file(), format!("{:?}", name));
}

/// Following the system's light or dark mode: the theme for each.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follow {
    pub on: bool,
    pub light: String,
    pub dark: String,
}

fn follow_file() -> std::path::PathBuf {
    crate::state::config_dir().join("appearance-follow.ron")
}

thread_local! {
    static FOLLOW: RefCell<Option<Follow>> = const { RefCell::new(None) };
    /// The system's mode last seen (so a theme is only switched when it changes).
    static SEEN: Cell<Option<egui::Theme>> = const { Cell::new(None) };
}

pub fn follow() -> Follow {
    FOLLOW.with(|f| f.borrow_mut().get_or_insert_with(|| gex_core::disk::read_to_string(follow_file()).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default()).clone())
}

pub fn set_follow(f: Follow) {
    let _ = gex_core::disk::write(follow_file(), ron::ser::to_string_pretty(&f, Default::default()).unwrap_or_default());
    FOLLOW.with(|c| *c.borrow_mut() = Some(f));
    SEEN.with(|s| s.set(None));
}

/// Once a frame: when following the system and its light/dark mode changed (or at start),
/// puts the theme for that mode in use. Costs a comparison otherwise.
pub fn follow_system(ctx: &egui::Context) {
    let Some(now) = ctx.system_theme() else { return };
    if SEEN.with(|s| s.replace(Some(now))) == Some(now) {
        return;
    }
    let f = follow();
    if !f.on {
        return;
    }
    let name = if now == egui::Theme::Light { &f.light } else { &f.dark };
    if name.is_empty() || *name == current().name {
        return;
    }
    if let Some(t) = find(name) {
        choose(&t.name);
        set(ctx, t);
    }
}

/// Puts the theme chosen last in use (before the first frame).
pub fn load_chosen() {
    let name: Option<String> = gex_core::disk::read_to_string(chosen_file()).ok().and_then(|t| ron::from_str(&t).ok());
    if let Some(t) = name.and_then(|n| find(&n)) {
        PAL.with(|p| p.set(t.colors));
        CUR.with(|c| *c.borrow_mut() = Rc::new(t));
    }
}

/// A theme as one file to share: its files (fonts...) go inside it.
pub fn export(t: &Theme) -> String {
    let mut t = t.clone();
    let dir = files_dir(&t.name);
    let mut files = std::mem::take(&mut t.files);
    let mut paths: Vec<&mut String> = vec![&mut t.fonts.ui, &mut t.fonts.heading, &mut t.code.font];
    paths.extend(crate::effects::paths_mut(&mut t.surfaces));
    for path in paths {
        if path.is_empty() {
            continue;
        }
        let real = crate::effects::resolve_in(&dir, path);
        if let Ok(bytes) = gex_core::disk::read(&real) {
            let name = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            files.insert(name.clone(), b64::encode(&bytes));
            *path = format!("theme:{}", name);
        }
    }
    t.files = files;
    to_text(&t)
}

/// Reads a shared theme file and saves it on this computer (under a free name); gives it.
pub fn import(text: &str) -> Result<Theme, String> {
    let mut t = parse(text)?;
    t.name = free_name(if t.name.is_empty() { "Imported theme" } else { &t.name });
    let dir = files_dir(&t.name);
    let files = std::mem::take(&mut t.files);
    if !files.is_empty() {
        gex_core::disk::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    for (name, data) in &files {
        let safe = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if safe.is_empty() {
            continue;
        }
        let bytes = b64::decode(data).ok_or("A file inside the theme is damaged.")?;
        gex_core::disk::write(dir.join(&safe), bytes).map_err(|e| e.to_string())?;
    }
    // Fonts are read by path; the rest stay "theme:name" (in the theme's own folder).
    for path in [&mut t.fonts.ui, &mut t.fonts.heading, &mut t.code.font] {
        if let Some(n) = path.strip_prefix("theme:") {
            let n = std::path::Path::new(n).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            *path = dir.join(n).to_string_lossy().into_owned();
        }
    }
    save(&t)?;
    Ok(t)
}

pub(crate) mod b64 {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    pub fn encode(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len() / 3 * 4 + 4);
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() {
                    s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }
    pub fn decode(s: &str) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(s.len() * 3 / 4);
        let (mut n, mut bits) = (0u32, 0);
        for ch in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
            let v = A.iter().position(|a| *a == ch)? as u32;
            n = n << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((n >> bits) as u8);
                n &= (1 << bits) - 1;
            }
        }
        Some(out)
    }
}

/// Where themes made or imported on this computer are kept.
pub fn dir() -> std::path::PathBuf {
    crate::state::config_dir().join("themes")
}

pub const EXT: &str = "gextheme";

pub fn to_text(t: &Theme) -> String {
    ron::ser::to_string_pretty(t, ron::ser::PrettyConfig::default().indentor("  ")).unwrap_or_default()
}

pub fn parse(text: &str) -> Result<Theme, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_files_round_trip() {
        let t = Theme::default();
        let back = parse(&to_text(&t)).unwrap();
        assert_eq!(back, t);
        // Missing parts are the defaults; unknown parts are ignored.
        let p = parse("(name: \"x\", colors: (accent: \"#ff0000\"), later: 3)").unwrap();
        assert_eq!(p.colors.accent, Col::rgb(255, 0, 0));
        assert_eq!(p.colors.text, Palette::default().text);
        for t in presets() {
            assert_eq!(parse(&to_text(&t)).unwrap(), t, "{}", t.name);
        }
        let data: Vec<u8> = (0..=255).chain(0..7).collect();
        assert_eq!(b64::decode(&b64::encode(&data)).unwrap(), data);
        assert_eq!(b64::encode(b"Ma"), "TWE=");
    }
}
