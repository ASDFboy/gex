//! The editor's layout: a tab per open blueprint along the top (in the menu bar). A tab has
//! the blueprint's objects and the picked one's properties and events on the left and the view
//! in the middle; scripts open as small windows floating over the view, wired to the object
//! they belong to. The assets and the console sit beside every tab.

use gex_core::disk::PathExt as _;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};

use crate::state::EditorState;
use crate::{code, panels, theme, viewport};

/// The tab of the Command reference (the other tabs are blueprints).
pub const COMMANDS_TAB: &str = "gex:commands";
/// A script kept as a tab at the top: this, then its res:// path.
pub const SCRIPT_TAB: &str = "gex:script:";

/// A tab at the top that isn't a blueprint (a window's, or a script's).
pub fn is_special_tab(t: &str) -> bool {
    t.starts_with("gex:")
}

/// The script a tab at the top holds, if it's a script's.
pub fn script_of_tab(t: &str) -> Option<&str> {
    t.strip_prefix(SCRIPT_TAB)
}

/// A script tab being dragged (see script_windows).
#[derive(Clone, Debug)]
struct ScriptDrag {
    res: String,
    /// The window it's in (its group's key).
    from: String,
    grab: Vec2,
    out: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The open blueprints, in tab order.
    pub tabs: Vec<String>,
    pub active: usize,
    pub show_assets: bool,
    pub show_console: bool,
    /// The console is folded down to its title bar (double-click folds, a click unfolds).
    pub console_min: bool,
    /// The scripts open in each blueprint's tab ("" = with no blueprint open), in tab order.
    pub scripts: BTreeMap<String, Vec<String>>,
    /// Open tool windows (Timeline, Profiler).
    pub tools: Vec<String>,
    /// The view tools (snap, grid, colliders) as they were left.
    pub view: crate::view_tools::Kept,
    /// What the view tools were last put back for.
    #[serde(skip)]
    view_showing: Option<(String, crate::view_tools::Scope)>,
    /// The tab at the top being dragged.
    #[serde(skip)]
    held_tab: Option<String>,
    /// Scripts moved into another script's window, or out into one of their own (this session):
    /// the window they're in. Others go in their object's window.
    #[serde(skip)]
    script_group: BTreeMap<String, String>,
    /// A script window to put somewhere (once, or every frame while it's carried).
    #[serde(skip)]
    script_place: Option<(String, Pos2)>,
    #[serde(skip)]
    script_drag: Option<ScriptDrag>,
    /// Where the row of tabs at the top is.
    #[serde(skip)]
    strip_rect: Option<egui::Rect>,
    /// A script just asked for: its window comes to the front showing it.
    #[serde(skip)]
    script_focus: Option<String>,
    /// The blueprint being edited last frame (to notice it changing from elsewhere).
    #[serde(skip)]
    pub last_blueprint: Option<String>,
    /// While the game plays: the tab to go back to when it stops.
    #[serde(skip)]
    tab_before_play: Option<usize>,
    #[serde(skip)]
    was_playing: bool,
    #[serde(skip)]
    saved_text: String,
    #[serde(skip)]
    file_ops_seen: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            tabs: Vec::new(),
            active: 0,
            show_assets: true,
            show_console: true,
            console_min: false,
            scripts: BTreeMap::new(),
            tools: Vec::new(),
            view: Default::default(),
            view_showing: None,
            held_tab: None,
            script_group: BTreeMap::new(),
            script_place: None,
            script_drag: None,
            strip_rect: None,
            script_focus: None,
            last_blueprint: None,
            tab_before_play: None,
            was_playing: false,
            saved_text: String::new(),
            file_ops_seen: 0,
        }
    }
}

/// A panel's size as it was last dragged to, or the theme's.
fn kept(which: fn(&crate::view_tools::PanelSizes) -> f32, theme: f32) -> f32 {
    let v = which(&crate::view_tools::prefs().panels);
    if v > 0.0 { v } else { theme }
}

fn file(dir: &Path) -> PathBuf {
    dir.join(".gex").join("layout.ron")
}

impl Layout {
    /// The project's saved layout (each project remembers its own), or a fresh one.
    pub fn load(dir: &Path) -> Layout {
        let mut l: Layout = gex_core::disk::read_to_string(file(dir)).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
        l.active = l.active.min(l.tabs.len().saturating_sub(1));
        l.saved_text = ron::to_string(&l).unwrap_or_default();
        l
    }

    /// Writes the layout when it changed.
    pub fn save(&mut self, dir: &Path) {
        let Ok(text) = ron::ser::to_string_pretty(self, Default::default()) else { return };
        let compact = ron::to_string(self).unwrap_or_default();
        if compact == self.saved_text {
            return;
        }
        let f = file(dir);
        if let Some(d) = f.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if gex_core::disk::write(&f, text).is_ok() {
            self.saved_text = compact;
        }
    }

    pub fn open_blueprint_tab(&mut self, res: &str) {
        match self.tabs.iter().position(|x| x == res) {
            Some(i) => self.active = i,
            None => {
                self.tabs.push(res.to_string());
                self.active = self.tabs.len() - 1;
            }
        }
    }

    /// Opens the Timeline or the Profiler as a window over the view.
    pub fn open_tool(&mut self, name: &str) {
        if !self.tools.iter().any(|t| t == name) {
            self.tools.push(name.to_string());
        }
        if let Some(p) = crate::docks::Pane::tool(name) {
            crate::docks::focus(p);
        }
    }
}

/// Scripts and sheets asked for as tabs at the top (st.open_in_tab): their tabs open and show,
/// out of any window they were in.
fn take_tab_requests(l: &mut Layout, st: &mut EditorState) {
    for r in std::mem::take(&mut st.tab_requests) {
        for list in l.scripts.values_mut() {
            list.retain(|x| *x != r);
        }
        l.script_group.remove(&r);
        st.open_requests.retain(|x| *x != r);
        l.open_blueprint_tab(&format!("{}{}", SCRIPT_TAB, r));
    }
}

