//! Running a game on its own thread, so a slow or stuck script never freezes the editor.
//! The editor sends input each frame; the game sends back what to draw, a copy of its
//! tree (for the inspector) and log lines.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

use gex_core::project::Project;
use gex_core::render::RenderList;
use gex_core::{blueprint, BlueprintTree};

use crate::world::{FrameInput, Game, LogKind, LogLine};
pub use jlb::host::Breakpoints;
use jlb::host::PauseHook;

pub enum ToGame {
    Frame(FrameInput),
    /// A file changed: a script is loaded again in the running game; a picture is measured
    /// again (its size, its click mask).
    Reload(String),
    /// Go online before the scripts start (playing together from the editor).
    Net(NetStart),
    /// Holds every sound where it is (the game's window lost focus, with pause_unfocused), or
    /// carries them on.
    HoldSounds(bool),
    /// A change from the editor's Properties while playing (see `Game::live_edit`).
    Edit(gex_core::ObjectId, LiveEdit),
    Stop,
}

/// What the editor changed in a running game's object.
#[derive(Clone, Debug)]
pub enum LiveEdit {
    Transform(gex_core::Transform),
    Visible(bool),
    Prop(String, gex_core::Variant),
}

/// How a game started from the editor goes online by itself.
pub enum NetStart {
    Host(u16),
    Join(String, u16),
    /// Playing together through Work together: hosts, with the others' connections coming
    /// through the receiver (pipes the editor carries).
    HostPipes(std::sync::mpsc::Receiver<crate::wire::Conn>),
    /// Joins the host's game through a pipe the editor carries.
    JoinPipe(crate::wire::Conn),
}

pub enum FromGame {
    /// `tree` (a copy for the editor's inspector) comes about ten times a second.
    /// `blueprint`: the blueprint the game is in (it changes with CHANGE_BLUEPRINT), with `tree`.
    /// `globals`: the GLOBAL variables' values (name, value as written), with `tree`.
    Frame { list: Box<RenderList>, tree: Option<BlueprintTree>, blueprint: Option<String>, globals: Option<Vec<(String, String)>>, logs: Vec<LogLine>, stats: crate::world::FrameStats },
    /// A breakpoint (or a step) stopped the game; it waits for `resume` / `step`.
    Paused(Paused),
    Stopped { logs: Vec<LogLine> },
}

/// Where the game is paused, for the editor's debugger.
#[derive(Clone, Debug)]
pub struct Paused {
    pub file: String,
    pub line: usize,
    pub stack: Vec<(String, usize)>,
    pub locals: Vec<(String, String)>,
    pub outside: Vec<(String, String)>,
    /// Watch expressions and their values.
    pub watches: Vec<(String, String)>,
    /// What scripts printed (and logged) since the last frame, up to the stop.
    pub logs: Vec<LogLine>,
}

pub enum Debug {
    Continue,
    Step,
    Stop,
}

pub struct GameHandle {
    tx: Sender<ToGame>,
    debug: Sender<Debug>,
    pub breakpoints: Arc<Breakpoints>,
    /// The game is stopped at a breakpoint.
    pub paused: Option<Paused>,
    pub rx: Receiver<FromGame>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Where there are no threads (a browser), the game runs here, a step per frame request.
    inline: Option<std::cell::RefCell<Box<Runner>>>,
    /// A frame request is out and not answered yet.
    pub waiting: bool,
}

impl GameHandle {
    /// Starts a game over a copy of `tree` (ids stay the same as the editor's, so the
    /// selection carries over into play mode).
    /// `blueprint` is the file it came from (multiplayer games match players' blueprints by it).
    pub fn start(project: Project, tree: BlueprintTree, blueprint: &str) -> GameHandle {
        Self::start_with(project, tree, blueprint, Arc::new(Breakpoints::default()))
    }

