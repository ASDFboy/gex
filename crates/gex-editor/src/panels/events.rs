//! The Events panel: an object's scripts and the events they handle.

use super::*;

// ---------------------------------------------------------------- events

/// The events a script can handle: (function signature, when it runs).
pub const EVENTS: &[(&str, &str)] = &[
    ("on_create()", "once the blueprint is loaded (or after SPAWN)"),
    ("on_step(dt)", "every frame"),
    ("on_physics(dt)", "60 times a second, before physics moves things"),
    ("on_draw()", "every frame, after on_step: the place for DRAW_* commands"),
    ("on_destroy()", "before the object is removed"),
    ("on_key_pressed(key)", "any key goes down"),
    ("on_key_released(key)", "any key goes up"),
    ("on_press_space()", "one key goes down (rename: on_press_a, on_press_left, on_press_pad_a...)"),
    ("on_release_space()", "one key goes up"),
    ("on_mouse_pressed(button, x, y)", "a mouse click"),
    ("on_mouse_moved(x, y)", "the mouse moved"),
    ("on_clicked(button)", "this 2D object was clicked. Write (button, part) to also hear its children that have no scripts"),
    ("on_click_held(button)", "every frame while a mouse button is held over this 2D object"),
    ("on_click_released(button)", "a mouse button came up over this 2D object"),
    ("on_mouse_enter()", "the mouse went over this 2D object"),
    ("on_mouse_leave()", "the mouse went off this 2D object"),
    ("on_draw_gui()", "every frame, after on_draw: DRAW_* commands in the window's pixels, over everything"),
    ("on_clip_end(clip)", "a clip of this Animator, or of one under this object, finished"),
    ("on_video_end()", "this Sprite2D's video finished"),
    ("on_achievement(name)", "ACHIEVE unlocked an achievement for the first time (runs on every script)"),
    ("on_online(service, what, ok, message)", "an online service answered (runs on every script)"),
    ("on_mouse_wheel(amount)", "the wheel turned"),
    ("on_collide_start(other)", "this object's collider or body starts touching another. Write (other, part) to also get which child collider touched (part is its name), once per child"),
    ("on_collide(other)", "every physics step while touching (add part for which child)"),
    ("on_collide_end(other)", "they stop touching (add part for which child)"),
    ("on_timer(name)", "a TIMER(name, seconds) on this object finishes"),
    ("on_timer_spawn()", "the TIMER named spawn finishes (rename for yours)"),
    ("on_pressed()", "this Button was clicked"),
    ("on_pressed_play()", "any Button named Play was clicked (runs on every script)"),
    ("on_text_changed(text)", "this TextInput's text changed"),
    ("on_text_submitted(text)", "Enter was pressed in this TextInput"),
    ("on_toggled(checked)", "this Checkbox was clicked (checked: whether it's ticked now)"),
    ("on_toggled_sound()", "any Checkbox named Sound was clicked (runs on every script, with checked)"),
    ("on_value_changed(value)", "this Slider's handle was moved"),
    ("on_value_changed_volume(value)", "any Slider named Volume moved (runs on every script)"),
    ("on_timeout(name)", "a Timer under this object (or this Timer) reached zero"),
    ("on_timeout_spawn()", "any Timer named Spawn reached zero (runs on every script)"),
    ("on_animation_end(name)", "a non-looping animation on this object finished"),
    ("on_tween_end(property)", "a TWEEN of one of this object's properties finished"),
    ("on_connected(id)", "multiplayer: you joined a game (id is your player number)"),
    ("on_join_failed(reason)", "multiplayer: JOIN_GAME couldn't join"),
    ("on_player_joined(id)", "multiplayer: another player joined"),
    ("on_player_left(id)", "multiplayer: a player left (their shared objects go with them)"),
    ("on_disconnected(reason)", "multiplayer: the host left, or the connection broke"),
    ("when_ready()", "a condition: return TRUE to run on_ready()"),
    ("on_ready()", "runs when when_ready() turns TRUE"),
];

