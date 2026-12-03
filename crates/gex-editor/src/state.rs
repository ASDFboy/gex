//! Everything the editor knows: the open project, the blueprint being edited, selection,
//! undo history, open scripts, the running game.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use gex_assets::Vfs;
use gex_core::project::Project;
use gex_core::render::RenderList;
use gex_core::{blueprint, ObjectId, BlueprintTree};
use gex_render::{EditorCamera2D, EditorCamera3D, Renderer};
use gex_script::thread::{FromGame, GameHandle};
use gex_script::{LogKind, LogLine};

pub struct Script {
    pub res: String,
    pub text: String,
    pub saved: String,
    /// Syntax problems from the last check: (line, message).
    pub problems: Vec<(usize, String)>,
    pub checked_text: String,
    /// A line to scroll to and put the cursor on next frame.
    pub goto_line: Option<usize>,
    pub vim: crate::vim::Vim,
    /// The find/replace bar, when open: (find, replace).
    pub find: Option<(String, String)>,
}

/// The console keeps the newest lines: a game printing every frame mustn't grow it forever.
fn trim_logs(logs: &mut Vec<LogLine>) {
    const KEEP: usize = 5000;
    if logs.len() > KEEP * 2 {
        logs.drain(..logs.len() - KEEP);
    }
}

impl Script {
    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }
}

/// A file change made in the editor that can be undone.
pub enum FileOp {
    Renamed { old: String, new: String },
    /// Moved to the project's .trash folder.
    /// `fixed`: blueprint files that used it and were changed, as they were before.
    /// `open`: open blueprints it was taken out of, with how deep their undo history was after.
    Trashed { res: String, at: PathBuf, fixed: Vec<(PathBuf, String)>, open: Vec<(String, usize)> },
    /// New files (imported or made).
    Created(Vec<String>),
}

impl FileOp {
    pub fn describe(&self) -> String {
        let short = |r: &str| r.rsplit('/').next().unwrap_or(r).to_string();
        match self {
            FileOp::Renamed { old, new } => format!("rename {} → {}", short(old), short(new)),
            FileOp::Trashed { res, .. } => format!("delete {}", short(res)),
            FileOp::Created(l) if l.len() == 1 => format!("make {}", short(&l[0])),
            FileOp::Created(l) => format!("import {} files", l.len()),
        }
    }
}

pub struct Playing {
    pub handle: GameHandle,
    /// When the profiler was last shown (it asks the game to time every event).
    pub profiled: Option<Instant>,
    pub list: RenderList,
    pub tree: BlueprintTree,
    pub last: Instant,
    pub keys: HashSet<String>,
    /// Keys pressed since the last frame request (so a quick tap isn't missed).
    pub taps: HashSet<String>,
    pub wheel: f32,
    pub ui_events: Vec<gex_script::UiEvent>,
    pub axes: std::collections::HashMap<String, f32>,
    pub mouse: [f32; 2],
    pub buttons: HashSet<String>,
    /// The viewport shows the game's own camera (else the editor camera, to look around).
    pub game_camera: bool,
    /// The blueprint the game is in now (it may have moved on from the one it started in).
    pub blueprint: String,
    /// Just started: the view takes the keyboard so the game can be played straight away.
    pub focus_view: bool,
    /// Raw mouse movement since the last frame request.
    pub mouse_delta: [f32; 2],
    /// The last few seconds of frames: (time between frames, where the game's time went).
    pub stats: std::collections::VecDeque<(f32, gex_script::world::FrameStats)>,
    pub last_frame: Instant,
    /// Slow frames, written down (see hitch.rs), and the game step that arrived this frame.
    pub hitch: crate::hitch::HitchLog,
    pub step: Option<gex_script::world::FrameStats>,
    /// The mouse is held for the game (MOUSE_LOCK), or Escape let it go for now.
    pub locked: bool,
    pub lock_suspended: bool,
}

/// What dragging a selected object does in the blueprint view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Move,
    Rotate,
    Scale,
}

/// A blueprint that's open but not the one being edited right now.
pub struct BlueprintDoc {
    pub tree: BlueprintTree,
    pub blueprint_res: Option<String>,
    pub blueprint_saved: String,
    pub selected: Option<ObjectId>,
    pub undo: Vec<BlueprintTree>,
    pub redo: Vec<BlueprintTree>,
    pub mode_3d: bool,
    pub cam2: EditorCamera2D,
    pub cam3: EditorCamera3D,
}

pub struct EditorState {
    pub project: Project,
    pub vfs: Vfs,
    pub tree: BlueprintTree,
    pub blueprint_res: Option<String>,
    pub blueprint_saved: String,
    pub selected: Option<ObjectId>,
    /// Every selected object (`selected` is the main one, shown in the inspector).
    pub selection: Vec<ObjectId>,
    /// Other open blueprints (the one being edited is in the fields above).
    pub docs: Vec<BlueprintDoc>,
    pub tool: Tool,
    pub undo: Vec<BlueprintTree>,
    pub redo: Vec<BlueprintTree>,
    last_change: Option<(String, Instant)>,
    pub logs: Vec<LogLine>,
    pub scripts: HashMap<String, Script>,
    /// Scripts the dock should open as tabs.
    pub open_requests: Vec<String>,
    /// Scripts (and other sheets) asked for as tabs at the top rather than windows.
    pub tab_requests: Vec<String>,
    /// What the Properties panel remembers per object (folded sections, scroll).
    pub inspector_mem: crate::inspector_mem::Mem,
    pub playing: Option<Playing>,
    /// The game built and running in a window of its own (the Build button).
    pub build: Option<Build>,
    /// The blueprint to go back to when the game stops (F5 ran it from the main blueprint).
    pub return_to: Option<String>,
    /// Where the object each script belongs to is in the blueprint view (script → screen
    /// point), for the wires of the script windows.
    pub view_anchors: std::collections::HashMap<String, [f32; 2]>,
    pub renderer: Option<Renderer>,
    pub mode_3d: bool,
    pub cam2: EditorCamera2D,
    pub cam3: EditorCamera3D,
    pub show_grid: bool,
    /// Snap steps while dragging: move in 2D (pixels), move and scale in 3D (meters), turn (degrees). 0 is off.
    pub snap2: f32,
    pub snap3: f32,
    pub snap_angle: f32,
    pub show_colliders: bool,
    /// Painting tiles into the selected TileMap2D with this tile (-1 erases).
    pub tile_brush: Option<i32>,
    /// Textures for UI Image objects and tile palettes.
    pub ui_images: std::collections::HashMap<String, eframe::egui::TextureHandle>,
    /// The 2D camera has been fitted to the game window once.
    pub cam_fitted: bool,
    pub asset_dir: String,
    /// Highlight colors of files and folders in the Assets panel (path → "#rrggbb"). Only
    /// for looks; kept in the project's .gex folder.
    pub asset_colors: std::collections::BTreeMap<String, String>,
    pub asset_selected: Option<String>,
    pub show_settings: bool,
    pub show_export: bool,
    pub status: String,
    /// What Edit → Copy (or Ctrl+C) copied last, for Edit → Paste.
    pub clipboard: String,
    /// The object being renamed in the Blueprint panel (F2, or double-click).
    pub renaming: Option<ObjectId>,
    /// Breakpoints by script (res:// path) → line numbers.
    pub breakpoints: HashMap<String, std::collections::BTreeSet<usize>>,
    /// Shared with the running game, which checks it as it runs.
    pub game_breakpoints: std::sync::Arc<gex_script::thread::Breakpoints>,
    /// Vim keys in the script editor.
    pub vim_enabled: bool,
    /// Particles2D previews in the blueprint view (not while playing).
    pub preview_particles: HashMap<ObjectId, gex_script::particles::Emitter>,
    pub preview_particles_3d: HashMap<ObjectId, gex_script::particles::Emitter3>,
    pub particle_clock: Instant,
    pub search: crate::tools::Search,
    /// The Command reference window is open (View → Commands, F1), and a command to show in it.
    pub commands_open: bool,
    /// The Command reference is in a window of its own (not a tab at the top).
    pub commands_floating: bool,
    /// The JLB Docs window (or tab) is open.
    pub jlb_docs_open: bool,
    pub commands_show: Option<String>,
    pub timeline: crate::timeline::TimelineState,
    /// Breakpoint conditions: (script, line) → expression.
    pub bp_conditions: HashMap<(String, usize), String>,
    /// A breakpoint condition being edited: (script, line, text).
    pub bp_edit: Option<(String, usize, String)>,
    /// Expressions the debugger shows whenever the game stops.
    pub watches: Vec<String>,
    pub watch_input: String,
    pub previews: crate::preview::Previews,
    /// Pictures' own sprite settings (`<picture>.sprite`) and sizes, as looked up.
    pub picture_meta: std::cell::RefCell<std::collections::HashMap<String, Option<(std::rc::Rc<gex_core::render::PictureSettings>, [u32; 2])>>>,
    pub any_picture_meta: std::cell::Cell<Option<bool>>,
    /// Fonts for measuring text (clicking labels in the view).
    pub fonts: std::cell::RefCell<gex_assets::text::Fonts>,
    /// When open files were last compared with the disk (see check_outside_changes), and what
    /// each open blueprint file held then.
    pub outside_checked: Option<Instant>,
    pub outside_seen: std::collections::HashMap<String, u64>,
    /// Pictures the editor shows, with their size and change time when last looked at: one
    /// changed by another program (a paint program) is loaded again.
    pub picture_stamps: std::collections::HashMap<String, Option<(u64, u128)>>,
    /// File changes made in the Assets panel, newest last, for "Undo file change".
    pub file_undo: Vec<FileOp>,
    /// Something asked for the Timeline panel to be shown.
    pub open_timeline: bool,
    /// The Sprite panel was asked for (Properties of a sprite).
    pub open_sprite: bool,
    /// Something asked for the command line to open (":" in Vim normal mode).
    pub open_command: bool,
    /// Working on the project together with others (File → Work together).
    pub collab: Option<crate::collab::Session>,
}

impl EditorState {
    pub fn new(project: Project) -> EditorState {
        let vfs = Vfs::new(&project.dir, &project.config);
        let mut st = EditorState {
            project,
            vfs,
            tree: BlueprintTree::new(),
            blueprint_res: None,
            blueprint_saved: String::new(),
            selected: None,
            selection: Vec::new(),
            docs: Vec::new(),
            tool: Tool::Move,
            snap2: 0.0,
            snap3: 0.0,
            snap_angle: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_change: None,
            logs: Vec::new(),
            scripts: HashMap::new(),
            open_requests: Vec::new(),
            tab_requests: Vec::new(),
            inspector_mem: Default::default(),
            playing: None,
            build: None,
            return_to: None,
            view_anchors: Default::default(),
            renderer: None,
            mode_3d: false,
            cam2: EditorCamera2D::default(),
            cam3: EditorCamera3D::default(),
            show_grid: true,
            show_colliders: true,
            tile_brush: None,
            ui_images: Default::default(),
            cam_fitted: false,
            asset_dir: "res://".into(),
            asset_colors: Default::default(),
            asset_selected: None,
            show_settings: false,
            show_export: false,
            status: String::new(),
            clipboard: String::new(),
            renaming: None,
            breakpoints: HashMap::new(),
            game_breakpoints: Default::default(),
            preview_particles: HashMap::new(),
            preview_particles_3d: HashMap::new(),
            timeline: Default::default(),
            bp_conditions: HashMap::new(),
            bp_edit: None,
            watches: Vec::new(),
            watch_input: String::new(),
            previews: Default::default(),
            picture_meta: Default::default(),
            any_picture_meta: Default::default(),
            fonts: Default::default(),
            outside_checked: None,
            outside_seen: Default::default(),
            picture_stamps: Default::default(),
            file_undo: Vec::new(),
            open_timeline: false,
            open_sprite: false,
            search: Default::default(),
            commands_open: false,
            commands_floating: false,
            jlb_docs_open: false,
            commands_show: None,
            particle_clock: Instant::now(),
            vim_enabled: std::fs::read_to_string(config_dir().join("vim")).map(|s| s.trim() == "on").unwrap_or(false),
            open_command: false,
            collab: None,
        };
        for w in st.vfs.warnings() {
            st.log(LogKind::Error, w);
        }
        let main = st.project.config.main_blueprint.clone();
        if st.project.res_to_path(&main).is_some_and(|p| p.is_file()) {
            st.open_blueprint(&main);
        } else {
            st.tree.add(None, gex_core::Object::new("Root", gex_core::ObjectKind::Object2D));
        }
        st
    }

    pub fn log(&mut self, kind: LogKind, text: impl Into<String>) {
        self.logs.push(LogLine { kind, text: text.into(), file: None, line: 0 });
        trim_logs(&mut self.logs);
    }


