//! The editor window: launcher (project library) or the editor (a tab per open blueprint).

use crate::docs::Tip as _;
use std::path::PathBuf;

use eframe::egui::{self, RichText};
use gex_core::project::{MountConfig, MountKind, Project};

use crate::state::{self, EditorState};
use crate::{panels, theme};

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
    ws_saved_at: std::time::Instant,
    /// "GEX closed unexpectedly last time": shown at the top until it's looked at or dismissed.
    crash_notice: Option<String>,
    /// A tutorial under way (Help, or the start screen).
    tutorial: Option<crate::tutorial::Run>,
    /// When changed files were last autosaved (or autosave last looked).
    autosaved_at: std::time::Instant,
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
    outside: Option<crate::outside::Watcher>,
}

pub use gex_player::play::{lock_cursor, mouse_motion};

/// Project settings' GitHub page.
const GITHUB_TAB: usize = 6;
const ONLINE_TAB: usize = 7;

#[derive(Default)]
struct SettingsForm {
    loaded: bool,
    name: String,
    main_blueprint: String,
    hl2_path: String,
    hl2_games: String,
    hl2_on: bool,
    message: String,
    /// Which page: General, Graphics, Physics, Input, Half-Life 2.
    tab: usize,
    /// (action name, keys as "space, w, pad_a").
    actions: Vec<(String, String)>,
    icon: String,
    /// The settings as they were when the window opened (Cancel puts them back).
    before: Option<gex_core::project::ProjectConfig>,
}

impl SettingsForm {
    /// The form's fields from the project's settings.
    fn load(&mut self, cfg: &gex_core::project::ProjectConfig) {
        self.name = cfg.name.clone();
        self.main_blueprint = cfg.main_blueprint.clone();
        self.actions = cfg.actions.iter().map(|(k, v)| (k.clone(), v.join(", "))).collect();
        self.icon = cfg.icon.clone();
        self.hl2_on = false;
        self.hl2_games = "ep2, episodic, hl2".into();
        self.hl2_path.clear();
        for m in &cfg.mounts {
            if let (true, MountKind::SourceGame { install, games }) = (m.scheme == "hl2", &m.kind) {
                self.hl2_on = true;
                self.hl2_path = install.to_string_lossy().into_owned();
                if !games.is_empty() {
                    self.hl2_games = games.join(", ");
                }
            }
        }
    }

    /// The form's fields into the project's settings. `mounts`: Half-Life 2's mount too (not
    /// while its folder is being typed).
    fn apply(&self, cfg: &mut gex_core::project::ProjectConfig, mounts: bool) {
        cfg.name = self.name.clone();
        cfg.main_blueprint = self.main_blueprint.clone();
        cfg.icon = self.icon.trim().to_string();
        cfg.actions = self
            .actions
            .iter()
            .map(|(n, k)| (n.trim().to_lowercase().replace(' ', "_"), k.split([',', ' ']).map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect::<Vec<_>>()))
            .filter(|(n, k)| !n.is_empty() && !k.is_empty())
            .collect();
        if mounts {
            let hl2 = (self.hl2_on && !self.hl2_path.trim().is_empty()).then(|| {
                let games = self.hl2_games.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect();
                MountConfig { scheme: "hl2".into(), kind: MountKind::SourceGame { install: PathBuf::from(self.hl2_path.trim()), games } }
            });
            if cfg.mounts.iter().find(|m| m.scheme == "hl2") != hl2.as_ref() {
                cfg.mounts.retain(|m| m.scheme != "hl2");
                cfg.mounts.extend(hl2);
            }
        }
    }
}

/// Project settings' Undo all button (Edit → Undo, Ctrl+Z, takes back one change).
fn undo_row(ui: &mut egui::Ui, steps_id: egui::Id, undo: &mut Option<crate::undo_steps::Ask>, undo_all: &mut bool) {
    if undo.is_none() {
        *undo = crate::undo_steps::asked::<String>(ui, steps_id);
    }
    let can = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<String>| s.can_undo());
    if ui.add_enabled(can, egui::Button::new("Undo all")).tip("Puts every setting back as it was when this window opened").clicked() {
        *undo_all = true;
    }
    ui.label(RichText::new("Kept as you change them (Ctrl+Z takes a change back)").small().color(theme::text_dim()));
}

impl EditorApp {
    pub fn new(cc: &eframe::CreationContext, project: Option<PathBuf>) -> EditorApp {
        crate::themes::load_chosen();
        theme::apply(&cc.egui_ctx);
        gex_script::commands::register();
        // Left over from the assistant GEX used to have.
        for f in ["rex_context.md", "claude_path.txt"] {
            let _ = std::fs::remove_file(state::config_dir().join(f));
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
            ws_saved_at: std::time::Instant::now(),
            crash_notice: crate::logs::unseen_crash(),
            tutorial: None,
            autosaved_at: std::time::Instant::now(),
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
        };
        if let Some(p) = project {
            app.open_project(&p);
        }
        app
    }

    /// The project closing: its last changes go to GitHub (when it's linked).
    fn stop_sync(&mut self) {
        // (In the background: the editor goes on while it's sent.)
        if let Some(s) = self.syncer.take() {
            std::thread::spawn(move || s.finish(std::time::Duration::from_secs(120)));
        }
        self.sync_looked = None;
    }

    /// Syncing with GitHub: started for a linked project, and results in.
    fn github(&mut self, ctx: &egui::Context) {
        self.github.update(ctx, self.st.as_mut(), &mut self.syncer);
        if let Some(d) = self.github.got.take() {
            if let Some(st) = &mut self.st {
                st.stop();
                st.save_all();
                self.ws.save(&st.project.dir);
            }
            self.open_project(&d);
        }
        let Some(st) = &mut self.st else { return };
        if std::mem::take(&mut self.github.link_failed) {
            { st.show_settings = true; crate::docks::focus(crate::docks::Pane::ProjectSettings); }
            self.settings.tab = GITHUB_TAB;
        }
        if self.sync_looked.as_deref() != Some(st.project.dir.as_path()) {
            self.sync_looked = Some(st.project.dir.clone());
            self.github.project_changed();
            // (A copy joined through Work together is the sharer's to sync, not this computer's.)
            let joined = st.collab.as_ref().is_some_and(|c| !c.host);
            self.syncer = crate::github::link_of(&st.project.dir).filter(|_| !joined).map(|l| crate::github::Syncer::start(ctx, &st.project.dir, l));
        }
        // Open files changed by another program are noticed: a thread looks every couple of
        // seconds and wakes the editor only when one did (no redrawing while nothing happens).
        let outside = self.outside.get_or_insert_with(|| crate::outside::Watcher::start(ctx));
        if outside.take_changed() {
            st.outside_checked = None;
        }
        if st.check_outside_changes() {
            outside.watch(st.watched_files());
        }
        if let Some(s) = &mut self.syncer {
            s.tick(ctx, st);
        }
    }

    fn open_project(&mut self, dir: &std::path::Path) {
        self.stop_sync();
        // (The start screen lists it first when it's back.)
        self.launcher.refresh();
        match Project::open(dir) {
            Ok(mut p) => {
                // Half-Life 2, mounted once, is mounted in every project.
                state::apply_shared_hl2(&mut p);
                // (A tutorial's project isn't one of yours.)
                if !crate::tutorial::is_tutorial(&p.dir) {
                    state::remember_project(&p.dir);
                }
                self.ws = crate::workspace::Layout::load(&p.dir);
                let mut st = EditorState::new(p);
                st.load_asset_colors();
                // The blueprint opened at start doesn't take over the tab that was showing.
                // The tabs (and the one showing) are as they were left; a project opened for
                // the first time shows its first blueprint.
                self.ws.tabs.retain(|t| crate::docks::is_pane_tab(t) || st.project.res_to_path(crate::workspace::script_of_tab(t).unwrap_or(t)).is_some_and(|p| p.is_file()));
                self.ws.active = self.ws.active.min(self.ws.tabs.len().saturating_sub(1));
                // The blueprint to edit: the tab showing, or (on the Commands tab) another one.
                let showing = self.ws.tabs.get(self.ws.active).filter(|t| !crate::workspace::is_special_tab(t)).or_else(|| self.ws.tabs.iter().find(|t| !crate::workspace::is_special_tab(t))).cloned();
                match showing {
                    Some(t) => st.open_blueprint(&t),
                    None => self.ws.tabs.extend(st.blueprint_res.clone()),
                }
                self.ws.last_blueprint = st.blueprint_res.clone();
                self.st = Some(st);
                self.viewport_tex = None;
                self.settings.loaded = false;
            }
            Err(e) => self.launcher.error = e,
        }
    }

    /// Starts a tutorial (see tutorial.rs): the project open now is saved and closed, and the
    /// tutorial's own opens.
    fn start_tutorial(&mut self, which: usize) {
        if let Some(st) = &mut self.st {
            st.stop();
            st.save_all();
            self.ws.save(&st.project.dir);
        }
        self.stop_sync();
        self.st = None;
        match crate::tutorial::make(which) {
            Ok(run) => {
                let dir = run.dir.clone();
                self.open_project(&dir);
                if self.st.is_some() {
                    self.tutorial = Some(run);
                }
            }
            Err(e) => self.launcher.error = format!("Couldn't start the tutorial: {}", e),
        }
    }

