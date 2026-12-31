//! The player: one game, full-window. The editor's `gex --play`, exported desktop games, and
//! the web, Android and iOS players all run this.

use std::collections::HashMap;

use eframe::egui;
use gex_core::project::Project;

use crate::paint as viewport;

/// Hides the mouse and holds it in the window (or gives it back).
pub fn lock_cursor(ctx: &egui::Context, on: bool) {
    if on {
        // Locked where the platform has it; elsewhere (X11) confined, which still gives raw motion.
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(if cfg!(target_os = "linux") { egui::CursorGrab::Confined } else { egui::CursorGrab::Locked }));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::CursorGrab::None));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(true));
    }
}

/// Raw mouse movement in this frame's events.
pub fn mouse_motion(i: &egui::InputState) -> [f32; 2] {
    let mut d = [0.0; 2];
    for e in &i.events {
        if let egui::Event::MouseMoved(v) = e {
            d[0] += v.x;
            d[1] += v.y;
        }
    }
    d
}


/// Just the game, full-window (`gex --play <project>`).
pub struct PlayerApp {
    /// The drawing area last frame (logged when it changes).
    drawn_size: (egui::Rect, f32),
    handle: gex_script::thread::GameHandle,
    vfs: gex_assets::Vfs,
    list: gex_core::render::RenderList,
    renderer: Option<gex_render::Renderer>,
    /// Slow frames, written down (see hitch.rs), and the game step that arrived this frame.
    hitch: crate::hitch::HitchLog,
    step: Option<gex_script::world::FrameStats>,
    /// When the player was made, and whether the game's first picture came (its time is logged).
    made: gex_core::time::Instant,
    showed: bool,
    tex: Option<egui::TextureId>,
    last: gex_core::time::Instant,
    ended: bool,
    ui_events: Vec<gex_script::UiEvent>,
    ui_images: HashMap<String, egui::TextureHandle>,
    pads: crate::gamepad::Pads,
    fingers: crate::touch::Fingers,
    pointer: crate::touch::Pointer,
    /// Keys and buttons that went down since the last game frame, so a quick tap (down and
    /// up between two frames) still counts as pressed once.
    keys: crate::keys::Keys,
    /// Wheel turned since the game's last frame: [sideways, up].
    wheel: [f32; 2],
    taps: std::collections::HashSet<String>,
    tap_buttons: std::collections::HashSet<String>,
    mouse_delta: [f32; 2],
    cursor_locked: bool,
    /// The window settings last asked of the OS (None until the first frame).
    applied: Option<gex_core::settings::Display>,
    applied_title: Option<String>,
    /// The splash screen (project settings), its picture and when it started.
    splash: gex_core::project::Splash,
    splash_tex: Option<Option<egui::TextureHandle>>,
    splash_start: Option<f64>,
    splash_done: bool,
    game_name: String,
    /// What's been done of the scripts' window wishes.
    applied_window: gex_core::render::WindowWish,
    /// Full screen as the window last reported it.
    last_real_full: Option<bool>,
    /// Stopped while the window isn't in front (pause_unfocused).
    held: bool,
    /// The player switched full screen: hold it until the game's frames agree...
    pending_full: Option<bool>,
    /// ...and tell the game in the next frame's input.
    report_full: Option<bool>,
    /// Called each frame (the editor notes that its window is up).
    pub on_frame: Option<Box<dyn Fn()>>,
    /// Script errors on the game's screen (project setting error_notices): what, and since when.
    notices: Vec<(String, f64)>,
    show_notices: bool,
    /// Game frames in a row that drew the same picture as the one before (idle_fps).
    still: u32,
}

/// What the window shows until the game's first frame comes (render::before_first_frame).
pub(crate) fn first_list(tree: &gex_core::BlueprintTree, project: &Project) -> gex_core::render::RenderList {
    let mut list = gex_core::render::before_first_frame(gex_core::render::extract(tree));
    list.graphics = project.config.graphics.clone();
    list.display = project.config.display.clone();
    if list.display.transparent {
        list.clear = [0.0; 4];
    }
    list
}