    /// Starts a game that stops at these breakpoints (which can change while it runs).
    pub fn start_with(project: Project, tree: BlueprintTree, blueprint: &str, breakpoints: Arc<Breakpoints>) -> GameHandle {
        let blueprint = blueprint.to_string();
        let (tx, game_rx) = channel::<ToGame>();
        let (game_tx, rx) = channel::<FromGame>();
        let (debug, debug_rx) = channel::<Debug>();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let bp = breakpoints.clone();
        gex_core::loading::game_started();
        if cfg!(target_arch = "wasm32") {
            // No threads: the game runs on this one (and has no debugger, which would wait).
            let runner = Runner::new(project, tree, blueprint, c2, game_tx, None);
            return GameHandle { tx, debug, breakpoints, paused: None, rx, cancel, thread: None, inline: Some(std::cell::RefCell::new(Box::new(runner))), waiting: false };
        }
        let thread = std::thread::Builder::new()
            .name("game".into())
            // The interpreter walks the syntax tree recursively; give deep code room.
            .stack_size(256 * 1024 * 1024)
            .spawn(move || run(project, tree, blueprint, c2, game_rx, game_tx, bp, debug_rx))
            .expect("couldn't start the game thread");
        GameHandle { tx, debug, breakpoints, paused: None, rx, cancel, thread: Some(thread), inline: None, waiting: false }
    }

    /// Hands a message to the game: its thread, or (inline) the game itself, now.
    fn send(&self, m: ToGame) -> bool {
        match &self.inline {
            Some(r) => {
                let mut r = r.borrow_mut();
                if !r.done {
                    r.handle(m);
                }
                true
            }
            None => self.tx.send(m).is_ok(),
        }
    }

    /// Hosts or joins a multiplayer game as it starts (see `NetStart`).
    pub fn go_online(&self, how: NetStart) {
        self.send(ToGame::Net(how));
    }

    /// See `ToGame::HoldSounds`.
    pub fn hold_sounds(&self, on: bool) {
        self.send(ToGame::HoldSounds(on));
    }

    /// Changes an object in the running game (Properties while playing).
    pub fn edit(&self, id: gex_core::ObjectId, e: LiveEdit) {
        self.send(ToGame::Edit(id, e));
    }

    pub fn reload(&self, res: &str) {
        self.send(ToGame::Reload(res.to_string()));
    }

    /// Goes on from a breakpoint.
    pub fn resume(&mut self) {
        if self.paused.take().is_some() {
            let _ = self.debug.send(Debug::Continue);
        }
    }

    /// Runs one statement, then stops again.
    pub fn step(&mut self) {
        if self.paused.take().is_some() {
            let _ = self.debug.send(Debug::Step);
        }
    }

    /// Asks for the next frame, unless the last one isn't done yet.
    pub fn request_frame(&mut self, input: FrameInput) {
        if !self.waiting && self.send(ToGame::Frame(input)) {
            self.waiting = true;
        }
    }