    /// A tutorial ended: left (back to the start screen) or kept as a project of your own.
    fn end_tutorial(&mut self, end: crate::tutorial::End) {
        let Some(run) = self.tutorial.take() else { return };
        if let Some(st) = &mut self.st {
            st.stop();
            st.save_all();
        }
        self.st = None;
        match end {
            crate::tutorial::End::Leave => {}
            crate::tutorial::End::Keep => match crate::tutorial::keep(&run, std::path::Path::new(self.launcher.location.trim())) {
                Ok(dir) => self.open_project(&dir),
                Err(e) => self.launcher.error = format!("Couldn't keep the tutorial's project: {}", e),
            },
        }
        let _ = std::fs::remove_dir_all(&run.dir);
    }

    fn launcher(&mut self, ui: &mut egui::Ui) {
        if let Some(dir) = self.launcher.show(ui, &mut self.github) {
            self.open_project(&dir);
            // Made to be kept on GitHub: linked in the background, then it syncs.
            if let Some((d, name)) = self.launcher.link.take() {
                if self.st.as_ref().is_some_and(|st| st.project.dir == d) {
                    self.github.link(ui.ctx(), &d, &name);
                }
            }
        }
        if let Some(t) = self.launcher.tutorial.take() {
            self.start_tutorial(t);
        }
        if std::mem::take(&mut self.launcher.join) {
            self.collab_panel.open = true;
        }
        if std::mem::take(&mut self.launcher.settings) {
            { self.gex_settings = Some(0); crate::docks::focus(crate::docks::Pane::GexSettings); }
        }
    }

    /// Working together: the window, joining, and the session itself.
    fn collab(&mut self, ctx: &egui::Context) {
        if let Some(j) = &mut self.joining {
            crate::collab::tick_joining(ctx, j);
            if let Some(why) = j.ended.take() {
                self.collab_panel.message = format!("Couldn't join: {}", why);
                self.collab_panel.open = true;
                self.joining = None;
            } else if j.ready {
                let mut s = self.joining.take().unwrap();
                let dir = s.dir.clone();
                // The project open until now is saved, not lost, as the joined one takes its place.
                if let Some(st) = &mut self.st {
                    st.save_all();
                    self.ws.save(&st.project.dir);
                }
                self.open_project(&dir);
                match &mut self.st {
                    Some(st) if st.project.dir == dir => {
                        s.opened = true;
                        st.collab = Some(s);
                    }
                    _ => self.collab_panel.message = "The project arrived but didn't open.".into(),
                }
            }
        }
        if let Some(st) = &mut self.st {
            crate::collab::tick(ctx, st);
            if let Some(why) = st.collab.as_mut().and_then(|s| s.ended.take()) {
                st.collab = None;
                st.log(gex_script::LogKind::Info, format!("Working together ended: {}. Your copy of the project stays here.", why));
                self.collab_panel.message = format!("Working together ended: {}. Your copy of the project stays here.", why);
                self.collab_panel.open = true;
            }
        }
    }

    /// The windows (see docks.rs), drawn after everything else: Project settings, Export
    /// game, Find in files, Work together, GEX settings. Windows kept as tabs at the top of GEX
    /// are open while their tab is there.
    fn windows(&mut self, ctx: &egui::Context) {
        use crate::docks::Pane;
        for p in crate::docks::main_panes() {
            match p {
                Pane::GexSettings => {
                    self.gex_settings.get_or_insert(0);
                }
                Pane::WorkTogether => self.collab_panel.open = true,
                Pane::ProjectSettings | Pane::Export | Pane::Find => {
                    if let Some(st) = &mut self.st {
                        match p {
                            Pane::ProjectSettings => st.show_settings = true,
                            Pane::Export => st.show_export = true,
                            _ => st.search.open = true,
                        }
                    }
                }
                _ => {}
            }
        }
        if self.st.is_some() {
            self.settings_window(ctx);
            self.export_window(ctx);
            if let Some(st) = &mut self.st {
                crate::tools::search_window(ctx, st);
            }
        }
        if let Some(j) = crate::collab::window(ctx, &mut self.collab_panel, self.st.as_mut(), &mut self.joining) {
            self.joining = Some(j);
        }
        self.gex_settings_window(ctx);
        crate::docks::end_frame(ctx);
    }