    pub fn reader(&self) -> impl Fn(&str) -> Result<String, String> + '_ {
        move |p: &str| self.project.read_text(p)
    }

    /// How big text is drawn, in game pixels (laid out as a Label2D draws it).
    pub fn text_size(&self, text: &str, size: f32, font: &str, wrap: f32) -> [f32; 2] {
        let style = gex_assets::text::Style { font, size, scale: 1.0, color: [255; 4], align: 0.0, wrap, outline: 0.0, outline_color: [0; 4] };
        gex_assets::text::measure(&mut self.fonts.borrow_mut(), &self.vfs, text, &style, &mut Vec::new())
    }

    /// A picture's own sprite settings and size, when it has settings.
    pub fn picture_meta(&self, path: &str) -> Option<(std::rc::Rc<gex_core::render::PictureSettings>, [u32; 2])> {
        if path.is_empty() || path.starts_with('@') {
            return None;
        }
        let any = self.any_picture_meta.get().unwrap_or_else(|| {
            let a = self.vfs.has_picture_settings();
            self.any_picture_meta.set(Some(a));
            a
        });
        if !any {
            return None;
        }
        self.picture_meta
            .borrow_mut()
            .entry(path.to_string())
            .or_insert_with(|| {
                let p = gex_core::render::PictureSettings::parse(&self.vfs.read_text(&gex_core::render::PictureSettings::file_for(path)).ok()?)?;
                let size = gex_assets::image_size(&self.vfs, path).ok()?;
                Some((std::rc::Rc::new(p), size))
            })
            .clone()
    }

    /// A Sprite2D just given a picture is sized to it (one frame of it, when the picture has
    /// its own sprite settings).
    pub fn size_to_picture(&mut self, id: gex_core::ObjectId) {
        let Some(n) = self.tree.objects.get(id).filter(|n| n.kind == gex_core::ObjectKind::Sprite2D) else { return };
        let path = n.text("texture").to_string();
        let size = match self.picture_meta(&path) {
            Some((m, s)) => m.frame_size(s),
            None => match gex_assets::image_size(&self.vfs, &path) {
                Ok([w, h]) => gex_core::glam::Vec2::new(w as f32, h as f32),
                Err(_) => return,
            },
        };
        let n = &mut self.tree.objects[id];
        n.props.insert("width".into(), gex_core::Variant::Num(size.x as f64));
        n.props.insert("height".into(), gex_core::Variant::Num(size.y as f64));
    }

    pub fn forget_picture_meta(&self, path: &str) {
        let mut m = self.picture_meta.borrow_mut();
        m.remove(path);
        if let Some(p) = path.strip_suffix(".sprite") {
            m.remove(p);
            self.any_picture_meta.set(None);
        }
    }

    pub fn remount(&mut self) {
        self.vfs = Vfs::new(&self.project.dir, &self.project.config);
        if let Some(r) = &mut self.renderer {
            r.reload_textures();
        }
        for w in self.vfs.warnings() {
            self.log(LogKind::Error, w);
        }
    }

    // ---------- blueprints ----------

    /// Opens a blueprint in its own tab (or switches to it if it's open).
    pub fn open_blueprint(&mut self, res: &str) {
        if self.blueprint_res.as_deref() == Some(res) {
            return;
        }
        if let Some(i) = self.docs.iter().position(|d| d.blueprint_res.as_deref() == Some(res)) {
            self.switch_blueprint(i);
            return;
        }
        if self.blueprint_res.is_some() || self.tree.objects.len() > 1 {
            let doc = self.take_doc();
            self.docs.push(doc);
        }
        self.load_blueprint(res);
    }

    fn take_doc(&mut self) -> BlueprintDoc {
        self.preview_particles.clear();
        self.preview_particles_3d.clear();
        BlueprintDoc {
            tree: std::mem::take(&mut self.tree),
            blueprint_res: self.blueprint_res.take(),
            blueprint_saved: std::mem::take(&mut self.blueprint_saved),
            selected: self.selected.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            mode_3d: self.mode_3d,
            cam2: self.cam2,
            cam3: self.cam3,
        }
    }

    fn put_doc(&mut self, d: BlueprintDoc) {
        self.tree = d.tree;
        self.blueprint_res = d.blueprint_res;
        self.blueprint_saved = d.blueprint_saved;
        self.selected = d.selected;
        self.selection = d.selected.into_iter().collect();
        self.undo = d.undo;
        self.redo = d.redo;
        self.mode_3d = d.mode_3d;
        self.cam2 = d.cam2;
        self.cam3 = d.cam3;
        self.last_change = None;
    }

    /// Makes another open blueprint the one being edited.
    pub fn switch_blueprint(&mut self, i: usize) {
        if i >= self.docs.len() || self.playing.is_some() {
            return;
        }
        let d = self.docs.remove(i);
        let cur = self.take_doc();
        self.docs.insert(i, cur);
        self.put_doc(d);
    }

    /// Runs `f` with another open blueprint as the one being edited, then puts things back
    /// (deleting and renaming files fix other blueprints this way). Loads the blueprint if it isn't open. Not while
    /// playing.
    pub fn with_blueprint<R>(&mut self, res: &str, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if self.blueprint_res.as_deref() == Some(res) {
            return Some(f(self));
        }
        if self.playing.is_some() {
            return None;
        }
        let i = match self.docs.iter().position(|d| d.blueprint_res.as_deref() == Some(res)) {
            Some(i) => i,
            None => {
                let text = self.project.read_text(res).ok()?;
                let tree = blueprint::load(&text, &self.reader()).ok()?;
                let saved = blueprint::save(&tree, &self.reader()).unwrap_or_default();
                let mode_3d = tree.walk().iter().any(|id| tree.objects[*id].kind.is_3d());
                let selected = tree.root;
                self.docs.push(BlueprintDoc { tree, blueprint_res: Some(res.to_string()), blueprint_saved: saved, selected, undo: Vec::new(), redo: Vec::new(), mode_3d, cam2: Default::default(), cam3: Default::default() });
                self.docs.len() - 1
            }
        };
        let other = self.docs.remove(i);
        let (sel, cam_fitted) = (self.selection.clone(), self.cam_fitted);
        let cur = self.swap_out();
        self.put_doc(other);
        let r = f(self);
        let back = self.swap_out();
        self.put_doc(cur);
        self.selection = sel;
        self.cam_fitted = cam_fitted;
        self.docs.insert(i, back);
        Some(r)
    }

    /// The blueprint being edited, taken out (without the side effects of switching tabs).
    fn swap_out(&mut self) -> BlueprintDoc {
        BlueprintDoc {
            tree: std::mem::take(&mut self.tree),
            blueprint_res: self.blueprint_res.take(),
            blueprint_saved: std::mem::take(&mut self.blueprint_saved),
            selected: self.selected.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            mode_3d: self.mode_3d,
            cam2: self.cam2,
            cam3: self.cam3,
        }
    }

    /// Whether an open blueprint has unsaved changes.
    pub fn is_dirty(&self, res: &str) -> bool {
        if self.blueprint_res.as_deref() == Some(res) {
            return self.blueprint_dirty();
        }
        self.docs.iter().find(|d| d.blueprint_res.as_deref() == Some(res)).is_some_and(|d| blueprint::save(&d.tree, &self.reader()).map(|t| t != d.blueprint_saved).unwrap_or(false))
    }

    /// Closes one open blueprint by path (unsaved changes are lost).
    pub fn close_blueprint_res(&mut self, res: &str) {
        if self.blueprint_res.as_deref() == Some(res) {
            self.close_blueprint();
        } else {
            self.docs.retain(|d| d.blueprint_res.as_deref() != Some(res));
        }
    }

    /// Closes the blueprint being edited (unsaved changes are lost), switching to another.
    pub fn close_blueprint(&mut self) {
        if self.playing.is_some() {
            return;
        }
        if self.docs.is_empty() {
            // The last one: nothing is open.
            let _ = self.swap_out();
            self.tree.add(None, gex_core::Object::new("Root", gex_core::ObjectKind::Object2D));
            self.selection.clear();
            self.last_change = None;
            return;
        }
        let d = self.docs.remove(0);
        self.put_doc(d);
    }

    fn load_blueprint(&mut self, res: &str) {
        let text = match self.project.read_text(res) {
            Ok(t) => t,
            Err(e) => return self.log(LogKind::Error, format!("couldn't open {}: {}", res, e)),
        };
        let loaded = blueprint::load(&text, &self.reader());
        match loaded {
            Ok(t) => {
                self.tree = t;
                self.blueprint_res = Some(res.to_string());
                self.selected = self.tree.root;
                self.selection = self.selected.into_iter().collect();
                self.cam_fitted = false;
                self.undo.clear();
                self.redo.clear();
                self.blueprint_saved = self.blueprint_text().unwrap_or_default();
                self.mode_3d = self.tree.walk().iter().any(|id| self.tree.objects[*id].kind.is_3d());
                self.status = format!("opened {}", res);
            }
            Err(e) => self.log(LogKind::Error, format!("{}: {}", res, e)),
        }
    }

    pub fn blueprint_text(&self) -> Result<String, String> {
        blueprint::save(&self.tree, &self.reader()).map_err(|e| e.0)
    }

    pub fn blueprint_dirty(&self) -> bool {
        self.blueprint_text().map(|t| t != self.blueprint_saved).unwrap_or(true)
    }

    pub fn save_blueprint(&mut self) {
        let res = match &self.blueprint_res {
            Some(r) => r.clone(),
            None => {
                let r = "res://blueprints/untitled.jblueprint".to_string();
                self.blueprint_res = Some(r.clone());
                r
            }
        };
        let users = self.instance_users(&res, None);
        let result = self.blueprint_text().and_then(|text| {
            let p = self.project.res_to_path(&res).ok_or("not a project path")?;
            // Not changed since it was opened or saved: the file is left exactly as it is (even
            // when it's laid out differently from how GEX would write it, or was changed by
            // something else meanwhile).
            if text == self.blueprint_saved && p.is_file() {
                return Ok((text, false));
            }
            let wrote = gex_core::project::write_if_changed(&p, text.as_bytes()).map_err(|e| e.to_string())?;
            Ok((text, wrote))
        });
        match result {
            Ok((_, false)) => self.status = format!("{} has no changes to save", res),
            Ok((t, true)) => {
                self.blueprint_saved = t;
                self.status = format!("saved {}", res);
                self.rebuild_users(users);
            }
            Err(e) => self.log(LogKind::Error, format!("couldn't save {}: {}", res, e)),
        }
    }

    /// Saves every changed script and every changed open blueprint (the other tabs' too).
    /// Only files whose contents change are written; the rest of the project isn't touched.
    pub fn save_all(&mut self) {
        self.save_blueprint();
        let dirty: Vec<String> = self.scripts.values().filter(|s| s.dirty()).map(|s| s.res.clone()).collect();
        for r in dirty {
            self.save_script(&r);
        }
        let unsaved: Vec<(usize, String, String)> = {
            let read = self.reader();
            self.docs
                .iter()
                .enumerate()
                .filter_map(|(i, d)| Some((i, d.blueprint_res.clone()?, blueprint::save(&d.tree, &read).ok()?)))
                .filter(|(i, _, t)| *t != self.docs[*i].blueprint_saved)
                .collect()
        };
        for (i, res, text) in unsaved {
            if let Some(p) = self.project.res_to_path(&res) {
                let users = self.instance_users(&res, Some(i));
                if gex_core::project::write_if_changed(&p, text.as_bytes()).is_ok() {
                    self.docs[i].blueprint_saved = text;
                    self.rebuild_users(users);
                }
            }
        }
    }

    /// The open blueprints (None: the one being edited; Some(i): another tab) with copies of
    /// `res` in them, except tab `except` (the one being saved; None: the one being edited is):
    /// each described against the file as it is now, so after it's written they can be rebuilt
    /// from the new file with their own changes kept. (Without that, a tab kept showing the old
    /// copy, different from the file the game reads, and saving it wrote the old copy's values
    /// down as changes of its own.)
    fn instance_users(&self, res: &str, except: Option<usize>) -> Vec<(Option<usize>, String)> {
        let read = self.reader();
        let uses = |t: &BlueprintTree| t.objects.iter().any(|(_, n)| n.instance_of.as_deref() == Some(res));
        let mut out = Vec::new();
        if except.is_some() && self.playing.is_none() && uses(&self.tree) {
            if let Ok(t) = blueprint::save(&self.tree, &read) {
                out.push((None, t));
            }
        }
        for (i, d) in self.docs.iter().enumerate() {
            if Some(i) != except && d.blueprint_res.as_deref() != Some(res) && uses(&d.tree) {
                if let Ok(t) = blueprint::save(&d.tree, &read) {
                    out.push((Some(i), t));
                }
            }
        }
        out
    }

    /// Rebuilds the open blueprints instance_users described, from the file as it is now.
    fn rebuild_users(&mut self, users: Vec<(Option<usize>, String)>) {
        for (which, text) in users {
            let Ok(mut tree) = blueprint::load(&text, &|p: &str| self.project.read_text(p)) else { continue };
            // Objects keep who they are (Work together tells objects apart by uid; a rebuilt
            // tree would give renamed or new ones other uids, as if they'd been deleted and
            // made again).
            {
                let old = match which {
                    None => &self.tree,
                    Some(i) => &self.docs[i].tree,
                };
                let by_path: HashMap<String, u64> = old.walk().into_iter().map(|id| (old.path_of(id), old.objects[id].uid)).collect();
                for id in tree.walk() {
                    if let Some(u) = by_path.get(&tree.path_of(id)) {
                        tree.objects[id].uid = *u;
                    }
                }
            }
            match which {
                None => {
                    // The selection by path, so it survives the rebuild.
                    let sel = self.selected.map(|id| self.tree.path_of(id));
                    self.undo.push(std::mem::replace(&mut self.tree, tree));
                    self.redo.clear();
                    self.selected = sel.and_then(|p| self.tree.find_path(None, &p)).or(self.tree.root);
                    self.selection = self.selected.into_iter().collect();
                }
                Some(i) => {
                    let d = &mut self.docs[i];
                    d.undo.push(std::mem::replace(&mut d.tree, tree));
                    d.redo.clear();
                    d.selected = d.tree.root;
                }
            }
        }
    }

    /// Open scripts and blueprints changed on disk by another program (another editor, a file
    /// copied in, a sync): about once a second they're compared with the disk. One with no
    /// unsaved changes is read again; one with unsaved changes keeps them (saving writes them),
    /// and the other program's version is kept in .trash so nothing is lost. So GEX never
    /// writes an old copy over a newer file.
    pub fn check_outside_changes(&mut self) {
        if self.outside_checked.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0) {
            return;
        }
        self.outside_checked = Some(Instant::now());
        self.check_pictures();
        let mut notes = Vec::new();
        for (res, sc) in self.scripts.iter_mut() {
            let Ok(disk) = self.project.read_text(res) else { continue };
            if disk == sc.saved {
                continue;
            }
            if !sc.dirty() {
                sc.text = disk.clone();
                notes.push(format!("{} changed outside GEX: read again", res));
            } else {
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let to = self.project.dir.join(".trash").join(stamp.to_string()).join(res.trim_start_matches("res://"));
                let _ = std::fs::create_dir_all(to.parent().unwrap());
                let _ = std::fs::write(&to, &disk);
                notes.push(format!("{} changed outside GEX while you had unsaved changes: yours are kept, the other version is in {}", res, to.display()));
            }
            sc.saved = disk;
        }
        // Blueprints: by what the file holds (GEX's own saves update it, below). Not while
        // playing (the game has its own copy).
        if self.playing.is_some() {
            for n in notes {
                self.status = n.clone();
                self.log(LogKind::Info, n);
            }
            return;
        }
        let mut changed = Vec::new();
        let open: Vec<String> = self.blueprint_res.iter().cloned().chain(self.docs.iter().filter_map(|d| d.blueprint_res.clone())).collect();
        for res in open {
            let Ok(text) = self.project.read_text(&res) else { continue };
            let h = {
                use std::hash::{Hash, Hasher};
                let mut s = std::collections::hash_map::DefaultHasher::new();
                text.hash(&mut s);
                s.finish()
            };
            match self.outside_seen.insert(res.clone(), h) {
                Some(old) if old != h => {
                    // Not one of GEX's own saves (those leave the file as it saved it).
                    let ours = blueprint::save(&self.tree, &self.reader()).ok().is_some_and(|t| t == text && Some(&res) == self.blueprint_res.as_ref());
                    if !ours {
                        changed.push(res.trim_start_matches("res://").to_string());
                    }
                }
                _ => {}
            }
        }
        if !changed.is_empty() {
            self.reload_changed(&changed);
            notes.push(format!("{} changed outside GEX", changed.join(", ")));
        }
        for n in notes {
            self.status = n.clone();
            self.log(LogKind::Info, n);
        }
    }

    /// A picture as an editor texture (tile palettes, sprite sheets, UI images, previews), loaded
    /// once and again when the file changes.
    pub fn ui_texture(&mut self, ctx: &eframe::egui::Context, path: &str) -> eframe::egui::TextureHandle {
        if let Some(t) = self.ui_images.get(path) {
            return t.clone();
        }
        let img = gex_assets::load_image(&self.vfs, path).unwrap_or(gex_assets::Rgba { width: 1, height: 1, pixels: vec![255, 0, 255, 255] });
        let ci = eframe::egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.pixels);
        let t = ctx.load_texture(path.to_string(), ci, eframe::egui::TextureOptions::NEAREST);
        self.picture_stamps.insert(path.to_string(), self.picture_stamp(path));
        self.ui_images.insert(path.to_string(), t.clone());
        t
    }

    fn picture_stamp(&self, res: &str) -> Option<(u64, u128)> {
        let m = std::fs::metadata(self.project.res_to_path(res)?).ok()?;
        Some((m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos()))
    }

    /// The project's pictures the editor is showing (its own textures, and the ones the open
    /// blueprint uses) that another program changed: shown again from the file (see reload_changed).
    fn check_pictures(&mut self) {
        let mut shown: HashSet<String> = self.ui_images.keys().filter(|p| p.starts_with("res://")).cloned().collect();
        for (_, n) in self.tree.objects.iter() {
            for v in n.props.values() {
                if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                    if p.starts_with("res://") && gex_assets::image_load::is_image(p) {
                        shown.insert(p.clone());
                    }
                }
            }
        }
        let mut changed = Vec::new();
        for p in shown {
            let now = self.picture_stamp(&p);
            match self.picture_stamps.insert(p.clone(), now) {
                Some(old) if old != now => changed.push(p.trim_start_matches("res://").to_string()),
                _ => {}
            }
        }
        if !changed.is_empty() {
            self.reload_changed(&changed);
        }
    }

    /// Files changed on disk by something else (syncing from another computer): what's open
    /// and has no unsaved changes of its own is read again. `rels`: project-relative paths.
    pub fn reload_changed(&mut self, rels: &[String]) {
        let mut textures = false;
        for rel in rels {
            let res = format!("res://{}", rel);
            if rel == gex_core::project::PROJECT_FILE {
                // The settings, keeping this computer's own mounts (its Half-Life 2, its folders).
                if let Ok(p) = Project::open(&self.project.dir) {
                    let mounts = std::mem::take(&mut self.project.config.mounts);
                    self.project.config = p.config;
                    self.project.config.mounts = mounts;
                }
            } else if let Some(sc) = self.scripts.get_mut(&res) {
                if !sc.dirty() {
                    if let Ok(t) = self.project.read_text(&res) {
                        sc.text = t.clone();
                        sc.saved = t;
                    }
                }
            } else if !rel.ends_with(".jblueprint") && !gex_core::neo::is_script(rel) {
                self.forget_picture_meta(&res);
                self.ui_images.remove(&res);
                if let Some(p) = res.strip_suffix(".sprite") {
                    self.ui_images.remove(p);
                }
                self.previews.forget(&res);
                textures = true;
                // A running game measures pictures (sizes, click masks) again too.
                if let Some(p) = &self.playing {
                    p.handle.reload(&res);
                }
            }
        }
        if textures {
            if let Some(r) = &mut self.renderer {
                r.reload_textures();
            }
        }
        if self.playing.is_some() {
            return;
        }
        // Other open blueprints that changed are read again when they're next shown.
        let changed = |r: &Option<String>| r.as_deref().is_some_and(|r| rels.iter().any(|x| r == format!("res://{}", x)));
        let project = &self.project;
        self.docs.retain(|d| !changed(&d.blueprint_res) || blueprint::save(&d.tree, &|p: &str| project.read_text(p)).ok().is_some_and(|t| t != d.blueprint_saved));
        if changed(&self.blueprint_res) && !self.blueprint_dirty() {
            let res = self.blueprint_res.clone().unwrap();
            let (cam2, cam3, mode) = (self.cam2, self.cam3, self.mode_3d);
            self.load_blueprint(&res);
            (self.cam2, self.cam3, self.mode_3d, self.cam_fitted) = (cam2, cam3, mode, true);
        }
    }

    // ---------- undo ----------

}

