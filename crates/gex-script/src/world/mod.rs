//! A running game: the object tree plus every script attached to it, driven one frame at
//! a time. Lives on one thread (the .jlb interpreter isn't thread-safe); see `thread.rs`
//! for running it beside the editor.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use gex_core::input::Input;
use gex_core::project::Project;
use gex_core::{blueprint, ObjectId, ObjectKind, BlueprintTree, Variant};
use jlb::embed::num;
use jlb::{Env, Fault, Interp, Value};

use crate::commands::{self, EngineHost};
use crate::convert::{id_value, to_value, to_variant};

mod start;
mod scripts;
mod step;
mod motion;
pub(crate) use motion::{tile_statics, CLIP_START};
mod draw;
mod events;
mod areas;
pub use areas::*;
mod load;
mod focus;
pub use load::*;

pub const PHYSICS_HZ: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub enum LogKind {
    Print,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub kind: LogKind,
    pub text: String,
    /// Where an error happened: the script file on disk and the line.
    pub file: Option<String>,
    pub line: usize,
    /// An error's call chain and variables (shown folded).
    pub details: String,
}

/// An object as a task tag, and back.
pub fn object_tag(id: ObjectId) -> u64 {
    use slotmap::Key;
    id.data().as_ffi()
}
pub fn tag_object(tag: u64) -> ObjectId {
    ObjectId::from(slotmap::KeyData::from_ffi(tag))
}

/// Objects in this group keep running while the game is paused (a pause menu).
pub const PAUSE_GROUP: &str = "while_paused";

/// Events that stop for paused objects. Custom events (SEND / EMIT), on_create and on_destroy
/// still run.
fn pausable(handler: &str) -> bool {
    ["on_step", "on_physics", "on_draw", "on_draw_gui", "on_timer", "on_key_", "on_press_", "on_release_", "on_mouse_", "on_click", "on_collide", "on_pressed", "on_text_", "on_animation_end", "on_tween_end", "on_video_end", "when_"]
        .iter()
        .any(|p| handler.starts_with(p))
}

/// A Sprite2D's video (see world::videos).
pub(crate) struct Video {
    pub path: String,
    pub player: Option<crate::video::VideoPlayer>,
}

/// Where a frame's time went (for the editor's profiler).
#[derive(Clone, Debug, Default)]
pub struct FrameStats {
    pub total_ms: f32,
    pub scripts_ms: f32,
    pub physics_ms: f32,
    /// The slowest event handlers this frame: (script, handler, ms).
    pub slowest: Vec<(String, String, f32)>,
    pub objects: usize,
    pub sprites: usize,
    pub meshes: usize,
    /// Every event handler's time this frame, when profiling: (script, handler, ms, calls).
    pub handlers: Vec<(String, String, f32, u32)>,
}

/// One frame's input from the window.
#[derive(Clone, Debug, Default)]
pub struct FrameInput {
    pub dt: f64,
    /// Keys (and gamepad buttons, "pad_a"...) held down.
    pub keys: HashSet<String>,
    pub mouse: [f32; 2],
    pub buttons: HashSet<String>,
    /// Mouse wheel movement this frame (positive is up).
    pub wheel: f32,
    /// Sideways wheel movement this frame (tilting the wheel, a touchpad; positive is right).
    pub wheel_x: f32,
    /// Raw mouse movement since the last frame (works while the mouse is locked).
    pub mouse_delta: [f32; 2],
    /// Gamepad sticks and triggers: "left_x", "left_y", "right_x", "right_y", "lt", "rt".
    pub axes: HashMap<String, f32>,
    pub ui: Vec<UiEvent>,
    /// Fingers on a touch screen: (finger id, where in the world, like `mouse`). A finger
    /// lifted within one frame still comes once.
    pub touches: Vec<(u64, [f32; 2])>,
    /// How much of the game shows in the window, in its own pixels (VIEW_SIZE); zeros: its resolution.
    pub view: [f32; 2],
    /// The player switched full screen itself (F11, Alt+Enter): the window's new state.
    pub fullscreen: Option<bool>,
    /// The editor's profiler is open: time every event handler (FrameStats::handlers).
    pub profile: bool,
}