    /// Updates: a bar when there's a new version (to install, or installed), and the Updates
    /// page (GEX settings → Updates).
    /// GEX crashed last time: a bar at the top saying so, with the report a click away.
    fn crash_bar(&mut self, ui: &mut egui::Ui) {
        let Some(text) = self.crash_notice.clone() else { return };
        egui::Panel::top("crash bar").frame(egui::Frame::NONE.fill(theme::gray()).inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).color(theme::text()));
                if ui.button("Show the report").clicked() {
                    self.gex_settings = Some(5);
                    crate::docks::to_main(crate::docks::Pane::GexSettings);
                    self.crash_notice = None;
                }
                if ui.button("Dismiss").clicked() {
                    crate::logs::mark_seen();
                    self.crash_notice = None;
                }
            });
        });
    }

    fn update_bar(&mut self, ui: &mut egui::Ui) {
        use crate::update::State;
        let progress = self.updater.poll();
        match &self.updater.state {
            State::Checking => ui.ctx().request_repaint_after(std::time::Duration::from_secs(1)),
            State::Downloading(_) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
            _ => {}
        }
        let (rel, ready) = match self.updater.state.clone() {
            State::Available(r) => (r, false),
            State::Downloading(r) => (r, false),
            State::Ready(r) => (r, true),
            _ => return,
        };
        if self.updater.dismissed {
            return;
        }
        egui::Panel::top("update bar").frame(egui::Frame::NONE.fill(theme::gray()).inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(f) = progress {
                    ui.label(RichText::new(format!("Downloading GEX {}…", rel.version)).color(theme::text()));
                    ui.add(egui::ProgressBar::new(f).desired_width(200.0).show_percentage());
                    return;
                }
                let what = if ready { format!("GEX {} is installed (this is {}). Restart to use it.", rel.version, crate::update::VERSION) } else { format!("GEX {} is out (this is {}).", rel.version, crate::update::VERSION) };
                ui.label(RichText::new(what).color(theme::text()));
                if !rel.notes.trim().is_empty() && ui.button("What's new").clicked() {
                    self.updater.window = true;
                    self.updater.notes = true;
                }
                if ready {
                    let label = if self.st.is_some() { "Save all and restart" } else { "Restart" };
                    if ui.button(label).clicked() {
                        let dir = self.st.as_mut().map(|st| {
                            st.save_all();
                            self.ws.save(&st.project.dir);
                            st.project.dir.clone()
                        });
                        crate::update::restart(ui.ctx(), self.updater.exe(), dir.as_deref());
                    }
                } else {
                    if ui.button("Install").tip("Downloads it, checks it and puts it in place; you choose when to restart").clicked() {
                        self.updater.install();
                    }
                    if ui.button("Skip this version").clicked() {
                        self.updater.skip();
                    }
                }
                if ui.button("Later").tip(if ready { "The new version starts next time you open GEX" } else { "Ask again next time" }).clicked() {
                    self.updater.dismissed = true;
                }
            });
        });
    }

    /// GEX settings (the start screen's Settings, File → GEX settings): for every project on
    /// this computer. Its Updates page is also where the update bar's "What's new" goes.
    fn gex_settings_window(&mut self, ctx: &egui::Context) {
        use crate::update::{Mode, State};
        if std::mem::take(&mut self.updater.window) {
            { self.gex_settings = Some(1); crate::docks::focus(crate::docks::Pane::GexSettings); }
        }
        let Some(mut tab) = self.gex_settings else {
            self.updater.notes = false;
            return;
        };
        let mut open = true;
        crate::docks::show(ctx, crate::docks::Pane::GexSettings, &mut open, |ui| {
            theme::tab_row(ui, &["GitHub", "Updates", "Editor", "Appearance", "Shortcuts", "Log"], &mut tab);
            if tab == 5 {
                crate::logs::page(ui);
                return;
            }
            if tab == 4 {
                crate::shortcuts::page(ui);
                return;
            }
            if tab == 0 {
                self.github.account_page(ui);
                return;
            }
            if tab == 2 {
                editor_settings_page(ui);
                return;
            }
            if tab == 3 {
                crate::appearance::page(ui);
                return;
            }
            let u = &mut self.updater;
            theme::title(ui, "Updates");
            ui.label(RichText::new(format!("GEX {}", crate::update::VERSION)).strong().color(theme::text()));
            let status = match &u.state {
                State::Off => "Not checked.".to_string(),
                State::Checking => "Checking for a new version…".to_string(),
                State::Available(r) => format!("GEX {} is out.", r.version),
                State::Downloading(r) => format!("Downloading GEX {}…", r.version),
                State::Ready(r) => format!("GEX {} is installed: restart to use it.", r.version),
                State::UpToDate => "Up to date.".to_string(),
                State::Failed(e) => format!("Couldn't update: {}", e),
            };
            ui.label(RichText::new(status).color(theme::text_dim()));
            ui.separator();
            let before = u.settings.mode;
            ui.radio_value(&mut u.settings.mode, Mode::Auto, "Install new versions by itself (then offer a restart)");
            ui.radio_value(&mut u.settings.mode, Mode::Ask, "Tell me first, and wait for Install");
            ui.radio_value(&mut u.settings.mode, Mode::Off, "Don't check");
            if u.settings.mode != before {
                u.settings.save();
            }
            ui.label(RichText::new("GEX checks GitHub (ASDFboy/gex) when it starts and every 6 hours. Downloads are checked against the release's SHA-256 list before they're used. The old version is removed once the new one runs.").small().color(theme::text_dim()));
            ui.horizontal(|ui| {
                if ui.add_enabled(!matches!(u.state, State::Checking | State::Downloading(_) | State::Ready(_)), egui::Button::new("Check now")).clicked() {
                    u.settings.skip = None;
                    u.check();
                }
                if let State::Available(_) = u.state {
                    if ui.button("Install").clicked() {
                        u.install();
                    }
                }
            });
            let notes = match &u.state {
                State::Available(r) | State::Downloading(r) | State::Ready(r) => Some(r.notes.clone()),
                _ => None,
            };
            if let Some(n) = notes.filter(|n| !n.trim().is_empty()) {
                ui.separator();
                egui::CollapsingHeader::new("What's new").default_open(u.notes).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        ui.label(n);
                    });
                });
            }
        });
        self.gex_settings = open.then_some(tab);
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        let Some(st) = &mut self.st else { return };
        let mut close = false;
        // Another project to open instead (File → Open project).
        let mut switch: Option<std::path::PathBuf> = None;
        // A tutorial to start (Help).
        let mut start_tutorial: Option<usize> = None;
        let bar_bg = ui.painter().add(egui::Shape::Noop);
        let top = ui.cursor().top();
        theme::window_drag(ui, egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=top + 24.0));
        let bar = egui::MenuBar::new().ui(ui, |ui| {
            crate::docs::menu(ui, "File", |ui| { crate::theme::fade_in(ui);
                if crate::icons::menu_item(ui, "disk", "Save all", &crate::shortcuts::label("save")).tip("Saves every changed blueprint and script.").clicked() {
                    st.save_all();
                    ui.close();
                }
                crate::docs::menu_icon(ui, "folder_page", "Open blueprint", |ui| { crate::theme::fade_in(ui);
                    for s in panels::list_files(st, "res://", "jblueprint") {
                        if ui.button(&s).clicked() {
                            st.open_blueprint(&s);
                            ui.close();
                        }
                    }
                });
                crate::docs::menu_icon(ui, "page_add", "New blueprint", |ui| { crate::theme::fade_in(ui);
                    for k in [gex_core::ObjectKind::Object2D, gex_core::ObjectKind::Object3D, gex_core::ObjectKind::Object] {
                        if ui.button(format!("{} root", k.name())).clicked() {
                            let mut res = "res://blueprints/new_blueprint.jblueprint".to_string();
                            let mut i = 2;
                            while st.project.res_to_path(&res).is_some_and(|p| p.exists()) {
                                res = format!("res://blueprints/new_blueprint_{}.jblueprint", i);
                                i += 1;
                            }
                            if let Some(p) = st.project.res_to_path(&res) {
                                let _ = std::fs::create_dir_all(p.parent().unwrap());
                                let _ = std::fs::write(&p, gex_core::blueprint::new_blueprint_text("Root", k));
                                st.open_blueprint(&res);
                            }
                            ui.close();
                        }
                    }
                });
                ui.separator();
                crate::docs::menu_icon(ui, "folder", "Open project", |ui| { crate::theme::fade_in(ui);
                    let here = st.project.dir.clone();
                    let recent: Vec<std::path::PathBuf> = state::recent_projects().into_iter().filter(|d| *d != here && d.join(gex_core::project::PROJECT_FILE).is_file()).take(10).collect();
                    for d in &recent {
                        let name = Project::peek(d).map(|c| c.name).unwrap_or_else(|_| d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                        if ui.button(&name).tip(d.to_string_lossy()).clicked() {
                            switch = Some(d.clone());
                            ui.close();
                        }
                    }
                    if recent.is_empty() {
                        ui.label(RichText::new("No other projects yet").color(theme::text_dim()));
                    }
                    ui.separator();
                    #[cfg(windows)]
                    if ui.button("Choose a folder…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            switch = Some(p);
                        }
                        ui.close();
                    }
                    if ui.button("Start screen").tip("Your projects (and the ones on your GitHub), and making a new one").clicked() {
                        st.stop();
                        close = true;
                        ui.close();
                    }
                });
                if crate::icons::menu_item(ui, "folder_explore", "Open project folder", "").tip("Shows the project's folder in the file manager").clicked() {
                    crate::files::reveal(&st.project.dir);
                    ui.close();
                }
                if crate::icons::menu_item(ui, "flag_green", "Set as main blueprint", "").tip("The game starts in this blueprint").clicked() {
                    if let Some(r) = st.blueprint_res.clone() {
                        st.project.config.main_blueprint = r;
                        let _ = st.project.save();
                    }
                    ui.close();
                }
                ui.separator();
                if crate::icons::menu_item(ui, "group", if st.collab.is_some() { "Working together…" } else { "Work together…" }, "").tip("Share this project so others can work on it with you, live, or join someone else's").clicked() {
                    self.collab_panel.open = true;
                    crate::docks::focus(crate::docks::Pane::WorkTogether);
                    ui.close();
                }
                if crate::icons::menu_item(ui, "drive_web", if self.syncer.is_some() { "Kept on GitHub…" } else { "Keep on GitHub…" }, "").tip("Keep this project the same on all your computers, through a private repository on your GitHub account (Project settings → GitHub)").clicked() {
                    { st.show_settings = true; crate::docks::focus(crate::docks::Pane::ProjectSettings); }
                    self.settings.tab = GITHUB_TAB;
                    ui.close();
                }
                if crate::icons::menu_item(ui, "package_go", "Export game…", "").tip("A folder with the game, ready to run or share").clicked() {
                    { st.show_export = true; crate::docks::focus(crate::docks::Pane::Export); }
                    ui.close();
                }
                if crate::icons::menu_item(ui, "cog", "Project settings…", "").tip("The game's name, window, start blueprint, input actions, graphics and physics.").clicked() {
                    { st.show_settings = true; crate::docks::to_main(crate::docks::Pane::ProjectSettings); }
                    ui.close();
                }
                if crate::icons::menu_item(ui, "wrench", "GEX settings…", "").tip("For every project on this computer: your GitHub sign-in, updates, and the editor").clicked() {
                    { self.gex_settings = Some(0); crate::docks::to_main(crate::docks::Pane::GexSettings); }
                    ui.close();
                }
                if crate::icons::menu_item(ui, "page_white_text", "GEX log and crash reports…", "").tip("What GEX has written to its log, and the logs of times it crashed (to see what went wrong, or send in a bug report)").clicked() {
                    { self.gex_settings = Some(5); crate::docks::to_main(crate::docks::Pane::GexSettings); }
                    ui.close();
                }
                ui.separator();
                if crate::icons::menu_item(ui, "door_out", "Close project", "").tip("Saves what's changed and goes back to the start screen.").clicked() {
                    st.stop();
                    close = true;
                    ui.close();
                }
            });
            crate::docs::menu(ui, "Edit", |ui| { crate::theme::fade_in(ui);
                if crate::icons::menu_item(ui, "arrow_undo", "Undo", &crate::shortcuts::label("undo")).tip("Takes back the last change: to the blueprint being edited, or to the settings or data you changed last.").clicked() {
                    if !crate::undo_steps::route(ui.ctx(), crate::undo_steps::Ask::Undo) {
                        st.undo();
                    }
                    ui.close();
                }
                if crate::icons::menu_item(ui, "arrow_redo", "Redo", &crate::shortcuts::label("redo")).tip("Puts back what Undo took away.").clicked() {
                    if !crate::undo_steps::route(ui.ctx(), crate::undo_steps::Ask::Redo) {
                        st.redo();
                    }
                    ui.close();
                }
                let file_op = st.file_undo.last().map(|o| o.describe());
                if ui.add_enabled(file_op.is_some() && st.playing.is_none(), egui::Button::image_and_text(crate::icons::image(ui.ctx(), "page_white_go"), format!("Undo file change{}", file_op.map(|d| format!(": {}", d)).unwrap_or_default()))).clicked() {
                    st.undo_file_op();
                    ui.close();
                }
                ui.separator();
                let editing = st.playing.is_none();
                let any = st.selected.is_some();
                if ui.add_enabled_ui(editing && any, |ui| crate::icons::menu_item(ui, "cut", "Cut", "Ctrl+X")).inner.tip("Copies the selected objects and removes them.").clicked() {
                    if let Some(t) = st.copy_selected() {
                        ui.ctx().copy_text(t);
                        st.delete_selected();
                    }
                    ui.close();
                }
                if ui.add_enabled_ui(any, |ui| crate::icons::menu_item(ui, "page_copy", "Copy", "Ctrl+C")).inner.tip("Copies the selected objects (with what's inside them), to paste here or in another blueprint.").clicked() {
                    if let Some(t) = st.copy_selected() {
                        ui.ctx().copy_text(t);
                    }
                    ui.close();
                }
                if ui.add_enabled_ui(editing && !st.clipboard.is_empty(), |ui| crate::icons::menu_item(ui, "page_paste", "Paste", "Ctrl+V")).inner.tip("Puts the copied objects in, next to the selection.").clicked() {
                    let t = st.clipboard.clone();
                    if st.paste_text(&t) {
                        st.status = "pasted".into();
                    }
                    ui.close();
                }
                if ui.add_enabled_ui(editing && any, |ui| crate::icons::menu_item(ui, "page_white_copy", "Duplicate", &crate::shortcuts::label("bp.duplicate"))).inner.tip("Makes a copy of the selected objects next to them.").clicked() {
                    st.duplicate_selected();
                    ui.close();
                }
                if ui.add_enabled_ui(editing && any, |ui| crate::icons::menu_item(ui, "textfield_rename", "Rename", &crate::shortcuts::label("bp.rename"))).inner.tip("Renames the selected object, in the Blueprint panel.").clicked() {
                    st.renaming = st.selected;
                    ui.close();
                }
                if ui.add_enabled_ui(editing && any, |ui| crate::icons::menu_item(ui, "delete", "Delete", &crate::shortcuts::label("bp.delete"))).inner.tip("Removes the selected objects (and what's inside them) from the blueprint.").clicked() {
                    st.delete_selected();
                    ui.close();
                }
                ui.separator();
                if ui.add_enabled_ui(editing, |ui| crate::icons::menu_item(ui, "shape_square_select", "Select all", &crate::shortcuts::label("bp.select_all"))).inner.tip("Selects every object in the blueprint.").clicked() {
                    st.select_all();
                    ui.close();
                }
                ui.separator();
                if crate::icons::menu_item(ui, "color_wheel", "Pick a color", "").tip("Click anything in GEX to copy its color's hex code (#rrggbb). Esc cancels.").clicked() {
                    crate::color_pick::toggle();
                    ui.close();
                }
            });
            crate::docs::menu(ui, "View", |ui| { crate::theme::fade_in(ui);
                ui.checkbox(&mut self.ws.show_assets, "Assets").tip("Shows or hides the Assets panel.");
                ui.checkbox(&mut self.ws.show_console, "Console").tip("Shows or hides the Console panel.");
                ui.separator();
                for (t, tip) in [("Timeline", "Shows or hides the Timeline (animating properties over time)."), ("Profiler", "Shows or hides the Profiler (how long each part of a frame takes while playing).")] {
                    let mut on = self.ws.tools.iter().any(|x| x == t);
                    if ui.checkbox(&mut on, t).tip(tip).changed() {
                        if on {
                            self.ws.open_tool(t);
                        } else {
                            self.ws.tools.retain(|x| x != t);
                        }
                    }
                }
                ui.separator();
                if crate::icons::menu_item(ui, "book_open", "GEX Docs", &crate::shortcuts::label("docs")).tip("Every engine command for scripts, explained, with examples; and the events.").clicked() {
                    st.commands_open = true;
                    ui.close();
                }
                if crate::icons::menu_item(ui, "script_code", "JLB Docs", "").tip("The .jlb language reference: syntax, values, operators, control flow, functions, tables, errors and built-in commands.").clicked() {
                    crate::jlb_docs::open(st);
                    ui.close();
                }
                if crate::icons::menu_item(ui, "find", "Find in files", &crate::shortcuts::label("find")).tip("Searches every script and blueprint in the project.").clicked() {
                    st.search.open = true;
                    st.search.focus = true;
                    ui.close();
                }
            });
            crate::docs::menu(ui, "Help", |ui| { crate::theme::fade_in(ui);
                for (i, (title, about)) in crate::tutorial::TITLES.iter().enumerate() {
                    if crate::icons::menu_item(ui, "lightbulb", &format!("Tutorial {}: {}", i + 1, title), "").tip(*about).clicked() {
                        start_tutorial = Some(i);
                        ui.close();
                    }
                }
                ui.separator();
                if crate::icons::menu_item(ui, "book_open", "GEX Docs", &crate::shortcuts::label("docs")).tip("Every engine command for scripts, explained, with examples; and the events.").clicked() {
                    st.commands_open = true;
                    ui.close();
                }
                if crate::icons::menu_item(ui, "script_code", "JLB Docs", "").tip("The .jlb language reference: syntax, values, operators, control flow, functions, tables, errors and built-in commands.").clicked() {
                    crate::jlb_docs::open(st);
                    ui.close();
                }
                if crate::icons::menu_item(ui, "keyboard", "Keyboard shortcuts…", "").tip("Every key GEX knows, and changing them (GEX settings → Shortcuts).").clicked() {
                    { self.gex_settings = Some(4); crate::docks::to_main(crate::docks::Pane::GexSettings); }
                    ui.close();
                }
                if crate::icons::menu_item(ui, "arrow_refresh", "Check for updates…", "").tip("Which version of GEX this is, and getting a newer one (GEX settings → Updates).").clicked() {
                    { self.gex_settings = Some(1); crate::docks::to_main(crate::docks::Pane::GexSettings); }
                    ui.close();
                }
                ui.separator();
                ui.label(RichText::new(format!("GEX {}", env!("CARGO_PKG_VERSION"))).small().color(theme::text_dim()));
                ui.label(RichText::new("Middle-click anything for what it does").small().color(theme::text_dim()));
            });
            // The color picker: click anything in GEX to copy its color.
            {
                let (rect, r) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                let on = crate::color_pick::active();
                if on || r.hovered() {
                    ui.painter().rect_filled(rect, 3.0, if on { theme::accent().gamma_multiply(0.5) } else { theme::gray_light() });
                }
                crate::icons::paint(ui, st, &crate::icons::Icon::Silk("color_wheel".into()), rect.shrink(3.0));
                if r.tip("Color picker: click anything in GEX to copy its color's hex code (#rrggbb)").clicked() {
                    crate::color_pick::toggle();
                }
            }
            let layout = crate::themes::current().layout.clone();
            if !layout.play_right {
                // Play controls in the middle.
                ui.add_space(24.0);
                play_controls(ui, st, false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::window_buttons(ui);
                ui.spacing_mut().item_spacing.x = 8.0;
                if layout.show_project_name {
                    ui.label(RichText::new(&st.project.config.name).strong().color(theme::accent()));
                }
                if layout.play_right {
                    play_controls(ui, st, true);
                    ui.add_space(8.0);
                }
                if let Some(s) = &self.syncer {
                    let (word, color) = s.status();
                    let tip = match (&s.problem, s.syncing()) {
                        (Some(p), _) => format!("Sync with GitHub: {}", p),
                        (None, true) => "Sending what you saved and bringing in what you did on your other computers".into(),
                        _ => format!("Kept in sync through github.com/{}/{}. Click for more.", s.link.owner, s.link.repo),
                    };
                    if ui.add(egui::Label::new(RichText::new(word).small().color(color)).sense(egui::Sense::click())).tip(tip).clicked() {
                        { st.show_settings = true; crate::docks::focus(crate::docks::Pane::ProjectSettings); }
                        self.settings.tab = GITHUB_TAB;
                    }
                }
                if crate::collab::people_bar(ui, st) {
                    self.collab_panel.open = true;
                    crate::docks::focus(crate::docks::Pane::WorkTogether);
                }
                ui.add_space(8.0);
                // The tabs take what's left between Play and the project's name.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Max), |ui| {
                    egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                        ui.horizontal(|ui| crate::workspace::tab_strip(ui, &mut self.ws, st));
                    });
                });
            });
        });
        let full = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), bar.response.rect.y_range()).expand2(egui::vec2(8.0, 2.0));
        crate::docs::mark(ui, full, "ui:menubar");
        ui.painter().set(bar_bg, theme::header(ui.ctx(), full, false));
        if let Some(t) = start_tutorial {
            self.start_tutorial(t);
            return;
        }
        if let Some(d) = switch {
            // What's changed is saved before the other project takes this one's place.
            if let Some(st) = &mut self.st {
                st.stop();
                st.save_all();
                self.ws.save(&st.project.dir);
            }
            self.open_project(&d);
            return;
        }
        if close {
            if let Some(st) = &mut self.st {
                st.save_all();
                self.ws.save(&st.project.dir);
            }
            self.stop_sync();
            self.st = None;
            self.tutorial = None;
            // The project's windows go with it.
            self.collab_panel.open = false;
            self.github.project_changed();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let Some(st) = &mut self.st else { return };
        let view: Option<egui::Id> = ctx.data(|d| d.get_temp(egui::Id::new("gex viewport id")));
        let focused = ctx.memory(|m| m.focused());
        // Typing in a text box (a script, a name, a number being typed): the keys are its. A
        // focused button or list row doesn't count (clicking one focuses it).
        let typing = ctx.text_edit_focused() && focused != view;
        use crate::shortcuts::{consume, pressed};
        let sprite = crate::shortcuts::editor_active();
        let (play_game, play_bp, stop, save, undo, redo, dup, del, colon) = ctx.input_mut(|i| {
            (
                consume(i, "play_game"),
                consume(i, "play_blueprint"),
                consume(i, "stop"),
                consume(i, "save"),
                // While typing, Ctrl+Z and Ctrl+Y are the text box's own undo and redo.
                !typing && !sprite && consume(i, "undo"),
                !typing && !sprite && consume(i, "redo"),
                !typing && consume(i, "bp.duplicate"),
                !typing && pressed(i, "bp.delete"),
                !typing && consume(i, "command_line"),
            )
        });
        let mut find_in_files = false;
        let (copy, cut, all, rename, paste, close_blueprint, tool, origin) = ctx.input_mut(|i| {
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
            let all = !typing && pressed(i, "bp.select_all");
            let rename = !typing && pressed(i, "bp.rename");
            let paste = i.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            });
            let close = consume(i, "bp.close");
            if consume(i, "find") {
                find_in_files = true;
            }
            let tool = if typing {
                None
            } else if pressed(i, "bp.move") {
                Some(state::Tool::Move)
            } else if pressed(i, "bp.rotate") {
                Some(state::Tool::Rotate)
            } else if pressed(i, "bp.scale") {
                Some(state::Tool::Scale)
            } else {
                None
            };
            (copy, cut, all, rename, paste, close, tool, !typing && pressed(i, "bp.origin"))
        });
        let (f8, f10) = ctx.input_mut(|i| (consume(i, "resume"), consume(i, "step")));
        let (pause, next_frame) = ctx.input_mut(|i| (consume(i, "pause"), consume(i, "next_frame")));
        if let Some(p) = &mut st.playing {
            if pause {
                p.frozen = !p.frozen;
            }
            if next_frame {
                p.frozen = true;
                p.steps += 1;
            }
            if pause || next_frame {
                ctx.request_repaint();
            }
            if f8 {
                p.handle.resume();
            }
            if f10 {
                p.handle.step();
            }
        }
        // F5: the game from its start (the main blueprint); F6: the blueprint being edited.
        // Either stops a game that's running.
        if stop {
            st.stop();
        } else if play_game || play_bp {
            if st.playing.is_some() {
                st.stop();
            } else {
                if play_game {
                    st.play_from_start();
                }
                st.play();
            }
        }
        if save {
            st.save_all();
        }
        if find_in_files {
            st.search.open = true;
            st.search.focus = true;
            crate::docks::focus(crate::docks::Pane::Find);
        }
        // F1 anywhere (outside a script, where F1 on a command opens its page): the Command reference.
        if !typing && ctx.input_mut(|i| consume(i, "docs")) {
            st.commands_open = true;
        }
        if std::mem::take(&mut st.open_timeline) {
            self.ws.open_tool("Timeline");
        }
        if std::mem::take(&mut st.open_sprite) {
            self.ws.open_tool("Sprite");
        }
        if typing {
            return;
        }
        // Over the Sprite editor (or the node shader editor), its keys (undo, delete, copy and
        // paste...) are its own.
        if sprite && st.playing.is_none() {
            return;
        }
        if origin {
            st.origin_mode = !st.origin_mode;
        }
        if undo && !crate::undo_steps::route(ctx, crate::undo_steps::Ask::Undo) {
            st.undo();
        }
        if redo && !crate::undo_steps::route(ctx, crate::undo_steps::Ask::Redo) {
            st.redo();
        }
        if dup {
            st.duplicate_selected();
        }
        if del && st.playing.is_none() {
            st.delete_selected();
        }
        if (colon || std::mem::take(&mut st.open_command)) && st.playing.is_none() && self.cmd.is_none() {
            self.cmd = Some(String::new());
        }
        if st.playing.is_none() {
            if let Some(t) = tool {
                st.tool = t;
            }
            if copy || cut {
                if let Some(t) = st.copy_selected() {
                    ctx.copy_text(t);
                    if cut {
                        st.delete_selected();
                        st.status = "cut".into();
                    }
                }
            }
            if all {
                st.select_all();
            }
            if rename {
                st.renaming = st.selected;
            }
            if let Some(t) = paste {
                if st.paste_text(&t) {
                    st.status = "pasted".into();
                }
            }
            if close_blueprint {
                st.close_blueprint();
            }
        }
    }

    /// The Neovim-style command line (press `:`).
    fn command_line(&mut self, ui: &mut egui::Ui) {
        let Some(st) = &mut self.st else { return };
        // No bar along the bottom: the command line shows only while it's being typed in,
        // and messages appear for a few seconds over the bottom left corner.
        if let Some(cmd) = &mut self.cmd {
            let bg = ui.painter().add(egui::Shape::Noop);
            let bar = egui::Panel::bottom("command line").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(":").monospace().color(theme::accent()));
                    let r = ui.add(egui::TextEdit::singleline(cmd).font(egui::TextStyle::Monospace).frame(egui::Frame::NONE).desired_width(f32::INFINITY));
                    r.request_focus();
                });
            });
            ui.painter().set(bg, theme::header(ui.ctx(), bar.response.rect, true));
            crate::docs::mark(ui, bar.response.rect, "ui:status");
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if esc {
                self.cmd = None;
            } else if enter {
                let c = self.cmd.take().unwrap_or_default();
                run_command(st, &c, &mut self.ws);
            }
        }
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let id = egui::Id::new("status toast");
        let (shown, since): (String, f64) = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        let since = if shown != st.status { now } else { since };
        ctx.data_mut(|d| d.insert_temp(id, (st.status.clone(), since)));
        let age = now - since;
        if !st.status.is_empty() && age < 4.0 {
            let fade = ((4.0 - age) / 0.6).clamp(0.0, 1.0) as f32;
            let mut msg = st.status.clone();
            if let Some(c) = msg.chars().next() {
                msg.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
            }
            // As wide as the column on the left (the blueprint's objects and properties) when
            // there is one, else a comfortable width; long messages wrap within it.
            let column: Option<(u64, egui::Rect)> = ctx.data(|d| d.get_temp(egui::Id::new(STATUS_COLUMN)));
            let frame_nr = ctx.cumulative_frame_nr();
            let (left, width) = match column.filter(|(f, _)| frame_nr.saturating_sub(*f) <= 1) {
                Some((_, r)) => (r.left() + 10.0, (r.width() - 20.0).max(160.0)),
                None => (10.0, 420.0f32.min(ctx.content_rect().width() - 20.0)),
            };
            egui::Area::new(id).anchor(egui::Align2::LEFT_BOTTOM, [left, -10.0]).order(egui::Order::Foreground).interactable(false).show(&ctx, |ui| {
                ui.set_opacity(fade);
                egui::Frame::new().fill(crate::themes::palette().header_top.c()).stroke(theme::glass_edge()).inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
                    // (Minus the frame's margins.)
                    ui.set_width(width - 20.0);
                    ui.add(egui::Label::new(RichText::new(msg).color(theme::text())).wrap());
                });
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(if age > 3.3 { 16 } else { 300 }));
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(st) = &mut self.st else { return };
        if !st.show_settings {
            self.settings.loaded = false;
            return;
        }
        let f = &mut self.settings;
        let (gh, syncer) = (&mut self.github, &mut self.syncer);
        if !f.loaded {
            f.loaded = true;
            f.before = Some(st.project.config.clone());
            f.message.clear();
            f.load(&st.project.config);
        }
        let mut open = true;
        let mut undo: Option<crate::undo_steps::Ask> = None;
        let mut undo_all = false;
        let steps_id = egui::Id::new(("project config steps", st.project.dir.clone()));
        crate::docks::show(ctx, crate::docks::Pane::ProjectSettings, &mut open, |ui| {
            theme::tab_row(ui, &["General", "Display", "Graphics", "Physics", "Input", "Half-Life 2", "GitHub", "Online"], &mut f.tab);
            if f.tab == ONLINE_TAB {
                crate::online_ui::page(ui, st);
            }
            if f.tab == GITHUB_TAB {
                gh.project_page(ui, st, syncer);
                return;
            }
            if (1..=3).contains(&f.tab) {
                let (display, graphics) = (f.tab == 1, f.tab == 2);
                ui.label(
                    RichText::new(if display {
                        "The game window: its resolution and how the picture fills the window or screen. Changes are kept as you make them (Undo puts them back). Scripts change them while playing with SET_DISPLAY(\"name\", value)."
                    } else if graphics {
                        "How the game looks. Changes show in the view at once and are kept (Undo puts them back). Scripts change them while playing with SET_GRAPHICS(\"name\", value)."
                    } else {
                        "How physics works. Changes are kept as you make them (Undo puts them back). Scripts change them while playing with SET_PHYSICS(\"name\", value)."
                    })
                    .small()
                    .color(theme::text_dim()),
                );
                if display {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Resolution").small().color(theme::text_dim()));
                        let d = &mut st.project.config.display;
                        for (w, h) in [(1920, 1080), (1280, 720), (640, 360), (320, 180), (1024, 768)] {
                            if ui.selectable_label(d.width == w && d.height == h, format!("{}×{}", w, h)).clicked() {
                                d.width = w;
                                d.height = h;
                            }
                        }
                    });
                }
                egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                    if display {
                        let cfg = &mut st.project.config.display;
                        let changes = settings_rows(ui, gex_core::settings::Display::FIELDS, &|k| cfg.get(k));
                        for (k, v) in changes {
                            let _ = cfg.set(&k, &v);
                        }
                    } else if graphics {
                        let cfg = &mut st.project.config.graphics;
                        let changes = settings_rows(ui, gex_core::settings::Graphics::FIELDS, &|k| cfg.get(k));
                        for (k, v) in changes {
                            let _ = cfg.set(&k, &v);
                        }
                    } else {
                        let cfg = &mut st.project.config.physics;
                        let changes = settings_rows(ui, gex_core::settings::PhysicsSettings::FIELDS, &|k| cfg.get(k));
                        for (k, v) in changes {
                            let _ = cfg.set(&k, &v);
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Reset to defaults").tip("Every setting on this page (Undo takes it back)").clicked() {
                        if display {
                            st.project.config.display = Default::default();
                        } else if graphics {
                            st.project.config.graphics = Default::default();
                        } else {
                            st.project.config.physics = Default::default();
                        }
                    }
                    undo_row(ui, steps_id, &mut undo, &mut undo_all);
                });
                return;
            }
            if f.tab == 0 {
            egui::Grid::new("proj").num_columns(2).show(ui, |ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut f.name);
                ui.end_row();
                ui.label("Main blueprint");
                egui::ComboBox::from_id_salt("main blueprint").selected_text(f.main_blueprint.trim_start_matches("res://")).width(300.0).show_ui(ui, |ui| {
                    for sc in blueprint_files(&st.project) {
                        let label = sc.trim_start_matches("res://").to_string();
                        ui.selectable_value(&mut f.main_blueprint, sc, label);
                    }
                });
                ui.end_row();
                ui.label("Icon");
                panels::asset_field(ui, &mut f.icon, "drop a .png here", 300.0, gex_assets::formats::is_image);
                ui.end_row();
            });
            splash_and_installer(ui, &mut st.project.config);
            ui.checkbox(&mut st.project.config.error_notices, "Show script errors in the game").tip("A script error shows for a few seconds in a corner of the game (Build and exported games), so players can tell why something stopped working");
            }
            if f.tab == 4 {
            theme::title(ui, "Input actions");
            ui.label(
                RichText::new("Name an action once and give it any keys: then KEY_DOWN(\"jump\") and on_press_jump() work with all of them. Keys: a–z, 0–9, space, enter, escape, shift, left, right, up, down, mouse_left, mouse_right, pad_a, pad_b, pad_x, pad_y, pad_left, pad_start… Scripts rebind keys while playing with SET_ACTION(\"jump\", [\"space\", \"w\"]).")
                    .small()
                    .color(theme::text_dim()),
            );
            let mut remove = None;
            for (i, (name, keys)) in f.actions.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized([120.0, 20.0], egui::TextEdit::singleline(name).hint_text("jump"));
                    ui.add_sized([300.0, 20.0], egui::TextEdit::singleline(keys).hint_text("space, w, pad_a"));
                    if ui.small_button("✖").tip("Removes this input action").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                f.actions.remove(i);
            }
            if ui.small_button("+ Action").clicked() {
                f.actions.push((String::new(), String::new()));
            }
            }
            if f.tab == 5 {
            theme::title(ui, "Half-Life 2 assets");
            ui.label(
                RichText::new("Reads textures, materials and other files straight from your own Steam install (hl2://…). Mounting it here mounts it for every project on this computer (and unmounting unmounts it everywhere). Nothing is copied into the project, and exported games never include these files.")
                    .small()
                    .color(theme::text_dim()),
            );
            ui.checkbox(&mut f.hl2_on, "Mount Half-Life 2 at hl2://");
            ui.add_enabled_ui(f.hl2_on, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Install folder");
                    ui.add(egui::TextEdit::singleline(&mut f.hl2_path).hint_text(r"…\steamapps\common\Half-Life 2").desired_width(300.0));
                    if let Some(p) = browse_button(ui) {
                        f.hl2_path = p;
                    }
                    if ui.button("Detect").tip("look in Steam's library folders").clicked() {
                        match gex_assets::source::find_hl2() {
                            Some(p) => f.hl2_path = p.to_string_lossy().into_owned(),
                            None => f.message = "Couldn't find Half-Life 2 through Steam; enter the folder yourself.".into(),
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Game folders, first wins");
                    ui.text_edit_singleline(&mut f.hl2_games);
                });
            });
            }
            if !f.message.is_empty() {
                ui.colored_label(theme::warn(), &f.message);
            }
            ui.separator();
            ui.horizontal(|ui| undo_row(ui, steps_id, &mut undo, &mut undo_all));
        });
        // Kept as they change: the form's fields go into the project's settings (Half-Life 2's
        // folder once it's typed, not letter by letter), which are written when a change is
        // let go of (not on every step of a drag). Undo goes back a step.
        if undo.is_some() || undo_all {
            let back = if undo_all {
                f.before.clone()
            } else {
                crate::undo_steps::with_ctx(ctx, steps_id, |s: &mut crate::undo_steps::Steps<String>| if undo == Some(crate::undo_steps::Ask::Redo) { s.redo() } else { s.undo() }).and_then(|t| ron::from_str(&t).ok())
            };
            if let Some(cfg) = back {
                st.project.config = cfg;
                f.load(&st.project.config);
                f.message = "Put back.".into();
            }
        } else {
            f.apply(&mut st.project.config, ctx.memory(|m| m.focused().is_none()));
        }
        let text = ron::to_string(&st.project.config).unwrap_or_default();
        let saved_id = steps_id.with("saved");
        let saved: Option<String> = ctx.data(|d| d.get_temp(saved_id));
        if saved.as_deref() != Some(text.as_str()) && !ctx.input(|i| i.pointer.any_down()) {
            let mounts_before = saved.as_deref().and_then(|t| ron::from_str::<gex_core::project::ProjectConfig>(t).ok()).map(|c| c.mounts);
            let hl2 = st.project.config.mounts.iter().find(|m| m.scheme == "hl2").cloned();
            // Mounting (or unmounting) Half-Life 2 counts for every project on this computer.
            if mounts_before.as_ref().is_some_and(|m| m.iter().find(|m| m.scheme == "hl2") != hl2.as_ref()) || state::shared_hl2().is_none() && hl2.is_some() {
                state::set_shared_hl2(hl2.as_ref());
            }
            match st.project.save() {
                Ok(()) => {
                    if mounts_before.is_some_and(|m| m != st.project.config.mounts) {
                        st.remount();
                        if hl2.is_some() {
                            let files: usize = st.vfs.mounts.iter().map(|m| match &m.imp { gex_assets::vfs::MountImpl::Source(s) => s.file_count(), _ => 0 }).sum();
                            f.message = format!("Mounted: {} files in archives. Browse them in Assets → hl2://", files);
                        }
                    }
                    ctx.data_mut(|d| d.insert_temp(saved_id, text.clone()));
                }
                Err(e) => f.message = e,
            }
        }
        let now = ctx.input(|i| i.time);
        crate::undo_steps::with_ctx(ctx, steps_id, |steps: &mut crate::undo_steps::Steps<String>| {
            if undo_all {
                steps.reset(&text);
            } else if undo.is_none() {
                steps.track(&text, now);
            }
        });
        if !open {
            st.show_settings = false;
        }
    }
}

