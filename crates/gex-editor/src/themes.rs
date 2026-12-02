//! Themes: everything about how the GEX editor looks, kept in a `.gextheme` file (RON) that
//! can be shared. Only the editor: exported games never use them.
//!
//! The built-in "GEX Dark" theme is exactly the look GEX always had. The one in use is read
//! through `theme::` (colors as functions), so a change shows at once.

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
    /// The code font ("" for the built-in one) and its size.
    pub font: String,
    pub size: f32,
    /// Extra room between letters (points).
    pub letter_spacing: f32,
    /// Behind the code (see-through for none).
    pub background: Col,
    pub line_numbers: Col,
    pub gutter: Col,
    /// The line the cursor is on (see-through for none).
    pub current_line: Col,
    /// Faint lines at each indent.
    pub indent_guides: bool,
    pub indent_guide: Col,
    pub cursor: Col,
    pub cursor_width: f32,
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
            font: String::new(),
            size: 14.0,
            letter_spacing: 0.0,
            background: Col::CLEAR,
            line_numbers: comment,
            gutter: Col::CLEAR,
            current_line: Col::CLEAR,
            indent_guides: false,
            indent_guide: white(18),
            cursor: p.cyan,
            cursor_width: 2.0,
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
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts { ui: String::new(), heading: String::new(), scale: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub author: String,
    pub colors: Palette,
    pub code: CodeLook,
    pub form: Form,
    pub fonts: Fonts,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { name: "GEX Dark".into(), author: "GEX".into(), colors: Palette::default(), code: CodeLook::default(), form: Form::default(), fonts: Fonts::default() }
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
    let fonts_changed = current().fonts != t.fonts || current().code.font != t.code.font;
    PAL.with(|p| p.set(t.colors));
    CUR.with(|c| *c.borrow_mut() = Rc::new(t));
    crate::theme::apply_visuals(ctx);
    if fonts_changed {
        crate::theme::apply_fonts(ctx);
    }
    ctx.request_repaint();
}

/// A font file's bytes (None if it can't be read).
fn font_file(path: &str) -> Option<egui::FontData> {
    std::fs::read(path).ok().map(egui::FontData::from_owned)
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

/// Font files on this computer (name, path), for picking one.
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
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth < 4 {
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
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// The built-in themes.
pub fn presets() -> Vec<Theme> {
    vec![Theme::default()]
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
    }
}
