//! The menu bar and the command line.

use gex_core::disk::PathExt as _;
use super::*;

impl EditorApp {
    pub(super) fn menu(&mut self, ui: &mut egui::Ui) {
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
                            while st.project.res_to_path(&res).is_some_and(|p| p.fs_exists()) {
                                res = format!("res://blueprints/new_blueprint_{}.jblueprint", i);
                                i += 1;
                            }
                            if let Some(p) = st.project.res_to_path(&res) {
                                let _ = gex_core::disk::create_dir_all(p.parent().unwrap());
                                let _ = gex_core::disk::write(&p, gex_core::blueprint::new_blueprint_text("Root", k));
                                st.open_blueprint(&res);
                            }
                            ui.close();
                        }
                    }
                });
                ui.separator();
                crate::docs::menu_icon(ui, "folder", "Open project", |ui| { crate::theme::fade_in(ui);
                    let here = st.project.dir.clone();
                    let recent: Vec<std::path::PathBuf> = state::recent_projects().into_iter().filter(|d| *d != here && d.join(gex_core::project::PROJECT_FILE).fs_is_file()).take(10).collect();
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
                #[cfg(target_arch = "wasm32")]
                if crate::icons::menu_item(ui, "compress", "Download project (.zip)", "").tip("The whole project as a .zip, saved to your computer (open it in GEX on Windows, or bring it back here)").clicked() {
                    st.save_all();
                    if let Err(e) = crate::web::download_folder(&st.project.dir, &crate::launcher::slug(&st.project.config.name)) {
                        log::error!(target: "gex", "couldn't download the project: {}", e);
                    }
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
                if ui.add_enabled_ui(editing && any, |ui| crate::icons::menu_item(ui, "cut", "Cut", &crate::shortcuts::system("X"))).inner.tip("Copies the selected objects and removes them.").clicked() {
                    if let Some(t) = st.copy_selected() {
                        ui.ctx().copy_text(t);
                        st.delete_selected();
                    }
                    ui.close();
                }
                if ui.add_enabled_ui(any, |ui| crate::icons::menu_item(ui, "page_copy", "Copy", &crate::shortcuts::system("C"))).inner.tip("Copies the selected objects (with what's inside them), to paste here or in another blueprint.").clicked() {
                    if let Some(t) = st.copy_selected() {
                        ui.ctx().copy_text(t);
                    }
                    ui.close();
                }
                if ui.add_enabled_ui(editing && !st.clipboard.is_empty(), |ui| crate::icons::menu_item(ui, "page_paste", "Paste", &crate::shortcuts::system("V"))).inner.tip("Puts the copied objects in, next to the selection.").clicked() {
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

    /// The Neovim-style command line (press `:`).
    pub(super) fn command_line(&mut self, ui: &mut egui::Ui) {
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
                run_command(ui.ctx(), st, &c, &mut self.ws);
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
            let msg = sentence_case(&st.status);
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

}

/// A message with a capital first letter, unless it starts with a file or path
/// ("res://mover.jlb changed…", "main.jblueprint…"), which stays as written.
pub(crate) fn sentence_case(msg: &str) -> String {
    let first = msg.split_whitespace().next().unwrap_or("");
    let is_name = first.contains("://") || first.contains('/') || first.contains('\\') || first.trim_end_matches([',', ':', '.']).contains('.');
    let mut out = msg.to_string();
    if let (false, Some(c)) = (is_name, msg.chars().next()) {
        out.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    out
}

#[cfg(test)]
mod sentence_tests {
    /// Messages start with a capital, but a file name they start with is left as it is (they
    /// once showed "Res://mover.jlb" and "Main.jblueprint").
    #[test]
    fn messages_keep_file_names_as_written() {
        assert_eq!(super::sentence_case("saved"), "Saved");
        assert_eq!(super::sentence_case("res://mover.jlb changed outside GEX"), "res://mover.jlb changed outside GEX");
        assert_eq!(super::sentence_case("main.jblueprint changed outside GEX"), "main.jblueprint changed outside GEX");
        assert_eq!(super::sentence_case("opened. Then"), "Opened. Then");
        assert_eq!(super::sentence_case(""), "");
    }
}
