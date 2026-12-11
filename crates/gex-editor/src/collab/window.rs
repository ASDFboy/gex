//! Working together: drawing the others in the view, and the Work together window.

use super::*;

// ------------------------------------------------------------------ drawing others

/// Small squares in their colors on a tab others are in.
pub fn tab_marks(ui: &egui::Ui, st: &EditorState, res: &str, rect: egui::Rect) {
    let Some(s) = &st.collab else { return };
    let mut x = rect.right() - 6.0;
    for p in &s.people {
        if p.p.bp == res || p.p.script == res {
            let r = egui::Rect::from_min_size(egui::pos2(x - 5.0, rect.top() + 2.0), egui::vec2(5.0, 5.0));
            ui.painter().rect_filled(r, 0.0, color(p.id));
            x -= 7.0;
        }
    }
}

pub(crate) fn label(painter: &egui::Painter, at: egui::Pos2, text: &str, c: Color32) {
    let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), Color32::BLACK);
    let r = egui::Rect::from_min_size(at, galley.size() + egui::vec2(6.0, 2.0));
    painter.rect_filled(r, 0.0, c);
    painter.galley(at + egui::vec2(3.0, 1.0), galley, Color32::BLACK);
}

/// Others' mice and selections in the blueprint view; this person's mouse, for them. Moving
/// the view here stops following someone.
pub fn viewport(painter: &egui::Painter, st: &mut EditorState, to_screen: &dyn Fn(gex_core::glam::Vec3) -> Option<egui::Pos2>, pointer: Option<gex_core::glam::Vec3>, moved_view: bool) {
    let Some(s) = &mut st.collab else { return };
    if pointer.is_some() {
        s.local.cursor = pointer.map(|p| p.to_array());
        s.cursor_frame = s.frame;
    }
    if moved_view {
        s.following = None;
    }
    let res = st.blueprint_res.clone().unwrap_or_default();
    let Some(s) = &st.collab else { return };
    for p in &s.people {
        if p.p.bp != res {
            continue;
        }
        let c = color(p.id);
        // What they've selected: a box around each, in their color.
        if s.ids.0 == res {
            for u in &p.p.sel {
                let Some(id) = s.ids.1.get(u).copied().filter(|i| st.tree.contains(*i)) else { continue };
                let n = &st.tree.objects[id];
                // (Their drawing's space: 0, 0 its top-left corner, moved by the origin.)
                let m = st.tree.content_matrix(id);
                if st.mode_3d || !matches!(n.kind, ObjectKind::Sprite2D | ObjectKind::Collider2D | ObjectKind::Label | ObjectKind::Button | ObjectKind::Panel) {
                    if let Some(sp) = to_screen(st.tree.pivot(id)) {
                        painter.rect_stroke(egui::Rect::from_center_size(sp, egui::vec2(14.0, 14.0)), 0.0, egui::Stroke::new(1.5, c), egui::StrokeKind::Outside);
                    }
                    continue;
                }
                let (w, h) = (n.num("width", 32.0) as f32, n.num("height", 32.0) as f32);
                let pv = gex_core::render::pivot_of(n);
                let (x0, y0) = (-pv.x * w, -pv.y * h);
                let pts: Vec<egui::Pos2> = [(x0, y0), (x0 + w, y0), (x0 + w, y0 + h), (x0, y0 + h)].iter().filter_map(|(x, y)| to_screen(m.transform_point3(gex_core::glam::Vec3::new(*x, *y, 0.0)))).collect();
                if pts.len() == 4 {
                    painter.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.5, c)));
                }
            }
        }
        // Their mouse: an arrow and their name.
        if let (Some(w), true) = (p.p.cursor, p.p.mode3d == st.mode_3d) {
            if let Some(sp) = to_screen(gex_core::glam::Vec3::from_array(w)) {
                if painter.clip_rect().contains(sp) {
                    let arrow = vec![sp, sp + egui::vec2(0.0, 14.0), sp + egui::vec2(4.0, 10.5), sp + egui::vec2(9.5, 10.0)];
                    painter.add(egui::Shape::convex_polygon(arrow, c, egui::Stroke::new(1.0, Color32::BLACK)));
                    label(painter, sp + egui::vec2(10.0, 12.0), &p.name, c);
                }
            }
        }
    }
}

