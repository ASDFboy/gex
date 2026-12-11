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
    pub port: u16,
    pub message: String,
    pub say: String,
    /// Windows Firewall: whether GEX's rule is there (checked once), and the rule being added.
    pub(crate) firewall: Option<Option<bool>>,
    pub(crate) firewall_job: Option<Receiver<Result<(), String>>>,
    /// Hosting, with people here: "Stop sharing" asks first.
    pub(crate) confirm_stop: bool,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel { open: false, name: default_name(), address: String::new(), code: String::new(), folder: default_folder().to_string_lossy().into_owned(), port: DEFAULT_PORT, message: String::new(), say: String::new(), firewall: None, firewall_job: None, confirm_stop: false }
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
                ui.horizontal(|ui| {
                    // (A browser shares only through the relay: no port.)
                    if !cfg!(target_arch = "wasm32") {
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut panel.port).range(1024..=65535));
                    }
                    if ui.button("Start sharing").tip("Others can join and work on this project with you: they get a copy of it. You get an invite code to give them.").clicked() {
                        match Session::host(ctx, st, &panel.name, panel.port) {
                            Ok(s) => {
                                st.collab = Some(s);
                                panel.message.clear();
                            }
                            Err(e) => panel.message = e,
                        }
                    }
                });
            }
            None => {
                ui.label(RichText::new("Open a project to share it.").small().color(theme::text_dim()));
            }
        }
        firewall_ui(ui, panel);
        ui.separator();
        theme::title(ui, "Join someone");
        egui::Grid::new("join").num_columns(2).show(ui, |ui| {
            ui.label("Address");
            let r = ui.add(egui::TextEdit::singleline(&mut panel.address).hint_text(format!("{}… or 192.168.1.20:7778", super::RELAY_PREFIX)).desired_width(280.0));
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

/// Windows: whether others can get in through the firewall, and a button to let them.
pub(crate) fn firewall_ui(ui: &mut egui::Ui, panel: &mut Panel) {
    if !cfg!(windows) {
        return;
    }
    if let Some(rx) = &panel.firewall_job {
        match rx.try_recv() {
            Ok(Ok(())) => {
                panel.firewall = Some(Some(true));
                panel.firewall_job = None;
            }
            Ok(Err(e)) => {
                panel.message = e;
                panel.firewall_job = None;
            }
            Err(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Waiting for Windows' admin prompt…");
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                return;
            }
        }
    }
    let state = *panel.firewall.get_or_insert_with(crate::firewall::allowed);
    if state == Some(true) {
        ui.label(RichText::new("Windows Firewall lets others in on every network (ZeroTier too).").small().color(theme::green()));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Windows Firewall may block friends on ZeroTier.").small().color(theme::warn()));
        if ui.small_button("Allow GEX through the firewall").tip("Windows treats ZeroTier, Tailscale and Hamachi networks as Public and blocks GEX on them unless it's allowed there. This lets GEX in on every network type, after a Windows admin prompt (once per computer, and again if GEX moves).").clicked() {
            panel.firewall_job = Some(crate::firewall::allow());
        }
    });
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
        // Every address, by network: friends on ZeroTier use the ZeroTier one, and so on; the
        // relay works from anywhere (and is the only way in from a browser).
        egui::Grid::new("invite").num_columns(3).show(ui, |ui| {
            if !s.relay_address.is_empty() && s.relay_problem.is_none() {
                ui.label(RichText::new("Anywhere").color(theme::text_dim()));
                ui.label(RichText::new(&s.relay_address).color(theme::accent()).monospace());
                if ui.small_button("Copy invite").tip("The relay address and the invite code together: works from anywhere, in GEX or in the browser (no port to open). The relay passes along only what's already encrypted.").clicked() {
                    ui.ctx().copy_text(format!("{}  {}", s.relay_address, s.code));
                }
                ui.end_row();
            }
            for (ip, label) in &s.addrs {
                ui.label(RichText::new(*label).color(if *label == "ZeroTier" { theme::orange() } else { theme::text_dim() }));
                let a = format!("{}:{}", ip, s.port);
                ui.label(RichText::new(&a).color(theme::accent()).monospace());
                if ui.small_button("Copy invite").tip(format!("{} and the invite code together, for someone on your {} network: they paste it into Address", a, label)).clicked() {
                    ui.ctx().copy_text(format!("{}  {}", a, s.code));
                }
                ui.end_row();
            }
        });
        if let Some(p) = &s.relay_problem {
            ui.label(RichText::new(format!("The relay isn't working ({}): only the addresses below work.", p)).small().color(theme::warn()));
        }
        if s.addrs.is_empty() && !cfg!(target_arch = "wasm32") {
            ui.label(RichText::new("This computer isn't on a network.").color(theme::warn()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if ui.small_button("Look again").tip("Joined ZeroTier or another network just now? This finds its address").clicked() {
                s.addrs = gex_script::wire::addresses();
            }
            ui.label(RichText::new("Give these only to people you trust. \"Anywhere\" goes through GEX's relay; friends on your ZeroTier (or Tailscale, Hamachi) network can use that address; on the same Wi-Fi, the LAN one.").small().color(theme::text_dim()));
        }
        firewall_ui(ui, panel);
        #[cfg(target_arch = "wasm32")]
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
            ui.label(RichText::new(Session::doing(&p.p)).small().color(theme::text_dim()));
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
        if s.host && ui.button("Play together").tip("Plays this blueprint, and everyone's GEX joins the game (hosted on port 7777; scripts see IS_HOST, on_player_joined...)").clicked() {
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