/// The blueprint being edited changed from elsewhere (Assets, a shortcut): its tab shows.
fn follow_blueprint(l: &mut Layout, st: &EditorState) {
    if st.blueprint_res != l.last_blueprint {
        if let Some(r) = st.blueprint_res.clone() {
            l.open_blueprint_tab(&r);
        }
        l.last_blueprint = st.blueprint_res.clone();
    }
}

/// After a rename or delete in Assets: tabs and script windows follow a renamed file, and
/// those of a file that's gone close.
fn follow_files(l: &mut Layout, st: &EditorState) {
    let n = st.file_undo.len();
    if n == l.file_ops_seen {
        return;
    }
    let renamed = match st.file_undo.last() {
        Some(crate::state::FileOp::Renamed { old, new }) if n > l.file_ops_seen => Some((old.clone(), new.clone())),
        _ => None,
    };
    l.file_ops_seen = n;
    let fix = |r: &str| -> String {
        match &renamed {
            Some((old, new)) if r == old => new.clone(),
            Some((old, new)) if r.strip_prefix(old.as_str()).is_some_and(|x| x.starts_with('/')) => format!("{}{}", new, &r[old.len()..]),
            _ => r.to_string(),
        }
    };
    let gone = |r: &str| r.starts_with("res://") && !st.project.res_to_path(r).is_some_and(|p| p.fs_is_file());
    let fix_tab = |t: &str| match script_of_tab(t) {
        Some(r) => format!("{}{}", SCRIPT_TAB, fix(r)),
        None => fix(t),
    };
    let gone_tab = |t: &str| gone(script_of_tab(t).unwrap_or(t));
    let here = l.tabs.get(l.active).map(|t| fix_tab(t));
    let mut tabs: Vec<String> = Vec::new();
    for t in l.tabs.iter().map(|t| fix_tab(t)) {
        if !tabs.contains(&t) && !gone_tab(&t) {
            tabs.push(t);
        }
    }
    l.tabs = tabs;
    let mut scripts = BTreeMap::new();
    for (k, v) in std::mem::take(&mut l.scripts) {
        let k = fix(&k);
        if k.is_empty() || !gone(&k) {
            let v: Vec<String> = v.iter().map(|r| fix(r)).filter(|r| !gone(r)).collect();
            scripts.insert(k, v);
        }
    }
    l.scripts = scripts;
    l.view.renamed(&fix, &gone);
    l.active = here.and_then(|t| l.tabs.iter().position(|x| *x == t)).unwrap_or(0);
}