/// Whether a blueprint is a 3D one: its top object is (or, for a top object that's neither,
/// it has 3D things in it).
pub fn blueprint_is_3d(tree: &BlueprintTree) -> bool {
    let Some(root) = tree.root else { return false };
    let k = tree.objects[root].kind;
    k.is_3d() || (!k.is_2d() && !k.is_ui() && tree.walk().iter().any(|id| tree.objects[*id].kind.is_3d()))
}

impl EditorState {
    /// Makes the open blueprint a 3D one or a 2D one: its top object becomes an Object3D or an
    /// Object2D (what's in it stays as it is). Undoable.
    pub fn set_blueprint_3d(&mut self, three: bool) {
        if self.playing.is_some() {
            return;
        }
        let Some(root) = self.tree.root else { return };
        if blueprint_is_3d(&self.tree) == three {
            self.mode_3d = three;
            return;
        }
        self.will_change("2d3d");
        use gex_core::object::ObjectKind;
        let kind = if three { ObjectKind::Object3D } else { ObjectKind::Object2D };
        let n = &mut self.tree.objects[root];
        let old = n.kind;
        n.kind = kind;
        // Properties the old kind had and the new one doesn't go.
        let keep: HashSet<&str> = kind.default_props().into_iter().map(|(k, _)| k).collect();
        let had: HashSet<&str> = old.default_props().into_iter().map(|(k, _)| k).collect();
        n.props.retain(|k, _| keep.contains(k.as_str()) || !had.contains(k.as_str()));
        self.mode_3d = three;
        self.cam_fitted = false;
        self.status = format!("{} is a {} blueprint", self.blueprint_res.as_deref().unwrap_or("this"), if three { "3D" } else { "2D" });
    }
}