    /// The newest message, if one arrived.
    pub fn poll(&mut self) -> Vec<FromGame> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match &m {
                FromGame::Frame { .. } => self.waiting = false,
                FromGame::Paused(p) => {
                    let mut kept = p.clone();
                    kept.logs.clear();
                    self.paused = Some(kept);
                }
                FromGame::Stopped { .. } => self.paused = None,
            }
            out.push(m);
        }
        out
    }

    /// Stops the game, interrupting a script that's still running.
    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        let _ = self.debug.send(Debug::Stop);
        self.send(ToGame::Stop);
        if let Some(r) = &self.inline {
            r.borrow_mut().finish();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for GameHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pause_hook(st: std::rc::Rc<std::cell::RefCell<crate::world::WorldState>>, bp: Arc<Breakpoints>, tx: Sender<FromGame>, debug: Arc<std::sync::Mutex<Receiver<Debug>>>, cancel: Arc<AtomicBool>) -> PauseHook {
    let b2 = bp.clone();
    PauseHook {
        breakpoints: bp,
        on_pause: Box::new(move |p| {
            let _ = tx.send(FromGame::Paused(Paused {
                file: p.file.to_string_lossy().into_owned(),
                line: p.line,
                stack: p.stack,
                locals: p.locals,
                outside: p.outside,
                watches: p.watches,
                logs: st.try_borrow_mut().map(|mut w| std::mem::take(&mut w.logs)).unwrap_or_default(),
            }));
            match debug.lock().unwrap_or_else(std::sync::PoisonError::into_inner).recv() {
                Ok(Debug::Continue) => true,
                Ok(Debug::Step) => {
                    b2.set_step(true);
                    true
                }
                _ => {
                    cancel.store(true, Ordering::Relaxed);
                    false
                }
            }
        }),
    }
}

/// The game, between messages (on its own thread, or inline).
struct Runner {
    project: Project,
    game: Game,
    cancel: Arc<AtomicBool>,
    tx: Sender<FromGame>,
    /// The debugger's breakpoints and messages (none inline).
    debugging: Option<(Arc<Breakpoints>, Arc<std::sync::Mutex<Receiver<Debug>>>)>,
    frames: u64,
    done: bool,
}

#[allow(clippy::too_many_arguments)]
fn run(project: Project, tree: BlueprintTree, blueprint: String, cancel: Arc<AtomicBool>, rx: Receiver<ToGame>, tx: Sender<FromGame>, bp: Arc<Breakpoints>, debug_rx: Receiver<Debug>) {
    let debug = Arc::new(std::sync::Mutex::new(debug_rx));
    let mut r = Runner::new(project, tree, blueprint, cancel, tx, Some((bp, debug)));
    while let Ok(msg) = rx.recv() {
        r.handle(msg);
        if r.done {
            break;
        }
    }
    r.finish();
}

impl Runner {
    fn new(project: Project, tree: BlueprintTree, blueprint: String, cancel: Arc<AtomicBool>, tx: Sender<FromGame>, debugging: Option<(Arc<Breakpoints>, Arc<std::sync::Mutex<Receiver<Debug>>>)>) -> Runner {
        let mut game = Game::new(project.clone(), tree, Some(cancel.clone()));
        game.st.borrow_mut().blueprint = blueprint;
        #[cfg(not(target_arch = "wasm32"))]
        game.st.borrow_mut().audio.open_early(&project.dir);
        if let Some((bp, debug)) = &debugging {
            let st = game.st.clone();
            game.set_pause_hook(pause_hook(st, bp.clone(), tx.clone(), debug.clone(), cancel.clone()));
        }
        Runner { project, game, cancel, tx, debugging, frames: 0, done: false }
    }

    /// Saves still being written finish before the game says it's stopped (and the player quits).
    fn finish(&mut self) {
        if self.frames == u64::MAX {
            return;
        }
        self.frames = u64::MAX;
        self.done = true;
        crate::extras::flush_saves();
        let _ = self.tx.send(FromGame::Stopped { logs: self.game.take_logs() });
    }

    fn handle(&mut self, msg: ToGame) {
        let (project, cancel, tx) = (self.project.clone(), self.cancel.clone(), self.tx.clone());
        let game = &mut self.game;
        match msg {
            ToGame::Stop => self.done = true,
            ToGame::HoldSounds(on) => game.st.borrow_mut().audio.hold(on),
            ToGame::Edit(id, e) => game.live_edit(id, e),
            ToGame::Reload(res) => {
                if gex_core::neo::is_script(&res) {
                    game.reload_script(&res);
                } else {
                    game.st.borrow_mut().images.forget(&res);
                }
            }
            ToGame::Net(how) => {
                let mut st = game.st.borrow_mut();
                let r = match how {
                    NetStart::Host(port) => crate::net::host(&mut st, port),
                    NetStart::Join(addr, port) => crate::net::join(&mut st, &addr, port),
                    NetStart::HostPipes(rx) => crate::net::host_pipes(&mut st, rx),
                    NetStart::JoinPipe(c) => crate::net::join_pipe(&mut st, c),
                };
                match r {
                    Ok(()) => {
                        if let Some(n) = st.net.as_mut() {
                            n.auto = true;
                        }
                    }
                    Err(e) => st.log(LogKind::Error, format!("playing together: {}", e)),
                }
            }
            ToGame::Frame(input) => {
                let started = gex_core::time::Instant::now();
                game.step(input);
                if cancel.load(Ordering::Relaxed) {
                    self.done = true;
                    return;
                }
                let next = game.st.borrow_mut().change_blueprint.take();
                if let Some(res) = next {
                    let mut logs = game.take_logs();
                    match project.read_text(&res).and_then(|t| blueprint::load(&t, &|p: &str| project.read_text(p)).map_err(|e| e.0)) {
                        Ok(t) => {
                            // Settings scripts changed last for the whole run, across blueprints
                            // (but not PAUSE and TIME_SCALE: each blueprint starts running).
                            let (fade, title, graphics, display, physics) = {
                                let st = game.st.borrow();
                                (st.fade.clone(), (st.window_title.clone(), st.window.clone()), st.project.config.graphics.clone(), st.project.config.display.clone(), st.physics.settings.clone())
                            };
                            // Achievements and online sign-ins carry on too.
                            let online = game.st.borrow_mut().online.take();
                            // A multiplayer game carries on in the next blueprint.
                            let net = {
                                let mut st = game.st.borrow_mut();
                                let old = st.blueprint.clone();
                                st.net.take().map(|mut n| {
                                    n.change_level(&old);
                                    n
                                })
                            };
                            let mut next = Game::new(project.clone(), t, Some(cancel.clone()));
                            next.carry_over(game);
                            *game = next;
                            if let Some((bp, debug)) = &self.debugging {
                                let st = game.st.clone();
                                game.set_pause_hook(pause_hook(st, bp.clone(), tx.clone(), debug.clone(), cancel.clone()));
                            }
                            let mut st = game.st.borrow_mut();
                            (st.window_title, st.window) = title;
                            st.project.config.graphics = graphics;
                            st.project.config.display = display;
                            st.physics.settings = physics;
                            st.blueprint = res.clone();
                            st.net = net;
                            if online.is_some() {
                                st.online = online;
                            }
                            // The fade comes back in from its color.
                            st.fade = fade.map(|f| crate::world::Fade { to_blueprint: None, time: 0.0, ..f });
                        }
                        Err(e) => {
                            logs.push(LogLine { kind: LogKind::Error, text: format!("CHANGE_BLUEPRINT {}: {}", res, e), file: None, line: 0, details: String::new() });
                            // Nothing to go to: the game carries on where it is, and the screen
                            // comes back from the fade.
                            let mut st = game.st.borrow_mut();
                            st.fade = st.fade.take().map(|f| crate::world::Fade { to_blueprint: None, time: 0.0, ..f });
                        }
                    }
                    game.st.borrow_mut().logs.extend(logs);
                }
                let quit = game.st.borrow().quit;
                let list = game.render_list();
                game.take_profile();
                let mut stats = std::mem::take(&mut game.stats);
                stats.total_ms = started.elapsed().as_secs_f32() * 1000.0;
                stats.objects = game.tree().objects.len();
                stats.sprites = list.sprites.len();
                stats.meshes = list.meshes.len();
                self.frames += 1;
                // The editor's object list follows the game a few times a second; a built game
                // has no editor to send it to.
                let standalone = crate::world::STANDALONE.load(Ordering::Relaxed);
                let tree = (!standalone && self.frames % 6 == 1).then(|| game.tree().clone());
                let blueprint = tree.as_ref().map(|_| game.st.borrow().blueprint.clone());
                let globals = tree.as_ref().map(|_| game.globals(300));
                let logs = game.take_logs();
                if tx.send(FromGame::Frame { list: Box::new(list), tree, blueprint, globals, logs, stats }).is_err() || quit {
                    self.done = true;
                }
            }
        }
        if self.done {
            self.finish();
        }
    }
}