/// An event function's name as people say it: on_press_space → "Key pressed: space".
pub(crate) fn event_label(h: &str) -> String {
    let fixed = [
        ("on_create", "Create"),
        ("on_destroy", "Destroy"),
        ("on_step", "Step"),
        ("on_physics", "Physics step"),
        ("on_draw", "Draw"),
        ("on_key_pressed", "Any key pressed"),
        ("on_key_released", "Any key released"),
        ("on_mouse_pressed", "Mouse pressed"),
        ("on_mouse_moved", "Mouse moved"),
        ("on_mouse_wheel", "Mouse wheel"),
        ("on_clicked", "Clicked (this object)"),
        ("on_click_held", "Held (this object)"),
        ("on_click_released", "Released (this object)"),
        ("on_mouse_enter", "Mouse over"),
        ("on_mouse_leave", "Mouse off"),
        ("on_draw_gui", "Draw on screen"),
        ("on_clip_end", "Clip end"),
        ("on_achievement", "Achievement unlocked"),
        ("on_online", "Online reply"),
        ("on_collide_start", "Collision start"),
        ("on_collide", "While colliding"),
        ("on_collide_end", "Collision end"),
        ("on_timer", "Any timer"),
        ("on_pressed", "Clicked"),
        ("on_text_changed", "Text changed"),
        ("on_text_submitted", "Text submitted"),
        ("on_toggled", "Toggled"),
        ("on_value_changed", "Value changed"),
        ("on_timeout", "Timer ran out"),
        ("on_animation_end", "Animation end"),
        ("on_tween_end", "Tween end"),
        ("on_video_end", "Video end"),
        ("on_connected", "Joined a game"),
        ("on_join_failed", "Couldn't join"),
        ("on_player_joined", "Player joined"),
        ("on_player_left", "Player left"),
        ("on_disconnected", "Disconnected"),
        ("on_ready", "When ready"),
        ("when_ready", "Ready condition"),
    ];
    if let Some((_, l)) = fixed.iter().find(|(n, _)| *n == h) {
        return l.to_string();
    }
    for (prefix, what) in [("on_press_", "Key pressed"), ("on_release_", "Key released"), ("on_timer_", "Timer"), ("on_pressed_", "Clicked")] {
        if let Some(rest) = h.strip_prefix(prefix) {
            return format!("{}: {}", what, rest);
        }
    }
    format!("Custom: {}", h.trim_start_matches("on_"))
}