impl EditorState {
    /// Call before changing the tree. Changes to the same thing within a second share one
    /// undo step (so dragging a value is one step).
    pub fn will_change(&mut self, what: &str) {
        if self.playing.is_some() {
            return;
        }
        let now = Instant::now();
        let merge = self.last_change.as_ref().is_some_and(|(w, t)| w == what && now.duration_since(*t).as_secs_f32() < 1.0);
        if !merge {
            self.undo.push(self.tree.clone());
            if self.undo.len() > 200 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_change = Some((what.to_string(), now));
    }

    pub fn undo(&mut self) {
        if let Some(t) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.tree, t));
            self.fix_selection();
            self.last_change = None;
        }
    }
    pub fn redo(&mut self) {
        if let Some(t) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.tree, t));
            self.fix_selection();
            self.last_change = None;
        }
    }
    fn fix_selection(&mut self) {
        let tree = &self.tree;
        self.selection.retain(|s| tree.contains(*s));
        if self.selected.is_some_and(|s| !self.tree.contains(s)) {
            self.selected = self.tree.root;
        }
    }

    // ---------- objects ----------

    /// Adds an object from the "+ Object" menu: at the top of the blueprint, in the middle of the view.
    /// Colliders are the exception: they go on the selected object, fitted to it.
    pub fn add_object(&mut self, kind: gex_core::ObjectKind) -> ObjectId {
        use gex_core::ObjectKind as K;
        let on_selected = matches!(kind, K::Collider2D | K::Collider3D) && self.selected.is_some_and(|s| Some(s) != self.tree.root && !matches!(self.tree.objects[s].kind, K::Collider2D | K::Collider3D));
        let parent = if on_selected { self.selected } else { self.tree.root };
        self.add_child(parent, kind)
    }

    /// Adds an object under a parent. Under the blueprint's root it appears in the middle of the view;
    /// under anything else it sits on its parent.
    pub fn add_child(&mut self, parent: Option<ObjectId>, kind: gex_core::ObjectKind) -> ObjectId {
        self.will_change("add");
        let mut n = gex_core::Object::new(kind.name(), kind);
        let root = self.tree.root;
        let mut parent = parent.or(root);
        // New objects start at 0,0 of what they're put in.
        if kind.is_ui() {
            parent = parent.filter(|s| self.tree.objects[*s].kind.is_ui()).or(root);
        } else if let (gex_core::ObjectKind::Collider2D, Some(p)) = (kind, parent) {
            // A collider starts the size of what it's on.
            let pn = &self.tree.objects[p];
            for k in ["width", "height"] {
                if let Some(v) = pn.prop(k).and_then(gex_core::Variant::as_f64) {
                    n.props.insert(k.into(), gex_core::Variant::Num(v));
                }
            }
        }
        let id = self.tree.add(parent, n);
        self.select(Some(id));
        id
    }

    pub fn instance_blueprint(&mut self, res: &str) -> Option<ObjectId> {
        if Some(res) == self.blueprint_res.as_deref() {
            self.log(LogKind::Error, "a blueprint can't contain itself");
            return None;
        }
        self.will_change("instance");
        let parent = self.selected.or(self.tree.root);
        let reader = |p: &str| self.project.read_text(p);
        let mut tree = std::mem::take(&mut self.tree);
        let r = blueprint::instance(&mut tree, parent, res, &reader);
        self.tree = tree;
        match r {
            Ok(id) => {
                // Named after the blueprint it's an instance of ("enemy", "enemy2"...).
                let stem = res.rsplit('/').next().unwrap_or(res).trim_end_matches(".jblueprint").to_string();
                let taken: Vec<String> = self.tree.objects[id].parent.map(|p| self.tree.objects[p].children.iter().filter(|c| **c != id).map(|c| self.tree.objects[*c].name.clone()).collect()).unwrap_or_default();
                let name = std::iter::once(stem.clone()).chain((2..).map(|i| format!("{}{}", stem, i))).find(|n| !taken.contains(n)).unwrap_or(stem);
                self.tree.objects[id].name = name;
                self.selected = Some(id);
                Some(id)
            }
            Err(e) => {
                self.log(LogKind::Error, e.0);
                None
            }
        }
    }

    /// Saves a branch as its own blueprint file, then puts an instance of that file where the
    /// branch was (so the branch can be reused in other blueprints and stays in sync).
    pub fn save_branch_as_blueprint(&mut self, id: ObjectId) -> Option<String> {
        let n = self.tree.get(id)?;
        if n.from_instance {
            self.status = "this object belongs to an instanced blueprint; open that blueprint to change it".into();
            return None;
        }
        let slug: String = n.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        let slug = if slug.trim_matches('_').is_empty() { "branch".to_string() } else { slug };
        // (A name no other blueprint has.)
        let res = crate::files::free_name(&self.project, "res://blueprints", &format!("{}.jblueprint", slug))?;
        // The branch on its own, with its root at the origin.
        let mut sub = BlueprintTree::new();
        let root = sub.copy_subtree(&self.tree, id, None);
        sub.objects[root].transform = Default::default();
        sub.objects[root].parent = None;
        let saved = blueprint::save(&sub, &self.reader());
        let text = match saved {
            Ok(t) => t,
            Err(e) => {
                self.log(LogKind::Error, e.0);
                return None;
            }
        };
        let path = self.project.res_to_path(&res)?;
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&path, text) {
            self.log(LogKind::Error, format!("{}: {}", path.display(), e));
            return None;
        }
        self.will_change("branch to blueprint");
        let (name, transform, visible, parent) = {
            let n = &self.tree.objects[id];
            (n.name.clone(), n.transform, n.visible, n.parent)
        };
        let index = parent.and_then(|p| self.tree.objects[p].children.iter().position(|c| *c == id));
        let reader = |p: &str| self.project.read_text(p);
        let mut tree = std::mem::take(&mut self.tree);
        let made = blueprint::instance(&mut tree, parent, &res, &reader);
        self.tree = tree;
        match made {
            Ok(new_id) => {
                self.tree.remove(id);
                let n = &mut self.tree.objects[new_id];
                n.name = name;
                n.transform = transform;
                n.visible = visible;
                if let (Some(p), Some(i)) = (parent, index) {
                    self.tree.reparent(new_id, p, Some(i));
                } else if parent.is_none() {
                    self.tree.root = Some(new_id);
                }
                self.selection.clear();
                self.selected = Some(new_id);
                self.log(LogKind::Info, format!("saved the branch as {}", res));
                Some(res)
            }
            Err(e) => {
                self.log(LogKind::Error, e.0);
                None
            }
        }
    }

    /// Turns an instance into ordinary objects of this blueprint (it stops following its file).
    pub fn make_local(&mut self, id: ObjectId) {
        if self.tree.get(id).is_none_or(|n| n.instance_of.is_none()) {
            return;
        }
        self.will_change("make local");
        let mut all = Vec::new();
        self.tree.walk_from(id, &mut all);
        for n in all {
            let object = &mut self.tree.objects[n];
            object.instance_of = None;
            object.from_instance = false;
        }
    }

    // ---------- project files ----------

    /// Renames a project file or folder, fixing references to it on disk and in everything open.
    pub fn rename_asset(&mut self, old: &str, new_name: &str) -> Result<String, String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        let (new, fixed) = crate::files::rename(&self.project, old, new_name)?;
        // A picture's sprite settings go with it.
        let (os, ns) = (gex_core::render::PictureSettings::file_for(old), gex_core::render::PictureSettings::file_for(&new));
        if let (Some(a), Some(b)) = (self.project.res_to_path(&os), self.project.res_to_path(&ns)) {
            if a.is_file() && !b.exists() {
                let _ = std::fs::rename(&a, &b);
                self.forget_picture_meta(&os);
                self.forget_picture_meta(&ns);
            }
        }
        let swap = |s: &str| -> Option<String> {
            if s == old {
                Some(new.clone())
            } else {
                s.strip_prefix(old).filter(|r| r.starts_with('/')).map(|r| format!("{}{}", new, r))
            }
        };
        let fix_tree = |t: &mut BlueprintTree| {
            for (_, n) in t.objects.iter_mut() {
                for sc in n.scripts.iter_mut() {
                    if let Some(x) = swap(sc) {
                        *sc = x;
                    }
                }
                if let Some(x) = n.instance_of.as_deref().and_then(swap) {
                    n.instance_of = Some(x);
                }
                for v in n.props.values_mut() {
                    match v {
                        gex_core::Variant::Res(r) | gex_core::Variant::Text(r) => {
                            if let Some(x) = swap(r) {
                                *r = x;
                            }
                        }
                        _ => {}
                    }
                }
            }
        };
        let fix_text = |t: &mut String| {
            if let Some(x) = crate::files::replace_ref(t, old, &new) {
                *t = x;
            }
        };
        fix_tree(&mut self.tree);
        self.undo.iter_mut().chain(self.redo.iter_mut()).for_each(fix_tree);
        fix_text(&mut self.blueprint_saved);
        if let Some(x) = self.blueprint_res.as_deref().and_then(swap) {
            self.blueprint_res = Some(x);
        }
        for d in &mut self.docs {
            fix_tree(&mut d.tree);
            d.undo.iter_mut().chain(d.redo.iter_mut()).for_each(fix_tree);
            fix_text(&mut d.blueprint_saved);
            if let Some(x) = d.blueprint_res.as_deref().and_then(swap) {
                d.blueprint_res = Some(x);
            }
        }
        let keys: Vec<String> = self.scripts.keys().cloned().collect();
        for k in keys {
            let mut sc = self.scripts.remove(&k).unwrap();
            fix_text(&mut sc.text);
            fix_text(&mut sc.saved);
            let key = match swap(&k) {
                Some(x) => {
                    sc.res = x.clone();
                    x
                }
                None => k,
            };
            self.scripts.insert(key, sc);
        }
        let bps: Vec<String> = self.breakpoints.keys().filter(|k| swap(k).is_some()).cloned().collect();
        for k in bps {
            let v = self.breakpoints.remove(&k).unwrap();
            self.breakpoints.insert(swap(&k).unwrap(), v);
        }
        if let Some(x) = self.asset_selected.as_deref().and_then(swap) {
            self.asset_selected = Some(x);
        }
        let colored: Vec<String> = self.asset_colors.keys().filter(|k| swap(k).is_some()).cloned().collect();
        for k in &colored {
            let v = self.asset_colors.remove(k).unwrap();
            self.asset_colors.insert(swap(k).unwrap(), v);
        }
        if !colored.is_empty() {
            self.save_asset_colors();
        }
        if let Some(x) = swap(&self.asset_dir) {
            self.asset_dir = x;
        }
        // A blueprint's main object is named after it, and keeps up with a new name.
        if let (Some(a), Some(b)) = (old.strip_suffix(".jblueprint"), new.strip_suffix(".jblueprint")) {
            let (a, b) = (a.rsplit('/').next().unwrap_or(a).to_string(), b.rsplit('/').next().unwrap_or(b).to_string());
            if self.blueprint_res.as_deref() == Some(new.as_str()) {
                if let Some(r) = self.tree.root.filter(|r| self.tree.objects[*r].name == a) {
                    self.tree.objects[r].name = b;
                    self.save_blueprint();
                }
            } else if let Some(path) = self.project.res_to_path(&new) {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let first = format!("name: \"{}\"", a);
                    if text.find("name: \"") == text.find(&first) && text.contains(&first) {
                        let _ = std::fs::write(&path, text.replacen(&first, &format!("name: \"{}\"", b), 1));
                    }
                }
            }
        }
        self.renderer.as_mut().map(|r| r.reload_textures());
        self.file_undo.push(FileOp::Renamed { old: old.to_string(), new: new.clone() });
        self.previews.forget(old);
        let msg = if fixed.is_empty() { format!("renamed to {}", new) } else { format!("renamed to {} (fixed {} file(s): {})", new, fixed.len(), fixed.join(", ")) };
        self.log(LogKind::Info, msg);
        Ok(new)
    }

    /// Moves a project file or folder to the hidden .trash folder.
    pub fn delete_asset(&mut self, res: &str) -> Result<(), String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        // Open blueprints being deleted (or inside a folder being deleted) close first.
        let inside = format!("{}/", res);
        let open: Vec<String> = self.blueprint_res.iter().chain(self.docs.iter().filter_map(|d| d.blueprint_res.as_ref())).filter(|r| r.as_str() == res || r.starts_with(&inside)).cloned().collect();
        for r in open {
            self.close_blueprint_res(&r);
        }
        let to = crate::files::trash(&self.project, res)?;
        // Its sprite settings go too.
        let side = gex_core::render::PictureSettings::file_for(res);
        if self.project.res_to_path(&side).is_some_and(|p| p.is_file()) {
            let _ = crate::files::trash(&self.project, &side);
            self.forget_picture_meta(&side);
        }
        self.scripts.retain(|k, _| k != res && !k.starts_with(&format!("{}/", res)));
        let (fixed, open) = self.forget_asset(res);
        if self.asset_selected.as_deref() == Some(res) {
            self.asset_selected = None;
        }
        self.log(LogKind::Info, format!("moved {} to {} (Undo file change puts it back)", res, to.display()));
        self.file_undo.push(FileOp::Trashed { res: res.to_string(), at: to, fixed, open });
        self.previews.forget(res);
        crate::icons::forget(res);
        Ok(())
    }

    /// After a file or folder is deleted: takes its instances, attached scripts and uses out of
    /// every blueprint. Open blueprints change in the editor (undoable there); the others on disk.
    /// Gives the changed files as they were, for undo.
    fn forget_asset(&mut self, res: &str) -> (Vec<(PathBuf, String)>, Vec<(String, usize)>) {
        let inside = format!("{}/", res);
        let gone = |s: &str| s == res || s.starts_with(&inside);
        let open: Vec<String> = self.blueprint_res.iter().chain(self.docs.iter().filter_map(|d| d.blueprint_res.as_ref())).cloned().collect();
        let mut n = 0;
        let mut changed_open = Vec::new();
        for r in &open {
            let depth = self.with_blueprint(r, |st| {
                let uses = |t: &BlueprintTree| {
                    t.objects.iter().any(|(id, x)| {
                        x.scripts.iter().any(|s| gone(s))
                            || (x.instance_of.as_deref().is_some_and(gone) && !x.from_instance && Some(id) != t.root)
                            || x.props.values().any(|v| matches!(v, gex_core::Variant::Res(p) | gex_core::Variant::Text(p) if p.contains("://") && gone(p)))
                    })
                };
                if !uses(&st.tree) {
                    return None;
                }
                st.will_change("asset deleted");
                st.last_change = None;
                let roots: Vec<ObjectId> = st.tree.objects.iter().filter(|(id, x)| x.instance_of.as_deref().is_some_and(gone) && !x.from_instance && Some(*id) != st.tree.root).map(|(id, _)| id).collect();
                for id in roots {
                    st.tree.remove(id);
                }
                for (_, x) in st.tree.objects.iter_mut() {
                    x.scripts.retain(|s| !gone(s));
                    for v in x.props.values_mut() {
                        if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                            if p.contains("://") && gone(p) {
                                p.clear();
                            }
                        }
                    }
                }
                st.selection.retain(|i| st.tree.contains(*i));
                st.selected = st.selected.filter(|i| st.tree.contains(*i)).or(st.tree.root);
                Some(st.undo.len())
            });
            if let Some(Some(d)) = depth {
                n += 1;
                changed_open.push((r.clone(), d));
            }
        }
        let mut fixed = Vec::new();
        for path in crate::files::blueprint_files(&self.project) {
            if self.project.path_to_res(&path).is_some_and(|r| open.contains(&r)) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Ok(mut file) = blueprint::parse(&text) else { continue };
            if blueprint::remove_refs(&mut file, &gone) && std::fs::write(&path, blueprint::to_text(&file)).is_ok() {
                fixed.push((path, text));
            }
        }
        if n + fixed.len() > 0 {
            self.log(LogKind::Info, format!("took it out of {} blueprint(s) that used it", n + fixed.len()));
        }
        (fixed, changed_open)
    }

    /// Moves a file or folder into another project folder (blueprints and scripts using it follow).
    pub fn move_asset(&mut self, res: &str, dir: &str) -> Result<String, String> {
        let name = res.rsplit('/').next().unwrap_or(res);
        let to = if dir.ends_with("://") { format!("{}{}", dir, name) } else { format!("{}/{}", dir.trim_end_matches('/'), name) };
        if to == res {
            return Ok(to);
        }
        self.rename_asset(res, &to)
    }

    fn asset_colors_file(&self) -> PathBuf {
        self.project.dir.join(".gex").join("colors.json")
    }

    pub fn load_asset_colors(&mut self) {
        self.asset_colors = std::fs::read_to_string(self.asset_colors_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    }

    fn save_asset_colors(&self) {
        let f = self.asset_colors_file();
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        if let Ok(t) = serde_json::to_string_pretty(&self.asset_colors) {
            let _ = gex_core::project::write_if_changed(&f, t.as_bytes());
        }
    }

    /// Gives a file or folder a highlight color in the Assets panel (None takes it away).
    pub fn set_asset_color(&mut self, res: &str, color: Option<String>) {
        match color {
            Some(c) => self.asset_colors.insert(res.to_string(), c),
            None => self.asset_colors.remove(res),
        };
        self.save_asset_colors();
    }

    /// The highlight of a file: its own, or the nearest folder's around it.
    pub fn asset_color(&self, res: &str) -> Option<&str> {
        if self.asset_colors.is_empty() {
            return None;
        }
        let mut at = res;
        loop {
            if let Some(c) = self.asset_colors.get(at) {
                return Some(c);
            }
            at = &at[..at.rfind('/').filter(|i| !at[..*i].ends_with(['/', ':']))?];
        }
    }

    /// Makes a folder in a project folder.
    pub fn new_folder(&mut self, dir: &str) -> Option<String> {
        let res = crate::files::free_name(&self.project, dir, "new_folder")?;
        let name = res.rsplit('/').next()?.to_string();
        match crate::files::new_folder(&self.project, dir, &name) {
            Ok(r) => {
                self.file_undo.push(FileOp::Created(vec![r.clone()]));
                Some(r)
            }
            Err(e) => {
                self.log(LogKind::Error, e);
                None
            }
        }
    }

    /// Copies files from disk into the project (dropped on the window, or picked).
    pub fn import_files(&mut self, files: &[PathBuf]) {
        let dir = if self.asset_dir.starts_with("res://") { self.asset_dir.clone() } else { "res://".to_string() };
        if let Some(p) = self.project.res_to_path(&dir) {
            let _ = std::fs::create_dir_all(p);
        }
        match crate::files::import(&self.project, &dir, files) {
            Ok(made) => {
                if let Some(last) = made.last() {
                    self.asset_dir = dir;
                    self.asset_selected = Some(last.clone());
                }
                self.log(LogKind::Info, format!("imported {}", made.join(", ")));
                self.file_undo.push(FileOp::Created(made));
            }
            Err(e) => self.log(LogKind::Error, format!("import: {}", e)),
        }
    }

    /// A new empty blueprint file in a folder, opened in a tab.
    pub fn new_blueprint_file(&mut self, dir: &str, kind: gex_core::ObjectKind) -> Option<String> {
        let _ = std::fs::create_dir_all(self.project.res_to_path(dir)?);
        // The first blueprint is where the game starts.
        let main = self.project.config.main_blueprint.clone();
        let first = !self.project.res_to_path(&main).is_some_and(|p| p.is_file());
        let res = crate::files::free_name(&self.project, dir, if first { "main.jblueprint" } else { "new_blueprint.jblueprint" })?;
        let path = self.project.res_to_path(&res)?;
        // The blueprint's main object is called what the blueprint is.
        let root = res.rsplit('/').next().unwrap_or("main").trim_end_matches(".jblueprint").to_string();
        let root = root.as_str();
        if first {
            self.project.config.main_blueprint = res.clone();
            let _ = self.project.save();
        }
        if let Err(e) = std::fs::write(&path, gex_core::blueprint::new_blueprint_text(root, kind)) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_blueprint(&res);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new script file in a folder (a neoScript, or typed JLB), opened in a tab.
    pub fn new_script_file(&mut self, dir: &str, neo: bool) -> Option<String> {
        let _ = std::fs::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, if neo { "new_script.neo" } else { "new_script.jlb" })?;
        let path = self.project.res_to_path(&res)?;
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { ">> Attach this to an object in the Events panel.\n\nDEF on_create() {\n\t\n}\n".to_string() };
        if let Err(e) = std::fs::write(&path, text) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new sprite (a 32×32 see-through .png) in `dir`, opened in the Sprite editor.
    pub fn new_pixel_file(&mut self, dir: &str) -> Option<String> {
        let _ = std::fs::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, "new_sprite.png")?;
        let path = self.project.res_to_path(&res)?;
        if let Err(e) = std::fs::write(&path, crate::pixel::new_png(32, 32)) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new sound effect (.sfx) in `dir`, opened in the Sound maker.
    pub fn new_sound_file(&mut self, dir: &str) -> Option<String> {
        let _ = std::fs::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, "new_sound.sfx")?;
        let path = self.project.res_to_path(&res)?;
        if let Err(e) = std::fs::write(&path, crate::sfx_ui::new_sound_text()) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// Copies a built-in asset (gex://...) into the project, under res://assets/placeholders,
    /// so it can be edited. Selects the copy.
    pub fn copy_builtin(&mut self, path: &str) {
        let Some(rel) = path.strip_prefix("gex://") else { return };
        let (dir, name) = rel.rsplit_once('/').map(|(d, n)| (format!("res://assets/placeholders/{}", d), n)).unwrap_or(("res://assets/placeholders".into(), rel));
        // Never overwrite an earlier (maybe edited) copy.
        let Some(res) = crate::files::free_name(&self.project, &dir, name) else { return };
        let r = (|| -> Result<(), String> {
            let bytes = self.vfs.read(path)?;
            let to = self.project.res_to_path(&res).ok_or("not a project path")?;
            std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&to, bytes).map_err(|e| e.to_string())
        })();
        match r {
            Ok(()) => {
                self.file_undo.push(FileOp::Created(vec![res.clone()]));
                self.log(LogKind::Info, format!("copied {} to {}", path, res));
                self.asset_dir = res.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
                self.asset_selected = Some(res);
            }
            Err(e) => self.log(LogKind::Error, format!("couldn't copy {}: {}", path, e)),
        }
    }

    /// Undoes the newest file change from the Assets panel.
    pub fn undo_file_op(&mut self) {
        let Some(op) = self.file_undo.pop() else { return };
        let depth = self.file_undo.len();
        let r = match &op {
            FileOp::Renamed { old, new } => {
                self.rename_asset(new, old).map(|_| ())
            }
            FileOp::Trashed { res, at, fixed, open } => match self.project.res_to_path(res) {
                Some(to) if to.exists() => Err(format!("{} exists again, so it wasn't put back", res)),
                Some(to) => {
                    let _ = std::fs::create_dir_all(to.parent().unwrap());
                    std::fs::rename(at, &to).map_err(|e| e.to_string()).map(|_| {
                        // The blueprints that used it get it back: files on disk, and open blueprints
                        // that haven't been changed since.
                        for (path, text) in fixed {
                            let _ = std::fs::write(path, text);
                        }
                        for (blueprint, depth) in open {
                            self.with_blueprint(blueprint, |st| {
                                if st.undo.len() == *depth {
                                    st.undo();
                                    st.redo.pop();
                                }
                            });
                        }
                        self.asset_selected = Some(res.clone());
                        self.log(LogKind::Info, format!("put {} back", res));
                    })
                }
                None => Err("not a project path".into()),
            },
            FileOp::Created(list) => {
                let mut r = Ok(());
                for res in list.iter().rev() {
                    // Close a tab showing it first.
                    self.scripts.remove(res);
                    if let Err(e) = self.delete_asset(res) {
                        r = Err(e);
                    }
                }
                r
            }
        };
        // Undoing doesn't itself become something to undo.
        self.file_undo.truncate(depth);
        if let Err(e) = r {
            self.log(LogKind::Error, format!("couldn't undo the file change: {}", e));
        }
    }

    /// Selects just this object.
    pub fn select(&mut self, id: Option<ObjectId>) {
        self.selected = id;
        self.selection = id.into_iter().collect();
    }

    /// Selects every object in the blueprint (but its root).
    pub fn select_all(&mut self) {
        let root = self.tree.root;
        self.selection = self.tree.walk().into_iter().filter(|i| Some(*i) != root).collect();
        self.selected = self.selection.first().copied();
    }

    /// Renames an object (not one inside an instance: those names are its blueprint's).
    pub fn rename_object(&mut self, id: ObjectId, name: &str) {
        let name = name.trim();
        if !self.tree.contains(id) || name.is_empty() || name.contains('/') || self.tree.objects[id].from_instance || self.tree.objects[id].name == name {
            return;
        }
        self.will_change(&format!("name {:?}", id));
        self.tree.objects[id].name = name.to_string();
    }

    /// Copies the selected objects (for Ctrl+V / Edit → Paste); gives the text for the clipboard.
    pub fn copy_selected(&mut self) -> Option<String> {
        let t = self.copy_text()?;
        self.clipboard = t.clone();
        self.status = format!("copied {} object(s)", self.selected_roots().len());
        Some(t)
    }

    /// Adds or removes an object from the selection (Ctrl+click).
    pub fn toggle_select(&mut self, id: ObjectId) {
        if let Some(i) = self.selection.iter().position(|s| *s == id) {
            self.selection.remove(i);
            if self.selected == Some(id) {
                self.selected = self.selection.last().copied();
            }
        } else {
            self.selection.push(id);
            self.selected = Some(id);
        }
    }

    pub fn is_selected(&self, id: ObjectId) -> bool {
        self.selected == Some(id) || self.selection.contains(&id)
    }

    /// The selected objects that still exist, without any whose parent is also selected.
    pub fn selected_roots(&self) -> Vec<ObjectId> {
        let tree = &self.tree;
        let mut all: Vec<ObjectId> = self.selection.iter().copied().chain(self.selected).filter(|i| tree.contains(*i)).collect();
        all.sort();
        all.dedup();
        let set = all.clone();
        all.into_iter().filter(|i| !set.iter().any(|o| o != i && tree.is_ancestor(*o, *i))).collect()
    }

    pub fn delete_selected(&mut self) {
        let ids = self.selected_roots();
        if ids.is_empty() {
            return;
        }
        if ids.iter().any(|i| Some(*i) == self.tree.root) {
            self.status = "the root object can't be deleted".into();
            return;
        }
        if ids.iter().any(|i| self.tree.objects[*i].from_instance) {
            self.status = "objects inside an instanced blueprint can't be deleted here (hide them, or edit that blueprint)".into();
            return;
        }
        self.will_change("delete");
        let parent = self.tree.objects[ids[0]].parent;
        for id in ids {
            self.tree.remove(id);
        }
        self.select(parent);
    }

    pub fn duplicate_selected(&mut self) {
        let ids = self.selected_roots();
        if ids.is_empty() || ids.iter().any(|i| self.tree.objects[*i].parent.is_none()) {
            return;
        }
        self.will_change("duplicate");
        let copy = self.tree.clone();
        let mut new = Vec::new();
        for id in ids {
            let parent = self.tree.objects[id].parent;
            new.push(self.tree.copy_subtree(&copy, id, parent));
        }
        self.selected = new.last().copied();
        self.selection = new;
    }

    /// The selected objects as text (for the clipboard): a list of blueprint-file object entries.
    pub fn copy_text(&self) -> Option<String> {
        let ids = self.selected_roots();
        if ids.is_empty() {
            return None;
        }
        let read = self.reader();
        let descs: Vec<blueprint::ObjectDesc> = ids.iter().filter_map(|i| blueprint::describe(&self.tree, *i, &read).ok()).collect();
        ron::ser::to_string_pretty(&descs, ron::ser::PrettyConfig::new().struct_names(false)).ok()
    }

    /// Pastes objects copied with `copy_text` (here or from another blueprint) next to the selection.
    pub fn paste_text(&mut self, text: &str) -> bool {
        let Ok(descs) = ron::from_str::<Vec<blueprint::ObjectDesc>>(text) else { return false };
        if descs.is_empty() || self.playing.is_some() {
            return false;
        }
        self.will_change("paste");
        let parent = self.selected.and_then(|s| self.tree.objects.get(s).and_then(|n| n.parent)).or(self.tree.root);
        let file = blueprint::BlueprintFile { format: blueprint::FORMAT, root: blueprint::ObjectDesc { name: "Paste".into(), kind: Some(gex_core::ObjectKind::Object), children: descs, ..Default::default() } };
        let Ok(tmp) = blueprint::load(&blueprint::to_text(&file), &self.reader()) else { return false };
        let troot = tmp.root.unwrap();
        let mut new = Vec::new();
        for c in tmp.objects[troot].children.clone() {
            new.push(self.tree.copy_subtree(&tmp, c, parent));
        }
        self.selected = new.last().copied();
        self.selection = new;
        true
    }

    // ---------- scripts ----------

    pub fn open_script(&mut self, res: &str, line: Option<usize>) {
        if !self.scripts.contains_key(res) {
            // A picture opens in the Sprite editor, kept as its text while it's open.
            let text = if crate::pixel::is_pixel(res) {
                match crate::pixel::load_text(self, res) {
                    Ok(t) => t,
                    Err(e) => {
                        self.status = format!("couldn't open {}: {}", res, e);
                        return;
                    }
                }
            } else {
                self.project.read_text(res).unwrap_or_default()
            };
            self.scripts.insert(
                res.to_string(),
                Script { res: res.to_string(), saved: text.clone(), text, problems: Vec::new(), checked_text: String::from("\0"), goto_line: None, vim: Default::default(), find: None },
            );
        }
        if let Some(s) = self.scripts.get_mut(res) {
            s.goto_line = line;
        }
        self.open_requests.push(res.to_string());
    }

    /// Opens a script (or a sound, a sprite, a text file) as a tab at the top of GEX.
    pub fn open_in_tab(&mut self, res: &str, line: Option<usize>) {
        self.open_script(res, line);
        self.open_requests.retain(|r| r != res);
        if !self.tab_requests.iter().any(|r| r == res) {
            self.tab_requests.push(res.to_string());
        }
    }

    pub fn save_script(&mut self, res: &str) {
        // A picture in the Sprite editor: written as the picture.
        if crate::pixel::is_pixel(res) {
            match crate::pixel::save_picture(self, res) {
                Ok(()) => {
                    if let Some(s) = self.scripts.get_mut(res) {
                        s.saved = s.text.clone();
                    }
                }
                Err(e) => self.status = format!("couldn't save {}: {}", res, e),
            }
            return;
        }
        let Some(s) = self.scripts.get_mut(res) else { return };
        let Some(p) = self.project.res_to_path(res) else { return };
        // Not changed since it was opened or saved: left as it is.
        if !s.dirty() && p.is_file() {
            self.status = format!("{} has no changes to save", res);
            return;
        }
        match gex_core::project::write_if_changed(&p, s.text.as_bytes()) {
            Ok(_) => {
                s.saved = s.text.clone();
                self.status = format!("saved {}", res);
                if gex_core::neo::is_script(&res) {
                    // A running game picks the change up at once.
                    if let Some(p) = &self.playing {
                        p.handle.reload(res);
                    }
                } else if let Some(r) = &mut self.renderer {
                    // A shader (or other file the renderer read): load it again.
                    r.reload_textures();
                }
            }
            Err(e) => {
                let m = format!("couldn't save {}: {}", res, e);
                self.log(LogKind::Error, m);
            }
        }
    }

    /// Toggles a breakpoint on a script line.
    pub fn toggle_breakpoint(&mut self, res: &str, line: usize) {
        let set = self.breakpoints.entry(res.to_string()).or_default();
        if !set.remove(&line) {
            set.insert(line);
        } else {
            self.bp_conditions.remove(&(res.to_string(), line));
        }
        self.sync_breakpoints();
    }

    /// Gives a breakpoint a condition (making the breakpoint if needed); empty removes it.
    pub fn set_breakpoint_condition(&mut self, res: &str, line: usize, expr: &str) {
        let key = (res.to_string(), line);
        if expr.trim().is_empty() {
            self.bp_conditions.remove(&key);
        } else {
            self.breakpoints.entry(res.to_string()).or_default().insert(line);
            self.bp_conditions.insert(key, expr.trim().to_string());
        }
        if let Some(p) = self.project.res_to_path(res).and_then(|p| p.canonicalize().ok()) {
            self.game_breakpoints.set_condition(p, line, expr);
        }
        self.sync_breakpoints();
    }

    /// Hands the breakpoints to the game (by the files' real paths).
    pub fn sync_breakpoints(&self) {
        for (res, lines) in &self.breakpoints {
            if let Some(p) = self.project.res_to_path(res).and_then(|p| p.canonicalize().ok()) {
                self.game_breakpoints.set(p.clone(), lines.iter().copied().collect());
                for l in lines {
                    self.game_breakpoints.set_condition(p.clone(), *l, self.bp_conditions.get(&(res.clone(), *l)).map(|s| s.as_str()).unwrap_or(""));
                }
            }
        }
        self.game_breakpoints.set_watches(self.watches.clone());
    }

    /// The text of a script: the open buffer if it's open, else the file.
    pub fn script_text(&self, res: &str) -> String {
        match self.scripts.get(res) {
            Some(s) => s.text.clone(),
            None => self.project.read_text(res).unwrap_or_default(),
        }
    }

    /// A script as the JLB it runs as (a neoScript turned into JLB; a typed one as it is).
    pub fn script_jlb(&self, res: &str) -> String {
        gex_core::neo::source(res, self.script_text(res))
    }

    /// Makes a new script file for an object and attaches it.
    pub fn new_script_for(&mut self, id: ObjectId, neo: bool) -> Option<String> {
        self.new_script_named(id, "", neo)
    }

    /// Turns a neoScript into the typed JLB script it runs as (next to it, with its name), and
    /// everything using it uses that instead. A copy of the neoScript goes to .trash.
    pub fn convert_neo(&mut self, res: &str) -> Result<String, String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        self.save_script(res);
        let path = self.project.res_to_path(res).ok_or("not a project file")?;
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let kept = self.project.dir.join(".trash").join(stamp.to_string()).join(res.trim_start_matches("res://"));
        let _ = std::fs::create_dir_all(kept.parent().unwrap());
        std::fs::write(&kept, &text).map_err(|e| e.to_string())?;
        let jlb = gex_core::neo::source(res, text);
        let jlb = jlb.replacen(">> Made from a neoScript: change the sheet, not this.", &format!(">> Made from the neoScript {}.", gex_core::neo::script_name(res)), 1);
        let dir = res.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_else(|| "res:/".into());
        let dir = if dir.ends_with(':') { format!("{}/", dir) } else { dir };
        let name = crate::files::free_name(&self.project, &dir, &format!("{}.jlb", gex_core::neo::script_name(res))).ok_or("no free name")?;
        let new_name = name.rsplit('/').next().unwrap_or(&name).to_string();
        std::fs::write(&path, jlb).map_err(|e| e.to_string())?;
        self.scripts.remove(res);
        let new = self.rename_asset(res, &new_name)?;
        self.open_script(&new, None);
        Ok(new)
    }

    /// Adds an event to an object the way picking it from "Add event" does: in a script of
    /// its own named after the object and the event ("bullet_step"), made and attached if it
    /// isn't there yet, and opened at the event.
    pub fn add_event_script(&mut self, id: ObjectId, signature: &str) {
        let event: String = signature.chars().take_while(|c| *c != '(').collect();
        let event = event.trim_start_matches("on_").to_string();
        let wanted = format!("{}_{}.jlb", Self::script_base(&self.tree.objects[id].name), event);
        // The event may be there already, in any of the object's scripts: go to it.
        let def = format!("{}(", signature.chars().take_while(|c| *c != '(').collect::<String>());
        let scripts = self.tree.objects[id].scripts.clone();
        let has = |s: &&String| {
            let text = self.scripts.get(*s).map(|o| o.text.clone()).or_else(|| self.project.read_text(s).ok()).unwrap_or_default();
            text.lines().any(|l| l.trim_start().strip_prefix("DEF ").is_some_and(|r| r.trim_start().starts_with(&def)))
        };
        let have = scripts.iter().find(has).or_else(|| scripts.iter().find(|s| s.rsplit('/').next() == Some(wanted.as_str()))).cloned();
        if let Some(res) = have.or_else(|| self.new_script_named(id, &event, false)) {
            self.add_event(&res, signature);
        }
    }

    /// A file name for an object's script: its name in lowercase with underscores.
    fn script_base(name: &str) -> String {
        let base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        if base.is_empty() { "script".to_string() } else { base }
    }

    /// The name a new script for an object starts as ("player", "player_2"...), for asking.
    pub fn new_script_suggestion(&self, id: ObjectId, neo: bool) -> String {
        let ext = if neo { "neo" } else { "jlb" };
        let base = Self::script_base(&self.tree.objects[id].name);
        let dir = self.script_dir();
        let mut name = base.clone();
        let mut i = 2;
        while self.project.res_to_path(&format!("{}/{}.{}", dir, name, ext)).is_some_and(|p| p.exists()) {
            name = format!("{}_{}", base, i);
            i += 1;
        }
        name
    }

    /// Where new scripts for this blueprint's objects go: beside it.
    fn script_dir(&self) -> String {
        self.blueprint_res.as_deref().and_then(|r| r.rsplit_once('/')).map(|(d, _)| d.trim_end_matches('/').to_string()).filter(|d| d.len() > "res:/".len()).unwrap_or_else(|| "res:/".into())
    }

    /// A script with the name given (asked for in Events → New script), attached and opened.
    pub fn new_script_called(&mut self, id: ObjectId, name: &str, neo: bool) -> Result<String, String> {
        let ext = if neo { "neo" } else { "jlb" };
        let name = name.trim().trim_end_matches(&format!(".{}", ext)).trim();
        let clean: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        if clean.is_empty() {
            return Err("give it a name".into());
        }
        let res = format!("{}/{}.{}", self.script_dir(), clean, ext);
        let p = self.project.res_to_path(&res).ok_or("not a project folder")?;
        if p.exists() {
            return Err(format!("there's already a {}.{} here", clean, ext));
        }
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { format!(">> {}'s script. `self` is the object.\n", self.tree.objects[id].name) };
        let _ = std::fs::create_dir_all(p.parent().ok_or("no folder")?);
        std::fs::write(&p, text).map_err(|e| format!("couldn't make {}: {}", res, e))?;
        self.will_change("script");
        self.tree.objects[id].scripts.push(res.clone());
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Ok(res)
    }

    /// Makes a script for an object, attaches and opens it. `event`: the event it's for
    /// (part of its name), or "" for a general script.
    fn new_script_named(&mut self, id: ObjectId, event: &str, neo: bool) -> Option<String> {
        let ext = if neo { "neo" } else { "jlb" };
        let base = Self::script_base(&self.tree.objects[id].name);
        let base = if event.is_empty() { base } else { format!("{}_{}", base, event) };
        // Next to the blueprint it's for (no folders are made for you).
        let dir = self.blueprint_res.as_deref().and_then(|r| r.rsplit_once('/')).map(|(d, _)| d.trim_end_matches('/').to_string()).filter(|d| d.len() > "res:/".len()).unwrap_or_else(|| "res:/".into());
        let mut res = format!("{}/{}.{}", dir, base, ext);
        let mut i = 2;
        while self.project.res_to_path(&res).is_some_and(|p| p.exists()) {
            res = format!("{}/{}_{}.{}", dir, base, i, ext);
            i += 1;
        }
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { format!(">> {}'s script. `self` is the object.\n", self.tree.objects[id].name) };
        let p = self.project.res_to_path(&res)?;
        let _ = std::fs::create_dir_all(p.parent()?);
        if let Err(e) = std::fs::write(&p, text) {
            self.log(LogKind::Error, format!("couldn't make {}: {}", res, e));
            return None;
        }
        self.will_change("script");
        self.tree.objects[id].scripts.push(res.clone());
        self.open_script(&res, None);
        Some(res)
    }

    /// Adds an event function to a script (if it isn't there) and opens it there.
    pub fn add_event(&mut self, res: &str, signature: &str) {
        self.open_script(res, None);
        let name: String = signature.chars().take_while(|c| *c != '(').collect();
        let Some(s) = self.scripts.get_mut(res) else { return };
        let line = s.text.lines().position(|l| {
            let l = l.trim_start();
            l.strip_prefix("DEF ").is_some_and(|r| r.trim_start().starts_with(&format!("{}(", name)))
        });
        let line = match line {
            Some(l) => l + 1,
            None => {
                if !s.text.ends_with('\n') && !s.text.is_empty() {
                    s.text.push('\n');
                }
                let at = s.text.lines().count() + 2;
                s.text.push_str(&format!("\nDEF {} {{\n\t\n}}\n", signature));
                at
            }
        };
        s.goto_line = Some(line + 1);
    }

    // ---------- playing ----------

    /// Before Play (F5): the main blueprint is opened, to run the game from its start; the
    /// one being edited opens again when the game stops.
    pub fn play_from_start(&mut self) {
        let main = self.project.config.main_blueprint.clone();
        if self.blueprint_res.as_deref() == Some(main.as_str()) || !self.project.res_to_path(&main).is_some_and(|p| p.is_file()) {
            return;
        }
        let back = self.blueprint_res.clone();
        self.open_blueprint(&main);
        if self.blueprint_res.as_deref() == Some(main.as_str()) {
            self.return_to = back;
        }
    }

    pub fn play(&mut self) {
        if self.playing.is_some() {
            return;
        }
        if self.blueprint_res.is_none() {
            self.status = "nothing to play yet: make a blueprint first (+ in Assets)".into();
            return;
        }
        // Scripts and the blueprints a game switches to run from disk: everything is saved first.
        self.save_all();
        self.logs.retain(|l| l.kind == LogKind::Error && l.file.is_none());
        self.sync_breakpoints();
        let handle = GameHandle::start_with(self.project.clone(), self.tree.clone(), self.blueprint_res.as_deref().unwrap_or(""), self.game_breakpoints.clone());
        self.playing = Some(Playing {
            handle,
            profiled: None,
            list: gex_core::render::extract(&self.tree),
            tree: self.tree.clone(),
            last: Instant::now(),
            keys: HashSet::new(),
            taps: HashSet::new(),
            wheel: 0.0,
            ui_events: Vec::new(),
            axes: Default::default(),
            mouse: [0.0; 2],
            buttons: HashSet::new(),
            game_camera: true,
            blueprint: String::new(),
            focus_view: true,
            mouse_delta: [0.0; 2],
            stats: Default::default(),
            last_frame: Instant::now(),
            hitch: crate::hitch::HitchLog::new(&self.project.config.name),
            step: None,
            locked: false,
            lock_suspended: false,
        });
        self.status = "F5 or F6 stops the game".into();
    }

    pub fn stop(&mut self) {
        if let Some(mut p) = self.playing.take() {
            p.handle.stop();
            for m in p.handle.poll() {
                if let FromGame::Stopped { logs } | FromGame::Frame { logs, .. } = m {
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                }
            }
            if let Some(s) = p.hitch.summary() {
                self.log(gex_script::LogKind::Info, s);
            }
            self.status = "stopped".into();
        }
    }

    /// Runs one step of the play loop: ask for a frame, take what came back.
    pub fn pump_game(&mut self) {
        let Some(p) = &mut self.playing else { return };
        let mut stopped = false;
        let mut paused_at = None;
        for m in p.handle.poll() {
            match m {
                FromGame::Frame { list, tree, blueprint, logs, stats } => {
                    if let Some(b) = blueprint {
                        p.blueprint = b;
                    }
                    p.step = Some(stats.clone());
                    p.stats.push_back((p.last_frame.elapsed().as_secs_f32() * 1000.0, stats));
                    p.last_frame = Instant::now();
                    while p.stats.len() > 240 {
                        p.stats.pop_front();
                    }
                    p.list = list;
                    if let Some(t) = tree {
                        p.tree = t;
                    }
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                }
                FromGame::Stopped { logs } => {
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                    stopped = true;
                }
                FromGame::Paused(at) => paused_at = Some(at),
            }
        }
        if stopped {
            if let Some(s) = self.playing.as_ref().and_then(|p| p.hitch.summary()) {
                self.log(gex_script::LogKind::Info, s);
            }
            self.playing = None;
            self.status = "the game ended".into();
            return;
        }
        if let Some(at) = paused_at {
            // Show where it stopped.
            if let Some(res) = self.project.dir.canonicalize().ok().and_then(|d| std::path::Path::new(&at.file).strip_prefix(&d).ok().map(|r| format!("res://{}", r.to_string_lossy().replace('\\', "/")))) {
                self.open_script(&res, Some(at.line));
            }
            self.status = format!("paused at line {}: F8 continue, F10 step, F5 or F6 stop", at.line);
            return;
        }
        let Some(p) = &mut self.playing else { return };
        if p.handle.paused.is_some() {
            return;
        }
        let now = Instant::now();
        if !p.handle.waiting {
            let dt = now.duration_since(p.last).as_secs_f64();
            p.last = now;
            let mut keys = p.keys.clone();
            keys.extend(p.taps.drain());
            p.handle.request_frame(gex_script::FrameInput {
                dt,
                keys,
                mouse: p.mouse,
                buttons: p.buttons.clone(),
                wheel: std::mem::take(&mut p.wheel),
                mouse_delta: std::mem::take(&mut p.mouse_delta),
                axes: p.axes.clone(),
                ui: std::mem::take(&mut p.ui_events),
                fullscreen: None,
                profile: p.profiled.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0),
            });
        }
    }

    /// The tree to show in the hierarchy/inspector: the live game's while playing.
    pub fn view_tree(&self) -> &BlueprintTree {
        match &self.playing {
            Some(p) => &p.tree,
            None => &self.tree,
        }
    }
}

