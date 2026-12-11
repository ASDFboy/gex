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

mod files;
mod scripts;
mod export;
mod overrides;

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
    /// Paused with the Pause button: no frames run, except `steps` more (Next frame).
    pub frozen: bool,
    pub steps: u32,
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
    /// The game's GLOBAL variables (name, value as written), a few times a second.
    pub globals: Vec<(String, String)>,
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
    /// The view's handles move and turn the selected object's origin instead of the object
    /// (the toolbar's Object / Origin switch).
    pub origin_mode: bool,
    pub undo: Vec<BlueprintTree>,
    pub redo: Vec<BlueprintTree>,
    last_change: Option<(String, Instant)>,
    /// A change being made by a drag (one undo step for all of it), and the redo steps from
    /// before it (put back if the drag changed nothing).
    open_change: Option<(String, Vec<BlueprintTree>)>,
    /// A change was made since the last undo step: what changed on instances is marked as set
    /// on them (see overrides.rs).
    mark_pending: bool,
    /// The instanced blueprints as their files are now, for Reset (see overrides.rs).
    base_cache: std::cell::RefCell<HashMap<String, (Instant, BlueprintTree)>>,
    pub logs: Vec<LogLine>,
    pub scripts: HashMap<String, Script>,
    /// Scripts the dock should open as tabs.
    pub open_requests: Vec<String>,
    /// Scripts (and other sheets) asked for as tabs at the top rather than windows.
    pub tab_requests: Vec<String>,
    /// What the Properties panel remembers per object (folded sections, scroll).
    pub inspector_mem: crate::inspector_mem::Mem,
    /// Which blocks of each script are folded (kept in the project's .gex/folds.ron).
    pub folds: crate::folds::Mem,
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
    pub collider_color: [f32; 4],
    /// Particles play in the blueprint view (View tools: Particles).
    pub animate_particles: bool,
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
            origin_mode: false,
            snap2: 0.0,
            snap3: 0.0,
            snap_angle: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_change: None,
            open_change: None,
            mark_pending: false,
            base_cache: Default::default(),
            logs: Vec::new(),
            scripts: HashMap::new(),
            open_requests: Vec::new(),
            tab_requests: Vec::new(),
            inspector_mem: Default::default(),
            folds: Default::default(),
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
            collider_color: crate::view_tools::COLLIDER_COLOR,
            animate_particles: true,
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
        self.logs.push(LogLine { kind, text: text.into(), file: None, line: 0 , details: String::new() });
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
                let p = gex_assets::picture_settings(&self.vfs, path)?;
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
        let origin = self.picture_meta(&path).map(|(m, _)| m.origin);
        let n = &mut self.tree.objects[id];
        n.keep_origin_on_resize("width", size.x as f64);
        n.keep_origin_on_resize("height", size.y as f64);
        n.props.insert("width".into(), gex_core::Variant::Num(size.x as f64));
        n.props.insert("height".into(), gex_core::Variant::Num(size.y as f64));
        // A picture with sprite settings says where its origin is.
        if let Some([x, y]) = origin {
            n.transform.origin.x = x;
            n.transform.origin.y = y;
        }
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
        self.mark_overrides();
        self.mark_pending = false;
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
        self.mark_overrides();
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
            crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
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

    /// Autosave: saves the changed blueprints and scripts (not pictures, and not a blueprint
    /// that was never saved, which has no file yet). The versions written over are kept (see
    /// backups.rs). Gives whether anything was saved.
    pub fn autosave(&mut self) -> bool {
        if self.playing.is_some() {
            return false;
        }
        self.mark_overrides();
        let mut any = false;
        if self.blueprint_res.is_some() && self.blueprint_dirty() {
            let status = self.status.clone();
            self.save_blueprint();
            self.status = status;
            any = true;
        }
        let dirty: Vec<String> = self.scripts.values().filter(|s| s.dirty() && crate::backups::backed_up(&s.res)).map(|s| s.res.clone()).collect();
        for r in dirty {
            let status = self.status.clone();
            self.save_script(&r);
            self.status = status;
            any = true;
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
                crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
                if gex_core::project::write_if_changed(&p, text.as_bytes()).is_ok() {
                    self.docs[i].blueprint_saved = text;
                    self.rebuild_users(users);
                    any = true;
                }
            }
        }
        if any {
            self.status = "autosaved".into();
        }
        any
    }

    /// Saves every changed script and every changed open blueprint (the other tabs' too).
    /// Only files whose contents change are written; the rest of the project isn't touched.
    pub fn save_all(&mut self) {
        self.mark_overrides();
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
                crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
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
    /// The files check_outside_changes reads: open scripts and blueprints, and the pictures shown.
    pub fn watched_files(&self) -> Vec<PathBuf> {
        let mut res: Vec<String> = self.scripts.keys().cloned().collect();
        res.extend(self.blueprint_res.iter().cloned());
        res.extend(self.docs.iter().filter_map(|d| d.blueprint_res.clone()));
        res.extend(self.ui_images.keys().filter(|p| p.starts_with("res://")).cloned());
        for (_, n) in self.tree.objects.iter() {
            for v in n.props.values() {
                if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                    if p.starts_with("res://") && gex_assets::image_load::is_image(p) {
                        res.push(p.clone());
                    }
                }
            }
        }
        res.sort();
        res.dedup();
        res.iter().filter_map(|r| self.project.res_to_path(r)).collect()
    }

    /// Reads again what another program changed (see outside.rs). False when it was checked
    /// less than a second ago.
    pub fn check_outside_changes(&mut self) -> bool {
        if self.outside_checked.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0) {
            return false;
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
            return true;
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
        true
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
        // Inside a drag: its one step already holds the tree from before.
        match &self.open_change {
            Some((w, _)) if w == what => return,
            Some(_) => self.end_change(false),
            None => {}
        }
        self.mark_overrides();
        self.mark_pending = true;
        crate::undo_steps::blueprint_changed();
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

    /// A drag starts: one undo step for all of it, however long it takes (`end_change` at the end).
    pub fn begin_change(&mut self, what: &str) {
        if self.playing.is_some() {
            return;
        }
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = true;
        let redo = std::mem::take(&mut self.redo);
        self.undo.push(self.tree.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.last_change = None;
        self.open_change = Some((what.to_string(), redo));
    }

    /// The drag ended. `nothing_changed`: it was only a click, so its step goes and redo is as it was.
    pub fn end_change(&mut self, nothing_changed: bool) {
        if let Some((_, redo)) = self.open_change.take() {
            if nothing_changed {
                self.undo.pop();
                self.redo = redo;
            } else {
                crate::undo_steps::blueprint_changed();
            }
        }
        self.last_change = None;
    }

    pub fn undo(&mut self) {
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = false;
        if let Some(t) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.tree, t));
            self.fix_selection();
            self.last_change = None;
        }
    }
    pub fn redo(&mut self) {
        self.end_change(false);
        self.mark_overrides();
        self.mark_pending = false;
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
        self.status = format!("copied {}", crate::theme::count(self.selected_roots().len(), "object"));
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
            frozen: false,
            steps: 0,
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
            globals: Vec::new(),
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
                FromGame::Frame { list, tree, blueprint, globals, logs, stats } => {
                    if let Some(b) = blueprint {
                        p.blueprint = b;
                    }
                    if let Some(g) = globals {
                        p.globals = g;
                    }
                    p.step = Some(stats.clone());
                    p.stats.push_back((p.last_frame.elapsed().as_secs_f32() * 1000.0, stats));
                    p.last_frame = Instant::now();
                    while p.stats.len() > 240 {
                        p.stats.pop_front();
                    }
                    p.list = *list;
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
            self.status = format!("paused at line {}: {} continue, {} step, {} stop", at.line, crate::shortcuts::label("resume"), crate::shortcuts::label("step"), crate::shortcuts::label("stop"));
            return;
        }
        let Some(p) = &mut self.playing else { return };
        if p.handle.paused.is_some() {
            return;
        }
        let now = Instant::now();
        if p.frozen && p.steps == 0 {
            // Paused: time doesn't pass for the game.
            p.last = now;
            return;
        }
        if !p.handle.waiting {
            let mut dt = now.duration_since(p.last).as_secs_f64();
            if p.frozen {
                // Next frame: one ordinary frame's time.
                dt = 1.0 / 60.0;
                p.steps -= 1;
            }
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
