//! The editor window: launcher (project library) or the editor (a tab per open blueprint).

use crate::docs::Tip as _;
use std::path::PathBuf;

use eframe::egui::{self, RichText};
use gex_core::project::{MountConfig, MountKind, Project};

use crate::state::{self, EditorState};
use crate::{panels, theme};

mod project;
mod windows;
mod menus;
mod keys;
mod settings;
use settings::*;
mod export;
use export::*;
mod play;
use play::*;

pub struct EditorApp {
    st: Option<EditorState>,
    viewport_tex: Option<egui::TextureId>,
    // Launcher fields.
    launcher: crate::launcher::Launcher,
    // Neovim-style command line.
    cmd: Option<String>,
    settings: SettingsForm,
    pads: crate::gamepad::Pads,
    /// The window holds and hides the mouse for the game right now.
    cursor_locked: bool,
    /// The layout (a tab per open blueprint) of the open project.
    ws: crate::workspace::Layout,
    ws_saved_at: gex_core::time::Instant,
    /// "GEX closed unexpectedly last time": shown at the top until it's looked at or dismissed.
    crash_notice: Option<String>,
    /// A tutorial under way (Help, or the start screen).
    tutorial: Option<crate::tutorial::Run>,
    /// When changed files were last autosaved (or autosave last looked).
    autosaved_at: gex_core::time::Instant,
    /// Errors in the console that have been seen (by closing the console or clearing it);
    /// while there are more, the window shows the error icon.
    errors_seen: usize,
    error_icon: bool,
    /// Checks for a newer GEX when the editor starts.
    updater: crate::update::Updater,
    /// File → Work together.
    collab_panel: crate::collab::Panel,
    /// Joining someone's project: its files are on their way.
    joining: Option<crate::collab::Session>,
    /// GitHub: the account (GEX settings), linking (Project settings → GitHub), the projects
    /// on GitHub (the start screen).
    github: crate::github::Panel,
    /// The GEX settings window, open at a page (0 GitHub, 1 Updates, 2 Editor).
    gex_settings: Option<usize>,
    /// The open project's syncing with GitHub (when it's linked), and the project it was
    /// looked for in.
    syncer: Option<crate::github::Syncer>,
    sync_looked: Option<std::path::PathBuf>,
    /// Looks for open files changed by other programs (see outside.rs).
    /// The window may close: what's unsaved was saved, or thrown away on purpose.
    closing: bool,
    /// Asking what to do with unsaved changes before closing.
    ask_close: bool,
    outside: Option<crate::outside::Watcher>,
}

pub use gex_player::play::{lock_cursor, mouse_motion};

/// Project settings' GitHub page.
const GITHUB_TAB: usize = 6;
const ONLINE_TAB: usize = 7;

impl EditorApp {
    pub fn new(cc: &eframe::CreationContext, project: Option<PathBuf>) -> EditorApp {
        crate::themes::load_chosen();
        theme::apply(&cc.egui_ctx);
        gex_script::commands::register();
        // Left over from the assistant GEX used to have.
        for f in ["rex_context.md", "claude_path.txt"] {
            let _ = gex_core::disk::remove_file(state::config_dir().join(f));
        }
        let mut app = EditorApp {
            st: None,
            viewport_tex: None,
            launcher: Default::default(),
            cmd: None,
            settings: SettingsForm::default(),
            pads: crate::gamepad::Pads::new(),
            cursor_locked: false,
            ws: Default::default(),
            ws_saved_at: gex_core::time::Instant::now(),
            crash_notice: crate::logs::unseen_crash(),
            tutorial: None,
            autosaved_at: gex_core::time::Instant::now(),
            errors_seen: 0,
            error_icon: false,
            updater: crate::update::Updater::start(),
            collab_panel: Default::default(),
            joining: None,
            github: Default::default(),
            gex_settings: None,
            syncer: None,
            sync_looked: None,
            outside: None,
            closing: false,
            ask_close: false,
        };
        // (Not after a crash: the start screen, in case that project is what crashes.)
        let last = (crate::view_tools::prefs().open_last && app.crash_notice.is_none()).then(|| state::recent_projects().into_iter().next()).flatten();
        if let Some(p) = project.or(last) {
            app.open_project(&p);
        }
        app
    }

}