/// Names sent with EMIT / BROADCAST / SEND anywhere in the project's scripts.
pub(crate) fn broadcast_names(st: &EditorState) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in script_files(st) {
        let text = st.script_jlb(&f);
        for call in ["EMIT(\"", "BROADCAST(\"", "NET_EMIT(\""] {
            for part in text.split(call).skip(1) {
                if let Some(name) = part.split('"').next().filter(|n| jlb::value::is_ident(n)) {
                    if !out.iter().any(|o| o == name) {
                        out.push(name.to_string());
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// The "Add event" menu. Gives back the function to add, like `on_press_space()`.
pub(crate) fn add_event_menu(ui: &mut egui::Ui, st: &EditorState) -> Option<String> {
    let pick = std::cell::RefCell::new(None::<String>);
    let item = |ui: &mut egui::Ui, label: &str, sig: &str| {
        let what = EVENTS.iter().find(|e| e.0 == sig).map(|e| e.1).unwrap_or("");
        let mut r = ui.button(label);
        if !what.is_empty() {
            r = r.tip(what);
        }
        if r.clicked() {
            *pick.borrow_mut() = Some(sig.to_string());
        }
    };
    item(ui, "Create", "on_create()");
    item(ui, "Destroy", "on_destroy()");
    item(ui, "Step", "on_step(dt)");
    item(ui, "Physics step", "on_physics(dt)");
    item(ui, "Draw", "on_draw()");
    item(ui, "Draw on screen", "on_draw_gui()");
    ui.separator();
    for (title, any, prefix) in [("Key pressed", "on_key_pressed(key)", "on_press_"), ("Key released", "on_key_released(key)", "on_release_")] {
        crate::docs::menu(ui, title, |ui| { crate::theme::fade_in(ui);
            item(ui, "Any key", any);
            ui.separator();
            for k in ["left", "right", "up", "down", "space", "enter", "escape", "shift", "w", "a", "s", "d"] {
                item(ui, k, &format!("{}{}()", prefix, k));
            }
            ui.separator();
            let mem = egui::Id::new(("other key", prefix));
            let mut key: String = ui.data_mut(|d| d.get_temp(mem).unwrap_or_default());
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut key).hint_text("other key or action").desired_width(120.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.add_enabled(jlb::value::is_ident(&key), egui::Button::new("Add")).tip("A key (f, tab, pad_a...) or an input action from Project settings").clicked() || enter) && jlb::value::is_ident(&key) {
                    *pick.borrow_mut() = Some(format!("{}{}()", prefix, key.to_lowercase()));
                    key.clear();
                }
            });
            ui.data_mut(|d| d.insert_temp(mem, key));
        });
    }
    crate::docs::menu(ui, "Mouse", |ui| { crate::theme::fade_in(ui);
        item(ui, "Pressed", "on_mouse_pressed(button, x, y)");
        item(ui, "Moved", "on_mouse_moved(x, y)");
        item(ui, "Wheel", "on_mouse_wheel(amount)");
        ui.separator();
        item(ui, "Clicked (this object)", "on_clicked(button)");
        item(ui, "Held (this object)", "on_click_held(button)");
        item(ui, "Released (this object)", "on_click_released(button)");
        item(ui, "Goes over it", "on_mouse_enter()");
        item(ui, "Goes off it", "on_mouse_leave()");
    });
    crate::docs::menu(ui, "Collision", |ui| { crate::theme::fade_in(ui);
        item(ui, "Start", "on_collide_start(other)");
        item(ui, "While colliding", "on_collide(other)");
        item(ui, "End", "on_collide_end(other)");
    });
    crate::docs::menu(ui, "Multiplayer", |ui| { crate::theme::fade_in(ui);
        item(ui, "Joined a game", "on_connected(id)");
        item(ui, "Couldn't join", "on_join_failed(reason)");
        item(ui, "Player joined", "on_player_joined(id)");
        item(ui, "Player left", "on_player_left(id)");
        item(ui, "Disconnected", "on_disconnected(reason)");
    });
    crate::docs::menu(ui, "Other", |ui| { crate::theme::fade_in(ui);
        item(ui, "Timer", "on_timer(name)");
        item(ui, "Animation end", "on_animation_end(name)");
        item(ui, "Tween end", "on_tween_end(property)");
        item(ui, "Clip end (an Animator)", "on_clip_end(clip)");
        item(ui, "Video end (a Sprite2D)", "on_video_end()");
        item(ui, "Clicked (a Button)", "on_pressed()");
        item(ui, "Text changed (a TextInput)", "on_text_changed(text)");
        item(ui, "Text submitted (a TextInput)", "on_text_submitted(text)");
        item(ui, "Toggled (a Checkbox)", "on_toggled(checked)");
        item(ui, "Value changed (a Slider)", "on_value_changed(value)");
        item(ui, "Timer ran out (a Timer object)", "on_timeout(name)");
        item(ui, "Achievement unlocked", "on_achievement(name)");
        item(ui, "Online reply", "on_online(service, what, ok, message)");
    });
    ui.separator();
    crate::docs::menu(ui, "Custom", |ui| { crate::theme::fade_in(ui);
        ui.label(RichText::new("Runs when any script calls BROADCAST(\"name\"),\nor SEND(object, \"name\") for one object.").small().color(theme::text_dim()));
        let known = broadcast_names(st);
        if !known.is_empty() {
            ui.separator();
        }
        for n in known {
            if ui.button(&n).tip("Already broadcast somewhere in this project").clicked() {
                *pick.borrow_mut() = Some(format!("on_{}()", n));
            }
        }
        ui.separator();
        let mem = egui::Id::new("custom event");
        let mut custom: String = ui.data_mut(|d| d.get_temp(mem).unwrap_or_default());
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut custom).hint_text("new name").desired_width(120.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add_enabled(jlb::value::is_ident(&custom), egui::Button::new("Add")).clicked() || enter) && jlb::value::is_ident(&custom) {
                *pick.borrow_mut() = Some(format!("on_{}()", custom));
                custom.clear();
            }
        });
        ui.data_mut(|d| d.insert_temp(mem, custom));
    });
    if pick.borrow().is_some() {
        ui.close();
    }
    pick.into_inner()
}