pub fn show(ui: &mut egui::Ui, l: &mut Layout, st: &mut EditorState, rs: Option<&egui_wgpu::RenderState>, viewport_tex: &mut Option<egui::TextureId>) {
    crate::shader_ui::set_render_state(rs);
    follow_files(l, st);
    follow_blueprint(l, st);
    l.view.follow(st, &mut l.view_showing);
    // Play shows the game (its blueprint's tab); Stop goes back to where you were.
    let playing = st.playing.is_some();
    if playing && !l.was_playing {
        if let Some(r) = st.blueprint_res.clone() {
            let before = l.active;
            l.open_blueprint_tab(&r);
            l.tab_before_play = (l.active != before).then_some(before);
        }
    } else if !playing && l.was_playing {
        if let Some(r) = st.return_to.take() {
            st.open_blueprint(&r);
            l.tab_before_play = None;
            follow_blueprint(l, st);
        } else if let Some(i) = l.tab_before_play.take().filter(|i| *i < l.tabs.len()) {
            l.active = i;
        }
    }
    l.was_playing = playing;
    let glass = egui::Frame::new().fill(theme::glass_fill()).stroke(theme::glass_edge()).inner_margin(6.0).surface(egui::epaint::surface::PANEL);
    let layout = crate::themes::current().layout.clone();
    let console_glass = theme::panel_frame(glass, crate::themes::PanelPart::Console);
    let glass = theme::panel_frame(glass, crate::themes::PanelPart::Assets);
    if l.show_assets {
        let assets = |ui: &mut egui::Ui, st: &mut EditorState| {
            theme::panel_inside(ui, crate::themes::PanelPart::Assets);
            // In a child that can't widen the panel (the asset grid fills whatever width it gets).
            let r = ui.available_rect_before_wrap();
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt("ws assets inner"));
            inner.set_clip_rect(r.intersect(ui.clip_rect()));
            // Three pages: the project's files, its Data (GLOBAL variables), and the order a frame runs scripts in.
            let id = egui::Id::new("assets page");
            let mut page: usize = inner.data(|d| d.get_temp(id).unwrap_or(0));
            theme::tab_row(&mut inner, &["Assets", "Data", "Sequence"], &mut page);
            inner.data_mut(|d| d.insert_temp(id, page));
            if page == 1 {
                crate::values::data_page(&mut inner, st);
            } else if page == 2 {
                crate::sequence_ui::sequence_page(&mut inner, st);
            } else {
                panels::assets(&mut inner, st);
            }
            ui.allocate_rect(r, Sense::hover());
        };
        use crate::themes::Place;
        match layout.assets {
            Place::Right => {
                let r = egui::Panel::right("ws assets").resizable(true).default_size(kept(|p| p.assets, layout.assets_width)).size_range(180.0..=700.0).frame(glass).show(ui, |ui| assets(ui, st));
                crate::view_tools::keep_panel_size(ui.ctx(), |p| &mut p.assets, r.response.rect.width());
            }
            Place::Left => {
                let r = egui::Panel::left("ws assets left").resizable(true).default_size(kept(|p| p.assets, layout.assets_width)).size_range(180.0..=700.0).frame(glass).show(ui, |ui| assets(ui, st));
                crate::view_tools::keep_panel_size(ui.ctx(), |p| &mut p.assets, r.response.rect.width());
            }
            Place::Floating => {
                floating(ui.ctx(), "Assets", layout.assets_width, glass, |ui| assets(ui, st));
            }
        }
    }
    // The console shows itself when there's something in it (or the game is paused at a breakpoint).
    let paused = st.playing.as_ref().is_some_and(|p| p.handle.paused.is_some());
    // (Notes of the editor's own, like "stopped", don't bring it up.)
    let printed = st.logs.iter().any(|x| x.kind != gex_script::LogKind::Info);
    if l.show_console && (printed || paused) {
        if l.console_min && !paused {
            let panel = if layout.console_top { egui::Panel::top("ws console bar") } else { egui::Panel::bottom("ws console bar") };
            panel.resizable(false).exact_size(30.0).frame(console_glass).show(ui, |ui| {
                theme::panel_inside(ui, crate::themes::PanelPart::Console);
                let r = ui.interact(ui.max_rect(), ui.id().with("open"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.horizontal(|ui| {
                    theme::title(ui, "Console");
                    let errors = st.logs.iter().filter(|x| x.kind == gex_script::LogKind::Error).count();
                    if errors > 0 {
                        ui.label(egui::RichText::new(theme::count(errors, "error")).small().color(theme::bad()));
                    }
                });
                if r.clicked() {
                    l.console_min = false;
                }
            });
        } else {
            let panel = if layout.console_top { egui::Panel::top("ws console") } else { egui::Panel::bottom("ws console") };
            let shown = panel.resizable(true).default_size(130.0).frame(console_glass).show(ui, |ui| {
                theme::panel_inside(ui, crate::themes::PanelPart::Console);
                theme::title(ui, "Console");
                panels::console(ui, st);
            });
            if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| shown.response.rect.contains(p)) {
                l.console_min = true;
            }
        }
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        // Again: the Assets and Console panels above may have just opened a blueprint.
        follow_blueprint(l, st);
        // A command picked in JLB Docs' search: its page in GEX Docs.
        if let Some(name) = ui.data_mut(|d| d.remove_temp::<String>(egui::Id::new(crate::jlb_docs::OPEN_GEX_COMMAND))) {
            st.commands_show = Some(name);
            st.commands_open = true;
        }
        // The Command reference asked for (View → Commands, F1): its tab (or its window).
        if std::mem::take(&mut st.commands_open) {
            if st.commands_floating {
                crate::docks::focus(crate::docks::Pane::Commands);
            } else {
                l.open_blueprint_tab(COMMANDS_TAB);
            }
        }
        take_tab_requests(l, st);
        // Scripts asked for open in the tab that's showing (from the Commands tab: in the
        // blueprint being edited, which comes back).
        let mut tab = l.tabs.get(l.active).cloned().unwrap_or_default();
        if is_special_tab(&tab) && !st.open_requests.is_empty() {
            if let Some(b) = st.blueprint_res.clone() {
                l.open_blueprint_tab(&b);
                tab = b;
            }
        }
        for r in std::mem::take(&mut st.open_requests) {
            // Kept as a tab at the top: that tab shows.
            let key = format!("{}{}", SCRIPT_TAB, r);
            if let Some(i) = l.tabs.iter().position(|t| *t == key) {
                l.active = i;
                continue;
            }
            let list = l.scripts.entry(tab.clone()).or_default();
            if !list.contains(&r) {
                list.push(r.clone());
            }
            l.script_focus = Some(r);
        }
        let view = match l.tabs.get(l.active).cloned() {
            Some(t) if t == COMMANDS_TAB => {
                let r = ui.available_rect_before_wrap();
                ui.painter().rect_filled(r, 0.0, theme::glass_fill());
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)).id_salt("commands tab"));
                crate::tools::command_page(&mut inner, st);
                ui.allocate_rect(r, Sense::hover());
                r
            }
            // Another window kept as a tab up here: it fills the area (drawn with the windows).
            // A script kept as a tab up here: it fills the area.
            Some(t) if script_of_tab(&t).is_some() => {
                let res = script_of_tab(&t).unwrap().to_string();
                if !st.scripts.contains_key(&res) {
                    st.open_script(&res, None);
                    st.open_requests.pop();
                }
                let r = ui.available_rect_before_wrap();
                ui.painter().rect_filled(r, 0.0, theme::glass_fill());
                let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)).id_salt(("script tab", res.as_str())));
                code::script_ui(&mut inner, st, &res);
                ui.allocate_rect(r, Sense::hover());
                r
            }
            Some(t) if crate::docks::is_pane_tab(&t) => {
                let r = ui.available_rect_before_wrap();
                ui.painter().rect_filled(r, 0.0, theme::glass_fill());
                crate::docks::set_main_area(crate::docks::Pane::from_key(&t).unwrap(), r.shrink(8.0));
                ui.allocate_rect(r, Sense::hover());
                r
            }
            Some(res) => blueprint_tab(ui, l, st, &res, rs, viewport_tex),
            None => nothing_open(ui, st),
        };
        crate::docks::set_bounds(view);
        if st.playing.is_none() && !is_special_tab(&tab) {
            script_windows(ui, l, st, &tab, view);
        }
        // The blueprint's tools (Timeline, Profiler, Sprite) float over its tab only: over a
        // script or another window's tab they step aside (and come back with the blueprint).
        let on_blueprint = !tab.is_empty() && !is_special_tab(&tab) && script_of_tab(&tab).is_none() && !crate::docks::is_pane_tab(&tab);
        tool_windows(ui, l, st, on_blueprint);
        crate::panels::asset_dialogs(ui, st);
        crate::asset_store::show(ui.ctx(), st);
        crate::docks::show(ui.ctx(), crate::docks::Pane::JlbDocs, &mut st.jlb_docs_open, crate::jlb_docs::page);
        // The Command reference in a window of its own.
        if st.commands_floating {
            let mut open = true;
            crate::docks::show(ui.ctx(), crate::docks::Pane::Commands, &mut open, |ui| crate::tools::command_page(ui, st));
            st.commands_floating = open;
        }
    });
}

