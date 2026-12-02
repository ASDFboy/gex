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
            font: String::new(),
            size: 14.0,
            letter_spacing: 0.0,
            background: Col::CLEAR,
            line_numbers: comment,
            gutter: Col::CLEAR,
            current_line: Col::CLEAR,
            indent_guides: false,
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
    /// Built on egui's light look (dark text on light controls) instead of the dark one.
    pub light: bool,
    pub colors: Palette,
    pub code: CodeLook,
    pub form: Form,
    pub fonts: Fonts,
    /// Files the theme uses (fonts, pictures...), carried inside an exported theme: name ->
    /// base64. On this computer they're kept in the theme's own folder instead.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub files: std::collections::BTreeMap<String, String>,
}

impl Default for Theme {
    fn default() -> Self {
        Theme { name: "GEX Dark".into(), author: "GEX".into(), light: false, files: Default::default(), colors: Palette::default(), code: CodeLook::default(), form: Form::default(), fonts: Fonts::default() }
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
    let sizes_changed = old.fonts.scale != t.fonts.scale;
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
    ]
}

/// Themes saved on this computer.
pub fn saved() -> Vec<Theme> {
    let mut out: Vec<Theme> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == EXT))
        .filter_map(|e| parse(&std::fs::read_to_string(e.path()).ok()?).ok())
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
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
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    std::fs::write(file_for(&t.name), to_text(t)).map_err(|e| e.to_string())
}

pub fn delete(name: &str) {
    let _ = std::fs::remove_file(file_for(name));
    let _ = std::fs::remove_dir_all(files_dir(name));
}

/// A name not used by any theme yet, like "Midnight (2)".
pub fn free_name(want: &str) -> String {
    let taken = |n: &str| is_preset(n) || file_for(n).exists();
    if !taken(want) {
        return want.to_string();
    }
    (2..).map(|i| format!("{} ({})", want, i)).find(|n| !taken(n)).unwrap()
}

/// Finds a theme by name (built-in first).
pub fn find(name: &str) -> Option<Theme> {
    presets().into_iter().find(|p| p.name == name).or_else(|| parse(&std::fs::read_to_string(file_for(name)).ok()?).ok())
}

fn chosen_file() -> std::path::PathBuf {
    crate::state::config_dir().join("appearance.ron")
}

/// Remembers which theme is in use.
pub fn choose(name: &str) {
    let _ = std::fs::write(chosen_file(), format!("{:?}", name));
}

/// Puts the theme chosen last in use (before the first frame).
pub fn load_chosen() {
    let name: Option<String> = std::fs::read_to_string(chosen_file()).ok().and_then(|t| ron::from_str(&t).ok());
    if let Some(t) = name.and_then(|n| find(&n)) {
        PAL.with(|p| p.set(t.colors));
        CUR.with(|c| *c.borrow_mut() = Rc::new(t));
    }
}

/// A theme as one file to share: its files (fonts...) go inside it.
pub fn export(t: &Theme) -> String {
    let mut t = t.clone();
    let dir = files_dir(&t.name);
    for path in [&mut t.fonts.ui, &mut t.fonts.heading, &mut t.code.font] {
        if path.is_empty() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&*path) {
            let name = std::path::Path::new(&*path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            t.files.insert(name.clone(), b64::encode(&bytes));
            *path = format!("theme:{}", name);
        }
    }
    let _ = dir;
    to_text(&t)
}

/// Reads a shared theme file and saves it on this computer (under a free name); gives it.
pub fn import(text: &str) -> Result<Theme, String> {
    let mut t = parse(text)?;
    t.name = free_name(if t.name.is_empty() { "Imported theme" } else { &t.name });
    let dir = files_dir(&t.name);
    let files = std::mem::take(&mut t.files);
    if !files.is_empty() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    for (name, data) in &files {
        let safe = std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if safe.is_empty() {
            continue;
        }
        let bytes = b64::decode(data).ok_or("A file inside the theme is damaged.")?;
        std::fs::write(dir.join(&safe), bytes).map_err(|e| e.to_string())?;
    }
    for path in [&mut t.fonts.ui, &mut t.fonts.heading, &mut t.code.font] {
        if let Some(n) = path.strip_prefix("theme:") {
            let n = std::path::Path::new(n).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            *path = dir.join(n).to_string_lossy().into_owned();
        }
    }
    save(&t)?;
    Ok(t)
}

mod b64 {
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
