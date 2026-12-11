//! The Blueprint panel: the tree of objects.

use super::*;

// ---------------------------------------------------------------- hierarchy

pub fn hierarchy(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:instances");
    let playing = st.playing.is_some();
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!playing, |ui| {
            crate::docs::menu(ui, "+ Object", |ui| add_object_menu(ui, st));
            crate::docs::menu_stays_open(ui, "+ Instance", |ui| {
                crate::theme::fade_in(ui);
                instance_menu(ui, st);
            });
        });
        if playing {
            ui.label(RichText::new("live").color(theme::good()));
        }
    });
    ui.separator();
    // A blueprint dragged here from Assets is placed in this one.
    let area = ui.available_rect_before_wrap();
    if !playing {
        if let Some(res) = blueprint_drop(ui, area) {
            st.instance_blueprint(&res);
        }
    }
    let Some(root) = st.view_tree().root else {
        ui.label("empty blueprint");
        return;
    };
    let mut action: Option<Action> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // (The tree is read where it is: no copy of it every frame.)
        let st: &EditorState = st;
        object_row(ui, st, st.view_tree(), root, &mut action, playing);
    });
    match action {
        Some(Action::Select(id)) => st.select(Some(id)),
        Some(Action::Toggle(id)) => st.toggle_select(id),
        Some(Action::StartRename(id)) if !playing => {
            st.select(Some(id));
            st.renaming = Some(id);
        }
        Some(Action::Rename(id, name)) => {
            st.renaming = None;
            if let Some(name) = name {
                st.rename_object(id, &name);
            }
        }
        Some(Action::Copy(id, cut)) => {
            if !st.is_selected(id) {
                st.select(Some(id));
            }
            if let Some(t) = st.copy_selected() {
                ui.ctx().copy_text(t);
                if cut && !playing {
                    st.delete_selected();
                }
            }
        }
        Some(Action::Paste(id)) if !playing => {
            st.select(Some(id));
            let t = st.clipboard.clone();
            if st.paste_text(&t) {
                st.status = "pasted".into();
            }
        }
        Some(Action::Reparent(id, to, at)) if !playing => {
            // Everything selected moves along when the dragged row is one of them.
            let mut moving: Vec<ObjectId> = if st.is_selected(id) { st.selected_roots() } else { vec![id] };
            moving.retain(|m| *m != to && !st.tree.is_ancestor(*m, to));
            if moving.iter().any(|m| st.tree.objects[*m].from_instance) {
                st.status = "objects inside an instanced blueprint can't be moved out of it".into();
            } else if !moving.is_empty() {
                st.will_change("move");
                st.move_objects(&moving, to, at);
            }
        }
        Some(Action::Delete(id)) if !playing => {
            if !st.is_selected(id) {
                st.select(Some(id));
            }
            st.delete_selected();
        }
        Some(Action::SaveBranch(id)) if !playing => {
            st.save_branch_as_blueprint(id);
        }
        Some(Action::MakeLocal(id)) if !playing => st.make_local(id),
        Some(Action::OpenBlueprint(res)) if !playing => st.open_blueprint(&res),
        Some(Action::Duplicate(id)) if !playing => {
            if !st.is_selected(id) {
                st.select(Some(id));
            }
            st.duplicate_selected();
        }
        Some(Action::Color(id, c)) if !playing => {
            st.will_change("color");
            match c {
                Some(c) => st.tree.objects[id].props.insert(COLOR_PROP.into(), Variant::Text(c)),
                None => st.tree.objects[id].props.remove(COLOR_PROP),
            };
        }
        Some(Action::Move(id, up)) if !playing => {
            if let Some(p) = st.tree.objects[id].parent {
                let kids = &st.tree.objects[p].children;
                let i = kids.iter().position(|c| *c == id).unwrap();
                let j = if up { i.checked_sub(1) } else { (i + 1 < kids.len()).then_some(i + 1) };
                if let Some(j) = j {
                    st.will_change("order");
                    st.tree.objects[p].children.swap(i, j);
                }
            }
        }
        Some(Action::AddChild(id, pick)) if !playing => {
            add_picked(st, pick, Some(id));
        }
        _ => {}
    }
}

/// The property an object's highlight color in the Blueprint panel is kept in (only for looks).
pub const COLOR_PROP: &str = "editor_color";