impl EditorState {
    /// Makes a standalone copy of the game in `dest`: the GEX program (renamed after the
    /// game) and the project's own files in dest/game. Files from mounted game installs are
    /// never copied; blueprints or scripts that use them are listed as warnings.
    /// Exports for this computer, named after the project.
    #[allow(dead_code)]
    pub fn export_game(&mut self, dest: &Path) -> Result<Vec<String>, String> {
        let p = crate::export::Platform::current();
        let player = crate::export::local_player(p).ok_or("can't find the GEX player")?;
        self.export_game_for(dest, p, &player, &self.project.config.name.clone())
    }

    /// Build: saves everything, copies the game as it is now to a temporary folder and runs
    /// that in a window of its own, with the project's own window and graphics settings. The
    /// copy is deleted when the game closes; nothing is kept (unlike Export).
    pub fn build_and_run(&mut self) {
        self.build = None; // closes a build that's still running
        self.save_all();
        // Like Play, it starts from the project's main blueprint (as players get it).
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("gex-build-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        let run = || -> Result<Build, String> {
            let mut stack = vec![self.project.dir.clone()];
            while let Some(d) = stack.pop() {
                let out = dir.join(d.strip_prefix(&self.project.dir).unwrap());
                std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                let top = d == self.project.dir;
                for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
                    let name = e.file_name();
                    let n = name.to_string_lossy();
                    // Not the game's: hidden folders, and exports and builds (kept off GitHub too).
                    if n.starts_with('.') || (top && (n == "export" || n == "target")) {
                        continue;
                    }
                    if e.path().is_dir() {
                        stack.push(e.path());
                    } else {
                        std::fs::copy(e.path(), out.join(&name)).map_err(|x| format!("{}: {}", e.path().display(), x))?;
                    }
                }
            }
            {
                // This computer's mounts too (they're kept apart from the project file).
                let cfg = self.project.config.clone();
                let text = ron::ser::to_string_pretty(&cfg, ron::ser::PrettyConfig::new().struct_names(false)).map_err(|e| e.to_string())?;
                std::fs::write(dir.join(gex_core::project::PROJECT_FILE), text).map_err(|e| e.to_string())?;
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let mut child = std::process::Command::new(exe)
                .arg("--play")
                .arg(&dir)
                .env("GEX_STOP_ON_EOF", "1")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("couldn't start the game: {}", e))?;
            // What the game prints comes back to the console.
            let (tx, lines) = std::sync::mpsc::channel();
            if let Some(err) = child.stderr.take() {
                std::thread::spawn(move || {
                    use std::io::BufRead;
                    for l in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                });
            }
            Ok(Build { child, dir: dir.clone(), lines })
        };
        match run() {
            Ok(b) => {
                self.build = Some(b);
                self.status = "Built. The game is running in its own window.".into();
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                self.log(LogKind::Error, format!("Build: {}", e));
            }
        }
    }

    /// Looks after the built game: passes on what it prints, and cleans up once it's closed.
    /// True while it's running.
    pub fn poll_build(&mut self) -> bool {
        let Some(b) = self.build.as_mut() else { return false };
        let lines: Vec<String> = b.lines.try_iter().collect();
        let status = b.child.try_wait().unwrap_or(None);
        let done = status.is_some() || b.child.try_wait().is_err();
        for l in lines {
            // A crash or an error from the player is the game's; its other notes (graphics
            // driver and such) aren't.
            if let Some(e) = l.strip_prefix("[ERROR] gex: ") {
                self.log(LogKind::Error, format!("Built game: {}", e));
                continue;
            }
            if l.starts_with('[') || l.starts_with("ALSA") || l.starts_with("libEGL") || l.trim().is_empty() {
                continue;
            }
            match l.strip_prefix("ERROR: ") {
                Some(e) => self.log(LogKind::Error, e.to_string()),
                None => self.log(LogKind::Print, l),
            }
        }
        if done {
            self.build = None;
            self.status = "The built game was closed.".into();
            if status.is_some_and(|s| !s.success()) {
                self.log(LogKind::Error, "The built game stopped with an error.");
            }
        }
        !done
    }

    /// Copies the game into `game_dir` as an exported game has it: every file but hidden ones
    /// (and `skip`, the export's own folder), the project file without mounts (an exported game
    /// reads only its own files), and copies of the installed fonts it asks for by name, so it
    /// looks the same everywhere. Returns the number of files and any warnings.
    pub fn stage_game(&mut self, game_dir: &Path, skip: &Path) -> Result<(usize, Vec<String>), String> {
        self.save_all();
        gex_export::stage::stage_game(&self.project, game_dir, skip)
    }

    /// The game's icon (the GEX game icon when the project has none or it won't load).
    fn export_icon(&self, warnings: &mut Vec<String>) -> image::RgbaImage {
        let fallback = || image::load_from_memory(crate::GAME_ICON).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
        if self.project.config.icon.is_empty() {
            return fallback();
        }
        match gex_assets::load_image(&self.vfs, &self.project.config.icon) {
            Ok(img) => image::RgbaImage::from_raw(img.width, img.height, img.pixels).unwrap_or_else(fallback),
            Err(e) => {
                warnings.push(format!("couldn't read the icon {}: {}", self.project.config.icon, e));
                fallback()
            }
        }
    }

    /// Exports for Windows, Linux or macOS as a folder in `dest`: the player program (named
    /// after the game, with its icon on Windows; inside `Name.app` on macOS) next to the game.
    pub fn export_game_for(&mut self, dest: &Path, platform: crate::export::Platform, player: &Path, name: &str) -> Result<Vec<String>, String> {
        self.desktop_folder(dest, dest, platform, player, name)
    }

    /// `export_game_for` into `dest`, leaving `skip` (the folder exports go in) out of the game.
    fn desktop_folder(&mut self, dest: &Path, skip: &Path, platform: crate::export::Platform, player: &Path, name: &str) -> Result<Vec<String>, String> {
        use crate::export::Platform;
        let name = crate::export::program_name(name);
        let (target, game_dir) = crate::export::layout(dest, platform, &name);
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut program = std::fs::read(player).map_err(|e| format!("reading the player {}: {}", player.display(), e))?;
        let mut warnings = Vec::new();
        if platform == Platform::Windows {
            let icon = self.export_icon(&mut warnings);
            match crate::export::set_exe_icon(&program, icon.as_raw(), icon.width(), icon.height()) {
                Ok(p) => program = p,
                Err(e) => warnings.push(format!("the program keeps the GEX icon: {}", e)),
            }
        }
        std::fs::write(&target, &program).map_err(|e| format!("writing the program: {}", e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
        }
        if platform == Platform::MacOs {
            // Finder wants an .icns; the window and Dock icon is set when the game runs.
            let contents = target.parent().and_then(|p| p.parent()).unwrap();
            std::fs::write(contents.join("Info.plist"), crate::export::info_plist(&name)).map_err(|e| e.to_string())?;
        }
        let (files, w) = self.stage_game(&game_dir, skip)?;
        warnings.extend(w);
        // Steam's library goes next to the program (from the folder set in Project settings →
        // Online: the Steamworks SDK's redistributable_bin, or a folder with just the file).
        let online = &self.project.config.online;
        if online.steam_app != 0 && !online.steam_lib_dir.trim().is_empty() {
            let want = match platform {
                Platform::Windows => "steam_api64.dll",
                Platform::MacOs => "libsteam_api.dylib",
                _ => "libsteam_api.so",
            };
            match find_file(Path::new(online.steam_lib_dir.trim()), want, 4) {
                Some(f) => {
                    if let Some(dir) = target.parent() {
                        std::fs::copy(&f, dir.join(want)).map_err(|e| format!("couldn't copy {}: {}", want, e))?;
                    }
                }
                None => warnings.push(format!("Steam: {} isn't in {} (Project settings → Online), so achievements won't reach Steam", want, online.steam_lib_dir)),
            }
        }
        self.status = format!("exported {} file(s) to {}", files, dest.display());
        Ok(warnings)
    }

    /// Exports the game: for `platform`, as `kind` (an installer, a portable .zip...), named
    /// `name`, into `dest`, with the player for that platform (a program for Windows, macOS and
    /// Linux; a folder for the others). Returns what was made and any warnings.
    pub fn export(&mut self, dest: &Path, platform: crate::export::Platform, kind: crate::export::Kind, player: &Path, name: &str) -> Result<(PathBuf, Vec<String>), String> {
        use crate::export::{Kind, Platform};
        if !crate::export::kinds(platform).contains(&kind) {
            return Err(format!("{} games can't be exported as {}", platform.label(), kind.label(platform)));
        }
        std::fs::create_dir_all(dest).map_err(|e| format!("{}: {}", dest.display(), e))?;
        let file_name = crate::export::program_name(name);
        let title = name.trim().to_string();
        let title = if title.is_empty() { self.project.config.name.clone() } else { title };
        // Everything is put together in a hidden folder first, then packed into what's made.
        let stage = dest.join(format!(".gex-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&stage);
        let r = (|| -> Result<(PathBuf, Vec<String>), String> {
            let version = format!("1.0.{}", gex_export::build_number());
            let id = gex_export::Game { name: title.clone(), pack: Vec::new(), icon: None, landscape: true }.app_id();
            if platform.is_desktop() {
                let mut warnings = self.desktop_folder(&stage, dest, platform, player, &file_name)?;
                let out = match (platform, kind) {
                    (Platform::Windows, Kind::Installer) => {
                        let out = dest.join(format!("{} Setup.exe", file_name));
                        let program = std::fs::read(stage.join(format!("{}.exe", file_name))).map_err(|e| e.to_string())?;
                        let info = gex_export::windows::SetupInfo { name: title.clone(), id, version, exe: format!("{}.exe", file_name), options: self.project.config.installer.clone() };
                        let icon = self.export_icon(&mut warnings);
                        let icon = gex_export::Game { name: String::new(), pack: Vec::new(), icon: Some(icon), landscape: true }.icon_png(128, &[]);
                        gex_export::windows::setup(&program, &stage.join("game"), &info, &icon, &out)?;
                        out
                    }
                    (Platform::MacOs, Kind::Installer) => {
                        let out = dest.join(format!("{}.pkg", file_name));
                        gex_export::macos::pkg(&stage.join(format!("{}.app", file_name)), &format!("Contents/MacOS/{}", file_name), &title, &id, &version, &out)?;
                        warnings.push("the installer isn't signed by Apple: the first time, Mac users right-click it and choose Open".into());
                        out
                    }
                    (Platform::Linux, Kind::Installer) => {
                        let out = dest.join(format!("{}_{}_amd64.deb", gex_export::package_name(&title), version));
                        let mut icon = Vec::new();
                        let img = self.export_icon(&mut warnings);
                        let img = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3);
                        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut icon), image::ImageFormat::Png).map_err(|e| e.to_string())?;
                        gex_export::linux::deb(&stage, &file_name, &title, &version, &icon, &out)?;
                        out
                    }
                    (Platform::MacOs, _) => {
                        let out = dest.join(format!("{} (macOS).zip", file_name));
                        let exe = format!("Contents/MacOS/{}", file_name);
                        gex_export::archive::zip_folder(&stage.join(format!("{}.app", file_name)), &format!("{}.app/", file_name), &out, &|r| r == exe)?;
                        out
                    }
                    (_, _) => {
                        let out = dest.join(format!("{} ({}).zip", file_name, platform.label()));
                        let exe = if platform == Platform::Windows { format!("{}.exe", file_name) } else { file_name.clone() };
                        gex_export::archive::zip_folder(&stage, &format!("{}/", file_name), &out, &|r| r == exe)?;
                        out
                    }
                };
                return Ok((out, warnings));
            }
            // The web, Android and iOS: the game packed into the player made for it.
            let game_dir = stage.join("game");
            let (_, mut warnings) = self.stage_game(&game_dir, dest)?;
            let project_text = std::fs::read_to_string(game_dir.join(gex_core::project::PROJECT_FILE)).map_err(|e| e.to_string())?;
            let pack = gex_player::pack::pack(&game_dir, &project_text)?;
            let icon = Some(self.export_icon(&mut warnings));
            let d = &self.project.config.display;
            let game = gex_export::Game { name: title.clone(), pack, icon, landscape: d.width >= d.height };
            let out = match (platform, kind) {
                (Platform::Web, _) => {
                    let app = kind == Kind::Installer;
                    let site = stage.join("site");
                    gex_export::web::export(&site, player, &game, app)?;
                    let out = dest.join(format!("{} ({}).zip", file_name, if app { "web app" } else { "web" }));
                    gex_export::archive::zip_folder(&site, "", &out, &|_| false)?;
                    out
                }
                (Platform::Android, Kind::Store) => {
                    let out = dest.join(format!("{}.aab", file_name));
                    let key = gex_export::aab::upload_key(&config_dir().join("android-upload-key.pem"))?;
                    gex_export::aab::bundle(&out, &android_libs(player)?, &game, &key)?;
                    out
                }
                (Platform::Android, _) => {
                    let out = dest.join(format!("{}.apk", file_name));
                    let key = gex_export::android::signing_key(&android_key_file())?;
                    gex_export::android::export(&out, &android_libs(player)?, &game, &key)?;
                    out
                }
                (Platform::Ios, _) => {
                    let out = dest.join(format!("{}.ipa", file_name));
                    gex_export::ios::export(&out, &player.join("GEX.app"), &game)?;
                    out
                }
                _ => unreachable!(),
            };
            Ok((out, warnings))
        })();
        let _ = std::fs::remove_dir_all(&stage);
        let (out, warnings) = r?;
        self.status = format!("exported {}", out.display());
        Ok((out, warnings))
    }
}