impl PlayerApp {
    pub fn new(project: Project) -> Result<PlayerApp, String> {
        crate::log_version();
        gex_script::commands::register();
        gex_script::world::STANDALONE.store(true, std::sync::atomic::Ordering::Relaxed);
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        gex_script::online::set_device(crate::game_center::start);
        let made = gex_core::time::Instant::now();
        let text = project.read_text(&project.config.main_blueprint)?;
        let tree = gex_core::blueprint::load(&text, &|p: &str| project.read_text(p)).map_err(|e| e.0)?;
        let vfs = gex_assets::Vfs::new(&project.dir, &project.config);
        let (splash, game_name) = (project.config.splash.clone(), project.config.name.clone());
        let show_notices = project.config.error_notices;
        let list = first_list(&tree, &project);
        Ok(PlayerApp { made, showed: false, hitch: crate::hitch::HitchLog::new(&project.config.name), step: None, handle: { let main = project.config.main_blueprint.clone(); gex_script::thread::GameHandle::start(project, tree, &main) }, vfs, list, renderer: None, tex: None, last: gex_core::time::Instant::now(), ended: false, ui_events: Vec::new(), ui_images: HashMap::new(), pads: crate::gamepad::Pads::new(), fingers: Default::default(), pointer: Default::default(), keys: Default::default(), wheel: [0.0; 2], taps: Default::default(), tap_buttons: Default::default(), mouse_delta: [0.0; 2], cursor_locked: false, applied: None, applied_title: None, applied_window: Default::default(), splash, splash_tex: None, splash_start: None, splash_done: false, game_name, last_real_full: None, held: false, pending_full: None, report_full: None, on_frame: None, drawn_size: (egui::Rect::NOTHING, 0.0), notices: Vec::new(), show_notices, still: 0 })
    }
}

impl PlayerApp {
    /// Asks the OS for the window the display settings describe: on the first frame, and
    /// whenever the game changes them.
    fn apply_display(&mut self, ctx: &egui::Context) {
        use egui::ViewportCommand as V;
        // Frames the game made before it heard about the player's own switch still have the old
        // value: keep the player's choice until the game's frames agree.
        if let Some(v) = self.pending_full {
            if self.list.display.fullscreen == v {
                self.pending_full = None;
            } else {
                self.list.display.fullscreen = v;
            }
        }
        let d = self.list.display.clone();
        let old = self.applied.clone();
        if old.as_ref() == Some(&d) {
            return;
        }
        let first = old.is_none();
        // On a phone the game always has the whole screen: no window to size or switch.
        if PHONE {
            self.applied = Some(d);
            return;
        }
        if first || old.as_ref().is_some_and(|o| o.fullscreen != d.fullscreen) {
            ctx.send_viewport_cmd(V::Fullscreen(d.fullscreen));
        }
        if first || old.as_ref().is_some_and(|o| o.resizable != d.resizable) {
            ctx.send_viewport_cmd(V::Resizable(d.resizable));
        }
        let resized = old.as_ref().is_some_and(|o| o.width != d.width || o.height != d.height || o.window_scale != d.window_scale || (o.fullscreen && !d.fullscreen));
        if !d.fullscreen && (first || resized) {
            window_size(ctx, &d);
        }
        self.applied = Some(d);
    }

    /// The player switched full screen (F11, Alt+Enter, or the OS did): `send` asks the
    /// window for it; either way the game is told.
    fn player_fullscreen(&mut self, ctx: &egui::Context, v: bool, send: bool) {
        if send && !PHONE {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(v));
        }
        if !v {
            window_size(ctx, &self.list.display);
        }
        if let Some(a) = &mut self.applied {
            a.fullscreen = v;
        }
        self.list.display.fullscreen = v;
        self.pending_full = Some(v);
        self.report_full = Some(v);
    }
}