/// True in a built or exported game (`gex --play`), false when playing in the editor.
pub static STANDALONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Debug)]
pub enum UiEvent {
    Pressed(ObjectId),
    Changed(ObjectId, String),
    Submitted(ObjectId, String),
    /// A Checkbox clicked: whether it's ticked now.
    Toggled(ObjectId, bool),
    /// A Slider's handle moved to a value.
    Slid(ObjectId, f64),
    /// A ScrollBox scrolled to a point (pixels from the top).
    Scrolled(ObjectId, f64),
}

fn jle_vec(x: f32, y: f32) -> glam::Vec3 {
    glam::Vec3::new(x, y, 0.0)
}

/// A screen fade: out (to `color`, then the blueprint changes) or in (from it).
#[derive(Clone, Debug)]
pub struct Fade {
    pub to_blueprint: Option<String>,
    pub time: f32,
    pub length: f32,
    pub color: [f32; 4],
}

impl Fade {
    /// How much of the screen the color covers now, 0 to 1.
    pub fn amount(&self) -> f32 {
        let t = (self.time / self.length.max(0.001)).clamp(0.0, 1.0);
        if self.to_blueprint.is_some() {
            t
        } else {
            1.0 - t
        }
    }
}

pub(crate) enum Pending {
    /// Run `handler` on one object's scripts, or on every object's when `target` is None.
    Event { target: Option<ObjectId>, handler: String, args: Vec<Value> },
    /// An object (and its subtree) just appeared: attach scripts, then on_create. The
    /// values SPAWN was given go to the object first.
    Created(ObjectId, Vec<(String, Value)>),
    /// Objects SPAWN made and started at once (see WorldState::adopt): their scripts join.
    Adopt(ObjectId),
    Destroy(ObjectId),
}

pub(crate) struct Timer {
    pub object: ObjectId,
    pub name: String,
    pub left: f64,
    pub every: Option<f64>,
}

