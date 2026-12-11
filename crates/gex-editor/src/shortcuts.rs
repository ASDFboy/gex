//! Keyboard shortcuts: every action that has a key, the keys it starts with, and the ones set in
//! GEX settings → Shortcuts (kept in `shortcuts.ron` in GEX's settings folder, only the changed
//! ones).
//!
//! Keys belong to a place: some work everywhere, others only in the blueprint view, a script or
//! the Sprite editor. While the Sprite editor is in use (the mouse over it), its keys win: a key
//! it uses does nothing else. Its keys start as Aseprite's.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use eframe::egui::{self, RichText};

use crate::docs::Tip as _;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Scope {
    Global,
    Blueprint,
    Script,
    Sprite,
    Nodes,
}

impl Scope {
    pub const ALL: [Scope; 5] = [Scope::Global, Scope::Blueprint, Scope::Script, Scope::Sprite, Scope::Nodes];

    pub fn name(self) -> &'static str {
        match self {
            Scope::Global => "Everywhere",
            Scope::Blueprint => "Blueprint view",
            Scope::Script => "Script editor",
            Scope::Sprite => "Sprite editor",
            Scope::Nodes => "Node shader editor",
        }
    }
}

pub struct Action {
    pub id: &'static str,
    pub scope: Scope,
    pub name: &'static str,
    /// The keys it starts with ("Ctrl+Shift+Z"; "Ctrl" is Cmd on a Mac).
    pub keys: &'static [&'static str],
}

const fn a(id: &'static str, scope: Scope, name: &'static str, keys: &'static [&'static str]) -> Action {
    Action { id, scope, name, keys }
}

use Scope::{Blueprint as B, Global as G, Nodes as N, Script as C, Sprite as S};

