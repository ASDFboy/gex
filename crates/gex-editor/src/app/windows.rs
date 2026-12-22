//! The GEX settings and Project settings windows.

use super::*;

impl EditorApp {
    /// GEX settings (the start screen's Settings, File → GEX settings): for every project on
    /// this computer. Its Updates page is also where the update bar's "What's new" goes.
    pub(super) fn gex_settings_window(&mut self, ctx: &egui::Context) {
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
            // (A browser loads the newest GEX each time the page opens: nothing to install.)
            if cfg!(target_arch = "wasm32") {
                ui.label(RichText::new("In the browser, GEX is always the newest version: the page loads it each time it opens.").color(theme::text_dim()));
                return;
            }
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

    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(st) = &mut self.st else { return };
        if !st.show_settings {
            self.settings.loaded = false;
            self.settings.applied = None;
            return;
        }
        let f = &mut self.settings;
        let (gh, syncer) = (&mut self.github, &mut self.syncer);
        if !f.loaded {
            f.loaded = true;
            f.before = Some(st.project.config.clone());
            f.message.clear();
            f.load(&st.project.config);
        } else if f.changed_elsewhere(&st.project.config) {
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
                ui.label("Version").tip("The game's version as players see it, like 1.2 (in the installer and the phone app). Empty: GEX numbers it.");
                ui.add(egui::TextEdit::singleline(&mut f.version).hint_text("1.0").desired_width(80.0));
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
                RichText::new("Name an action once and give it any keys: then KEY_DOWN(\"jump\") and on_press_jump() work with all of them. Keys: a–z, 0–9, space, enter, escape, shift, left, right, up, down, mouse_left, mouse_right, pad_a, pad_b, pad_x, pad_y, pad_left, pad_start… (one pad's own: pad1_a, pad2_start…). Scripts rebind keys while playing with SET_ACTION(\"jump\", [\"space\", \"w\"]).")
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
        f.applied = Some(st.project.config.clone());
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