/// What scripts can reach through engine commands, while the interpreter runs.
pub struct WorldState {
    pub tree: BlueprintTree,
    pub input: Input,
    pub time: f64,
    /// Real seconds since the blueprint started (paused or not, whatever TIME_SCALE is).
    pub(crate) real_time: f64,
    pub dt: f64,
    pub project: Project,
    pub logs: Vec<LogLine>,
    pub quit: bool,
    pub change_blueprint: Option<String>,
    /// Object whose script is running now (what NULL / no target means in commands).
    pub current: Option<ObjectId>,
    /// What's touching right now: (owner, part, other).
    pub touching: areas::Touches,
    /// COLLIDING's areas, kept through one event's scripts (see AreaCache).
    pub(crate) area_cache: RefCell<AreaCache>,
    pub(crate) queue: VecDeque<Pending>,
    pub(crate) timers: Vec<Timer>,
    pub physics: crate::physics::Physics,
    pub audio: crate::audio::Audio,
    /// Achievements, score boards and online services (made on first use).
    pub online: Option<crate::online::Online>,
    pub vfs: gex_assets::Vfs,
    pub axes: HashMap<String, f32>,
    pub wheel: f32,
    pub wheel_x: f32,
    pub mouse_delta: [f32; 2],
    /// Fingers on the screen this frame (TOUCHES()).
    pub touches: Vec<(u64, [f32; 2])>,
    /// How much of the game shows in the window, in its own pixels (VIEW_SIZE); zeros: its resolution.
    pub view: [f32; 2],
    /// The UI object keys and gamepads act on (FOCUS, Display → ui_navigation).
    pub ui_focus: Option<ObjectId>,
    /// Which way the left stick pointed last frame (a menu step each push).
    pub nav_stick: glam::Vec2,
    /// A script asked for the mouse to be hidden and held (first-person look).
    pub mouse_locked: bool,
    pub window_title: Option<String>,
    pub window: gex_core::render::WindowWish,
    /// DRAW_* commands from this frame.
    pub draws: Vec<crate::commands::Draw>,
    /// This frame's DRAW_* in screen space (screen: TRUE, or inside on_draw_gui).
    pub draws_screen: Vec<crate::commands::Draw>,
    /// This frame's DRAW_* into canvases (target:), by canvas.
    pub canvas_draws: HashMap<String, Vec<crate::commands::Draw>>,
    /// Canvases to clear before this frame's drawing into them (with a color, or their own).
    pub canvas_clear: HashMap<String, Option<[f32; 4]>>,
    /// Surfaces made by SURFACE_CREATE: name → size.
    pub surfaces: HashMap<String, [u32; 2]>,
    pub(crate) surface_count: u64,
    pub(crate) surfaces_freed: RefCell<Vec<String>>,
    /// Running on_draw_gui: DRAW_* are in screen space unless they say otherwise.
    pub(crate) gui: bool,
    /// From screen space (the game window's pixels, (0, 0) its top-left, as with no camera)
    /// to the 2D world, as of the last frame drawn.
    pub(crate) screen_fix: std::cell::Cell<glam::Mat4>,
    /// SET_CURSOR: a picture drawn as the mouse pointer (its size), or the pointer hidden.
    pub(crate) cursor: Option<(String, [f32; 2], [f32; 2])>,
    pub(crate) cursor_hidden: bool,
    /// The full-screen shader's values (POST_SHADER).
    pub(crate) post_values: [f32; 4],
    /// Sprite animations: object → (animation, time, ended).
    pub(crate) anims: HashMap<ObjectId, (String, f64, bool)>,
    /// When ANIMATE last asked for the animation an object has (real_time).
    pub(crate) anim_asked: HashMap<ObjectId, f64>,
    /// Model crossfades: object → (from animation, its time, progress 0..1, length).
    pub(crate) anim_blends: HashMap<ObjectId, (String, f32, f32, f32)>,
    /// Tilemap collision boxes: object → (what they were made from, boxes).
    pub(crate) tile_boxes: HashMap<ObjectId, (String, Vec<crate::physics::StaticBox2>)>,
    /// Collision meshes made from Mesh3D models: object → (what they were made from, mesh).
    pub(crate) mesh_colliders: HashMap<ObjectId, (String, crate::physics::StaticMesh)>,
    /// REMEMBER'd values: they outlive CHANGE_BLUEPRINT (but not the game).
    pub shared: HashMap<String, serde_json::Value>,
    /// A fade to a color (before a CHANGE_BLUEPRINT) or from it (after one).
    pub fade: Option<Fade>,
    /// Where the 2D camera looks after smoothing and limits.
    pub cam2_center: Option<glam::Vec2>,
    /// SHAKE: strength left (pixels in 2D, centimetres in 3D) and how fast it fades per second.
    pub shake: (f32, f32),
    shake_seed: u32,
    pub(crate) tweens: Vec<crate::tween::Tween>,
    /// Animators playing a clip: object → (clip, seconds in).
    pub(crate) clips_playing: HashMap<ObjectId, (String, f32)>,
    /// Loaded .anim files.
    pub(crate) anim_files: HashMap<String, Arc<gex_core::anim::AnimFile>>,
    /// PAUSE: only objects in the "while_paused" group keep getting frame, input and timer events.
    pub paused: bool,
    /// TIME_SCALE: 0.5 is slow motion, 2 is double speed.
    pub time_scale: f64,
    /// Particles2D emitters and their live particles.
    pub(crate) particles: HashMap<ObjectId, crate::particles::Emitter>,
    pub(crate) particles_3d: HashMap<ObjectId, crate::particles::Emitter3>,
    /// Sprite2D objects playing a video (or whose video couldn't be opened: not tried again).
    pub(crate) videos: HashMap<ObjectId, Video>,
    /// Frames since objects were last looked over for a new video (none playing: every 8th).
    video_look: u32,
    /// The blueprint file being played ("" when the tree didn't come from one).
    pub blueprint: String,
    /// A multiplayer game (HOST_GAME / JOIN_GAME).
    pub net: Option<crate::net::Net>,
    /// Pictures' sizes and see-through parts (DRAW_SPRITE, precise mouse hits).
    pub(crate) images: crate::hit::Images,
    /// What each script file has (events, $variables), read once per file.
    pub(crate) script_info: HashMap<PathBuf, ScriptInfoEntry>,
    /// Scripts SPAWN attached at once (and ran on_create on): handed to the World with
    /// Pending::Adopt.
    pub(crate) adopt: Vec<(ObjectId, Vec<ScriptInst>)>,
    /// Pictures to get ready in the background (handed to the next render list).
    pub(crate) preload: Vec<String>,
    /// Goes up when an object loses a property (objects otherwise only gain them), so a
    /// script's `self` only needs its names checked one by one after that.
    pub(crate) props_gen: u64,
    /// Errors already shown (file, line, message): one that happens again (every frame in
    /// on_step) isn't shown again.
    pub(crate) shown_errors: std::collections::HashSet<(String, usize, String)>,
}