/// The Android player's libraries: (ABI, file), the player's own and those it needs (the C++
/// library video decoding uses).
fn android_libs(player: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    gex_export::android::player_libs(player)
}

/// The key exported Android apps are signed with: made once on this computer and kept (phones
/// only update an app with one signed by the same key).
pub fn android_key_file() -> PathBuf {
    config_dir().join("android-signing.pem")
}

/// Where the editor keeps its own settings (recent projects).
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("gex")
}

/// The Half-Life 2 mount set on this computer, for every project: Some(Some(m)) mounted,
/// Some(None) turned off, None never set (projects keep their own).
pub fn shared_hl2() -> Option<Option<gex_core::project::MountConfig>> {
    let text = std::fs::read_to_string(config_dir().join("hl2_mount.ron")).ok()?;
    ron::from_str(&text).ok()
}

pub fn set_shared_hl2(m: Option<&gex_core::project::MountConfig>) {
    let _ = std::fs::create_dir_all(config_dir());
    if let Ok(text) = ron::to_string(&m) {
        let _ = std::fs::write(config_dir().join("hl2_mount.ron"), text);
    }
}

/// Gives a project this computer's Half-Life 2 mount (or takes it away when it was turned
/// off), saving the project when that changes it. True if it changed.
pub fn apply_shared_hl2(p: &mut gex_core::project::Project) -> bool {
    let shared = shared_hl2();
    if shared.is_none() {
        // Never set on this computer: a project that has it mounted sets it for all.
        // (Only when it's there: a project from another computer names that computer's folder.)
        if let Some(m) = p.config.mounts.iter().find(|m| m.scheme == "hl2" && matches!(&m.kind, gex_core::project::MountKind::SourceGame { install, games } if install.is_dir() && games.iter().all(|g| gex_assets::source::HL2_GAMES.contains(&g.as_str())))) {
            set_shared_hl2(Some(m));
        }
    }
    apply_hl2(p, shared)
}

