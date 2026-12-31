//! Everything the editor knows: the open project, the blueprint being edited, selection,
//! undo history, open scripts, the running game.

use gex_core::disk::PathExt as _;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use gex_core::time::Instant;

use gex_assets::Vfs;
use gex_core::project::Project;
use gex_core::render::RenderList;
use gex_core::{blueprint, ObjectId, BlueprintTree};
use gex_render::{EditorCamera2D, EditorCamera3D, Renderer};
use gex_script::thread::{FromGame, GameHandle};
use gex_script::{LogKind, LogLine};


mod blueprints;
mod watch;
mod edit;
mod play;
mod config;
pub use config::*;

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
    /// The own names of the scripts this one shares names with through IMPORT (from the last check).
    pub linked: std::collections::HashSet<String>,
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
    /// A neoScript turned into JLB: undoing it puts the sheet's own text back.
    Converted { old: String, new: String, text: String },
    /// New files (imported or made).
    Created(Vec<String>),
}

impl FileOp {
    pub fn describe(&self) -> String {
        let short = |r: &str| r.rsplit('/').next().unwrap_or(r).to_string();
        match self {
            FileOp::Converted { old, .. } => format!("turn {} into JLB", short(old)),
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
    pub wheel_x: f32,
    /// Keys held, by where they are on the keyboard (what `keys` is made from).
    pub key_reader: gex_player::keys::Keys,
    /// Fingers on a touch screen over the game (already placed in the world).
    pub fingers: gex_player::touch::Fingers,
    /// How much of the game shows, in its own pixels (VIEW_SIZE).
    pub view: [f32; 2],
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
    /// Game frames in a row that drew the same picture as the one before (idle_fps).
    pub still: u32,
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

/// The tile painting tools (Tiles in Properties).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TileTool {
    #[default]
    Pen,
    Box,
    Fill,
    Pick,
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
    /// Move and Rotate handles follow the selected object's own axes (the toolbar's Local).
    pub local_axes: bool,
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
    /// Painting an autotile type (by name) instead: tile_brush is then only its icon.
    pub tile_type: Option<String>,
    /// Setting up an autotile type: what the next click on the tileset gives a tile to.
    pub tile_case: Option<crate::panels::TileCase>,
    /// How tiles are painted: Pen, Box (drag a rectangle), Fill (bucket), Pick (take the tile
    /// under the pointer as the brush).
    pub tile_tool: TileTool,
    /// The view moves to show the selected objects (the bp.frame key), next frame.
    pub frame_selected: bool,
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
    /// The tab showing at the top is to be closed (Ctrl+W).
    pub close_tab: bool,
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
            local_axes: false,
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
            tile_type: None,
            tile_case: None,
            tile_tool: TileTool::Pen,
            frame_selected: false,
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
            close_tab: false,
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
            vim_enabled: gex_core::disk::read_to_string(config_dir().join("vim")).map(|s| s.trim() == "on").unwrap_or(false),
            open_command: false,
            collab: None,
        };
        for w in st.vfs.warnings() {
            st.log(LogKind::Error, w);
        }
        let main = st.project.config.main_blueprint.clone();
        if st.project.res_to_path(&main).is_some_and(|p| p.fs_is_file()) {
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
    /// The tree to show in the hierarchy/inspector: the live game's while playing.
    pub fn view_tree(&self) -> &BlueprintTree {
        match &self.playing {
            Some(p) => &p.tree,
            None => &self.tree,
        }
    }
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
        let until = gex_core::time::Instant::now() + std::time::Duration::from_secs(3);
        while gex_core::time::Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = gex_core::disk::remove_dir_all(&self.dir);
    }
}

/// A file by name somewhere in a folder (a few levels down), 64-bit folders first.
fn find_file(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.fs_is_file() {
        return Some(direct);
    }
    if depth == 0 {
        return None;
    }
    let mut subs: Vec<PathBuf> = gex_core::disk::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.fs_is_dir()).collect();
    subs.sort_by_key(|p| !p.to_string_lossy().contains("64"));
    subs.iter().find_map(|d| find_file(d, name, depth - 1))
}

#[cfg(test)]
mod hl2_mount_tests {
    use gex_core::project::{MountConfig, MountKind, Project};

    #[test]
    fn the_computers_hl2_mount_reaches_every_project() {
        let dir = std::env::temp_dir().join(format!("gex-hl2-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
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
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