pub const ACTIONS: &[Action] = &[
    a("save", G, "Save all", &["Ctrl+S"]),
    a("undo", G, "Undo", &["Ctrl+Z"]),
    a("redo", G, "Redo", &["Ctrl+Y", "Ctrl+Shift+Z"]),
    a("play_game", G, "Play the game (from its first blueprint)", &["F5"]),
    a("play_blueprint", G, "Play this blueprint", &["F6"]),
    a("stop", G, "Stop the game", &["Shift+F5", "Shift+F6"]),
    a("resume", G, "Go on (paused at a breakpoint)", &["F8"]),
    a("step", G, "Step one line (paused at a breakpoint)", &["F10"]),
    a("pause", G, "Pause or go on (while playing)", &["F7"]),
    a("next_frame", G, "Next frame (while paused)", &["Shift+F7"]),
    a("find", G, "Find in files", &["Ctrl+F", "Ctrl+Shift+F"]),
    a("docs", G, "GEX Docs (every command)", &["F1"]),
    a("command_line", G, "Command line", &[":"]),
    a("bp.duplicate", B, "Duplicate", &["Ctrl+D"]),
    a("bp.delete", B, "Delete", &["Delete"]),
    a("bp.select_all", B, "Select all", &["Ctrl+A"]),
    a("bp.rename", B, "Rename", &["F2"]),
    a("bp.close", B, "Close the blueprint", &["Ctrl+W"]),
    a("bp.move", B, "Move tool", &["1"]),
    a("bp.rotate", B, "Rotate tool", &["2"]),
    a("bp.scale", B, "Scale tool", &["3"]),
    a("bp.origin", B, "Object / Origin handles", &[]),
    a("bp.local", B, "Local / world axes for Move and Rotate", &[]),
    a("bp.frame", B, "Show the selected objects in the view", &["F"]),
    a("script.replace", C, "Find and replace", &["Ctrl+H"]),
    a("script.help", C, "The command's page (under the cursor)", &["F1"]),
    a("script.goto", C, "Go to where it's made", &["F12"]),
    a("script.zoom_reset", C, "Text size back to normal", &["Ctrl+0"]),
    a("script.indent", C, "Indent the selected lines", &["Tab"]),
    a("script.outdent", C, "Outdent the selected lines (or this one)", &["Shift+Tab"]),
    // The Sprite editor: Aseprite's keys.
    a("sprite.marquee", S, "Rectangular marquee", &["M"]),
    a("sprite.ellipse_marquee", S, "Elliptical marquee", &["Shift+M"]),
    a("sprite.lasso", S, "Lasso", &["Q"]),
    a("sprite.wand", S, "Magic wand", &["W"]),
    a("sprite.pencil", S, "Pencil", &["B"]),
    a("sprite.spray", S, "Spray", &["Shift+B"]),
    a("sprite.eraser", S, "Eraser", &["E"]),
    a("sprite.eyedropper", S, "Eyedropper", &["I"]),
    a("sprite.zoom", S, "Zoom tool", &["Z"]),
    a("sprite.hand", S, "Hand", &["H"]),
    a("sprite.move", S, "Move", &["V"]),
    a("sprite.bucket", S, "Paint bucket", &["G"]),
    a("sprite.gradient", S, "Gradient", &["Shift+G"]),
    a("sprite.line", S, "Line", &["L"]),
    a("sprite.rect", S, "Rectangle (again: filled)", &["U"]),
    a("sprite.ellipse", S, "Ellipse (again: filled)", &["Shift+U"]),
    a("sprite.contour", S, "Contour", &["D"]),
    a("sprite.poly_lasso", S, "Polygonal lasso", &["Shift+Q"]),
    a("sprite.curve", S, "Curve", &["Shift+L"]),
    a("sprite.polygon", S, "Polygon", &["Shift+D"]),
    a("sprite.blur", S, "Blur (again: jumble)", &["R"]),
    a("sprite.jumble", S, "Jumble", &[]),
    a("sprite.text", S, "Text", &["T"]),
    a("sprite.slice", S, "Slice", &["C"]),
    a("sprite.tiles_mode", S, "Tilemap layer: pixels / tiles", &["Shift+Tab"]),
    a("sprite.swap_colors", S, "Swap colors", &["X"]),
    a("sprite.prev_color", S, "Previous palette color", &["[", "9"]),
    a("sprite.next_color", S, "Next palette color", &["]", "0"]),
    a("sprite.brush_bigger", S, "Bigger brush", &["+", "="]),
    a("sprite.brush_smaller", S, "Smaller brush", &["-"]),
    a("sprite.undo", S, "Undo", &["Ctrl+Z"]),
    a("sprite.redo", S, "Redo", &["Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+R"]),
    a("sprite.clear", S, "Clear (the selection, or the layer)", &["Delete", "Backspace"]),
    a("sprite.fill", S, "Fill the selection", &["F"]),
    a("sprite.stroke", S, "Stroke the selection", &["S"]),
    a("sprite.flip_h", S, "Flip horizontal", &["Shift+H"]),
    a("sprite.flip_v", S, "Flip vertical", &["Shift+V"]),
    a("sprite.replace_color", S, "Replace color", &["Shift+R"]),
    a("sprite.outline", S, "Outline", &["Shift+O"]),
    a("sprite.canvas_size", S, "Canvas size", &["Ctrl+Alt+C"]),
    a("sprite.select_all", S, "Select all", &["Ctrl+A"]),
    a("sprite.deselect", S, "Deselect", &["Ctrl+D", "Escape"]),
    a("sprite.reselect", S, "Reselect", &["Ctrl+Shift+D"]),
    a("sprite.invert", S, "Invert selection", &["Ctrl+Shift+I"]),
    a("sprite.select_content", S, "Select the layer's content", &["Ctrl+T"]),
    a("sprite.new_layer", S, "New layer", &["Shift+N"]),
    a("sprite.layer_visible", S, "Show / hide the layer", &["Shift+X"]),
    a("sprite.layer_rename", S, "Layer properties (rename)", &["Shift+P"]),
    a("sprite.prev_layer", S, "Layer below", &["Down"]),
    a("sprite.next_layer", S, "Layer above", &["Up"]),
    a("sprite.new_frame", S, "New frame", &["Alt+N"]),
    a("sprite.new_empty_frame", S, "New empty frame", &["Alt+B"]),
    a("sprite.remove_frame", S, "Delete the frame", &["Alt+C"]),
    a("sprite.prev_frame", S, "Previous frame", &["Left"]),
    a("sprite.next_frame", S, "Next frame", &["Right"]),
    a("sprite.first_frame", S, "First frame", &["Home"]),
    a("sprite.last_frame", S, "Last frame", &["End"]),
    a("sprite.prev_tag_frame", S, "Previous frame in the tag", &[","]),
    a("sprite.next_tag_frame", S, "Next frame in the tag", &["."]),
    a("sprite.play", S, "Play / stop the animation", &["Enter"]),
    a("sprite.onion", S, "Onion skin", &["F3"]),
    a("sprite.timeline", S, "Show / hide the timeline", &["Tab"]),
    a("sprite.grid", S, "Pixel grid", &["Ctrl+'"]),
    a("sprite.zoom_in", S, "Zoom in", &["Ctrl+=", "Ctrl++"]),
    a("sprite.zoom_out", S, "Zoom out", &["Ctrl+-"]),
    a("sprite.zoom_50", S, "Zoom 50%", &["`"]),
    a("sprite.zoom_100", S, "Zoom 100%", &["1"]),
    a("sprite.zoom_200", S, "Zoom 200%", &["2"]),
    a("sprite.zoom_400", S, "Zoom 400%", &["3"]),
    a("sprite.zoom_800", S, "Zoom 800%", &["4"]),
    a("sprite.zoom_1600", S, "Zoom 1600%", &["5"]),
    a("sprite.zoom_3200", S, "Zoom 3200%", &["6"]),
    a("sprite.center", S, "Center the sprite", &["Shift+Z"]),
    a("nodes.undo", N, "Undo", &["Ctrl+Z"]),
    a("nodes.redo", N, "Redo", &["Ctrl+Y", "Ctrl+Shift+Z"]),
    a("nodes.delete", N, "Delete the box", &["Delete", "Backspace"]),
    a("nodes.duplicate", N, "Duplicate the box", &["Ctrl+D"]),
    a("nodes.add", N, "Add a box (at the mouse)", &["Space", "Tab"]),
    a("nodes.frame", N, "Show every box", &["Home"]),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Chord {
    pub key: egui::Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        let mut rest = s.trim();
        loop {
            let lower = rest.to_ascii_lowercase();
            if let Some(r) = ["ctrl+", "cmd+"].iter().find(|p| lower.starts_with(*p)) {
                ctrl = true;
                rest = &rest[r.len()..];
            } else if lower.starts_with("shift+") {
                shift = true;
                rest = &rest[6..];
            } else if lower.starts_with("alt+") {
                alt = true;
                rest = &rest[4..];
            } else {
                break;
            }
        }
        let key = match rest {
            "'" => egui::Key::Quote,
            "-" => egui::Key::Minus,
            "Del" => egui::Key::Delete,
            "Esc" => egui::Key::Escape,
            k => egui::Key::from_name(k)?,
        };
        Some(Chord { key, ctrl, shift, alt })
    }

    /// As it's written in files ("Ctrl+Shift+OpenBracket").
    pub fn code(&self) -> String {
        format!("{}{}{}{}", if self.ctrl { "Ctrl+" } else { "" }, if self.shift { "Shift+" } else { "" }, if self.alt { "Alt+" } else { "" }, self.key.name())
    }

    /// As it's shown ("Ctrl+Shift+[").
    pub fn text(&self) -> String {
        let key = match self.key {
            egui::Key::ArrowUp => "Up",
            egui::Key::ArrowDown => "Down",
            egui::Key::ArrowLeft => "Left",
            egui::Key::ArrowRight => "Right",
            egui::Key::Escape => "Esc",
            egui::Key::Delete => "Del",
            egui::Key::Quote => "'",
            egui::Key::Minus => "-",
            k => k.symbol_or_name(),
        };
        let ctrl = if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };
        format!("{}{}{}{}", if self.ctrl { ctrl } else { "" }, if self.shift { "Shift+" } else { "" }, if self.alt { "Alt+" } else { "" }, key)
    }

    /// A key that's a symbol: Shift may be needed to type it (+ on most keyboards), so Shift
    /// isn't asked about unless the chord has it.
    fn symbol(key: egui::Key) -> bool {
        use egui::Key::*;
        matches!(key, Plus | Minus | Equals | Colon | Semicolon | Comma | Period | OpenBracket | CloseBracket | OpenCurlyBracket | CloseCurlyBracket | Backtick | Quote | Slash | Backslash | Pipe | Questionmark | Exclamationmark)
    }

    pub fn matches(&self, key: egui::Key, m: egui::Modifiers) -> bool {
        key == self.key && m.command == self.ctrl && m.alt == self.alt && (m.shift == self.shift || (!self.shift && Self::symbol(key)))
    }
}