/// The selected object's events (the on_... functions of its scripts) and the scripts themselves.
pub fn events(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:events");
    let Some(id) = st.selected.filter(|i| st.tree.contains(*i)) else {
        ui.label(RichText::new("Select an object to see its events.").color(theme::text_dim()));
        return;
    };
    let playing = st.playing.is_some();
    let scripts = st.tree.objects[id].scripts.clone();
    ui.horizontal(|ui| {
        theme::title(ui, &format!("Events of {}", st.tree.objects[id].name));
        if !playing {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut add = None;
                // (Stays open while its Custom name box is clicked into; picking an event
                // closes it.)
                crate::docs::menu_stays_open(ui, "Add event", |ui| {
                    add = add_event_menu(ui, st);
                    if add.is_some() {
                        ui.close();
                    }
                });
                if let Some(sig) = add {
                    st.add_event_script(id, &sig);
                }
            });
        }
    });
    let mut any = false;
    for res in &scripts {
        let text = st.script_jlb(res);
        // In the order they're written.
        let found = gex_script::world::scan_handlers_text(&text);
        let mut handlers: Vec<(usize, String)> = found.into_iter().filter_map(|h| text.lines().position(|l| gex_script::casing::def_rest(l).is_some_and(|r| r.starts_with(&format!("{}(", h)))).map(|l| (l + 1, h))).collect();
        handlers.sort();
        for (line, h) in handlers {
            any = true;
            let r = ui.add(egui::Button::selectable(false, event_label(&h))).tip(format!("{} in {}", h, res.trim_start_matches("res://")));
            if crate::docs::on(r, ui, format!("event:{}", h)).clicked() {
                st.open_script(res, Some(line));
            }
        }
    }
    if !any {
        ui.label(RichText::new("None yet.").color(theme::text_dim()));
    }
    ui.add_space(6.0);
    ui.separator();
    theme::title(ui, "Scripts");
    let mut detach = None;
    for (i, res) in scripts.iter().enumerate() {
        ui.horizontal(|ui| {
            let link = ui.link(res.trim_start_matches("res://"));
            if link.clicked() {
                st.open_script(res, None);
            }
            // Right-click: what the Assets panel offers for the file, and Detach.
            link.context_menu(|ui| {
                crate::theme::fade_in(ui);
                if ui.button("Open").clicked() {
                    st.open_script(res, None);
                    ui.close();
                }
                if ui.button("Open in new tab").tip("Opens it as a tab at the top of GEX instead of a window over the blueprint").clicked() {
                    st.open_in_tab(res, None);
                    ui.close();
                }
                if !playing && ui.button("Detach").tip("Remove from this object (the file stays)").clicked() {
                    detach = Some(i);
                    ui.close();
                }
                copy_path_button(ui, res);
                ui.separator();
                if ui.button("Rename…").tip("Gives it a new name. Blueprints that use it are updated.").clicked() {
                    let name = res.rsplit('/').next().unwrap_or_default().to_string();
                    set_dialog(ui.ctx(), AssetDialog::Rename(res.clone(), name));
                    ui.close();
                }
                if ui.button("Show in file manager").tip("Opens the folder it's in.").clicked() {
                    if let Some(p) = st.project.res_to_path(res) {
                        crate::files::reveal(&p);
                    }
                    ui.close();
                }
                if !playing {
                    ui.separator();
                    if ui.button(RichText::new("Delete").color(theme::bad())).tip("Takes it off every object that has it and moves the file to the project's hidden .trash folder").clicked() {
                        set_dialog(ui.ctx(), AssetDialog::Delete(res.clone()));
                        ui.close();
                    }
                }
            });
            if !playing && ui.small_button("Detach").tip("Remove from this object (the file stays). Right-click the name for more").clicked() {
                detach = Some(i);
            }
        });
    }
    if let Some(i) = detach {
        st.will_change("detach");
        st.tree.objects[id].scripts.remove(i);
    }
    if playing {
        return;
    }
    ui.horizontal(|ui| {
        crate::docs::menu(ui, "New script", |ui| {
            crate::theme::fade_in(ui);
            for neo in script_kinds() {
                if ui.button(if neo { "neoScript…" } else { "JLB script…" }).tip(script_kind_tip(neo)).clicked() {
                    set_dialog(ui.ctx(), AssetDialog::NewScript(id, neo, st.new_script_suggestion(id, neo)));
                    ui.close();
                }
            }
        });
        crate::docs::menu(ui, "Attach", |ui| { crate::theme::fade_in(ui);
            let all: Vec<String> = script_files(st).into_iter().filter(|s| !scripts.contains(s)).collect();
            if all.is_empty() {
                ui.label(RichText::new("No other scripts in the project.").color(theme::text_dim()));
            }
            for s in all {
                if ui.button(s.trim_start_matches("res://")).clicked() {
                    st.will_change("attach");
                    st.tree.objects[id].scripts.push(s);
                    ui.close();
                }
            }
        });
    });
}

/// Every file with this extension under a folder (res:// paths).
/// The kinds of script to offer, the default (GEX settings → Editor) first: true is a neoScript.
pub fn script_kinds() -> [bool; 2] {
    let neo = crate::view_tools::prefs().neo_scripts;
    [neo, !neo]
}

pub fn script_kind_tip(neo: bool) -> &'static str {
    if neo {
        "A script made of rows: when something happens, check conditions, do actions. Picked from lists, no typing needed."
    } else {
        "A script typed in JLB."
    }
}

/// Every script in the project (typed .jlb and neoScripts), sorted.
pub fn script_files(st: &EditorState) -> Vec<String> {
    let mut v = list_files(st, "res://", "jlb");
    v.extend(list_files(st, "res://", "neo"));
    v.sort();
    v
}