pub(crate) enum Action {
    Select(ObjectId),
    StartRename(ObjectId),
    /// Renaming done: the new name, or None (cancelled).
    Rename(ObjectId, Option<String>),
    /// Copy (true: cut).
    Copy(ObjectId, bool),
    Paste(ObjectId),
    Toggle(ObjectId),
    /// Moves an object (with the rest of the selection) under another, at a place among its
    /// children (None: last).
    Reparent(ObjectId, ObjectId, Option<usize>),
    Delete(ObjectId),
    Duplicate(ObjectId),
    Move(ObjectId, bool),
    AddChild(ObjectId, ObjectPick),
    SaveBranch(ObjectId),
    MakeLocal(ObjectId),
    OpenBlueprint(String),
    Color(ObjectId, Option<String>),
}

pub(crate) fn object_row(ui: &mut egui::Ui, st: &EditorState, tree: &gex_core::BlueprintTree, id: ObjectId, action: &mut Option<Action>, playing: bool) {
    let n = &tree.objects[id];
    let selected = st.is_selected(id);
    let label = n.name.clone();
    let icon = crate::icons::object(tree, id);
    let color = if n.from_instance { theme::text_dim() } else if !n.visible { Color32::from_gray(110) } else { theme::text() };
    let draw_label = |ui: &mut egui::Ui, action: &mut Option<Action>| {
        // Being renamed (F2, double-click): a box to type the name in. Enter keeps it, Esc
        // (or clicking elsewhere without changing it) doesn't.
        if st.renaming == Some(id) && !playing {
            let mem = egui::Id::new(("renaming", id));
            let mut text: String = ui.data(|d| d.get_temp(mem)).unwrap_or_else(|| label.clone());
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0));
            // Focused until it has been once (the click that started it may take a frame to settle).
            let had = ui.data(|d| d.get_temp::<bool>(mem.with("focused"))).is_some();
            if r.has_focus() {
                if !had {
                    ui.data_mut(|d| d.insert_temp(mem.with("focused"), true));
                    // Everything selected, to type the new name straight over it.
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
                        state.store(ui.ctx(), r.id);
                    }
                }
            } else if !had {
                r.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(mem, text.clone()));
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if (had && !r.has_focus()) || esc {
                ui.data_mut(|d| {
                    d.remove::<String>(mem);
                    d.remove::<bool>(mem.with("focused"));
                });
                *action = Some(Action::Rename(id, (!esc).then_some(text)));
            }
            return;
        }
        let tint = std::iter::successors(Some(id), |i| tree.objects[*i].parent).find_map(|i| theme::hex(tree.objects[i].text(COLOR_PROP)));
        let r = theme::tinted(ui, tint, |ui| crate::icons::row(ui, st, &icon, RichText::new(&label).color(color), selected));
        crate::docs::mark(ui, r.rect, format!("object:{}", n.kind.name()));
        // Small marks after the name: it has scripts, it's an instance of a blueprint.
        for (on, mark, tip) in [(!n.scripts.is_empty(), "script", "Has a script"), (n.instance_of.is_some() && !n.from_instance, "link", "An instance of a blueprint")] {
            if on {
                let (mr, m) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), egui::Sense::hover());
                crate::icons::paint(ui, st, &crate::icons::Icon::Silk(mark.into()), egui::Rect::from_center_size(mr.center(), egui::vec2(12.0, 12.0)));
                m.tip(tip);
            }
        }
        if r.clicked() {
            *action = Some(if ui.input(|i| i.modifiers.command) { Action::Toggle(id) } else { Action::Select(id) });
        }
        if r.double_clicked() && !playing && !n.from_instance {
            *action = Some(Action::StartRename(id));
        }
        // Right-clicking something not selected selects it (its menu acts on it, and Properties
        // shows it).
        if r.secondary_clicked() && !selected {
            *action = Some(Action::Select(id));
        }
        if !playing {
            r.dnd_set_drag_payload(id);
            // Dropped on the top or bottom edge of a row: before or after it, among its
            // siblings; on the middle: inside it, last.
            let zone = |y: f32| {
                let h = r.rect.height();
                match n.parent {
                    Some(_) if y < r.rect.top() + h * 0.28 => -1,
                    Some(_) if y > r.rect.bottom() - h * 0.28 => 1,
                    _ => 0,
                }
            };
            let pointer_y = ui.input(|i| i.pointer.interact_pos().map(|p| p.y));
            if let (Some(from), Some(y)) = (r.dnd_release_payload::<ObjectId>(), pointer_y) {
                if *from != id {
                    let here = n.parent.and_then(|p| tree.objects[p].children.iter().position(|c| *c == id));
                    *action = Some(match (zone(y), n.parent, here) {
                        (z, Some(p), Some(i)) if z != 0 => Action::Reparent(*from, p, Some(if z < 0 { i } else { i + 1 })),
                        _ => Action::Reparent(*from, id, None),
                    });
                }
            }
            if let (Some(_), Some(y)) = (r.dnd_hover_payload::<ObjectId>(), pointer_y) {
                let stroke = egui::Stroke::new(2.0, theme::accent());
                let x = r.rect.x_range();
                match zone(y) {
                    -1 => {
                        ui.painter().hline(x, r.rect.top(), stroke);
                    }
                    1 => {
                        ui.painter().hline(x, r.rect.bottom(), stroke);
                    }
                    _ => {
                        ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
                    }
                }
            }
        }
        let tip = match &n.instance_of {
            Some(p) => format!("{} — instance of {}", n.kind.name(), p),
            None => n.kind.name().to_string(),
        };
        let r = r.tip(tip);
        r.context_menu(|ui| { crate::theme::fade_in(ui);
            if let Some(Some(pick)) = crate::docs::menu(ui, "Add child", |ui| object_menu(ui, st)).inner {
                *action = Some(Action::AddChild(id, pick));
            }
            ui.separator();
            if !n.from_instance && theme::menu_item(ui, "Rename", &crate::shortcuts::label("bp.rename")).clicked() {
                *action = Some(Action::StartRename(id));
                ui.close();
            }
            if theme::menu_item(ui, "Cut", "Ctrl+X").tip("Copies it (with what's inside) and removes it.").clicked() {
                *action = Some(Action::Copy(id, true));
                ui.close();
            }
            if theme::menu_item(ui, "Copy", "Ctrl+C").tip("Copies it (with what's inside), to paste here or in another blueprint.").clicked() {
                *action = Some(Action::Copy(id, false));
                ui.close();
            }
            if ui.add_enabled_ui(!st.clipboard.is_empty(), |ui| theme::menu_item(ui, "Paste", "Ctrl+V")).inner.tip("Puts the copied objects in next to it.").clicked() {
                *action = Some(Action::Paste(id));
                ui.close();
            }
            if theme::menu_item(ui, "Duplicate", &crate::shortcuts::label("bp.duplicate")).tip("Makes a copy of the selected objects next to them.").clicked() {
                *action = Some(Action::Duplicate(id));
                ui.close();
            }
            ui.separator();
            if !n.from_instance && n.instance_of.is_none() && ui.button("Save branch as blueprint").tip("make this object and its children a reusable .jblueprint").clicked() {
                *action = Some(Action::SaveBranch(id));
                ui.close();
            }
            if let Some(p) = &n.instance_of {
                if ui.button("Open its blueprint").tip("Opens the blueprint file this instance comes from.").clicked() {
                    *action = Some(Action::OpenBlueprint(p.clone()));
                    ui.close();
                }
                if !n.from_instance && ui.button("Make local").tip("stop following the blueprint file: its objects become this blueprint's own").clicked() {
                    *action = Some(Action::MakeLocal(id));
                    ui.close();
                }
            }
            if !n.from_instance {
                if let Some(c) = theme::color_menu(ui) {
                    *action = Some(Action::Color(id, c));
                }
            }
            ui.separator();
            if ui.button("Move up").tip("Moves it earlier among its siblings (drawn earlier, so behind).").clicked() {
                *action = Some(Action::Move(id, true));
                ui.close();
            }
            if ui.button("Move down").tip("Moves it later among its siblings (drawn later, so in front).").clicked() {
                *action = Some(Action::Move(id, false));
                ui.close();
            }
            ui.separator();
            if ui.add(egui::Button::new(RichText::new("Delete").color(theme::bad())).shortcut_text(RichText::new("Del").color(theme::text_dim()))).clicked() {
                *action = Some(Action::Delete(id));
                ui.close();
            }
        });
    };
    if n.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            draw_label(ui, action);
        });
    } else {
        let cid = ui.make_persistent_id(("tree", id));
        // An instance starts folded: what's inside it is its blueprint's business.
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), cid, n.instance_of.is_none())
            .show_header(ui, |ui| draw_label(ui, action))
            .body(|ui| {
                for c in &n.children {
                    object_row(ui, st, tree, *c, action, playing);
                }
            });
    }
}