/// GEX settings → Editor: the blueprint view's tools (snap, grid, colliders), how they're kept
/// and what they start as.
fn editor_settings_page(ui: &mut egui::Ui) {
    use crate::view_tools::{prefs, set_prefs, Scope};
    let mut p = prefs();
    let before = p;
    let steps_id = egui::Id::new("editor prefs steps");
    let undo = crate::undo_steps::asked::<crate::view_tools::Prefs>(ui, steps_id);
    ui.label(RichText::new("Kept as you change them (Ctrl+Z takes a change back)").small().color(theme::text_dim()));
    theme::title(ui, "Autosave");
    ui.horizontal(|ui| {
        let label = |m: f32| if m <= 0.0 { "Off".to_string() } else if m < 1.0 { format!("Every {} seconds", (m * 60.0).round()) } else if m == 1.0 { "Every minute".to_string() } else { format!("Every {} minutes", m) };
        egui::ComboBox::from_id_salt("autosave every").selected_text(label(p.autosave_minutes)).show_ui(ui, |ui| {
            for m in [0.0, 0.5, 1.0, 2.0, 5.0, 10.0] {
                ui.selectable_value(&mut p.autosave_minutes, m, label(m));
            }
        }).response.tip("Saves changed blueprints and scripts on its own (not while the game is playing). Each time GEX saves over a file, the version that was there is kept: right-click it in Assets → Earlier versions.");
    });
    ui.add_space(6.0);
    theme::title(ui, "Interface size");
    ui.horizontal(|ui| {
        // Taken up when the slider is let go (everything resizing under the mouse mid-drag
        // would move the slider away).
        let id = egui::Id::new("ui zoom pending");
        let mut pct: f32 = ui.data(|d| d.get_temp(id)).unwrap_or((p.ui_zoom * 100.0).round());
        let r = ui.add(egui::Slider::new(&mut pct, 50.0..=250.0).step_by(5.0).suffix("%")).tip("Makes all of GEX bigger or smaller (also Ctrl+plus and Ctrl+minus)");
        if r.dragged() {
            ui.data_mut(|d| d.insert_temp(id, pct));
        } else {
            ui.data_mut(|d| d.remove::<f32>(id));
            p.ui_zoom = pct / 100.0;
        }
        if p.ui_zoom != 1.0 && ui.button("Reset").tip("Back to 100%").clicked() {
            p.ui_zoom = 1.0;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Script text: {}% (Ctrl+wheel over a script, Ctrl+0 resets)", (p.code_zoom * 100.0).round())).small().color(theme::text_dim()));
        if p.code_zoom != 1.0 && ui.button("Reset").tip("Back to 100%").clicked() {
            p.code_zoom = 1.0;
        }
    });
    ui.add_space(8.0);
    theme::title(ui, "New scripts");
    ui.radio_value(&mut p.neo_scripts, false, "JLB scripts (typed code)");
    ui.radio_value(&mut p.neo_scripts, true, "neoScripts (rows of conditions and actions)");
    ui.label(RichText::new("Both kinds are always offered; this one comes first. A neoScript can be turned into JLB later.").small().color(theme::text_dim()));
    ui.add_space(8.0);
    theme::title(ui, "Prefabs");
    ui.checkbox(&mut p.more_prefabs, "Offer more prefabs in + Instance").tip("Coins, hearts, keys, chests, platforms, moving platforms, doors, jump pads, checkpoints, goals, spikes, walking enemies and spawners (2D), and coins, crates and jump pads (3D). Player controllers are always there.");
    ui.add_space(8.0);
    theme::title(ui, "Blueprint view tools");
    ui.label(RichText::new("Snap steps, Grid and Colliders above the blueprint view are kept as you leave them (with the project, on this computer):").small().color(theme::text_dim()));
    ui.radio_value(&mut p.scope, Scope::Blueprint, "For each blueprint: every tab keeps its own");
    ui.radio_value(&mut p.scope, Scope::Project, "For the whole project: one set for every blueprint");
    ui.add_space(6.0);
    ui.label(RichText::new("What a blueprint (or project) starts with:").small().color(theme::text_dim()));
    egui::Grid::new("view tool defaults").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let d = &mut p.defaults;
        ui.label("Move snap in 2D");
        ui.add(egui::DragValue::new(&mut d.snap2).range(0.0..=1024.0).speed(1.0).suffix(" px")).tip("0 is off");
        ui.end_row();
        ui.label("Move snap in 3D");
        ui.add(egui::DragValue::new(&mut d.snap3).range(0.0..=100.0).speed(0.05).suffix(" m")).tip("0 is off");
        ui.end_row();
        ui.label("Turn snap");
        ui.add(egui::DragValue::new(&mut d.snap_angle).range(0.0..=180.0).speed(1.0).suffix("°")).tip("0 is off");
        ui.end_row();
        ui.label("Grid");
        ui.checkbox(&mut d.grid, "shown");
        ui.end_row();
        ui.label("Colliders");
        ui.checkbox(&mut d.colliders, "outlined");
        ui.end_row();
    });
    ui.add_space(8.0);
    theme::title(ui, "Grid");
    ui.label(RichText::new("The grid in the blueprint view: how big its squares are and where they start, from the blueprint's origin. (Far out, squares are shown doubled so the grid stays readable.)").small().color(theme::text_dim()));
    egui::Grid::new("grid settings").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let g = &mut p.grid;
        ui.label("Square size in 2D");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut g.size[0]).range(1.0..=4096.0).speed(0.5).prefix("x ").suffix(" px"));
            ui.add(egui::DragValue::new(&mut g.size[1]).range(1.0..=4096.0).speed(0.5).prefix("y ").suffix(" px"));
        });
        ui.end_row();
        ui.label("Square size in 3D");
        ui.add(egui::DragValue::new(&mut g.size_3d).range(0.01..=1000.0).speed(0.05).suffix(" m"));
        ui.end_row();
        ui.label("Offset");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut g.offset[0]).speed(0.5).prefix("x "));
            ui.add(egui::DragValue::new(&mut g.offset[1]).speed(0.5).prefix("y "));
            ui.add(egui::DragValue::new(&mut g.offset[2]).speed(0.5).prefix("z ")).tip("3D only: the grid's z. In 3D, y is its height");
        })
        .response
        .tip("Pixels in 2D, meters in 3D");
        ui.end_row();
        ui.label("");
        if ui.small_button("Reset grid").clicked() {
            *g = Default::default();
        }
        ui.end_row();
    });
    // (Panel sizes are kept here too, but they're changed by dragging panels, not on this page.)
    let page = |mut x: crate::view_tools::Prefs| {
        x.panels = Default::default();
        x
    };
    if let Some(ask) = undo {
        if let Some(mut back) = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<crate::view_tools::Prefs>| if ask == crate::undo_steps::Ask::Redo { s.redo() } else { s.undo() }) {
            back.panels = p.panels;
            p = back;
        }
    } else {
        let now = ui.input(|i| i.time);
        crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<crate::view_tools::Prefs>| s.track(&page(p), now));
    }
    if p != before {
        set_prefs(p);
    }
}