/// The tabs (one per open blueprint), drawn in the top bar. Drag one sideways to move it.
pub fn tab_strip(ui: &mut egui::Ui, l: &mut Layout, st: &mut EditorState) {
    take_tab_requests(l, st);
    // Windows dropped on these tabs (docks.rs) become tabs here.
    for p in crate::docks::take_to_main() {
        if p == crate::docks::Pane::Commands {
            st.commands_floating = false;
        }
        if p.tool_name().is_some_and(|n| !l.tools.iter().any(|t| t == n)) {
            l.tools.push(p.tool_name().unwrap().to_string());
        }
        l.open_blueprint_tab(&p.key());
    }
    let mut activate = None;
    // A window kept up here asked for again (from a menu): its tab shows.
    for p in crate::docks::take_wanted() {
        if let Some(i) = l.tabs.iter().position(|t| *t == p.key()) {
            activate = Some(i);
        }
    }
    let mut close = std::mem::take(&mut st.close_tab).then_some(l.active).filter(|i| *i < l.tabs.len());
    let mut started = None;
    ui.spacing_mut().item_spacing.x = 3.0;
    ui.add_space(8.0);
    let mut rects = Vec::new();
    for (i, r) in l.tabs.iter().enumerate() {
        let pane = crate::docks::Pane::from_key(r);
        let script = script_of_tab(r);
        let label = match (pane, script) {
            (Some(p), _) => p.title(),
            (_, Some(s)) => gex_core::neo::script_name(s),
            _ => { let n = r.rsplit('/').next().unwrap_or(r); n.strip_suffix(".jblueprint").or_else(|| n.strip_suffix(".jshader")).unwrap_or(n) }
        };
        let dirty = match script {
            Some(s) => st.scripts.get(s).is_some_and(|x| x.dirty()),
            None => pane.is_none() && st.is_dirty(r),
        };
        let out = theme::tab(ui, label, i == l.active, true, dirty);
        crate::docs::mark(ui, out.resp.rect, "ui:tabs");
        rects.push(out.resp.rect);
        if out.close || out.resp.middle_clicked() {
            close = Some(i);
        } else if out.resp.clicked() || out.resp.drag_started() {
            activate = Some(i);
        }
        if out.resp.drag_started() {
            started = Some(i);
            l.held_tab = Some(r.clone());
        }
    }
    let moved = theme::tab_reorder(ui, "top", &rects, started);
    let row = rects.iter().fold(egui::Rect::NOTHING, |a, r| a.union(*r));
    let free = ui.available_rect_before_wrap();
    let strip_rect = row.union(egui::Rect::from_min_max(egui::pos2(row.right(), row.top()), egui::pos2(free.right(), row.bottom())));
    // A window's tab dragged down out of the row is a window again.
    let (down, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    if !down {
        l.held_tab = None;
    }
    l.strip_rect = Some(strip_rect);
    if let (Some(held), Some(pos)) = (l.held_tab.clone(), pos) {
        // A script: back into a window of its own over the blueprint, carried along.
        if let Some(res) = script_of_tab(&held).filter(|_| pos.y > strip_rect.bottom() + 24.0).map(|s| s.to_string()) {
            l.held_tab = None;
            if let Some(i) = l.tabs.iter().position(|t| *t == held) {
                l.tabs.remove(i);
                if l.active >= i && l.active > 0 {
                    l.active -= 1;
                }
                l.active = l.active.min(l.tabs.len().saturating_sub(1));
            }
            // The blueprint tab that shows now gets it (another blueprint tab, if a window's is showing).
            if l.tabs.get(l.active).is_some_and(|t| is_special_tab(t)) {
                if let Some(i) = l.tabs.iter().position(|t| !is_special_tab(t)) {
                    l.active = i;
                }
            }
            let tab = l.tabs.get(l.active).filter(|t| !is_special_tab(t)).cloned().unwrap_or_default();
            if !tab.is_empty() && st.playing.is_none() {
                st.open_blueprint(&tab);
                l.last_blueprint = st.blueprint_res.clone();
            }
            let list = l.scripts.entry(tab).or_default();
            if !list.contains(&res) {
                list.push(res.clone());
            }
            let key = format!("own:{}", res);
            let grab = Vec2::new(40.0, 14.0);
            l.script_group.insert(res.clone(), key.clone());
            l.script_place = Some((key.clone(), pos - grab));
            l.script_drag = Some(ScriptDrag { res, from: key, grab, out: true });
            return;
        }
        if let Some(p) = crate::docks::Pane::from_key(&held).filter(|_| pos.y > strip_rect.bottom() + 24.0) {
            l.held_tab = None;
            if let Some(i) = l.tabs.iter().position(|t| *t == held) {
                l.tabs.remove(i);
                if l.active >= i && l.active > 0 {
                    l.active -= 1;
                }
                l.active = l.active.min(l.tabs.len().saturating_sub(1));
            }
            if p == crate::docks::Pane::Commands {
                st.commands_floating = true;
            }
            crate::docks::float_from_main(ui.ctx(), p);
            if let Some(r) = l.tabs.get(l.active).cloned().filter(|r| !is_special_tab(r) && st.playing.is_none()) {
                st.open_blueprint(&r);
                l.last_blueprint = st.blueprint_res.clone();
            }
            return;
        }
    }
    crate::docks::set_main(l.tabs.iter().filter_map(|t| crate::docks::Pane::from_key(t)).collect(), strip_rect);
    // A blueprint dragged here from Assets opens in a tab of its own.
    // (The strip scrolls sideways: the part of it that shows.)
    let strip = ui.max_rect().union(ui.min_rect()).intersect(ui.clip_rect());
    if let Some(res) = crate::panels::blueprint_drop(ui, strip) {
        if st.playing.is_some() {
            st.status = "stop the game to open another blueprint".into();
        } else {
            st.open_blueprint(&res);
            if let Some(r) = st.blueprint_res.clone() {
                l.open_blueprint_tab(&r);
            }
            l.last_blueprint = st.blueprint_res.clone();
            return;
        }
    }
    // Who's on which tab (working together): on top of the tabs, the showing one too.
    for (r, rect) in l.tabs.iter().zip(&rects) {
        crate::collab::tab_marks(ui, st, r, *rect);
    }
    if let Some((a, b)) = moved {
        l.tabs.swap(a, b);
        l.active = if l.active == a { b } else if l.active == b { a } else { l.active };
        activate = None;
    }
    // While playing, the game stays in its own tab (other blueprints open once it stops).
    if let (Some(i), true) = (activate, st.playing.is_some()) {
        if l.tabs.get(i) != st.blueprint_res.as_ref() && !is_special_tab(&l.tabs[i]) {
            st.status = "stop the game to switch blueprints".into();
            activate = None;
        }
    }
    if let Some(i) = activate {
        l.active = i;
        let r = l.tabs[i].clone();
        if !is_special_tab(&r) {
            st.open_blueprint(&r);
            l.last_blueprint = st.blueprint_res.clone();
        }
    }
    // A window's tab just closes (also while playing).
    if let Some(i) = close.filter(|i| is_special_tab(&l.tabs[*i])) {
        let key = l.tabs.remove(i);
        // A script's tab: what was changed in it is saved.
        if let Some(s) = script_of_tab(&key) {
            st.save_script(s);
        }
        if let Some(p) = crate::docks::Pane::from_key(&key) {
            crate::docks::close(p);
            if let Some(n) = p.tool_name() {
                l.tools.retain(|t| t != n);
            }
        }
        if l.active > i {
            l.active -= 1;
        }
        l.active = l.active.min(l.tabs.len().saturating_sub(1));
        if let Some(r) = l.tabs.get(l.active).cloned().filter(|r| !is_special_tab(r) && st.playing.is_none()) {
            st.open_blueprint(&r);
            l.last_blueprint = st.blueprint_res.clone();
        }
        return;
    }
    if let Some(i) = close.filter(|_| st.playing.is_none()) {
        let r = l.tabs.remove(i);
        // Closing a tab saves what was changed in it and in its scripts.
        if st.is_dirty(&r) {
            st.open_blueprint(&r);
            st.save_blueprint();
        }
        for sc in l.scripts.remove(&r).unwrap_or_default() {
            st.save_script(&sc);
        }
        st.close_blueprint_res(&r);
        if l.active > i {
            l.active -= 1;
        }
        l.active = l.active.min(l.tabs.len().saturating_sub(1));
        // (Landing on the Commands tab, the blueprint being edited is another open one.)
        let next = l.tabs.get(l.active).filter(|t| !is_special_tab(t)).or_else(|| l.tabs.iter().find(|t| !is_special_tab(t))).cloned();
        if let Some(r) = next {
            st.open_blueprint(&r);
        }
        l.last_blueprint = st.blueprint_res.clone();
    }
}

/// No blueprint is open: says how to get one. Gives the area back (windows float over it).
fn nothing_open(ui: &mut egui::Ui, st: &mut EditorState) -> egui::Rect {
    let rect = ui.available_rect_before_wrap();
    ui.painter().add(crate::effects::paint(ui.ctx(), crate::effects::Kind::Start, crate::effects::surf(rect, 0.0, 0), theme::vgradient(rect, crate::themes::palette().start_top.c(), crate::themes::palette().start_bottom.c())));
    let has_any = st.project.res_to_path(&st.project.config.main_blueprint).is_some_and(|p| p.fs_is_file());
    let r = egui::Rect::from_center_size(rect.center(), Vec2::new(380.0, 80.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Center)));
    if has_any {
        c.label(RichText::new("Double-click a blueprint in Assets to open it.").color(theme::text_dim()));
    } else if st.playing.is_none() {
        c.label(RichText::new("This project is empty. Start with a blueprint:").color(theme::text_dim()));
        c.add_space(6.0);
        c.horizontal(|ui| {
            ui.add_space(96.0);
            for (label, k) in [("New 2D blueprint", gex_core::ObjectKind::Object2D), ("New 3D blueprint", gex_core::ObjectKind::Object3D)] {
                if ui.button(label).clicked() {
                    st.new_blueprint_file("res://", k);
                }
            }
        });
    }
    ui.allocate_rect(rect, Sense::hover());
    rect
}