fn apply_hl2(p: &mut gex_core::project::Project, shared: Option<Option<gex_core::project::MountConfig>>) -> bool {
    let now: Vec<_> = p.config.mounts.iter().filter(|m| m.scheme == "hl2").cloned().collect();
    let Some(shared) = shared else { return false };
    let want: Vec<_> = shared.into_iter().collect();
    if now == want {
        return false;
    }
    p.config.mounts.retain(|m| m.scheme != "hl2");
    p.config.mounts.extend(want);
    let _ = p.save();
    true
}

pub fn recent_projects() -> Vec<PathBuf> {
    std::fs::read_to_string(config_dir().join("recent.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(PathBuf::from)
        .filter(|p| p.join(gex_core::project::PROJECT_FILE).is_file())
        .collect()
}

pub fn remember_project(dir: &Path) {
    let mut list = recent_projects();
    list.retain(|p| p != dir);
    list.insert(0, dir.to_path_buf());
    list.truncate(40);
    let _ = std::fs::create_dir_all(config_dir());
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = std::fs::write(config_dir().join("recent.txt"), text.join("\n"));
}

fn write_recent(list: &[PathBuf]) {
    let _ = std::fs::create_dir_all(config_dir());
    let text: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = std::fs::write(config_dir().join("recent.txt"), text.join("\n"));
}

/// Takes a project off the launcher's list (its folder isn't touched).
pub fn forget_project(dir: &Path) {
    let mut list = recent_projects();
    list.retain(|p| p != dir);
    write_recent(&list);
}

/// A project's folder was renamed.
pub fn replace_project(old: &Path, new: &Path) {
    let list: Vec<PathBuf> = recent_projects().into_iter().map(|p| if p == old { new.to_path_buf() } else { p }).collect();
    // recent_projects drops folders that are gone; the new one exists by now.
    let mut list = list;
    if !list.iter().any(|p| p == new) {
        list.insert(0, new.to_path_buf());
    }
    write_recent(&list);
}

/// A built game running in its own window, and the temporary folder it runs from.
pub struct Build {
    child: std::process::Child,
    dir: PathBuf,
    lines: std::sync::mpsc::Receiver<String>,
}

impl Drop for Build {
    fn drop(&mut self) {
        // Asked to close (its input ends), so the game finishes properly (saves written);
        // stopped outright if it hasn't closed in a few seconds.
        drop(self.child.stdin.take());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod hl2_mount_tests {
    use gex_core::project::{MountConfig, MountKind, Project};

    #[test]
    fn the_computers_hl2_mount_reaches_every_project() {
        let dir = std::env::temp_dir().join(format!("gex-hl2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = crate::templates::create_project(&dir, "Plain").unwrap();
        let m = MountConfig { scheme: "hl2".into(), kind: MountKind::SourceGame { install: "C:/Steam/Half-Life 2".into(), games: vec!["hl2".into()] } };
        // Mounted on this computer: a project without it gets it, saved.
        assert!(super::apply_hl2(&mut p, Some(Some(m.clone()))));
        assert_eq!(Project::open(&dir).unwrap().config.mounts, vec![m.clone()]);
        // Already the same: nothing to do.
        assert!(!super::apply_hl2(&mut p, Some(Some(m.clone()))));
        // Turned off on this computer: taken away.
        assert!(super::apply_hl2(&mut p, Some(None)));
        assert!(Project::open(&dir).unwrap().config.mounts.is_empty());
        // Never set: the project keeps its own.
        p.config.mounts.push(m.clone());
        assert!(!super::apply_hl2(&mut p, None));
        assert_eq!(p.config.mounts, vec![m]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A file by name somewhere in a folder (a few levels down), 64-bit folders first.
fn find_file(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subs.sort_by_key(|p| !p.to_string_lossy().contains("64"));
    subs.iter().find_map(|d| find_file(d, name, depth - 1))
}