thread_local! {
    /// The keys set by hand (action → keys), read once.
    static SET: RefCell<Option<BTreeMap<String, Vec<String>>>> = const { RefCell::new(None) };
    static CACHE: RefCell<HashMap<&'static str, Vec<Chord>>> = RefCell::new(HashMap::new());
    /// Places in use, this frame and the last (keys are read before the places are drawn).
    static ACTIVE: Cell<(u8, u8, u64)> = const { Cell::new((0, 0, 0)) };
}

fn file() -> std::path::PathBuf {
    crate::state::config_dir().join("shortcuts.ron")
}

fn with_set<R>(f: impl FnOnce(&mut BTreeMap<String, Vec<String>>) -> R) -> R {
    SET.with(|s| {
        let mut s = s.borrow_mut();
        let set = s.get_or_insert_with(|| gex_core::disk::read_to_string(file()).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default());
        f(set)
    })
}

fn save_set() {
    with_set(|s| {
        let _ = gex_core::disk::create_dir_all(crate::state::config_dir());
        if let Ok(t) = ron::ser::to_string_pretty(s, ron::ser::PrettyConfig::default()) {
            let _ = gex_core::disk::write(file(), t);
        }
    });
    CACHE.with(|c| c.borrow_mut().clear());
}

pub fn action(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// The keys an action has now.
pub fn keys(id: &str) -> Vec<Chord> {
    let Some(act) = action(id) else { return Vec::new() };
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(act.id)
            .or_insert_with(|| match with_set(|s| s.get(act.id).cloned()) {
                Some(set) => set.iter().filter_map(|k| Chord::parse(k)).collect(),
                None => act.keys.iter().filter_map(|k| Chord::parse(k)).collect(),
            })
            .clone()
    })
}