/// A blueprint's tab: its objects and their properties on the left, the view in the middle.
/// Gives the view's area back.
fn blueprint_tab(ui: &mut egui::Ui, l: &mut Layout, st: &mut EditorState, res: &str, rs: Option<&egui_wgpu::RenderState>, viewport_tex: &mut Option<egui::TextureId>) -> egui::Rect {
    if st.blueprint_res.as_deref() != Some(res) && st.playing.is_none() {
        st.open_blueprint(res);
        l.last_blueprint = st.blueprint_res.clone();
    }
    let glass = egui::Frame::new().fill(theme::glass_fill()).stroke(theme::glass_edge()).inner_margin(6.0).surface(egui::epaint::surface::PANEL);
    let layout = crate::themes::current().layout.clone();
    let view_frame = glass.surface(0);
    let glass = theme::panel_frame(glass, crate::themes::PanelPart::Blueprint);
    let props = theme::panel_frame(egui::Frame::NONE, crate::themes::PanelPart::Properties);
    let side_ui = |ui: &mut egui::Ui, st: &mut EditorState| {
        // (Kept from covering the object list when the column gets shorter, as when the
        // console opens.)
        let room = ui.available_height();
        let shown = (if layout.properties_above { egui::Panel::top("blueprint tab inspector") } else { egui::Panel::bottom("blueprint tab inspector") }).resizable(true).default_size(kept(|p| p.inspector, room * 0.5)).size_range(80.0..=(room - 90.0).max(80.0)).frame(props.inner_margin(if layout.properties_above { egui::Margin { bottom: 6, ..Default::default() } } else { egui::Margin { top: 6, ..Default::default() } })).show(ui, |ui| {
            theme::panel_inside(ui, crate::themes::PanelPart::Properties);
            let id = egui::Id::new("blueprint tab side events");
            let mut page: usize = ui.data(|d| d.get_temp(id).unwrap_or(0));
            theme::tab_row(ui, &["Properties", "Events"], &mut page);
            ui.data_mut(|d| d.insert_temp(id, page));
            let ev = page == 1;
            // Each object's properties keep their own scroll (kept with the project).
            let key = (!ev && st.playing.is_none()).then(|| st.selected.filter(|i| st.tree.contains(*i)).map(|i| panels::inspector_key(st, i))).flatten();
            if ev {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| panels::events(ui, st));
            } else {
                let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("inspector scroll", key.clone()));
                if let Some(k) = &key {
                    let dir = st.project.dir.clone();
                    if let Some(y) = st.inspector_mem.for_project(&dir).scroll_to_restore(k) {
                        sa = sa.vertical_scroll_offset(y);
                    }
                }
                let out = sa.show(ui, |ui| panels::inspector(ui, st));
                if let Some(k) = &key {
                    let now = ui.input(|i| i.time);
                    st.inspector_mem.set_scroll(k, out.state.offset.y, now);
                }
            }
            if key.is_none() {
                st.inspector_mem.none_shown();
            }
        });
        crate::view_tools::keep_panel_size(ui.ctx(), |p| &mut p.inspector, shown.response.rect.height());
        theme::panel_inside(ui, crate::themes::PanelPart::Blueprint);
        theme::title(ui, "Blueprint");
        panels::hierarchy(ui, st);
        };
    use crate::themes::Place;
    let side_rect = match layout.blueprint {
        Place::Left => egui::Panel::left("blueprint tab side").resizable(true).default_size(kept(|p| p.side, layout.blueprint_width)).frame(glass).show(ui, |ui| side_ui(ui, st)).response.rect,
        Place::Right => egui::Panel::right("blueprint tab side right").resizable(true).default_size(kept(|p| p.side, layout.blueprint_width)).frame(glass).show(ui, |ui| side_ui(ui, st)).response.rect,
        Place::Floating => floating(ui.ctx(), "Blueprint", layout.blueprint_width, glass, |ui| side_ui(ui, st)).unwrap_or(egui::Rect::from_min_size(ui.max_rect().left_bottom(), Vec2::new(layout.blueprint_width, 0.0))),
    };
    if layout.blueprint != Place::Floating {
        crate::view_tools::keep_panel_size(ui.ctx(), |p| &mut p.side, side_rect.width());
    }
    // Messages (bottom left) take the width of this column.
    crate::app::status_column(ui.ctx(), side_rect);
    // (Not a themed panel: the view covers it.)
    egui::CentralPanel::default().frame(view_frame).show(ui, |ui| viewport::viewport(ui, st, rs, viewport_tex)).response.rect
}