/// Others' text cursors in a script: a bar in their color with their name.
pub fn carets(ui: &egui::Ui, s: Option<&Session>, res: &str, text: &str, galley: &egui::Galley, origin: egui::Pos2) {
    let Some(s) = s else { return };
    let mut n: Option<usize> = None;
    for p in &s.people {
        let (true, Some(c)) = (p.p.script == res, p.p.caret) else { continue };
        let len = *n.get_or_insert_with(|| text.chars().count());
        let cur = egui::text::CCursor::new((c as usize).min(len));
        let r = galley.pos_from_cursor(cur).translate(origin.to_vec2());
        let col = color(p.id);
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(2.0, r.height())), 0.0, col);
        ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(ui.clip_rect().left(), r.top()), egui::pos2(ui.clip_rect().right(), r.bottom())), 0.0, theme::alpha(col, 14));
        label(ui.painter(), r.min + egui::vec2(2.0, -12.0), &p.name, col);
    }
}

/// Coloured squares with initials in the menu bar: who's here (hover for what they're doing),
/// and unread chat. Gives true when one was clicked.
pub fn people_bar(ui: &mut egui::Ui, st: &EditorState) -> bool {
    let Some(s) = &st.collab else { return false };
    let mut clicked = false;
    if s.reconnecting() {
        ui.label(RichText::new("reconnecting…").small().color(theme::warn()));
    }
    if s.unread > 0 {
        clicked |= ui.add(egui::Button::new(RichText::new(format!("{} new", s.unread)).small()).corner_radius(0.0)).tip("Chat in Work together").clicked();
    }
    for p in s.people.iter().rev() {
        let initial: String = p.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
        let fill = if s.following == Some(p.id) { Color32::WHITE } else { color(p.id) };
        let r = ui.add(egui::Button::new(RichText::new(initial).color(Color32::BLACK).strong()).fill(fill).corner_radius(0.0).min_size(egui::vec2(18.0, 18.0)));
        let follow = if s.following == Some(p.id) { "following (move the view to stop)" } else { "click for Work together" };
        if r.on_hover_text(format!("{}: {}\n{}", p.name, Session::doing(&p.p), follow)).clicked() {
            clicked = true;
        }
    }
    clicked
}

// ------------------------------------------------------------------ the window

pub struct Panel {
    pub open: bool,
    pub name: String,
    pub address: String,
    pub code: String,
    pub folder: String,
    pub message: String,
    pub say: String,
    /// Hosting, with people here: "Stop sharing" asks first.
    pub(crate) confirm_stop: bool,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel { open: false, name: default_name(), address: String::new(), code: String::new(), folder: default_folder().to_string_lossy().into_owned(), message: String::new(), say: String::new(), confirm_stop: false }
    }
}

pub(crate) fn swatch(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, c);
}