impl WorldState {
    /// An Animator's clips (loaded once).
    pub fn anim_file(&mut self, animator: ObjectId) -> Result<Arc<gex_core::anim::AnimFile>, String> {
        let res = self.tree.objects[animator].text("clips").to_string();
        if res.is_empty() {
            return Err(format!("the Animator {} has no clips file yet (make clips in the Timeline)", self.tree.objects[animator].name));
        }
        if let Some(f) = self.anim_files.get(&res) {
            return Ok(f.clone());
        }
        let f = Arc::new(gex_core::anim::AnimFile::parse(&self.project.read_text(&res)?).map_err(|e| format!("{}: {}", res, e))?);
        self.anim_files.insert(res, f.clone());
        Ok(f)
    }

    /// Paused, and this object isn't one that runs while paused.
    pub fn frozen(&self, id: ObjectId) -> bool {
        self.paused && !self.tree.get(id).is_some_and(|n| n.groups.iter().any(|g| g == PAUSE_GROUP))
    }

    pub fn log(&mut self, kind: LogKind, text: impl Into<String>) {
        self.logs.push(LogLine { kind, text: text.into(), file: None, line: 0 , details: String::new() });
    }
}

pub(crate) struct ScriptInst {
    pub(crate) res: String,
    pub(crate) env: Env,
    /// The on_/when_ functions this script defines.
    pub(crate) handlers: HashSet<String, jlb::value::FastHash>,
    pub(crate) when_was: HashMap<String, bool>,
    pub(crate) dead: bool,
    /// What this script's `self` holds, entry by entry, as of the last event: kept so the
    /// next event only updates what changed on the object meanwhile.
    pub(crate) sync: SelfSnap,
    /// props_gen when `sync` was last checked name by name.
    pub(crate) sync_gen: u64,
    /// The object's properties' version (`Props::ver`) when `sync` was last brought up to date
    /// with them (u64::MAX: unknown, check them all).
    pub(crate) props_ver: u64,
}

pub struct Game {
    /// Timings gathered during the frame.
    pub stats: FrameStats,
    /// Profiling this frame: handler time by (script, handler).
    profile: Option<HashMap<(String, String), (f32, u32)>>,
    pub(crate) it: Interp,
    pub st: Rc<RefCell<WorldState>>,
    pub(crate) scripts: HashMap<ObjectId, Vec<ScriptInst>, jlb::value::FastHash>,
    physics_acc: f64,
    /// The time tasks' WAITs count in: game time, going on while paused for the objects that do.
    task_clock: f64,
    started: bool,
    /// Persistent objects brought over from the last blueprint: already running (their
    /// scripts keep their variables; on_create doesn't run again).
    carried: HashSet<ObjectId>,
    /// Per script file: its change stamp, its events and its $variables.
    /// Objects the mouse is over (for on_mouse_enter / on_mouse_leave).
    hovered: HashSet<ObjectId>,
    /// Names of the parts touching at the last collision check (for on_collide_end(other,
    /// part) after the part was destroyed). Only kept while a script asks for the part.
    part_names: HashMap<ObjectId, String>,
    /// Children under the mouse for handlers that take the part: (owner, part) -> part's name.
    hovered_parts: HashMap<(ObjectId, ObjectId), String>,
    /// Which objects have each event, in tree order (made when first asked, again after the
    /// tree or the scripts change: see `with_handler`).
    handler_index: HashMap<String, Rc<Vec<ObjectId>>>,
    index_key: (u64, u64),
    /// Goes up whenever a script is attached, reloaded or turned off.
    scripts_rev: u64,
}

type ScriptInfoEntry = ((Option<std::time::SystemTime>, u64), Rc<(HashSet<String>, Vec<String>)>);

impl Drop for Game {
    fn drop(&mut self) {
        // Let task threads end rather than wait forever.
        self.it.shutdown_tasks();
    }
}

/// PRINT output goes to the game's log.
struct LogWriter(Rc<RefCell<WorldState>>, Vec<u8>);
impl Write for LogWriter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.1.extend_from_slice(b);
        while let Some(i) = self.1.iter().position(|c| *c == b'\n') {
            let line: Vec<u8> = self.1.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]).trim_end_matches('\r').to_string();
            self.0.borrow_mut().log(LogKind::Print, text);
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