/// A panel the theme puts in a window of its own (moved and sized freely). Gives its area.
fn floating(ctx: &egui::Context, title: &str, width: f32, frame: egui::Frame, add: impl FnOnce(&mut egui::Ui)) -> Option<egui::Rect> {
    let frame = frame.fill(crate::themes::palette().window.c()).surface(egui::epaint::surface::WINDOW).shadow(ctx.global_style().visuals.window_shadow);
    egui::Window::new(title)
        .id(egui::Id::new(("gex floating panel", title)))
        .frame(frame)
        .default_width(width)
        .default_height(520.0)
        .default_pos(ctx.content_rect().left_top() + Vec2::new(24.0, 90.0))
        .resizable(true)
        .collapsible(true)
        .show(ctx, |ui| add(ui))
        .map(|r| r.response.rect)
}

/// The Timeline, the Profiler and the Sprite panel: windows (see docks.rs).
fn tool_windows(ui: &mut egui::Ui, l: &mut Layout, st: &mut EditorState, on_blueprint: bool) {
    let ctx = ui.ctx().clone();
    let mut close = Vec::new();
    let main = crate::docks::main_panes();
    for name in l.tools.clone() {
        let Some(pane) = crate::docks::Pane::tool(&name) else { continue };
        // (Kept as a tab at the top, it shows when its tab does.)
        if !on_blueprint && !main.contains(&pane) {
            crate::docks::keep_hidden(pane);
            continue;
        }
        // The Sprite panel steps aside while the game runs (it edits the blueprint).
        if pane == crate::docks::Pane::Sprite && st.playing.is_some() {
            continue;
        }
        let mut open = true;
        crate::docks::show(&ctx, pane, &mut open, |ui| match pane {
            crate::docks::Pane::Timeline => crate::timeline::timeline(ui, st),
            crate::docks::Pane::Sprite => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| crate::sprites::panel(ui, st));
            }
            _ => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| crate::tools::profiler(ui, st));
            }
        });
        if !open {
            close.push(name);
        }
    }
    l.tools.retain(|t| !close.contains(t));
}