/// File → Work together. Gives back a session being joined (the app opens its project when
/// every file is in).
pub fn window(ctx: &egui::Context, panel: &mut Panel, mut st: Option<&mut EditorState>, joining: &mut Option<Session>) -> Option<Session> {
    if !panel.open {
        return None;
    }
    let mut out = None;
    let mut open = true;
    crate::docks::show(ctx, crate::docks::Pane::WorkTogether, &mut open, |ui| {
        if let Some(j) = joining {
            ui.label(&j.status);
            if j.total > 0 {
                ui.add(egui::ProgressBar::new((j.got as f32 / j.total as f32).clamp(0.0, 1.0)).show_percentage());
            } else {
                ui.spinner();
            }
            if ui.button("Cancel").clicked() {
                *joining = None;
            }
            return;
        }
        let in_session = st.as_ref().is_some_and(|s| s.collab.is_some());
        if let (true, Some(st)) = (in_session, st.as_deref_mut()) {
            session_ui(ui, panel, st);
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Your name");
            ui.add(egui::TextEdit::singleline(&mut panel.name).desired_width(200.0).char_limit(32));
        });
        ui.separator();
        theme::title(ui, "Share this project");
        match st {
            Some(st) => {
                if ui.button("Start sharing").tip("Others can join and work on this project with you, from anywhere: they get a copy of it. You get an invite to give them.").clicked() {
                    match Session::host(ctx, st, &panel.name, DEFAULT_PORT) {
                        Ok(s) => {
                            st.collab = Some(s);
                            panel.message.clear();
                        }
                        Err(e) => panel.message = e,
                    }
                }
            }
            None => {
                ui.label(RichText::new("Open a project to share it.").small().color(theme::text_dim()));
            }
        }
        ui.separator();
        theme::title(ui, "Join someone");
        egui::Grid::new("join").num_columns(2).show(ui, |ui| {
            ui.label("Session");
            let r = ui.add(egui::TextEdit::singleline(&mut panel.address).hint_text(format!("{}… (paste the whole invite here)", super::RELAY_PREFIX)).desired_width(280.0));
            // A pasted invite ("address  code") fills both.
            if r.changed() {
                let parts: Vec<String> = panel.address.split_whitespace().map(str::to_string).collect();
                if parts.len() == 2 && normal_code(&parts[1]).len() == 16 {
                    panel.address = parts[0].clone();
                    panel.code = parts[1].clone();
                }
            }
            ui.end_row();
            ui.label("Invite code");
            ui.add(egui::TextEdit::singleline(&mut panel.code).hint_text("XXXX-XXXX-XXXX-XXXX").desired_width(280.0));
            ui.end_row();
            ui.label("Put it in");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut panel.folder).desired_width(if cfg!(windows) { 206.0 } else { 280.0 })).tip("The project is copied into a folder here, named after it.");
                #[cfg(windows)]
                if ui.button("Browse…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(&panel.folder).pick_folder() {
                        panel.folder = p.to_string_lossy().into_owned();
                    }
                }
            });
            ui.end_row();
        });
        ui.label(RichText::new("Only join people you trust: their scripts run on your computer when you play.").small().color(theme::text_dim()));
        let ok = !panel.address.trim().is_empty() && normal_code(&panel.code).len() == 16;
        if ui.add_enabled(ok, egui::Button::new("Join")).clicked() {
            out = Some(Session::join(ctx, &panel.name, &panel.address, &panel.code, Path::new(panel.folder.trim())));
            panel.message.clear();
        }
        if !panel.message.is_empty() {
            ui.label(RichText::new(&panel.message).color(theme::warn()));
        }
    });
    if !open {
        panel.open = false;
    }
    out
}