pub fn list_files(st: &EditorState, dir: &str, ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_string()];
    while let Some(d) = stack.pop() {
        for e in st.vfs.list(&d) {
            if e.is_dir {
                stack.push(e.path);
            } else if e.name.to_ascii_lowercase().ends_with(&format!(".{}", ext)) {
                out.push(e.path);
            }
        }
    }
    out.sort();
    out
}

/// The + Instance menu: the project's blueprints by name, in their folders (which open and
/// close as in Assets); the one being edited isn't there (a blueprint can't hold itself).
/// Ready-made objects (prefabs.rs) at the top of "+ Instance".
pub(crate) fn prefab_menu(ui: &mut egui::Ui, st: &mut EditorState) {
    let two_d = st.tree.root.map(|r| st.tree.objects[r].kind.is_2d()).unwrap_or(true);
    let more = crate::view_tools::prefs().more_prefabs;
    let mut group = "";
    for p in crate::prefabs::offered(two_d, more) {
        if p.group != group {
            group = p.group;
            ui.label(RichText::new(format!("Prefabs: {}", group.to_lowercase())).small().color(theme::text_dim()));
        }
        if ui.button(p.name).tip(format!("{} Its blueprint and script go in the project's prefabs folder (yours to change).", p.help)).clicked() {
            match crate::prefabs::install(&mut st.project, p) {
                Ok(res) => {
                    st.instance_blueprint(&res);
                }
                Err(e) => st.log(LogKind::Error, format!("couldn't add the prefab: {}", e)),
            }
            ui.close_kind(egui::UiKind::Menu);
        }
    }
    if !more {
        ui.label(RichText::new("More prefabs (coins, chests, platforms, enemies...): GEX settings → Editor").small().color(theme::text_dim()));
    }
    ui.separator();
}

pub(crate) fn instance_menu(ui: &mut egui::Ui, st: &mut EditorState) {
    prefab_menu(ui, st);
    let files = project_files(ui, st);
    let open = st.blueprint_res.clone();
    // (Blueprints made object types are in + Object instead.)
    let blueprints: Vec<&str> = files.iter().filter(|(p, d)| !d && p.ends_with(".jblueprint") && Some(p) != open.as_ref() && !crate::panels::is_object_type(st, p)).map(|(p, _)| p.as_str()).collect();
    if blueprints.is_empty() {
        ui.label(RichText::new("No other blueprints yet").color(theme::text_dim()));
        return;
    }
    // Folders with a blueprint somewhere in them.
    let dirs: Vec<&str> = files.iter().filter(|(p, d)| *d && blueprints.iter().any(|b| b.starts_with(&format!("{}/", p)))).map(|(p, _)| p.as_str()).collect();
    ui.set_min_width(180.0);
    egui::ScrollArea::vertical().max_height(420.0).min_scrolled_height(420.0).show(ui, |ui| instance_level(ui, st, "res://", &dirs, &blueprints));
}

pub(crate) fn instance_level(ui: &mut egui::Ui, st: &mut EditorState, dir: &str, dirs: &[&str], blueprints: &[&str]) {
    for d in dirs.iter().filter(|d| parent_dir(d) == dir) {
        let name = d.rsplit('/').next().unwrap_or(d);
        let id = egui::Id::new(("instance menu folder", *d));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
        let r = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
                crate::icons::row(ui, st, &crate::icons::Icon::Silk("folder".into()), RichText::new(name), false)
            })
            .inner;
        if r.clicked() {
            state.toggle(ui);
        }
        state.show_body_indented(&r, ui, |ui| instance_level(ui, st, d, dirs, blueprints));
    }
    for b in blueprints.iter().filter(|b| parent_dir(b) == dir) {
        let r = crate::icons::row(ui, st, &crate::icons::blueprint(st, b), RichText::new(crate::files::blueprint_name(b)), false).tip(*b);
        if r.clicked() {
            st.instance_blueprint(b);
            // (The menu, not the folder it's in.)
            ui.close_kind(egui::UiKind::Menu);
        }
    }
}

/// A blueprint dragged from Assets and let go over `rect` (shown while it's over it): its path.
pub fn blueprint_drop(ui: &egui::Ui, rect: egui::Rect) -> Option<String> {
    let p = egui::DragAndDrop::payload::<AssetPath>(ui.ctx()).filter(|p| p.0.starts_with("res://") && p.0.ends_with(".jblueprint"))?;
    let over = ui.input(|i| i.pointer.latest_pos()).is_some_and(|at| rect.contains(at));
    if !over {
        return None;
    }
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
    if ui.input(|i| i.pointer.any_released()) {
        egui::DragAndDrop::clear_payload(ui.ctx());
        return Some(p.0.clone());
    }
    None
}