impl PlayerApp {
    /// The splash screen while it shows (the game waits: it only moves on frames asked for).
    /// Gives whether it's showing.
    fn show_splash(&mut self, ui: &mut egui::Ui) -> bool {
        let sp = &self.splash;
        if self.splash_done || sp.seconds <= 0.0 {
            return false;
        }
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let start = *self.splash_start.get_or_insert(now);
        let t = (now - start) as f32;
        let fade = sp.fade.max(0.0);
        let total = sp.seconds + fade;
        let skip = sp.skippable && t > 0.15 && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::PointerButton { pressed: true, .. } | egui::Event::Touch { .. })));
        if t >= total || skip {
            self.splash_done = true;
            // (The key or click that skipped it isn't the game's.)
            self.taps.clear();
            self.tap_buttons.clear();
            return false;
        }
        if self.splash_tex.is_none() {
            let tex = (!sp.picture.is_empty()).then(|| self.vfs.read(&sp.picture).ok().and_then(|b| image::load_from_memory(&b).ok())).flatten().map(|img| {
                let rgba = img.to_rgba8();
                let (w, h, rgba) = gex_render::loader::fit_card(rgba.width(), rgba.height(), rgba.into_raw());
                let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                // (Small pictures, like pixel art, stay sharp when made bigger.)
                let filter = if w.max(h) < 256 { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
                ctx.load_texture("gex splash", ci, filter)
            });
            self.splash_tex = Some(tex);
        }
        let a = if fade > 0.0 { (t / fade).min((total - t) / fade).clamp(0.0, 1.0) } else { 1.0 };
        let bg = hex(&sp.background).unwrap_or(egui::Color32::BLACK);
        let rect = ctx.content_rect();
        let p = ui.painter();
        p.rect_filled(rect, 0.0, bg);
        let mut bottom = rect.center().y;
        if let Some(Some(tex)) = &self.splash_tex {
            let size = tex.size_vec2();
            let k = (rect.width() * 0.6 / size.x).min(rect.height() * 0.6 / size.y);
            let r = egui::Rect::from_center_size(rect.center(), size * k);
            p.image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE.gamma_multiply(a));
            bottom = r.bottom();
        }
        if sp.name {
            let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
            let c = if lum > 140.0 { egui::Color32::from_gray(20) } else { egui::Color32::from_gray(235) };
            let size = (rect.height() * 0.05).clamp(16.0, 56.0);
            p.text(egui::pos2(rect.center().x, bottom + size * 0.6), egui::Align2::CENTER_TOP, &self.game_name, egui::FontId::proportional(size), c.gamma_multiply(a));
        }
        ctx.request_repaint();
        true
    }

    /// Carries out what scripts asked of the window (WINDOW_BORDERS, WINDOW_ON_TOP...).
    fn apply_window(&mut self, ctx: &egui::Context) {
        use egui::ViewportCommand as V;
        let w = self.list.window.clone();
        if PHONE || w == self.applied_window {
            return;
        }
        let a = &self.applied_window;
        if let Some(b) = w.borders.filter(|b| a.borders != Some(*b)) {
            ctx.send_viewport_cmd(V::Decorations(b));
        }
        if let Some(t) = w.on_top.filter(|t| a.on_top != Some(*t)) {
            ctx.send_viewport_cmd(V::WindowLevel(if t { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
        }
        if let Some(t) = w.click_through.filter(|t| a.click_through != Some(*t)) {
            ctx.send_viewport_cmd(V::MousePassthrough(t));
        }
        if let Some((p, _)) = w.position.filter(|p| a.position != Some(*p)) {
            let ppp = ctx.pixels_per_point();
            ctx.send_viewport_cmd(V::OuterPosition(egui::pos2(p[0] / ppp, p[1] / ppp)));
        }
        if let Some((m, _)) = w.minimized.filter(|m| a.minimized != Some(*m)) {
            ctx.send_viewport_cmd(V::Minimized(m));
        }
        if let Some(path) = w.icon.as_ref().filter(|p| a.icon.as_ref() != Some(*p)) {
            match self.vfs.read(path).ok().and_then(|b| image::load_from_memory(&b).ok()) {
                Some(img) => {
                    // (Big pictures are made icon-sized: systems only show up to 256 pixels.)
                    let img = if img.width() > 256 || img.height() > 256 { img.thumbnail(256, 256) } else { img };
                    let rgba = img.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    ctx.send_viewport_cmd(V::Icon(Some(std::sync::Arc::new(egui::IconData { rgba: rgba.into_raw(), width, height }))));
                }
                None => print_line(true, &format!("WINDOW_ICON: couldn't read the picture {}", path)),
            }
        }
        self.applied_window = w;
    }
}

fn hex(s: &str) -> Option<egui::Color32> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)?;
    Some(egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Android and iOS: the game is the whole screen.
const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// A window's size and place on a screen (points): shrunk to fit, centred in what the taskbar
/// (at the bottom) leaves, title bar included, so none of the game is under the taskbar.
fn fit_window(size: egui::Vec2, screen: egui::Vec2) -> (egui::Vec2, egui::Pos2) {
    const TITLE: f32 = 32.0;
    const TASKBAR: f32 = 48.0;
    let most = egui::vec2(screen.x * 0.92, (screen.y * 0.88).min(screen.y - TITLE - TASKBAR - 8.0).max(90.0));
    let size = size * (most.x / size.x).min(most.y / size.y).min(1.0);
    let at = egui::pos2((screen.x - size.x) / 2.0, (screen.y - TASKBAR - TITLE - size.y) / 2.0);
    (size, at.max(egui::Pos2::ZERO))
}

/// Sizes the game's window (not full screen): the resolution times window_scale in real
/// pixels, kept inside the screen and centred on it.
fn window_size(ctx: &egui::Context, d: &gex_core::settings::Display) {
    use egui::ViewportCommand as V;
    if PHONE {
        return;
    }
    let ppp = ctx.pixels_per_point();
    let mut size = egui::vec2(d.width as f32, d.height as f32) * d.window_scale / ppp;
    match ctx.input(|i| i.viewport().monitor_size) {
        Some(m) => {
            let (s, at) = fit_window(size, m);
            size = s;
            ctx.send_viewport_cmd(V::InnerSize(size));
            ctx.send_viewport_cmd(V::OuterPosition(at));
        }
        None => ctx.send_viewport_cmd(V::InnerSize(size)),
    }
}

impl eframe::App for PlayerApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.list.display.transparent {
            [0.0; 4]
        } else {
            // (eframe's own.)
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let frame_start = gex_core::time::Instant::now();
        if let Some(f) = &self.on_frame {
            f();
        }
        let ctx = ui.ctx().clone();
        for m in self.handle.poll() {
            match m {
                gex_script::thread::FromGame::Frame { list, logs, stats, .. } => {
                    let mut list = *list;
                    if list.display.transparent {
                        // (A see-through window: nothing behind the game but the desktop.)
                        list.clear = [0.0; 4];
                    }
                    // (Only worth comparing when idle_fps could use it.)
                    self.still = if list.graphics.idle_fps > 0 && list == self.list { self.still.saturating_add(1) } else { 0 };
                    self.list = list;
                    if !self.showed {
                        self.showed = true;
                        log::info!(target: "gex", "the game's first picture came after {:.0} ms (starting its scripts took {:.0} ms)", self.made.elapsed().as_secs_f32() * 1000.0, stats.total_ms);
                    }
                    self.step = Some(stats);
                    self.note_errors(&logs, ctx.input(|i| i.time));
                    print_logs(logs);
                }
                gex_script::thread::FromGame::Stopped { logs } => {
                    self.note_errors(&logs, ctx.input(|i| i.time));
                    print_logs(logs);
                    self.ended = true;
                }
                gex_script::thread::FromGame::Paused(_) => self.handle.resume(),
            }
        }
        if self.ended {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let now = gex_core::time::Instant::now();
        let (mut keys, mut buttons) = ctx.input(|i| {
            self.keys.read(i);
            for e in &i.events {
                if let egui::Event::PointerButton { button, pressed: true, .. } = e {
                    self.tap_buttons.insert(crate::keys::button_name(*button).to_string());
                }
            }
            let w = crate::keys::wheel(i);
            self.wheel = [self.wheel[0] + w[0], self.wheel[1] + w[1]];
            (self.keys.down(i.modifiers), crate::keys::mouse_buttons(i))
        });
        self.taps.extend(self.keys.take_taps());
        let d = ctx.input(mouse_motion);
        self.mouse_delta[0] += d[0];
        self.mouse_delta[1] += d[1];
        // Display settings from the game (SET_DISPLAY, FULLSCREEN) and WINDOW_TITLE; Alt+Enter or F11 toggles full screen too.
        let real = ctx.input(|i| i.viewport().fullscreen);
        if ctx.input(|i| (i.modifiers.alt && i.key_pressed(egui::Key::Enter)) || i.key_pressed(egui::Key::F11)) {
            let now = real.unwrap_or(self.list.display.fullscreen);
            self.player_fullscreen(&ctx, !now, true);
        } else if let (Some(r), Some(last)) = (real, self.last_real_full) {
            // Switched some other way (by the OS): the game should know too.
            if r != last && self.pending_full.is_none() && self.applied.as_ref().is_some_and(|a| a.fullscreen != r) {
                self.player_fullscreen(&ctx, r, false);
            }
        }
        self.last_real_full = real;
        self.apply_display(&ctx);
        if self.list.window_title.is_some() && self.list.window_title != self.applied_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.list.window_title.clone().unwrap()));
            self.applied_title = self.list.window_title.clone();
        }
        self.apply_window(&ctx);
        // MOUSE_LOCK, let go while the window isn't focused.
        let want = self.list.mouse_locked && ctx.input(|i| i.focused);
        if want != self.cursor_locked {
            lock_cursor(&ctx, want);
            self.cursor_locked = want;
        }
        let (pad_keys, axes) = self.pads.poll();
        keys.extend(pad_keys);
        // Something pressed, held or moved: drawn at the full rate (idle_fps).
        let busy = !keys.is_empty() || !buttons.is_empty() || axes.values().any(|v| v.abs() > 0.01) || ctx.input(|i| !i.events.is_empty() || i.pointer.any_down());
        if self.show_splash(ui) {
            return;
        }
        let Some(rs) = frame.wgpu_render_state() else { return };
        let lost = crate::gpu_lost::check(rs, &ctx);
        // The graphics card stopped (its driver restarted): the window starts again on a new one.
        #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
        if let Some(why) = lost {
            crate::startup::restart_after_gpu_loss(&why, None);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        #[cfg(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))]
        let _ = lost;
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let ppp = ctx.pixels_per_point();
            // On phones the game stays clear of the screen's cutout (camera hole, notch).
            let rect = crate::safe_area::inside(ui.max_rect(), ppp);
            if rect != ui.max_rect() {
                ui.painter().rect_filled(ui.max_rect(), 0.0, egui::Color32::BLACK);
            }
            let px = [(rect.width() * ppp) as u32, (rect.height() * ppp) as u32];
            if self.drawn_size != (rect, ppp) {
                self.drawn_size = (rect, ppp);
                log::info!(target: "gex", "drawing area {:?} at {} pixels per point", rect, ppp);
            }
            // The game is drawn at its resolution and scaled into the window (scale_mode).
            let d = &self.list.display;
            let design = d.size();
            let gv = gex_render::GameView::new(&d.scale_mode, px, design);
            let view = egui::Rect::from_min_size(rect.min + egui::vec2(gv.rect[0], gv.rect[1]) / ppp, egui::vec2(gv.rect[2], gv.rect[3]) / ppp);
            let cams = gex_render::Cameras::for_game(&self.list, gv.render, design);
            let to_world = |p: egui::Pos2| cams.screen_to_2d(gv.to_render(gex_core::glam::Vec2::new((p.x - rect.min.x) * ppp, (p.y - rect.min.y) * ppp)));
            let m = ctx.input(|i| self.pointer.read(&i.events)).map(to_world).unwrap_or_default();
            ctx.input(|i| self.fingers.read(&i.events));
            // pause_unfocused: no frames (and sounds held) while another window is in front.
            let held = self.list.display.pause_unfocused && !ctx.input(|i| i.focused);
            if held != self.held {
                self.handle.hold_sounds(held);
                self.held = held;
            }
            if held {
                self.wheel = [0.0; 2];
                self.last = now;
            } else if !self.handle.waiting {
                keys.extend(self.taps.drain());
                buttons.extend(self.tap_buttons.drain());
                let wheel = std::mem::take(&mut self.wheel);
                self.handle.request_frame(gex_script::FrameInput {
                    dt: now.duration_since(self.last).as_secs_f64(),
                    keys,
                    mouse: [m.x, m.y],
                    buttons,
                    wheel: wheel[1],
                    wheel_x: wheel[0],
                    mouse_delta: std::mem::take(&mut self.mouse_delta),
                    axes,
                    ui: std::mem::take(&mut self.ui_events),
                    touches: self.fingers.take(|p| to_world(p).into()),
                    view: viewport::ui_visible(d, gex_core::glam::Vec2::new(design[0] as f32, design[1] as f32), view).into(),
                    fullscreen: self.report_full.take(),
                    profile: false,
                });
                self.last = now;
            }
            // The game draws its own pointer (SET_CURSOR), or hides it.
            if self.list.hide_cursor && ui.rect_contains_pointer(view) {
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
            if view != rect {
                ui.painter().rect_filled(rect, 0.0, viewport::bar_color(d));
            }
            let nearest = d.scale_filter == "pixel" && d.scale_mode != "expand";
            let probs = viewport::paint_list(ui, rs, &mut self.renderer, &mut self.tex, &self.vfs, view, &self.list, &cams, &gex_render::Overlay::default(), nearest);
            for p in probs {
                print_line(true, &p);
            }
            if self.hitch.wants_gpu() {
                self.hitch.set_gpu(&rs.adapter.get_info());
            }
            let focused = ctx.input(|i| i.focused);
            self.hitch.frame(self.step.take().as_ref(), self.renderer.as_ref().map(|r| &r.stats), "", focused);
            let design = gex_core::glam::Vec2::new(design[0] as f32, design[1] as f32);
            let (map, scale) = viewport::ui_mapping(&self.list.display, design, view);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            child.set_clip_rect(view);
            let pinned = gex_core::render::pin_to_window(&self.list.ui, design, viewport::ui_visible(&self.list.display, design, view));
            let ev = crate::ui_layer::paint_ui(&mut child, pinned.as_deref().unwrap_or(&self.list.ui), design, &map, scale, true, &mut self.ui_images, &self.vfs, self.list.ui_focus.map(|f| (f, self.list.display.focus_color)));
            self.ui_events.extend(ev);
            viewport::paint_fade(ui, rect, self.list.fade);
            self.paint_notices(ui, view);
        });
        // (Held: drawn again only when something happens, like the window coming back in front.)
        if !self.held {
            let still = self.still >= STILL_FRAMES && !busy && self.renderer.as_ref().is_some_and(|r| r.settled() && viewport::can_idle(&self.list, &|s| r.shader_rests(s, self.list.graphics.idle_fps)));
            if still && self.list.graphics.idle_fps > 0 {
                self.hitch.rest();
            }
            repaint_paced(&ctx, &self.list.graphics, still, frame_start);
        }
    }

    fn on_exit(&mut self) {
        // The renderer goes while the window's still there (wgpu's OpenGL backend on Windows
        // panics if it's dropped after).
        self.renderer = None;
        #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
        crate::startup::CLOSING.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// How long a script error stays on the game's screen.
const NOTICE_SECONDS: f64 = 8.0;

impl PlayerApp {
    fn note_errors(&mut self, logs: &[gex_script::LogLine], now: f64) {
        if !self.show_notices {
            return;
        }
        for l in logs.iter().filter(|l| l.kind == gex_script::LogKind::Error) {
            self.notices.push((l.text.clone(), now));
        }
        // The newest few.
        let extra = self.notices.len().saturating_sub(3);
        self.notices.drain(..extra);
    }

    /// Script errors in a corner of the game, fading after a while (a click closes one).
    fn paint_notices(&mut self, ui: &mut egui::Ui, view: egui::Rect) {
        if self.notices.is_empty() {
            return;
        }
        let now = ui.ctx().input(|i| i.time);
        self.notices.retain(|(_, t)| now - t < NOTICE_SECONDS);
        let mut y = view.top() + 8.0;
        let mut close = None;
        for (i, (text, t)) in self.notices.iter().enumerate() {
            let fade = ((NOTICE_SECONDS - (now - t)) as f32).clamp(0.0, 1.0);
            let width = (view.width() - 16.0).clamp(120.0, 560.0);
            let galley = ui.painter().layout(text.clone(), egui::FontId::monospace(12.0), egui::Color32::from_white_alpha((235.0 * fade) as u8), width - 16.0);
            let r = egui::Rect::from_min_size(egui::pos2(view.left() + 8.0, y), galley.size() + egui::vec2(16.0, 12.0));
            ui.painter().rect_filled(r, 6.0, egui::Color32::from_rgba_unmultiplied(120, 20, 24, (215.0 * fade) as u8));
            ui.painter().galley(r.min + egui::vec2(8.0, 6.0), galley, egui::Color32::WHITE);
            if ui.interact(r, ui.id().with(("notice", i)), egui::Sense::click()).clicked() {
                close = Some(i);
            }
            y = r.bottom() + 6.0;
        }
        if let Some(i) = close {
            self.notices.remove(i);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// What the game printed and what went wrong: see `print_line`.
fn print_logs(logs: Vec<gex_script::LogLine>) {
    for l in logs {
        print_line(l.kind == gex_script::LogKind::Error, &l.text);
    }
}

/// One thing the game says, on stderr: the editor's Build reads it back into its console
/// (errors marked so they show as errors there). A phone or a web page has no stderr: its
/// system log (adb logcat, Xcode's console) or the browser's console shows it.
fn print_line(error: bool, text: &str) {
    if cfg!(any(target_arch = "wasm32", target_os = "android", target_os = "ios")) {
        match error {
            true => log::error!(target: "gex", "{}", text),
            false => log::info!(target: "gex", "{}", text),
        }
        return;
    }
    match error {
        // (Later lines of an error carry on the one before: "ERROR| ".)
        true => eprintln!("ERROR: {}", text.replace('\n', "\nERROR| ")),
        false => eprintln!("{}", text),
    }
}

/// Asks for the next frame: at once, or (with a frame-rate cap) when the frame's time is up.
/// This many game frames in a row with the same picture, and it counts as still (idle_fps).
pub const STILL_FRAMES: u32 = 3;

/// Draws again at the game's pace: as `repaint_capped`, or at idle_fps while the picture is
/// `still` (the game's next frame waits too; anything pressed wakes it at once).
pub fn repaint_paced(ctx: &egui::Context, g: &gex_core::settings::Graphics, still: bool, frame_start: gex_core::time::Instant) {
    repaint_capped(ctx, frame_cap(g, still), frame_start);
}

/// The most frames a second: fps_cap, or idle_fps (if lower) while the picture is still.
pub fn frame_cap(g: &gex_core::settings::Graphics, still: bool) -> u32 {
    match (still, g.idle_fps, g.fps_cap) {
        (true, idle, 0) if idle > 0 => idle,
        (true, idle, cap) if idle > 0 => idle.min(cap),
        (_, _, cap) => cap,
    }
}

pub fn repaint_capped(ctx: &egui::Context, cap: u32, frame_start: gex_core::time::Instant) {
    if cap == 0 {
        ctx.request_repaint();
    } else {
        let budget = std::time::Duration::from_secs_f64(1.0 / cap as f64);
        ctx.request_repaint_after(budget.saturating_sub(frame_start.elapsed()));
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_stays_clear_of_the_taskbar() {
        for (w, h) in [(1024.0, 768.0), (1280.0, 720.0), (1440.0, 900.0), (1920.0, 1080.0), (3840.0, 2160.0)] {
            let (size, at) = fit_window(egui::vec2(1248.0, 960.0), egui::vec2(w, h));
            assert!(at.y >= 0.0 && at.y + 32.0 + size.y <= h - 48.0, "{w} x {h}: {size:?} at {at:?}");
            assert!((size.x / size.y - 1.3).abs() < 0.001, "keeps its shape");
        }
        assert_eq!(fit_window(egui::vec2(400.0, 300.0), egui::vec2(1920.0, 1080.0)).0, egui::vec2(400.0, 300.0), "room enough: its own size");
    }

    #[test]
    fn idle_fps_only_slows_a_still_picture() {
        let mut g = gex_core::settings::Graphics::default();
        assert_eq!(g.idle_fps, 0, "off unless a project asks");
        assert_eq!((frame_cap(&g, false), frame_cap(&g, true)), (0, 0));
        g.idle_fps = 30;
        assert_eq!((frame_cap(&g, false), frame_cap(&g, true)), (0, 30), "full rate while anything changes");
        g.fps_cap = 20;
        assert_eq!((frame_cap(&g, false), frame_cap(&g, true)), (20, 20), "never faster than fps_cap");
        g.fps_cap = 144;
        assert_eq!(frame_cap(&g, true), 30);
    }

    #[test]
    fn only_pictures_that_cant_move_by_themselves_idle() {
        let mut l = gex_core::render::RenderList::default();
        l.sprites.push(gex_core::render::Sprite::default());
        let moves = |_: &str| false;
        assert!(viewport::can_idle(&l, &moves));
        assert!(l == l.clone(), "lists compare");
        l.sprites[0].shader = "res://wave.wgsl".into();
        assert!(!viewport::can_idle(&l, &moves), "a sprite shader that uses the time");
        assert!(viewport::can_idle(&l, &|s| s == "res://wave.wgsl"), "one that doesn't, or steps slowly");
        l.sprites[0].shader.clear();
        l.graphics.post_shader.0 = "res://crt.wgsl".into();
        assert!(!viewport::can_idle(&l, &|_| true), "full-screen shader");
    }

    #[test]
    fn blueprint_objects_wait_for_the_first_game_frame() {
        // (Bug: the window showed the blueprint as saved, e.g. a player and its HUD, for a moment
        // before on_create's start screen covered it.)
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ci/check-game");
        let project = Project::open(&dir).unwrap();
        let text = project.read_text(&project.config.main_blueprint).unwrap();
        let tree = gex_core::blueprint::load(&text, &|p: &str| project.read_text(p)).map_err(|e| e.0).unwrap();
        let all = gex_core::render::extract(&tree);
        assert!(!all.sprites.is_empty() || !all.labels.is_empty() || !all.ui.is_empty(), "the test blueprint draws something");
        let first = first_list(&tree, &project);
        assert!(first.sprites.is_empty() && first.labels.is_empty() && first.ui.is_empty() && first.meshes.is_empty());
        assert_eq!(first.clear, all.clear, "its background shows");
        assert_eq!(first.display, project.config.display, "window settings kept");
    }
}