pub(crate) fn session_ui(ui: &mut egui::Ui, panel: &mut Panel, st: &mut EditorState) {
    let (mut stop, mut play) = (false, false);
    let s = st.collab.as_mut().unwrap();
    s.unread = 0;
    ui.label(RichText::new(&s.status).color(theme::text()));
    if s.host {
        ui.horizontal(|ui| {
            ui.label("Invite code");
            ui.label(RichText::new(&s.code).color(theme::accent()).monospace());
        });
        if s.relay_problem.is_none() {
            ui.horizontal(|ui| {
                ui.label("Session");
                ui.label(RichText::new(&s.relay_address).color(theme::accent()).monospace());
            });
            if ui.button("Copy invite").tip("The session and the invite code together: they paste it into Join someone, in GEX or in the browser, from anywhere (no port to open).").clicked() {
                ui.ctx().copy_text(format!("{}  {}", s.relay_address, s.code));
            }
        } else if let Some(p) = &s.relay_problem {
            ui.label(RichText::new(format!("Can't reach GEX's relay ({}): no one can join until it's back. Trying again…", p)).small().color(theme::warn()));
        }
        ui.label(RichText::new("Give it only to people you trust. It goes through GEX's relay, which passes along only what's already encrypted.").small().color(theme::text_dim()));
    } else if !s.editor {
        ui.label(RichText::new("View only: the host decides who can make changes.").color(theme::warn()));
    }
    if !s.fetching.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(format!("Getting {} file{} from others' Half-Life 2 or asset folders…", s.fetching.len(), if s.fetching.len() == 1 { "" } else { "s" })).small().color(theme::text_dim()));
        });
    }
    ui.separator();
    ui.horizontal(|ui| {
        swatch(ui, color(s.me.max(1)));
        ui.label(format!("{} (you)", s.name));
    });
    let (mut follow, mut role, mut kick) = (None, None, None);
    for p in &s.people {
        ui.horizontal(|ui| {
            swatch(ui, color(p.id));
            ui.label(&p.name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if s.host {
                    if ui.small_button("Remove").tip("Takes them out of the session; their computer can't come back in this time").clicked() {
                        kick = Some(p.id);
                    }
                    let mut ed = p.editor;
                    if ui.checkbox(&mut ed, "Can edit").changed() {
                        role = Some((p.id, ed));
                    }
                } else if !p.editor {
                    ui.label(RichText::new("view only").small());
                }
                let on = s.following == Some(p.id);
                if ui.selectable_label(on, "Follow").tip("Go where they are: their blueprint, view and script (move the view to stop)").clicked() {
                    follow = Some(if on { None } else { Some(p.id) });
                }
                // What they're doing, in the room left (cut short rather than under the buttons).
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(Session::doing(&p.p)).small().color(theme::text_dim())).truncate());
                });
            });
        });
    }
    if s.people.is_empty() {
        ui.label(RichText::new(if s.host { "No one has joined yet." } else { "The host is the only other one here." }).small().color(theme::text_dim()));
    }
    if let Some(f) = follow {
        s.following = f;
    }
    if let Some((id, ed)) = role {
        s.set_editor(id, ed);
    }
    if let Some(id) = kick {
        s.kick(id);
    }
    ui.separator();
    egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
        for l in &s.chat {
            if l.from == 0 {
                ui.label(RichText::new(&l.text).small().italics().color(theme::text_dim()));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}:", l.name)).color(color(l.from)).strong());
                    ui.label(&l.text);
                });
            }
        }
    });
    let r = ui.add(egui::TextEdit::singleline(&mut panel.say).hint_text("Say something (Enter)").desired_width(f32::INFINITY).char_limit(500));
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        let t = std::mem::take(&mut panel.say);
        s.say(&t);
        r.request_focus();
    }
    ui.separator();
    ui.horizontal(|ui| {
        if s.host && ui.button("Play together").tip("Plays this blueprint, and everyone's GEX joins the game, through Work together (scripts see IS_HOST, on_player_joined...)").clicked() {
            play = true;
        }
        if panel.confirm_stop && s.host && !s.people.is_empty() {
            ui.label(RichText::new("End it for everyone?").color(theme::warn()));
            if ui.button("Stop sharing").clicked() {
                stop = true;
            }
            if ui.button("Keep sharing").clicked() {
                panel.confirm_stop = false;
            }
        } else if ui.button(if s.host { "Stop sharing" } else { "Leave" }).tip(if s.host { "Ends working together for everyone; each keeps their copy" } else { "Your copy of the project stays here" }).clicked() {
            if s.host && !s.people.is_empty() {
                panel.confirm_stop = true;
            } else {
                stop = true;
            }
        }
    });
    if play {
        let mut s = st.collab.take().unwrap();
        s.play_together(st);
        st.collab = Some(s);
    }
    if stop {
        st.collab = None;
        panel.confirm_stop = false;
        panel.message = "Stopped.".into();
    }
}