/// A system key that can't be changed (Cut, Copy, Paste: the clipboard's own), written the
/// way the registry's keys are ("Ctrl+C"; "Cmd+C" on a Mac).
pub fn system(key: &str) -> String {
    format!("{}{}", if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" }, key)
}

/// The first key, as shown in menus and tips ("" when it has none).
pub fn label(id: &str) -> String {
    keys(id).first().map(|c| c.text()).unwrap_or_default()
}

/// "text (key)" for a tip.
pub fn tip(text: &str, id: &str) -> String {
    match label(id) {
        k if k.is_empty() => text.to_string(),
        k => format!("{} ({})", text, k),
    }
}

/// A place is in use this frame (the Sprite editor under the mouse...).
pub fn set_active(scope: Scope, frame: u64) {
    ACTIVE.with(|a| {
        let (mut now, mut last, mut f) = a.get();
        if frame != f {
            last = now;
            now = 0;
            f = frame;
        }
        now |= 1 << scope as u8;
        a.set((now, last, f));
    });
}

/// In use this frame or the last.
pub fn is_active(scope: Scope) -> bool {
    ACTIVE.with(|a| {
        let (now, last, _) = a.get();
        (now | last) & (1 << scope as u8) != 0
    })
}

/// Taken by an editor in use that's more particular than this action's place (a Sprite
/// editor key over the blueprint's).
fn shadowed(act: &Action, c: &Chord) -> bool {
    [Scope::Sprite, Scope::Nodes].iter().any(|s| act.scope != *s && is_active(*s) && ACTIONS.iter().any(|o| o.scope == *s && keys(o.id).contains(c)))
}

/// The Sprite editor or the node shader editor has the keys (the mouse is over one).
pub fn editor_active() -> bool {
    is_active(Scope::Sprite) || is_active(Scope::Nodes)
}

/// The key press that runs the action, this frame.
fn hit(i: &egui::InputState, id: &str) -> Option<usize> {
    let act = action(id)?;
    let ks = keys(id);
    i.events.iter().position(|e| match e {
        egui::Event::Key { key, pressed: true, modifiers, .. } => ks.iter().any(|c| c.matches(*key, *modifiers) && !shadowed(act, c)),
        _ => false,
    })
}

/// Was the action's key pressed this frame?
pub fn pressed(i: &egui::InputState, id: &str) -> bool {
    hit(i, id).is_some()
}

/// Pressed, and the key taken so nothing else sees it.
pub fn consume(i: &mut egui::InputState, id: &str) -> bool {
    match hit(i, id) {
        Some(n) => {
            i.events.remove(n);
            true
        }
        None => false,
    }
}

/// The key being pressed for an action on the page: (action, which of its keys, or None for
/// a new one).
type Recording = Option<(&'static str, Option<usize>)>;

/// GEX settings → Shortcuts.
pub fn page(ui: &mut egui::Ui) {
    let rec_id = egui::Id::new("shortcut recording");
    let find_id = egui::Id::new("shortcut find");
    let mut rec: Recording = ui.data(|d| d.get_temp(rec_id)).unwrap_or(None);
    let mut find: String = ui.data(|d| d.get_temp(find_id)).unwrap_or_default();
    // A key while recording: it's the action's.
    if let Some((id, which)) = rec {
        let got = ui.input_mut(|i| {
            let n = i.events.iter().position(|e| matches!(e, egui::Event::Key { pressed: true, key, .. } if !matches!(key, egui::Key::Escape | egui::Key::ShiftLeft | egui::Key::ShiftRight | egui::Key::ControlLeft | egui::Key::ControlRight | egui::Key::AltLeft | egui::Key::AltRight | egui::Key::SuperLeft | egui::Key::SuperRight)))?;
            let ev = i.events.remove(n);
            match ev {
                egui::Event::Key { key, modifiers, .. } => Some(Chord { key, ctrl: modifiers.command, shift: modifiers.shift, alt: modifiers.alt }),
                _ => None,
            }
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            rec = None;
        } else if let Some(c) = got {
            let mut ks = keys(id);
            match which {
                Some(n) if n < ks.len() => ks[n] = c,
                _ => ks.push(c),
            }
            ks.dedup();
            with_set(|s| s.insert(id.to_string(), ks.iter().map(|c| c.code()).collect()));
            save_set();
            rec = None;
        }
    }
    theme::title(ui, "Shortcuts");
    ui.label(RichText::new("Click a key to press a new one (Esc: leave it). Sprite editor keys work while the mouse is over it, and win there; they start as Aseprite's.").small().color(theme::text_dim()));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut find).hint_text("Find an action or key").desired_width(200.0));
        let any = with_set(|s| !s.is_empty());
        if ui.add_enabled(any, egui::Button::new("Reset all")).tip("Every action back to the keys it started with").clicked() {
            with_set(|s| s.clear());
            save_set();
        }
    });
    // Two actions of one place on the same key.
    let mut clash: HashMap<(Scope, Chord), usize> = HashMap::new();
    for act in ACTIONS {
        for c in keys(act.id) {
            *clash.entry((act.scope, c)).or_default() += 1;
        }
    }
    let q = find.to_lowercase();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for scope in Scope::ALL {
            let rows: Vec<&Action> = ACTIONS.iter().filter(|a| a.scope == scope && (q.is_empty() || a.name.to_lowercase().contains(&q) || keys(a.id).iter().any(|c| c.text().to_lowercase().contains(&q)))).collect();
            if rows.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            ui.label(RichText::new(scope.name()).strong().color(theme::text()));
            egui::Grid::new(("shortcut grid", scope as u8)).num_columns(2).min_col_width(250.0).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                for act in rows {
                    ui.label(act.name);
                    ui.horizontal(|ui| {
                        let ks = keys(act.id);
                        let mut remove = None;
                        for (n, c) in ks.iter().enumerate() {
                            let recording = rec == Some((act.id, Some(n)));
                            let text = if recording { "Press a key…".to_string() } else { c.text() };
                            let mut t = RichText::new(text).monospace();
                            if clash.get(&(act.scope, *c)).is_some_and(|k| *k > 1) {
                                t = t.color(egui::Color32::from_rgb(230, 110, 90));
                            }
                            let r = ui.add(egui::Button::new(t).selected(recording)).tip("Click, then press the new key. Right click: take it off");
                            if r.clicked() {
                                rec = Some((act.id, Some(n)));
                            }
                            if r.secondary_clicked() {
                                remove = Some(n);
                            }
                        }
                        let adding = rec == Some((act.id, None));
                        if ui.add(egui::Button::new(if adding { "Press a key…" } else { "+" }).small().selected(adding)).tip("Another key for it").clicked() {
                            rec = Some((act.id, None));
                        }
                        if let Some(n) = remove {
                            let mut ks = ks.clone();
                            ks.remove(n);
                            with_set(|s| s.insert(act.id.to_string(), ks.iter().map(|c| c.code()).collect()));
                            save_set();
                        }
                        if with_set(|s| s.contains_key(act.id)) && ui.small_button("↺").tip("Back to the keys it started with").clicked() {
                            with_set(|s| s.remove(act.id));
                            save_set();
                        }
                    });
                    ui.end_row();
                }
            });
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Copy, cut and paste use your system's keys. Shown in red: two actions of one place on the same key.").small().color(theme::text_dim()));
    });
    ui.data_mut(|d| {
        d.insert_temp(rec_id, rec);
        d.insert_temp(find_id, find);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_key_reads_and_round_trips() {
        for act in ACTIONS {
            for k in act.keys {
                let c = Chord::parse(k).unwrap_or_else(|| panic!("{}: {}", act.id, k));
                assert_eq!(Chord::parse(&c.code()), Some(c), "{}", k);
            }
        }
        let plus = Chord::parse("+").unwrap();
        assert!(plus.matches(egui::Key::Plus, egui::Modifiers::SHIFT));
        let u = Chord::parse("U").unwrap();
        assert!(!u.matches(egui::Key::U, egui::Modifiers::SHIFT));
        assert!(Chord::parse("Shift+U").unwrap().matches(egui::Key::U, egui::Modifiers::SHIFT));
        let mut ids: Vec<&str> = ACTIONS.iter().map(|a| a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ACTIONS.len());
    }
}
