//! Opening and closing projects, the tutorials, GitHub sync, working together, the editor's windows, and the crash and update bars.

use gex_core::disk::PathExt as _;
use super::*;

impl EditorApp {
    /// The project closing: its last changes go to GitHub (when it's linked).
    pub(super) fn stop_sync(&mut self) {
        // (In the background: the editor goes on while it's sent.)
        if let Some(s) = self.syncer.take() {
            crate::bg::spawn(move || s.finish(std::time::Duration::from_secs(120)));
        }
        self.sync_looked = None;
    }

    /// Syncing with GitHub: started for a linked project, and results in.
    pub(super) fn github(&mut self, ctx: &egui::Context) {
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

    pub(super) fn open_project(&mut self, dir: &std::path::Path) {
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
                self.ws.tabs.retain(|t| crate::docks::is_pane_tab(t) || st.project.res_to_path(crate::workspace::script_of_tab(t).unwrap_or(t)).is_some_and(|p| p.fs_is_file()));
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
    pub(super) fn start_tutorial(&mut self, which: usize) {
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
    pub(super) fn end_tutorial(&mut self, end: crate::tutorial::End) {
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
        let _ = gex_core::disk::remove_dir_all(&run.dir);
    }

    pub(super) fn launcher(&mut self, ui: &mut egui::Ui) {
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
    pub(super) fn collab(&mut self, ctx: &egui::Context) {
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
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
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
    pub(super) fn crash_bar(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn update_bar(&mut self, ui: &mut egui::Ui) {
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
                        self.closing = true;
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

}