const STATUS_COLUMN: &str = "status column";

/// Where messages show: over this column (its width), this frame.
pub fn status_column(ctx: &egui::Context, rect: egui::Rect) {
    let f = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATUS_COLUMN), (f, rect)));
}

fn run_command(ctx: &egui::Context, st: &mut EditorState, c: &str, ws: &mut crate::workspace::Layout) {
    let mut parts = c.trim().splitn(2, ' ');
    let head = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("").trim();
    match head {
        "w" | "write" => st.save_all(),
        "e" | "edit" => {
            let res = if arg.contains("://") { arg.to_string() } else { format!("res://{}", arg) };
            if res.ends_with(".jblueprint") {
                st.open_blueprint(&res);
            } else {
                st.open_script(&res, None);
            }
        }
        "play" | "run" => st.play(),
        "stop" => st.stop(),
        "add" | "object" => match gex_core::ObjectKind::from_name(arg) {
            Some(k) => {
                st.add_object(k);
            }
            None => st.status = format!("no object kind called {:?}", arg),
        },
        "del" | "delete" => st.delete_selected(),
        "dup" => st.duplicate_selected(),
        "name" | "rename" => {
            if let Some(id) = st.selected {
                st.rename_object(id, arg);
            }
        }
        "2d" => st.mode_3d = false,
        "3d" => st.mode_3d = true,
        "u" | "undo" => st.undo(),
        "redo" => st.redo(),
        "find" | "sel" => match st.tree.find_path(None, arg).or_else(|| st.tree.find_named(arg)) {
            Some(id) => st.select(Some(id)),
            None => st.status = format!("no object {:?}", arg),
        },
        "script" => {
            if let Some(id) = st.selected {
                st.new_script_for(id, crate::view_tools::prefs().neo_scripts);
            }
        }
        "layout" => {
            // The panels back as they start: Assets and the Console shown, tool windows closed.
            ws.show_assets = true;
            ws.show_console = true;
            ws.console_min = false;
            ws.tools.clear();
        }
        "vim" => {
            st.vim_enabled = !st.vim_enabled;
            let _ = gex_core::disk::create_dir_all(state::config_dir());
            let _ = gex_core::disk::write(state::config_dir().join("vim"), if st.vim_enabled { "on" } else { "off" });
            st.status = format!("Vim keys {}", if st.vim_enabled { "on" } else { "off" });
        }
        "branch" => {
            if let Some(id) = st.selected {
                st.save_branch_as_blueprint(id);
            }
        }
        "q" | "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        "" => {}
        _ => {
            st.status = "commands: w · e <file> · play · stop · add <Kind> · del · dup · rename <name> · find <path> · script · branch · vim · 2d · 3d · u · redo · layout · q".into()
        }
    }
}