impl EditorApp {
    fn export_window(&mut self, ctx: &egui::Context) {
        use crate::export::{Kind, Platform};
        type Done = Result<(std::path::PathBuf, Vec<String>), String>;
        type Fetch = std::sync::Arc<std::sync::Mutex<Option<Result<std::path::PathBuf, String>>>>;
        let Some(st) = &mut self.st else { return };
        if !st.show_export {
            return;
        }
        let mem = egui::Id::new("export folder");
        let mut folder: String = ctx.data(|d| d.get_temp(mem)).unwrap_or_else(|| st.project.dir.join("export").to_string_lossy().into_owned());
        let mut open = true;
        let mut result: Option<Done> = ctx.data(|d| d.get_temp(mem.with("result")));
        let mut pick: Platform = ctx.data(|d| d.get_temp(mem.with("platform"))).unwrap_or(Platform::current());
        let mut kind: Kind = ctx.data(|d| d.get_temp(mem.with("kind"))).unwrap_or(Kind::Installer);
        let mut name: String = ctx.data(|d| d.get_temp(mem.with("name"))).unwrap_or_else(|| st.project.config.name.clone());
        // A player being downloaded: which one, and its result when it's done.
        let mut fetch: Option<(Platform, Fetch)> = ctx.data(|d| d.get_temp(mem.with("fetch")));
        let mut go = false;
        let mut fetched = None;
        if let Some((p, f)) = &fetch {
            let done = f.lock().ok().and_then(|mut g| g.take());
            match done {
                Some(Ok(path)) => {
                    go = *p == pick;
                    fetched = Some(path);
                    fetch = None;
                }
                Some(Err(e)) => {
                    result = Some(Err(e));
                    fetch = None;
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        crate::docks::show(ctx, crate::docks::Pane::Export, &mut open, |ui| {
            ui.label("Makes a copy of your game that runs without GEX, for the system you pick.");
            egui::Grid::new("export grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("For");
                ui.horizontal_wrapped(|ui| {
                    for p in Platform::ALL {
                        ui.radio_value(&mut pick, p, p.label());
                    }
                });
                ui.end_row();
                let kinds = crate::export::kinds(pick);
                if !kinds.contains(&kind) {
                    kind = kinds[0];
                }
                ui.label("As");
                ui.horizontal_wrapped(|ui| {
                    for k in &kinds {
                        ui.radio_value(&mut kind, *k, k.label(pick));
                    }
                });
                ui.end_row();
                ui.label("Folder");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut folder).desired_width(320.0));
                    if let Some(p) = browse_button(ui) {
                        folder = p;
                    }
                });
                ui.end_row();
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
                ui.end_row();
                ui.label("Icon");
                if st.project.config.icon.is_empty() {
                    ui.label(RichText::new("the GEX game icon (set your own in File → Project settings)").color(theme::text_dim()));
                } else {
                    ui.label(&st.project.config.icon);
                }
                ui.end_row();
            });
            ui.label(RichText::new(kind.note(pick)).color(theme::text_dim()));
            match pick {
                Platform::Web => {
                    ui.label(RichText::new("Browsers only run it from a web server (itch.io, GitHub Pages...), not from files on your disk.").small().color(theme::text_dim()));
                }
                Platform::Android => {
                    ui.label(RichText::new(format!("Signed with a key made on this computer ({}). Keep it: phones only take an update to the app signed with the same key. To install, allow \"unknown apps\" on the phone, or use adb install.", crate::state::android_key_file().display())).small().color(theme::text_dim()));
                }
                Platform::Ios => {
                    ui.label(RichText::new("iPhones only run signed apps. Sign the .ipa with your Apple ID using a free tool like Sideloadly or AltStore (free signing lasts 7 days, then sign it again), or with a paid Apple Developer account for TestFlight and the App Store.").small().color(theme::text_dim()));
                }
                Platform::MacOs => {
                    ui.label(RichText::new("It isn't signed by Apple, so the first time, Mac users right-click it and choose Open.").small().color(theme::text_dim()));
                }
                Platform::Windows => {
                    ui.label(RichText::new("It isn't code-signed, so Windows may say it \"protected your PC\" the first time: More info → Run anyway.").small().color(theme::text_dim()));
                }
                _ => {}
            }
            let local = crate::export::local_player(pick);
            if local.is_none() && fetch.is_none() {
                ui.label(RichText::new(format!("The {} player is downloaded the first time (once for this version of GEX).", pick.label())).small().color(theme::text_dim()));
            }
            ui.add_enabled_ui(fetch.is_none(), |ui| {
                ui.add_space(4.0);
                if theme::primary_button(ui, "Export", theme::accent_dim()).clicked() {
                    result = None;
                    if local.is_some() {
                        go = true;
                    } else {
                        let f: Fetch = Default::default();
                        let f2 = f.clone();
                        let ctx2 = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let r = crate::export::download_player(pick);
                            if let Ok(mut g) = f2.lock() {
                                *g = Some(r);
                            }
                            ctx2.request_repaint();
                        });
                        fetch = Some((pick, f));
                    }
                }
            });
            if let Some((p, _)) = &fetch {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Downloading the {} player…", p.label()));
                });
            }
            if go {
                let dest = std::path::Path::new(&folder);
                result = Some(match fetched.or_else(|| crate::export::local_player(pick)) {
                    None => Err(format!("the {} player isn't here", pick.label())),
                    Some(player) => st.export(dest, pick, kind, &player, &name),
                });
            }
            match &result {
                Some(Ok((made, w))) => {
                    ui.horizontal(|ui| {
                        ui.colored_label(theme::good(), format!("Made {}", made.file_name().unwrap_or_default().to_string_lossy()));
                        if ui.small_button("Show").clicked() {
                            crate::files::reveal(made);
                        }
                    });
                    for x in w {
                        ui.colored_label(theme::warn(), x);
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(theme::bad(), e);
                }
                None => {}
            }
        });
        ctx.data_mut(|d| {
            d.insert_temp(mem, folder);
            d.insert_temp(mem.with("platform"), pick);
            d.insert_temp(mem.with("kind"), kind);
            d.insert_temp(mem.with("name"), name);
            match fetch {
                Some(f) => { d.insert_temp(mem.with("fetch"), f); }
                None => { d.remove::<(Platform, Fetch)>(mem.with("fetch")); }
            }
            match result {
                Some(r) => { d.insert_temp(mem.with("result"), r); }
                None => { d.remove::<Done>(mem.with("result")); }
            }
        });
        if !open {
            st.show_export = false;
            ctx.data_mut(|d| d.remove::<Done>(mem.with("result")));
        }
    }
}