/// The scripts open in a tab: small windows floating over the view, one per object (its
/// scripts are tabs in it), each wired to where its object is.
fn script_windows(ui: &mut egui::Ui, l: &mut Layout, st: &mut EditorState, tab: &str, view: egui::Rect) {
    if l.scripts.get(tab).is_none_or(|v| v.is_empty()) {
        l.script_focus = None;
        return;
    }
    let focus = l.script_focus.take();
    let list = l.scripts.entry(tab.to_string()).or_default();
    // Scripts remembered from last time are loaded again; those whose file is gone close.
    list.retain(|r| st.scripts.contains_key(r) || st.project.res_to_path(r).is_some_and(|p| p.fs_is_file()));
    for r in list.iter() {
        if !st.scripts.contains_key(r) {
            st.open_script(r, None);
            st.open_requests.pop();
        }
    }
    let ctx = ui.ctx().clone();
    let wires = ui.painter().with_clip_rect(view);
    // One window per object: its scripts are tabs in it. (A script no object here has gets
    // a window of its own.)
    let mut owner: std::collections::HashMap<&str, gex_core::ObjectId> = Default::default();
    for (id, n) in st.tree.objects.iter() {
        for sc in &n.scripts {
            owner.entry(sc.as_str()).or_insert(id);
        }
    }
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, res) in list.iter().enumerate() {
        let key = l.script_group.get(res).cloned().unwrap_or_else(|| owner.get(res.as_str()).map(|o| format!("{:?}", o)).unwrap_or_else(|| res.clone()));
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1.push(i),
            None => groups.push((key, vec![i])),
        }
    }
    drop(owner);
    let mut close = None;
    let mut swap = None;
    let mut strips: Vec<(String, egui::Rect, usize)> = Vec::new();
    let carried = l.script_drag.as_ref().is_some_and(|d| d.out);
    // Where windows already are (to put new ones beside them, not on top), and where the
    // objects are (not to cover them).
    let mut taken: Vec<egui::Rect> = groups.iter().filter_map(|(key, _)| ctx.memory(|m| m.area_rect(egui::Id::new(("blueprint script", key))))).collect();
    let marks: Vec<Pos2> = st.view_anchors.values().map(|a| Pos2::new(a[0], a[1])).collect();
    for (gi, (key, members)) in groups.iter().enumerate() {
        let at_id = egui::Id::new(("blueprint script at", key));
        let mut showing: String = ctx.data(|d| d.get_temp(at_id)).filter(|r| members.iter().any(|i| list[*i] == *r)).unwrap_or_else(|| list[members[0]].clone());
        let wanted = focus.as_ref().filter(|f| members.iter().any(|i| list[*i] == **f));
        if let Some(f) = wanted {
            showing = f.clone();
        }
        let frame = egui::Frame::new().fill(crate::themes::palette().window.c()).stroke(Stroke::new(theme::edge_width(), theme::gray())).inner_margin(6.0).surface(egui::epaint::surface::WINDOW);
        // A new window is as big as its script needs (within the view), and opens beside
        // its object.
        let text = st.scripts.get(&showing).map(|s| s.text.as_str()).unwrap_or("");
        let cols = text.lines().map(|x| x.replace('\t', "    ").chars().count()).max().unwrap_or(0) as f32;
        let rows = text.lines().count().max(6) as f32 + 2.0;
        let size = Vec2::new((cols * 8.5 + 110.0).clamp(380.0, (view.width() - 24.0).max(380.0)), (rows * 17.5 + 78.0).clamp(200.0, (view.height() - 24.0).max(200.0)));
        // The Sprite editor wants room for its canvas, whatever its file's text is like.
        let size = if crate::pixel::is_pixel(&showing) { Vec2::new((view.width() - 24.0).clamp(380.0, 1000.0), (view.height() - 24.0).max(200.0)) } else { size };
        let k = (gi % 6) as f32 * 26.0;
        let win_id = egui::Id::new(("blueprint script", key));
        let new = ctx.memory(|m| m.area_rect(win_id)).is_none();
        let fit = |p: Pos2| Pos2::new(p.x.clamp(view.left(), (view.right() - size.x).max(view.left())), p.y.clamp(view.top(), (view.bottom() - size.y).max(view.top())));
        let pos = match members.iter().find_map(|i| st.view_anchors.get(&list[*i])) {
            // Beside its object: right, left, below or above, whichever covers the least of the
            // other windows and objects.
            Some(a) => {
                let a = Pos2::new(a[0], a[1]);
                let tries = [
                    Pos2::new(a.x + 70.0, a.y - 30.0),
                    Pos2::new(a.x - 70.0 - size.x, a.y - 30.0),
                    Pos2::new(a.x - size.x / 2.0, a.y + 60.0),
                    Pos2::new(a.x - size.x / 2.0, a.y - 60.0 - size.y),
                ];
                let cost = |p: Pos2| {
                    let r = egui::Rect::from_min_size(p, size);
                    let over: f32 = taken.iter().map(|t| t.intersect(r)).filter(|i| i.is_positive()).map(|i| i.area()).sum();
                    let covers = marks.iter().filter(|m| r.expand(12.0).contains(**m)).count() as f32;
                    over + covers * 1e6
                };
                tries.into_iter().map(fit).min_by(|p, q| cost(*p).total_cmp(&cost(*q))).unwrap()
            }
            None => fit(Pos2::new(view.right() - size.x - 20.0 - k, view.top() + 130.0 + k)),
        };
        if new {
            taken.push(egui::Rect::from_min_size(pos, size));
        }
        let mut window = egui::Window::new(key.as_str());
        if let Some((_, p)) = l.script_place.as_ref().filter(|(k, _)| k == key) {
            window = window.current_pos(*p);
        }
        let shown = window
            .id(win_id)
            .title_bar(false)
            .frame(frame)
            .resizable(true)
            .default_pos(pos)
            .default_size(size)
            .min_size([240.0, 140.0])
            .constrain_to(view)
            .show(&ctx, |ui| {
                egui::ScrollArea::horizontal().id_salt("tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (mut rects, mut started) = (Vec::new(), None);
                        for (n, i) in members.iter().enumerate() {
                            let res = &list[*i];
                            let dirty = st.scripts.get(res).is_some_and(|s| s.dirty());
                            let out = theme::tab(ui, gex_core::neo::script_name(res), *res == showing, true, dirty);
                            let out = crate::theme::TabOut { resp: out.resp.on_hover_text(res.trim_start_matches("res://")), close: out.close };
                            rects.push(out.resp.rect);
                            if out.close || out.resp.middle_clicked() {
                                close = Some(*i);
                            } else if out.resp.clicked() || out.resp.drag_started() {
                                showing = res.clone();
                            }
                            if out.resp.drag_started() {
                                started = Some(n);
                                let at = ui.ctx().memory(|m| m.area_rect(win_id)).map(|r| r.min).unwrap_or(Pos2::ZERO);
                                let grab = ui.input(|i| i.pointer.press_origin()).map(|o| o - at).unwrap_or(Vec2::new(40.0, 14.0));
                                l.script_drag = Some(ScriptDrag { res: res.clone(), from: key.clone(), grab, out: false });
                            }
                        }
                        let row = rects.iter().fold(egui::Rect::NOTHING, |a, r| a.union(*r));
                        let free = ui.available_rect_before_wrap();
                        strips.push((key.clone(), row.union(egui::Rect::from_min_max(Pos2::new(row.right(), row.top()), Pos2::new(free.right().max(row.right()), row.bottom()))), members.len()));
                        let moved = theme::tab_reorder(ui, key.as_str(), &rects, started).filter(|_| !carried);
                        for (i, rect) in members.iter().zip(&rects) {
                            crate::collab::tab_marks(ui, st, &list[*i], *rect);
                        }
                        if let Some((a, b)) = moved {
                            swap = Some((members[a], members[b]));
                        }
                    });
                });
                code::script_ui(ui, st, &showing);
            });
        ctx.data_mut(|d| d.insert_temp(at_id, showing.clone()));
        let Some(shown) = shown else { continue };
        if wanted.is_some() {
            ctx.move_to_top(shown.response.layer_id);
        }
        let r = shown.response.rect;
        // The wire to the object.
        if let Some(a) = members.iter().find_map(|i| st.view_anchors.get(&list[*i])) {
            let from = Pos2::new(a[0], a[1]);
            // Into the side facing the object: left or right when it's beside the window, the
            // top or bottom edge when it's above or below it.
            let (to, out) = if from.x < r.left() {
                (Pos2::new(r.left(), r.top() + 14.0), Vec2::X)
            } else if from.x > r.right() {
                (Pos2::new(r.right(), r.top() + 14.0), -Vec2::X)
            } else if from.y < r.top() {
                (Pos2::new(from.x.clamp(r.left() + 20.0, r.right() - 20.0), r.top()), Vec2::Y)
            } else {
                (Pos2::new(from.x.clamp(r.left() + 20.0, r.right() - 20.0), r.bottom()), -Vec2::Y)
            };
            let reach = if out.x != 0.0 { (to.x - from.x).abs() } else { (to.y - from.y).abs() };
            let bend = out * (reach * 0.5).max(30.0);
            if !r.contains(from) {
                wires.add(egui::epaint::CubicBezierShape::from_points_stroke([from, from + bend, to - bend, to], false, Color32::TRANSPARENT, Stroke::new(1.5, Color32::from_gray(0x90))));
                wires.circle_filled(from, 3.0, Color32::from_gray(0x90));
            }
        }
    }
    if let Some((a, b)) = swap {
        list.swap(a, b);
    }
    if let Some(i) = close {
        st.save_script(&list[i]);
        let r = list.remove(i);
        l.script_group.remove(&r);
    }
    script_drags(&ctx, l, tab, &strips);
}