impl EditorApp {
    /// The window is being closed: with unsaved changes, GEX stays open and asks first.
    fn before_closing(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            let tutorial = self.tutorial.is_some();
            if self.st.as_mut().is_some_and(|st| !tutorial && !st.unsaved().is_empty()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.ask_close = true;
            }
        }
        if !self.ask_close {
            return;
        }
        let Some(st) = &mut self.st else {
            self.ask_close = false;
            return;
        };
        let names = st.unsaved();
        let mut discard = false;
        let answer = theme::dialog(
            ctx,
            "Save before closing?",
            "Save",
            false,
            true,
            |ui| {
                let mut list = names.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
                if names.len() > 6 {
                    list += &format!(" and {} more", names.len() - 6);
                }
                ui.label(format!("Changed and not saved: {}", list));
            },
            |ui| discard = ui.button("Don't save").clicked(),
        );
        let close = match answer {
            _ if discard => true,
            theme::Answer::Yes => {
                st.stop();
                st.save_all();
                // (Something couldn't be written: GEX stays open, the console says what.)
                self.ask_close = false;
                st.unsaved().is_empty()
            }
            theme::Answer::No => {
                self.ask_close = false;
                false
            }
            theme::Answer::Open => false,
        };
        if close {
            self.ask_close = false;
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The window's icon turns to the error one when a game (played or built) reports an
    /// error, until the console is cleared or closed.
    fn error_icon(&mut self, ctx: &egui::Context) {
        let errors = self.st.as_ref().map_or(0, |st| st.logs.iter().filter(|l| l.kind == gex_script::LogKind::Error).count());
        if errors < self.errors_seen || !self.ws.show_console || self.ws.console_min {
            self.errors_seen = errors;
        }
        let want = errors > self.errors_seen;
        if want != self.error_icon {
            self.error_icon = want;
            let icon = crate::png_icon(if want { crate::ERROR_ICON } else { crate::ICON });
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(icon.map(std::sync::Arc::new)));
        }
    }
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // The theme's effects go on every surface once the frame is drawn (however it ends).
        let _effects = crate::effects::AtEnd(ui.ctx().clone());
        let frame_start = gex_core::time::Instant::now();
        crate::startup::mark_running();
        let ctx = ui.ctx().clone();
        #[cfg(not(target_arch = "wasm32"))]
        if self.gpu_lost(&ctx, frame) {
            return;
        }
        self.before_closing(&ctx);
        crate::themes::follow_system(&ctx);
        theme::backdrop(&ctx);
        theme::window_resize(&ctx);
        crate::theme_pick::show(&ctx);
        if let Some(hex) = crate::color_pick::show(&ctx) {
            if let Some(st) = &mut self.st {
                st.status = format!("copied {}", hex);
            }
        }
        if let Some(st) = &mut self.st {
            // The Timeline went away with its preview playing: the blueprint is put back.
            if !std::mem::take(&mut st.timeline.shown) {
                crate::timeline::end_preview(st);
            }
            // What the last frame changed on instances is theirs now (see state/overrides.rs).
            st.mark_overrides();
        }
        self.update_bar(ui);
        self.crash_bar(ui);
        self.collab(&ctx);
        self.github(&ctx);
        if self.st.is_none() {
            // (In a browser there's no window to move or close: no bar.)
            #[cfg(not(target_arch = "wasm32"))]
            egui::Panel::top("launcher bar").frame(egui::Frame::NONE).show(ui, |ui| {
                let top = ui.cursor().top();
                theme::window_drag(ui, egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + 24.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), theme::window_buttons);
            });
            self.launcher(ui);
            // No tabs at the top here: windows kept there in a project are windows again.
            crate::docks::set_main(Vec::new(), egui::Rect::NOTHING);
            self.windows(&ctx);
            return;
        }
        apply_ui_zoom(&ctx);
        self.shortcuts(&ctx);
        self.error_icon(&ctx);
        // Middle-click documentation, for what the last frame drew under the pointer.
        crate::docs::show(&ctx);
        // A tutorial: its step's pop-up, pointing at what the last frame drew.
        if let (Some(run), Some(st)) = (&mut self.tutorial, &self.st) {
            if let Some(end) = crate::tutorial::show(&ctx, run, st) {
                self.end_tutorial(end);
                return;
            }
        }
        if let Some(st) = &mut self.st {
            if let Some(p) = &mut st.playing {
                let (keys, axes) = self.pads.poll();
                p.taps.extend(keys);
                p.axes = axes;
            }
            st.pump_game();
            if let Some(p) = &mut st.playing {
                if p.frozen && p.steps == 0 && !p.handle.waiting {
                    // Paused: nothing moves, so no redrawing until something happens.
                } else {
                    // A still picture with nothing pressed is drawn less often (idle_fps).
                    let busy = !p.taps.is_empty() || p.axes.values().any(|v| v.abs() > 0.01) || ctx.input(|i| !i.events.is_empty() || !i.keys_down.is_empty() || i.pointer.any_down());
                    let still = p.still >= gex_player::play::STILL_FRAMES && !busy && st.renderer.as_ref().is_some_and(|r| r.settled() && gex_player::paint::can_idle(&p.list, &|s| r.shader_rests(s, p.list.graphics.idle_fps)));
                    if still && p.list.graphics.idle_fps > 0 {
                        p.hitch.rest();
                    }
                    gex_player::play::repaint_paced(&ctx, &p.list.graphics, still, frame_start);
                }
            }
            // MOUSE_LOCK: hold the mouse while the game wants it; Escape lets go until the
            // game view is clicked again.
            if let Some(p) = &mut st.playing {
                if self.cursor_locked && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    p.lock_suspended = true;
                }
            }
            let want = st.playing.as_ref().is_some_and(|p| p.list.mouse_locked && !p.lock_suspended && p.game_camera) && ctx.input(|i| i.focused);
            if want != self.cursor_locked {
                lock_cursor(&ctx, want);
                self.cursor_locked = want;
            }
            if let Some(p) = &mut st.playing {
                p.locked = self.cursor_locked;
            }
            // Files dropped on the window go into the project (in a browser: once read, through
            // the Assets panel, as Import files does).
            #[cfg(target_arch = "wasm32")]
            {
                let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
                if !files.is_empty() {
                    crate::web::dropped(files);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
                if !dropped.is_empty() {
                    st.import_files(&dropped);
                }
            }
        }
        if crate::themes::current().layout.bar_bottom && self.st.is_some() {
            egui::Panel::bottom("gex menu bar").frame(egui::Frame::NONE).show(ui, |ui| self.menu(ui));
        } else {
            self.menu(ui);
        }
        if self.st.is_none() {
            return;
        }
        self.command_line(ui);
        let rs = frame.wgpu_render_state();
        let st = self.st.as_mut().unwrap();
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(4.0)).show(ui, |ui| {
            panels::set_project_dir(&st.project.dir);
            crate::workspace::show(ui, &mut self.ws, st, rs, &mut self.viewport_tex);
        });
        self.windows(&ctx);
        let Some(st) = self.st.as_mut() else { return };
        if self.ws_saved_at.elapsed().as_secs_f32() > 2.0 {
            self.ws.save(&st.project.dir);
            self.ws_saved_at = gex_core::time::Instant::now();
        }
        // Autosave (GEX settings → Editor), not in the middle of a drag; the versions written
        // over are kept. One wake-up at the time it's due, no redrawing meanwhile.
        let every = crate::view_tools::prefs().autosave_minutes;
        if every > 0.0 {
            let due = std::time::Duration::from_secs_f32(every * 60.0);
            let since = self.autosaved_at.elapsed();
            if since >= due {
                if !ctx.input(|i| i.pointer.any_down()) {
                    st.autosave();
                    self.autosaved_at = gex_core::time::Instant::now();
                }
            } else {
                ctx.request_repaint_after(due - since);
            }
        }
    }

    fn on_exit(&mut self) {
        if let Some(st) = &mut self.st {
            self.ws.save(&st.project.dir);
            st.stop();
            // Synced with GitHub: the last changes go up.
            if let Some(s) = self.syncer.take() {
                s.finish(std::time::Duration::from_secs(8));
            }
            // Working together: others are told it ended (a moment for that to go out).
            if st.collab.take().is_some() {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
        // Everything holding the graphics card goes now, while the window (and, on the OpenGL
        // backend, its drawing context) is still there: dropped later, after the window is gone,
        // wgpu's OpenGL backend panics on Windows ("The handle is invalid").
        self.st = None;
        crate::shader_ui::release_gpu();
        crate::startup::CLOSING.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}


#[cfg(not(target_arch = "wasm32"))]
impl EditorApp {
    /// The graphics card stopped under the window (its driver restarted): what's changed is
    /// saved (autosave, the versions written over kept) and GEX starts again on a new device,
    /// with the same project open. True once that's under way.
    fn gpu_lost(&mut self, ctx: &egui::Context, frame: &eframe::Frame) -> bool {
        static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if gex_player::startup::gpu_restarts() > 0 && !TOLD.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(st) = &mut self.st {
                st.log(gex_script::LogKind::Info, "GEX started again: the graphics card stopped for a moment (its driver restarted). Changes were saved first.");
                TOLD.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let Some(why) = frame.wgpu_render_state().and_then(|rs| gex_player::gpu_lost::check(rs, ctx)) else { return false };
        let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
        if let Some(st) = &mut self.st {
            st.stop();
            crate::timeline::end_preview(st);
            st.autosave();
            self.closing = true;
            args = vec![st.project.dir.clone().into_os_string()];
        }
        gex_player::startup::restart_after_gpu_loss(&why, Some(args));
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        true
    }
}

/// Project settings → General: the splash screen and the Windows installer.
fn splash_and_installer(ui: &mut egui::Ui, cfg: &mut gex_core::project::ProjectConfig) {
    ui.add_space(6.0);
    egui::CollapsingHeader::new("Splash screen").default_open(cfg.splash.seconds > 0.0).show(ui, |ui| {
        let s = &mut cfg.splash;
        ui.label(RichText::new("Shows as the game opens, before its first blueprint (Build and exported games; Play in the editor skips it).").small().color(theme::text_dim()));
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut s.seconds, 0.0..=10.0).suffix(" s"));
            ui.label("How long (0: none)");
        });
        if s.seconds > 0.0 {
            ui.horizontal(|ui| {
                panels::asset_field(ui, &mut s.picture, "drop a picture here", 260.0, gex_assets::formats::is_image);
                ui.label("Picture");
            });
            ui.horizontal(|ui| {
                let mut c = theme::hex(&s.background).unwrap_or(egui::Color32::BLACK);
                if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                    s.background = format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
                }
                ui.label("Background");
            });
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut s.fade, 0.0..=2.0).suffix(" s"));
                ui.label("Fade in and out");
            });
            ui.checkbox(&mut s.name, "The game's name under the picture");
            ui.checkbox(&mut s.skippable, "A key, click or touch skips it");
        }
    });
    egui::CollapsingHeader::new("Windows installer").show(ui, |ui| {
        let o = &mut cfg.installer;
        ui.label(RichText::new("For Export → Windows → Installer (Setup.exe). Mac and Linux installers use their system's own.").small().color(theme::text_dim()));
        egui::Grid::new("installer opts").num_columns(2).show(ui, |ui| {
            ui.label("Publisher");
            ui.add(egui::TextEdit::singleline(&mut o.publisher).hint_text("you or your studio").desired_width(300.0));
            ui.end_row();
            ui.label("Welcome");
            ui.add(egui::TextEdit::multiline(&mut o.welcome).hint_text("a few words at the top of the installer").desired_rows(2).desired_width(300.0));
            ui.end_row();
            ui.label("License");
            ui.add(egui::TextEdit::multiline(&mut o.license).hint_text("terms players must agree to (leave empty for none)").desired_rows(3).desired_width(300.0));
            ui.end_row();
        });
        ui.checkbox(&mut o.desktop_shortcut, "\"Add a shortcut to the desktop\" starts ticked");
        ui.checkbox(&mut o.choose_folder, "Players can choose where it's installed");
        ui.checkbox(&mut o.offer_play, "A Play button when it's installed");
    });
}

/// GEX settings → Interface size, kept in step with Ctrl+plus / Ctrl+minus (egui's own keys).
fn apply_ui_zoom(ctx: &egui::Context) {
    thread_local! {
        static APPLIED: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    }
    let want = crate::view_tools::prefs().ui_zoom.clamp(0.5, 2.5);
    let now = ctx.zoom_factor();
    APPLIED.with(|a| match a.get() {
        None => {
            if (now - want).abs() > 1e-3 {
                ctx.set_zoom_factor(want);
            }
            a.set(Some(want));
        }
        Some(last) if (now - last).abs() > 1e-3 => {
            // Changed with the keys: that's the setting now.
            let mut p = crate::view_tools::prefs();
            p.ui_zoom = now;
            crate::view_tools::set_prefs(p);
            a.set(Some(now));
        }
        Some(last) if (want - last).abs() > 1e-3 => {
            ctx.set_zoom_factor(want);
            a.set(Some(want));
        }
        _ => {}
    });
}