const STATUS_COLUMN: &str = "status column";

/// Where messages show: over this column (its width), this frame.
pub fn status_column(ctx: &egui::Context, rect: egui::Rect) {
    let f = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(STATUS_COLUMN), (f, rect)));
}

fn run_command(st: &mut EditorState, c: &str, ws: &mut crate::workspace::Layout) {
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
                st.will_change("rename");
                st.tree.objects[id].name = arg.to_string();
            }
        }
        "2d" => st.mode_3d = false,
        "3d" => st.mode_3d = true,
        "u" | "undo" => st.undo(),
        "redo" => st.redo(),
        "find" | "sel" => match st.tree.find_path(None, arg).or_else(|| st.tree.find_named(arg)) {
            Some(id) => st.selected = Some(id),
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
            let _ = std::fs::create_dir_all(state::config_dir());
            let _ = std::fs::write(state::config_dir().join("vim"), if st.vim_enabled { "on" } else { "off" });
            st.status = format!("Vim keys {}", if st.vim_enabled { "on" } else { "off" });
        }
        "branch" => {
            if let Some(id) = st.selected {
                st.save_branch_as_blueprint(id);
            }
        }
        "q" | "quit" => std::process::exit(0),
        "" => {}
        _ => {
            st.status = "commands: w · e <file> · play · stop · add <Kind> · del · dup · rename <name> · find <path> · script · branch · vim · 2d · 3d · u · redo · layout · q".into()
        }
    }
}