/// A script's tab dragged out of its window's row: onto another script window's row it joins
/// that window, onto the tabs at the top it fills the whole area, and anywhere else it gets a
/// window of its own (a window with one script just moves along).
fn script_drags(ctx: &egui::Context, l: &mut Layout, tab: &str, strips: &[(String, egui::Rect, usize)]) {
    let Some(d) = l.script_drag.clone() else { return };
    let (pos, down) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
    let Some(pos) = pos else { return };
    let Some((_, own, count)) = strips.iter().find(|(k, _, _)| *k == d.from).cloned() else {
        if !down {
            l.script_drag = None;
            l.script_place = None;
        }
        return;
    };
    let mut d = d;
    if !d.out && !own.expand2(Vec2::new(40.0, 14.0)).contains(pos) {
        d.out = true;
    }
    let target = strips.iter().find(|(k, r, _)| *k != d.from && r.contains(pos)).map(|(k, r, _)| (k.clone(), *r));
    let on_top = l.strip_rect.filter(|r| r.contains(pos));
    if down {
        if d.out {
            if count == 1 {
                l.script_place = Some((d.from.clone(), pos - d.grab));
            } else {
                l.script_place = None;
                egui::Area::new(egui::Id::new("script ghost")).order(egui::Order::Tooltip).fixed_pos(pos - Vec2::new(40.0, 12.0)).interactable(false).show(ctx, |ui| {
                    ui.set_opacity(0.85);
                    theme::tab(ui, gex_core::neo::script_name(&d.res), true, false, false);
                    theme::flush_active_tab(ui);
                });
            }
            if let Some(r) = target.as_ref().map(|t| t.1).or(on_top) {
                ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("script hint"))).rect_stroke(r.expand(2.0), 0.0, Stroke::new(2.0, theme::accent()), egui::StrokeKind::Outside);
            }
            ctx.request_repaint();
        }
        l.script_drag = Some(d);
        return;
    }
    // Let go of.
    l.script_drag = None;
    l.script_place = None;
    if !d.out {
        return;
    }
    if let Some((k, _)) = target {
        l.script_group.insert(d.res.clone(), k);
    } else if on_top.is_some() {
        if let Some(list) = l.scripts.get_mut(tab) {
            list.retain(|r| *r != d.res);
        }
        l.script_group.remove(&d.res);
        l.open_blueprint_tab(&format!("{}{}", SCRIPT_TAB, d.res));
    } else if count > 1 {
        let key = format!("own:{}", d.res);
        l.script_group.insert(d.res.clone(), key.clone());
        l.script_place = Some((key, pos - Vec2::new(40.0, 14.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_scripts_follow_renames_and_save() {
        let dir = std::env::temp_dir().join(format!("gex-layout-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        let mut l = Layout::default();
        l.open_blueprint_tab("res://blueprints/main.jblueprint");
        l.open_blueprint_tab("res://blueprints/coin.jblueprint");
        l.open_blueprint_tab("res://blueprints/main.jblueprint");
        assert_eq!((l.tabs.len(), l.active), (2, 0));
        l.scripts.insert("res://blueprints/coin.jblueprint".into(), vec!["res://scripts/player.jlb".into()]);
        st.rename_asset("res://blueprints/coin.jblueprint", "gem.jblueprint").unwrap();
        follow_files(&mut l, &st);
        assert_eq!(l.tabs[1], "res://blueprints/gem.jblueprint");
        assert!(l.scripts.contains_key("res://blueprints/gem.jblueprint"));
        l.save(&dir);
        let back = Layout::load(&dir);
        assert_eq!(back.tabs, l.tabs);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