/// Every .jblueprint in the project, as res:// paths.
fn blueprint_files(p: &Project) -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "jblueprint") {
                out.push(path);
            }
        }
    }
    let mut v = Vec::new();
    walk(&p.dir, &mut v);
    let mut r: Vec<String> = v.iter().filter_map(|x| p.path_to_res(x)).collect();
    r.sort();
    r
}

/// A "Browse…" button with the native folder dialog (Windows; elsewhere, type the path).
fn browse_button(ui: &mut egui::Ui) -> Option<String> {
    #[cfg(windows)]
    {
        if ui.button("Browse…").clicked() {
            return rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
        }
    }
    #[cfg(not(windows))]
    let _ = ui;
    None
}

impl EditorApp {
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
        let frame_start = std::time::Instant::now();
        crate::startup::mark_running();
        let ctx = ui.ctx().clone();
        theme::backdrop(&ctx);
        theme::window_resize(&ctx);
        if let Some(hex) = crate::color_pick::show(&ctx) {
            if let Some(st) = &mut self.st {
                st.status = format!("copied {}", hex);
            }
        }
        if let Some(st) = &mut self.st {
            // What the last frame changed on instances is theirs now (see state/overrides.rs).
            st.mark_overrides();
        }
        self.update_bar(ui);
        self.crash_bar(ui);
        self.collab(&ctx);
        self.github(&ctx);
        if self.st.is_none() {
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
            if let Some(p) = &st.playing {
                if p.frozen && p.steps == 0 && !p.handle.waiting {
                    // Paused: nothing moves, so no redrawing until something happens.
                } else {
                    repaint_capped(&ctx, p.list.graphics.fps_cap, frame_start);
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
            // Files dropped on the window go into the project.
            let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
            if !dropped.is_empty() {
                st.import_files(&dropped);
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
            self.ws_saved_at = std::time::Instant::now();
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
                    self.autosaved_at = std::time::Instant::now();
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
        gex_player::startup::CLOSING.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

pub use gex_player::play::repaint_capped;

/// Editors for a list of settings, in their sections. Gives back the ones changed.
fn settings_rows(ui: &mut egui::Ui, fields: &[gex_core::settings::FieldInfo], get: &dyn Fn(&str) -> Option<gex_core::Variant>) -> Vec<(String, gex_core::Variant)> {
    use gex_core::Variant;
    let mut changes = Vec::new();
    let mut sections: Vec<&str> = Vec::new();
    for f in fields {
        if !sections.contains(&f.section) {
            sections.push(f.section);
        }
    }
    for sec in sections {
        egui::CollapsingHeader::new(sec).id_salt(("settings", sec, fields.len())).default_open(true).show(ui, |ui| {
            egui::Grid::new(("settings grid", sec, fields.len())).num_columns(2).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
                for f in fields.iter().filter(|f| f.section == sec) {
                    let Some(mut v) = get(f.name) else { continue };
                    ui.label(f.name).tip(f.doc);
                    let changed = match (&mut v, f.kind) {
                        (Variant::Text(cur), "choice") => {
                            let mut ch = false;
                            egui::ComboBox::from_id_salt(("setting", f.name)).selected_text(cur.as_str()).show_ui(ui, |ui| {
                                for c in f.choices {
                                    if ui.selectable_label(cur == c, *c).clicked() && cur != c {
                                        *cur = c.to_string();
                                        ch = true;
                                    }
                                }
                            });
                            ch
                        }
                        (Variant::Res(cur), "file") => {
                            let r = ui.add(egui::TextEdit::singleline(cur).hint_text("res://shaders/...wgsl").desired_width(220.0));
                            r.changed()
                        }
                        (Variant::Num(n), "whole") => {
                            let mut k = *n as i64;
                            // Wide ranges (resolution, shadow map size) are typed or dragged, not slid.
                            let r = if f.max - f.min > 2000.0 {
                                ui.add(egui::DragValue::new(&mut k).range(f.min as i64..=f.max as i64).speed(1.0))
                            } else {
                                ui.add(egui::Slider::new(&mut k, f.min as i64..=f.max as i64))
                            };
                            *n = k as f64;
                            r.changed()
                        }
                        (Variant::Num(n), _) if f.max > f.min => ui.add(egui::Slider::new(n, f.min..=f.max).max_decimals(3)).changed(),
                        (Variant::Num(n), _) => ui.add(egui::DragValue::new(n).speed(0.05)).changed(),
                        (Variant::Bool(b), _) => ui.checkbox(b, "").changed(),
                        (Variant::Color(c), _) => {
                            let mut c32 = egui::Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8);
                            let r = egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend);
                            if r.changed() {
                                let [rr, g, b, a] = c32.to_srgba_unmultiplied();
                                *c = [rr as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0];
                            }
                            r.changed()
                        }
                        (Variant::Vec2(p), _) => {
                            let mut ch = false;
                            ui.horizontal(|ui| {
                                ch |= ui.add(egui::DragValue::new(&mut p[0]).prefix("x ").speed(1.0)).changed();
                                ch |= ui.add(egui::DragValue::new(&mut p[1]).prefix("y ").speed(1.0)).changed();
                            });
                            ch
                        }
                        (Variant::Vec3(p), _) => {
                            let mut ch = false;
                            ui.horizontal(|ui| {
                                for (k, l) in ["x ", "y ", "z "].iter().enumerate() {
                                    ch |= ui.add(egui::DragValue::new(&mut p[k]).prefix(*l).speed(0.05)).changed();
                                }
                            });
                            ch
                        }
                        _ => false,
                    };
                    if changed {
                        changes.push((f.name.to_string(), v));
                    }
                    ui.end_row();
                }
            });
        });
    }
    changes
}

/// Play (or Stop) and Build. In a right-to-left row, Build is added first so they still read
/// Play, Build.
fn play_controls(ui: &mut egui::Ui, st: &mut EditorState, rtl: bool) {
    let build = |ui: &mut egui::Ui, st: &mut EditorState| {
        // Build: the game as players get it, in a window of its own.
        let building = st.poll_build();
        if building {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        let b = theme::primary_button(ui, if building { "■  Build" } else { "⚙  Build" }, crate::themes::palette().build.c());
        crate::docs::mark(ui, b.rect, "ui:build");
        if b.on_hover_text(if building { "Close the built game" } else { "Build the game and run it in its own window, with the project's window and graphics settings. Nothing is kept when it closes." }).clicked() {
            if building {
                st.build = None;
            } else {
                st.build_and_run();
            }
        }
    };
    // While playing in the editor: tiny Pause and Next frame, between Play/Stop and Build.
    let frame_controls = |ui: &mut egui::Ui, st: &mut EditorState| {
        let Some(p) = &mut st.playing else { return };
        let pause = |ui: &mut egui::Ui, p: &mut crate::state::Playing| {
            let r = ui.add(egui::Button::selectable(p.frozen, if p.frozen { "▶" } else { "⏸" }).small());
            if r.tip(crate::shortcuts::tip(if p.frozen { "Go on" } else { "Pause the game" }, "pause")).clicked() {
                p.frozen = !p.frozen;
                ui.ctx().request_repaint();
            }
        };
        let next = |ui: &mut egui::Ui, p: &mut crate::state::Playing| {
            if ui.add(egui::Button::new("⏭").small()).tip(crate::shortcuts::tip("Next frame: pauses and runs one frame", "next_frame")).clicked() {
                p.frozen = true;
                p.steps += 1;
                ui.ctx().request_repaint();
            }
        };
        ui.spacing_mut().item_spacing.x = 2.0;
        if rtl {
            next(ui, p);
            pause(ui, p);
        } else {
            pause(ui, p);
            next(ui, p);
        }
    };
    if rtl {
        build(ui, st);
        frame_controls(ui, st);
    }
    let playing = st.playing.is_some();
    let r = if !playing {
        let r = theme::primary_button(ui, "▶  Play", crate::themes::palette().play.c()).tip(format!("Run the game from its main blueprint ({}). {} runs the blueprint you're editing.", crate::shortcuts::label("play_game"), crate::shortcuts::label("play_blueprint")));
        if r.clicked() {
            st.play_from_start();
            st.play();
        }
        r
    } else {
        let r = theme::primary_button(ui, "■  Stop", crate::themes::palette().stop.c()).tip(crate::shortcuts::tip("Stop the game", "stop"));
        if r.clicked() {
            st.stop();
        }
        r
    };
    crate::docs::mark(ui, r.rect, "ui:play");
    if !rtl {
        frame_controls(ui, st);
        build(ui, st);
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
