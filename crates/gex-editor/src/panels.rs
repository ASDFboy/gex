//! Hierarchy, inspector, events, assets and console panels.

use crate::docs::Tip as _;
use eframe::egui::{self, Color32, RichText};
use gex_core::object::ALL_KINDS;
use gex_core::{ObjectId, ObjectKind, Variant};
use gex_script::LogKind;

use crate::state::EditorState;
use crate::theme;

pub fn add_object_menu(ui: &mut egui::Ui, st: &mut EditorState) {
    add_object_menu_under(ui, st, None);
}

/// What the + Object menu picked.
#[derive(Clone, Copy)]
pub enum ObjectPick {
    Kind(ObjectKind),
    /// A Mesh3D set up as ground from a heightmap.
    Terrain,
}

/// Adds what the + Object menu picked under `parent` (None: where + Object puts things).
pub fn add_picked(st: &mut EditorState, pick: ObjectPick, parent: Option<ObjectId>) -> ObjectId {
    let kind = match pick {
        ObjectPick::Kind(k) => k,
        ObjectPick::Terrain => ObjectKind::Mesh3D,
    };
    let id = match parent {
        Some(p) => st.add_child(Some(p), kind),
        None => st.add_object(kind),
    };
    if let ObjectPick::Terrain = pick {
        let n = &mut st.tree.objects[id];
        n.name = "Terrain".into();
        n.transform.scale = gex_core::glam::Vec3::new(50.0, 5.0, 50.0);
        n.props.insert("mesh".into(), Variant::Text("terrain".into()));
        n.props.insert("collision".into(), Variant::Bool(true));
        n.props.insert("uv_scale_x".into(), Variant::Num(10.0));
        n.props.insert("uv_scale_y".into(), Variant::Num(10.0));
    }
    id
}

pub fn add_object_menu_under(ui: &mut egui::Ui, st: &mut EditorState, parent: Option<ObjectId>) {
    if let Some(p) = object_menu(ui, st) {
        add_picked(st, p, parent);
    }
}

/// The + Object menu: kinds of objects in columns (General, 2D, UI, 3D). Gives the one
/// clicked.
pub fn object_menu(ui: &mut egui::Ui, st: &EditorState) -> Option<ObjectPick> {
    let groups: [(&str, fn(ObjectKind) -> bool); 4] = [
        ("General", |k| !k.is_2d() && !k.is_3d() && !k.is_ui()),
        ("2D", |k| k.is_2d()),
        ("UI (screen space)", |k| k.is_ui()),
        ("3D", |k| k.is_3d()),
    ];
    // A 2D blueprint offers no 3D objects, and the other way round.
    let root = st.tree.root.map(|r| st.tree.objects[r].kind);
    let skip = match root {
        Some(k) if k.is_2d() => "3D",
        Some(k) if k.is_3d() => "2D",
        _ => "",
    };
    theme::fade_in(ui);
    let mut out = None;
    // One column per kind of object.
    ui.horizontal_top(|ui| {
        for (i, (title, f)) in groups.iter().filter(|g| g.0 != skip).enumerate() {
            if i > 0 {
                ui.separator();
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(*title).color(theme::text_dim()));
                for k in ALL_KINDS.iter().filter(|k| f(**k)) {
                    if object_button(ui, st, *k).clicked() {
                        out = Some(ObjectPick::Kind(*k));
                        ui.close();
                    }
                }
                if *title == "3D" {
                    let r = crate::icons::row(ui, st, &crate::icons::Icon::Silk(crate::icons::kind(ObjectKind::Mesh3D).into()), RichText::new("Terrain"), false);
                    if r.on_hover_text("A Mesh3D whose mesh is terrain: ground shaped by a heightmap picture (white highest). Set its heightmap and texture in the inspector; its scale is its size (y: the tallest hill).").clicked() {
                        out = Some(ObjectPick::Terrain);
                        ui.close();
                    }
                }
            });
        }
    });
    out
}

/// A menu row for a kind of object: its icon and name.
fn object_button(ui: &mut egui::Ui, st: &EditorState, k: ObjectKind) -> egui::Response {
    let r = crate::icons::row(ui, st, &crate::icons::Icon::Silk(crate::icons::kind(k).into()), RichText::new(k.name()), false);
    crate::docs::on(r, ui, format!("object:{}", k.name()))
}

/// The $variables a script declares (from the open editor, or the file read twice a second).
fn script_vars_of(ui: &egui::Ui, st: &EditorState, res: &str) -> Vec<String> {
    if st.scripts.contains_key(res) {
        return gex_core::object::script_vars(&st.script_jlb(res));
    }
    let id = egui::Id::new(("script vars", res));
    let now = ui.input(|i| i.time);
    if let Some((t, v)) = ui.data(|d| d.get_temp::<(f64, Vec<String>)>(id)) {
        if now - t < 0.5 {
            return v;
        }
    }
    let v = st.project.read_text(res).map(|t| gex_core::object::script_vars(&gex_core::neo::source(res, t))).unwrap_or_default();
    ui.data_mut(|d| d.insert_temp(id, (now, v.clone())));
    v
}

/// Picking a tile to paint with, from the TileMap2D's tileset image.
fn tile_palette(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId) {
    let n = &st.tree.objects[id];
    let path = n.text("tileset").to_string();
    let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
    ui.horizontal(|ui| {
        let painting = st.tile_brush.is_some();
        if ui.selectable_label(painting, "Paint tiles").tip("LMB paints in the blueprint view, Shift+LMB erases").clicked() {
            st.tile_brush = if painting { None } else { Some(0) };
        }
        if ui.selectable_label(st.tile_brush == Some(-1), "Eraser").clicked() {
            st.tile_brush = Some(-1);
        }
    });
    if path.is_empty() {
        ui.label(RichText::new("Set a tileset image to pick tiles from.").color(theme::text_dim()));
        return;
    }
    let tex = st.ui_texture(ui.ctx(), &path);
    let size = tex.size_vec2();
    let cols = (size.x / tw).floor().max(1.0) as i32;
    let rows = (size.y / th).floor().max(1.0) as i32;
    let scale = (ui.available_width() / size.x).min(3.0).max(0.25);
    let (rect, resp) = ui.allocate_exact_size(size * scale, egui::Sense::click());
    ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    for c in 0..=cols {
        let x = rect.min.x + c as f32 * tw * scale;
        ui.painter().line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.min.y + rows as f32 * th * scale)], egui::Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    for r in 0..=rows {
        let y = rect.min.y + r as f32 * th * scale;
        ui.painter().line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.min.x + cols as f32 * tw * scale, y)], egui::Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    if let Some(b) = st.tile_brush.filter(|b| *b >= 0) {
        let (c, r) = ((b % cols) as f32, (b / cols) as f32);
        let r0 = egui::Rect::from_min_size(rect.min + egui::vec2(c * tw * scale, r * th * scale), egui::vec2(tw * scale, th * scale));
        ui.painter().rect_stroke(r0, 0.0, egui::Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
    }
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
        let local = (p - rect.min) / scale;
        let (c, r) = ((local.x / tw).floor() as i32, (local.y / th).floor() as i32);
        if c < cols && r < rows {
            st.tile_brush = Some(r * cols + c);
        }
    }
    ui.label(RichText::new(format!("tile {}", st.tile_brush.unwrap_or(-1))).small().color(theme::text_dim()));
}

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
    let tree = st.view_tree().clone();
    // A blueprint dragged here from Assets is placed in this one.
    let area = ui.available_rect_before_wrap();
    if !playing {
        if let Some(res) = blueprint_drop(ui, area) {
            st.instance_blueprint(&res);
        }
    }
    let Some(root) = tree.root else {
        ui.label("empty blueprint");
        return;
    };
    let mut action: Option<Action> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        object_row(ui, st, &tree, root, &mut action, playing);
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
        Some(Action::Reparent(id, to)) if !playing => {
            if st.tree.objects[id].from_instance {
                st.status = "objects inside an instanced blueprint can't be moved out of it".into();
            } else {
                st.will_change("move");
                // Keep where it is in the world.
                let world = st.tree.global_matrix(id);
                if st.tree.reparent(id, to, None) {
                    let local = st.tree.global_matrix(to).inverse() * world;
                    let (s2, r, t) = local.to_scale_rotation_translation();
                    let (ry, rx, rz) = r.to_euler(gex_core::glam::EulerRot::YXZ);
                    let tr = &mut st.tree.objects[id].transform;
                    tr.position = t;
                    tr.scale = s2;
                    tr.rotation = gex_core::glam::Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
                }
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

enum Action {
    Select(ObjectId),
    StartRename(ObjectId),
    /// Renaming done: the new name, or None (cancelled).
    Rename(ObjectId, Option<String>),
    /// Copy (true: cut).
    Copy(ObjectId, bool),
    Paste(ObjectId),
    Toggle(ObjectId),
    Reparent(ObjectId, ObjectId),
    Delete(ObjectId),
    Duplicate(ObjectId),
    Move(ObjectId, bool),
    AddChild(ObjectId, ObjectPick),
    SaveBranch(ObjectId),
    MakeLocal(ObjectId),
    OpenBlueprint(String),
    Color(ObjectId, Option<String>),
}

fn object_row(ui: &mut egui::Ui, st: &EditorState, tree: &gex_core::BlueprintTree, id: ObjectId, action: &mut Option<Action>, playing: bool) {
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
            if let Some(from) = r.dnd_release_payload::<ObjectId>() {
                if *from != id {
                    *action = Some(Action::Reparent(*from, id));
                }
            }
            if r.dnd_hover_payload::<ObjectId>().is_some() {
                ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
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
            if !n.from_instance && theme::menu_item(ui, "Rename", "F2").clicked() {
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
            if theme::menu_item(ui, "Duplicate", "Ctrl+D").tip("Makes a copy of the selected objects next to them.").clicked() {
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

// ---------------------------------------------------------------- inspector

/// A number as people write it: up to 3 decimals, no trailing zeros ("320", "0.5", "1.25").
pub fn num_text(n: f64) -> String {
    let s = format!("{:.3}", n);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

fn fmt(n: f64, _: std::ops::RangeInclusive<usize>) -> String {
    num_text(n)
}

/// A built-in property's name as words: border_color → "Border color" (UV, FPS... stay capitals).
pub fn prop_label(k: &str) -> String {
    let words: Vec<String> = k
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| match w {
            "uv" | "fps" | "fov" | "ui" | "hl2" => w.to_ascii_uppercase(),
            _ => w.to_string(),
        })
        .collect();
    let mut s = words.join(" ");
    if let Some(c) = s.get(0..1) {
        if c.chars().all(|c| c.is_ascii_lowercase()) {
            s.replace_range(0..1, &c.to_ascii_uppercase());
        }
    }
    s
}

fn transform_ui(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId) {
    let kind = st.tree.objects[id].kind;
    let mut t = st.tree.objects[id].transform;
    let before = t;
    let drag = |ui: &mut egui::Ui, v: &mut f32, speed: f64, label: &str| {
        let d = egui::DragValue::new(v).speed(speed).max_decimals(3).custom_formatter(fmt);
        // Degrees: "45°"; the rest: "x 12".
        ui.add(if label == "°" { d.suffix("°") } else { d.prefix(label) });
    };
    egui::Grid::new("xform").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let flat = kind.is_2d();
        // Menus and buttons are placed by x and y only (their size is their width and height).
        let origin_tip = "The origin: the point of the object (in its own pixels or metres) that sits at its position, and that it turns and scales around. What it draws and its shape move by it; what's inside it doesn't. Scripts: self.origin_x, origin_y, origin_z.";
        if kind.is_ui() {
            ui.label("Position");
            ui.horizontal(|ui| {
                drag(ui, &mut t.position.x, 1.0, "x ");
                drag(ui, &mut t.position.y, 1.0, "y ");
            });
            ui.end_row();
            ui.label("Origin").tip(origin_tip);
            ui.horizontal(|ui| {
                drag(ui, &mut t.origin.x, 1.0, "x ");
                drag(ui, &mut t.origin.y, 1.0, "y ");
            });
            ui.end_row();
            return;
        }
        let speed = if flat { 1.0 } else { 0.05 };
        ui.label("Position");
        ui.horizontal(|ui| {
            drag(ui, &mut t.position.x, speed, "x ");
            drag(ui, &mut t.position.y, speed, "y ");
            // In 2D, z is the drawing order: higher draws on top.
            drag(ui, &mut t.position.z, speed, "z ");
        });
        ui.end_row();
        ui.label("Rotation");
        ui.horizontal(|ui| {
            if flat {
                drag(ui, &mut t.rotation.z, 1.0, "°");
            } else {
                drag(ui, &mut t.rotation.x, 1.0, "x ");
                drag(ui, &mut t.rotation.y, 1.0, "y ");
                drag(ui, &mut t.rotation.z, 1.0, "z ");
            }
        });
        ui.end_row();
        ui.label("Scale");
        ui.horizontal(|ui| {
            drag(ui, &mut t.scale.x, 0.01, "x ");
            drag(ui, &mut t.scale.y, 0.01, "y ");
            if !flat {
                drag(ui, &mut t.scale.z, 0.01, "z ");
            }
        });
        ui.end_row();
        ui.label("Origin").tip(origin_tip);
        ui.horizontal(|ui| {
            drag(ui, &mut t.origin.x, speed, "x ");
            drag(ui, &mut t.origin.y, speed, "y ");
            drag(ui, &mut t.origin.z, speed, "z ");
        });
        ui.end_row();
    });
    if t != before {
        st.will_change(&format!("xform {:?}", id));
        st.tree.objects[id].transform = t;
    }
}

/// Edits a property value; true when it changed.
/// A built-in property's editor: a list for choices, a slider for numbers with a range,
/// otherwise the plain editor for its type.
fn prop_ui(ui: &mut egui::Ui, v: &mut Variant, key: &str, info: &gex_core::props::PropInfo) -> bool {
    // A mesh is a built-in shape or a model file: a list of shapes, and a field that takes a
    // typed path or a model dropped from the assets (yours or a mounted game's).
    if let (true, Variant::Text(cur)) = (key == "mesh", &mut *v) {
        let mut changed = false;
        // Anything that isn't a shape's name is a model path (maybe still being typed).
        let model = !info.choices.contains(&cur.as_str());
        ui.horizontal(|ui| {
            let combo = egui::ComboBox::from_id_salt(("choice", key)).width(70.0).selected_text(if model { "model" } else { cur.as_str() }).show_ui(ui, |ui| {
                for c in info.choices {
                    if ui.selectable_label(cur == c, *c).clicked() && cur != c {
                        *cur = c.to_string();
                        changed = true;
                    }
                }
            });
            let mut path = if model { cur.clone() } else { String::new() };
            let field = ui.add(egui::TextEdit::singleline(&mut path).hint_text("or drop a model here").desired_width(f32::INFINITY));
            if field.changed() {
                *cur = if path.is_empty() { "cube".into() } else { path };
                changed = true;
            }
            for r in [&combo.response, &field] {
                if r.dnd_hover_payload::<AssetPath>().is_some_and(|p| gex_assets::model::is_model(&p.0)) {
                    ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
                }
                if let Some(p) = r.dnd_release_payload::<AssetPath>().filter(|p| gex_assets::model::is_model(&p.0)) {
                    *cur = p.0.clone();
                    changed = true;
                }
            }
        });
        return changed;
    }
    if !info.choices.is_empty() {
        if let Variant::Text(cur) = v {
            let mut changed = false;
            egui::ComboBox::from_id_salt(("choice", key)).selected_text(cur.as_str()).show_ui(ui, |ui| {
                for c in info.choices {
                    if ui.selectable_label(cur == c, *c).clicked() && cur != c {
                        *cur = c.to_string();
                        changed = true;
                    }
                }
            });
            return changed;
        }
    }
    if let (Some((lo, hi)), Variant::Num(n)) = (info.range, &mut *v) {
        return ui.add(egui::Slider::new(n, lo..=hi).clamping(egui::SliderClamping::Never).max_decimals(3).custom_formatter(fmt)).changed();
    }
    variant_ui(ui, v, key)
}

pub fn variant_ui(ui: &mut egui::Ui, v: &mut Variant, key: &str) -> bool {
    match v {
        Variant::Null => {
            ui.label(RichText::new("NULL").color(theme::text_dim()));
            false
        }
        Variant::Bool(b) => ui.checkbox(b, "").changed(),
        Variant::Num(n) => ui.add(egui::DragValue::new(n).speed(if key == "zoom" || key == "energy" { 0.01 } else { 0.5 }).max_decimals(3).custom_formatter(fmt)).changed(),
        Variant::Text(s) if key == "tiles" || key == "animations" || key == "text" && s.contains('\n') => {
            ui.add(egui::TextEdit::multiline(s).code_editor().desired_rows(3).desired_width(f32::INFINITY)).changed()
        }
        Variant::Text(s) => ui.add(egui::TextEdit::singleline(s).desired_width(f32::INFINITY)).changed(),
        Variant::Res(s) => {
            let r = ui.add(egui::TextEdit::singleline(s).hint_text("drop an asset here").desired_width(f32::INFINITY));
            let mut changed = r.changed();
            if let Some(p) = r.dnd_release_payload::<AssetPath>() {
                *s = p.0.clone();
                changed = true;
            }
            changed
        }
        Variant::Color(c) => {
            let mut c32 = Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8);
            let r = ui.horizontal(|ui| {
                let r = egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend);
                // An edge, so dark colors show against the panel, and the color as text.
                ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.0, Color32::from_gray(110)), egui::StrokeKind::Outside);
                let [rr, g, b, a] = c32.to_srgba_unmultiplied();
                let alpha = if a < 255 { format!(" {}%", (a as f32 / 2.55).round()) } else { String::new() };
                ui.label(RichText::new(format!("#{:02x}{:02x}{:02x}{}", rr, g, b, alpha)).small().color(theme::text_dim()));
                r
            }).inner;
            if r.changed() {
                let [rr, g, b, a] = c32.to_srgba_unmultiplied();
                *c = [rr as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0];
            }
            r.changed()
        }
        Variant::Vec2(p) => {
            let mut ch = false;
            ui.horizontal(|ui| {
                ch |= ui.add(egui::DragValue::new(&mut p[0]).prefix("x ").custom_formatter(fmt)).changed();
                ch |= ui.add(egui::DragValue::new(&mut p[1]).prefix("y ").custom_formatter(fmt)).changed();
            });
            ch
        }
        Variant::Vec3(p) => {
            let mut ch = false;
            ui.horizontal(|ui| {
                for (k, l) in ["x ", "y ", "z "].iter().enumerate() {
                    ch |= ui.add(egui::DragValue::new(&mut p[k]).prefix(*l).custom_formatter(fmt)).changed();
                }
            });
            ch
        }
        Variant::List(_) | Variant::Table(_) => {
            let salt = key.to_string();
            ui.vertical(|ui| crate::values::table_ui(ui, salt, v, &mut |ui, v, k| variant_ui(ui, v, k))).inner
        }
    }
}

/// A value as plain text (for read-only views).
fn show_variant(v: &Variant) -> String {
    let n = num_text;
    match v {
        Variant::Null => "NULL".into(),
        Variant::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Variant::Num(x) => n(*x),
        Variant::Text(s) | Variant::Res(s) => s.clone(),
        Variant::Color(c) => format!("#{:02x}{:02x}{:02x}{}", (c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, if c[3] < 0.999 { format!(" {}%", (c[3] * 100.0).round()) } else { String::new() }),
        Variant::Vec2(p) => format!("{}, {}", n(p[0]), n(p[1])),
        Variant::Vec3(p) => format!("{}, {}, {}", n(p[0]), n(p[1]), n(p[2])),
        Variant::List(l) => format!("list of {}", l.len()),
        Variant::Table(t) => format!("table of {}", t.len()),
    }
}

/// An asset dragged from the asset browser.
#[derive(Clone)]
pub struct AssetPath(pub String);

pub fn inspector(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:properties");
    let Some(id) = st.selected else {
        ui.label("Select an object to see its properties.");
        return;
    };
    if let Some(p) = &st.playing {
        // Live, read-only view of the running game.
        let Some(n) = p.tree.get(id) else {
            ui.label("This object isn't in the running game (it was destroyed).");
            return;
        };
        ui.label(RichText::new(&n.name).strong());
        ui.label(RichText::new("Live values from the running game").small().color(theme::good()));
        ui.separator();
        let t = n.transform;
        egui::Grid::new("live").num_columns(2).show(ui, |ui| {
            let v3 = |v: gex_core::glam::Vec3| format!("{}, {}, {}", num_text(v.x as f64), num_text(v.y as f64), num_text(v.z as f64));
            ui.label("Position");
            ui.label(v3(t.position));
            ui.end_row();
            ui.label("Rotation");
            ui.label(v3(t.rotation));
            ui.end_row();
            // The object's own look settings (editor_icon...) aren't shown.
            for (k, v) in n.props.iter().filter(|(k, _)| !k.starts_with("editor_")) {
                ui.label(prop_label(k)).tip(format!("In scripts: self.{}", k));
                ui.label(show_variant(v));
                ui.end_row();
            }
        });
        return;
    }
    if !st.tree.contains(id) {
        st.selected = st.tree.root;
        return;
    }
    let kind = st.tree.objects[id].kind;
    ui.horizontal(|ui| {
        // The object's icon; click to pick another.
        let icon = crate::icons::object(&st.tree, id);
        let (rect, r) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
        if r.hovered() {
            ui.painter().rect_filled(rect, 0.0, theme::gray_light());
        }
        crate::icons::paint(ui, st, &icon, rect.shrink(3.0));
        let r = crate::docs::on(r.tip("Icon: click to change"), ui, "ui:icon");
        let current = st.tree.objects[id].text(crate::icons::PROP).to_string();
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            theme::fade_in(ui);
            if let Some(pick) = crate::icons::picker(ui, st, &current) {
                st.will_change("icon");
                if pick.is_empty() {
                    st.tree.objects[id].props.remove(crate::icons::PROP);
                } else {
                    st.tree.objects[id].props.insert(crate::icons::PROP.into(), Variant::Text(pick));
                }
                ui.close();
            }
        });
        let mut name = st.tree.objects[id].name.clone();
        let renamable = !st.tree.objects[id].from_instance;
        if ui.add_enabled(renamable, egui::TextEdit::singleline(&mut name).desired_width(160.0)).named("Name", "The object's name: what shows in Instances and what scripts find it by, as in OBJECT(\"../Player\"). Names inside an instance belong to its blueprint.").changed() && !name.is_empty() && !name.contains('/') {
            st.will_change(&format!("name {:?}", id));
            st.tree.objects[id].name = name;
        }
        let mut vis = st.tree.objects[id].visible;
        if ui.checkbox(&mut vis, "Visible").tip("Whether it's drawn. Hiding an object hides everything inside it too. Scripts: self.visible.").changed() {
            st.will_change("visible");
            st.tree.objects[id].visible = vis;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(kind.name()).color(theme::text_dim()));
        ui.add_space(8.0);
        let mut keep = st.tree.objects[id].prop("persistent").is_some_and(|v| v.as_bool());
        if ui.checkbox(&mut keep, "Persistent").tip("Comes along when the game moves to another blueprint (CHANGE_BLUEPRINT), with everything inside it, like GameMaker's persistent: its scripts keep their variables and on_create doesn't run again. Scripts: self.persistent.").changed() {
            st.will_change("persistent");
            if keep {
                st.tree.objects[id].props.insert("persistent".into(), gex_core::Variant::Bool(true));
            } else {
                st.tree.objects[id].props.remove("persistent");
            }
        }
    });
    if let Some(p) = st.tree.objects[id].instance_of.clone() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Instance of {}", p.trim_start_matches("res://"))).color(theme::accent()));
            if ui.small_button("Open").clicked() {
                st.open_blueprint(&p);
            }
        });
    }
    if st.tree.objects[id].from_instance {
        ui.label(RichText::new("Inside an instanced blueprint: changes here are saved as overrides for this instance only.").small().color(theme::warn()));
    }
    let n_sel = st.selected_roots().len();
    if n_sel > 1 {
        ui.label(RichText::new(format!("{} objects selected (editing this one; drag in the view moves them all)", n_sel)).small().color(theme::accent()));
    }
    ui.separator();
    if kind == ObjectKind::Sprite2D && ui.button("Sprite sheet & animations…").tip("Cut the picture into frames and make named animations by clicking them, with a preview").clicked() {
        st.open_sprite = true;
    }
    if kind == ObjectKind::Animator && ui.button("Edit clips in the Timeline").tip("Opens the Timeline for this Animator: clips that change properties over time.").clicked() {
        st.open_timeline = true;
    }
    // Every section starts open; each object (and instance) remembers which ones were folded.
    let okey = inspector_key(st, id);
    let now = ui.input(|i| i.time);
    let dir = st.project.dir.clone();
    st.inspector_mem.for_project(&dir).tick(now);
    let defaults: Vec<&str> = kind.default_props().iter().map(|p| p.0).collect();
    // $variables its scripts declare: set here, for this instance.
    let mut vars: Vec<String> = Vec::new();
    for res in st.tree.objects[id].scripts.clone() {
        for v in script_vars_of(ui, st, &res) {
            if !vars.contains(&v) && !defaults.contains(&v.as_str()) {
                vars.push(v);
            }
        }
    }
    let custom = egui::CollapsingHeader::new("Custom properties").id_salt(("insp", &okey, "Custom properties")).default_open(st.inspector_mem.is_open(&okey, "Custom properties")).show(ui, |ui| {
        let keys: Vec<String> = st.tree.objects[id].props.keys().filter(|k| !defaults.contains(&k.as_str()) && k.as_str() != crate::icons::PROP && k.as_str() != COLOR_PROP && !vars.contains(k)).cloned().collect();
        let mut remove = None;
        egui::Grid::new("custom props").num_columns(3).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
            for k in keys {
                ui.label(RichText::new(&k).color(theme::c_event()));
                let mut v = st.tree.objects[id].props[&k].clone();
                if variant_ui(ui, &mut v, &k) {
                    st.will_change(&format!("prop {:?} {}", id, k));
                    st.tree.objects[id].props.insert(k.clone(), v);
                }
                if ui.small_button("✖").tip("remove this property").clicked() {
                    remove = Some(k.clone());
                }
                ui.end_row();
            }
        });
        if let Some(k) = remove {
            st.will_change("remove prop");
            st.tree.objects[id].props.remove(&k);
        }
        // Custom properties: what scripts see as self.<name>.
        let mem_id = egui::Id::new("new prop name");
        let mut name: String = ui.data_mut(|d| d.get_temp(mem_id).unwrap_or_default());
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut name).hint_text("new_property").desired_width(120.0)).tip("Its name (scripts: self.<name>). Left empty, it gets one you can see in the list");
            let taken = |n: &str| st.tree.objects[id].props.contains_key(n) || defaults.contains(&n);
            let ok = name.is_empty() || (jlb::value::is_ident(&name) && !taken(&name));
            let r = ui.add_enabled_ui(ok, |ui| ui.menu_button("+ Property", |ui| crate::values::type_menu(ui))).inner;
            r.response.clone().tip(if ok { "Adds a property of the type you pick: Number, Text, Switch, Color, Vector 2, Vector 3, Asset or Table" } else { "That name is taken (or isn't a name scripts can use)" });
            if let Some(Some(v)) = r.inner {
                let n = if name.is_empty() { crate::values::free_name("property", |n| taken(n)) } else { name.clone() };
                st.will_change("add prop");
                st.tree.objects[id].props.insert(n, v);
                name.clear();
            }
        });
        ui.data_mut(|d| d.insert_temp(mem_id, name));
    });
    remember(st, &okey, "Custom properties", custom.openness, now);
    crate::docs::mark(ui, custom.header_response.rect.union(custom.body_response.map_or(custom.header_response.rect, |b| b.rect)), "ui:custom_props");
    // An instance is always placed by its own transform, whatever its blueprint's root is.
    if (kind != ObjectKind::Object && kind != ObjectKind::Animator) || st.tree.objects[id].instance_of.is_some() {
        let h = egui::CollapsingHeader::new("Transform").id_salt(("insp", &okey, "Transform")).default_open(st.inspector_mem.is_open(&okey, "Transform")).show(ui, |ui| transform_ui(ui, st, id));
        remember(st, &okey, "Transform", h.openness, now);
        crate::docs::mark(ui, h.header_response.rect.union(h.body_response.map_or(h.header_response.rect, |b| b.rect)), "ui:transform");
    }
    let keys: Vec<String> = st.tree.objects[id].props.keys().cloned().collect();
    let order: Vec<String> = defaults.iter().map(|d| d.to_string()).filter(|d| keys.contains(d)).collect();
    for group in gex_core::props::groups(kind) {
        let in_group: Vec<&String> = order.iter().filter(|k| gex_core::props::info(kind, k).group == group).collect();
        // Faces of their own are a cube's.
        if in_group.is_empty() || (group == "Advanced texture settings" && st.tree.objects[id].text("mesh") != "cube") {
            continue;
        }
        let title = if group == "Main" { "Properties".to_string() } else { group.to_string() };
        let h = egui::CollapsingHeader::new(title).id_salt(("insp", &okey, group)).default_open(st.inspector_mem.is_open(&okey, group)).show(ui, |ui| {
            egui::Grid::new(("props grid", group)).num_columns(2).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
                for k in in_group {
                    let info = gex_core::props::info(kind, k);
                    let label = ui.label(prop_label(k));
                    let row = label.rect;
                    // The help, and the name scripts use for it.
                    let script = format!("In scripts: self.{}", k);
                    label.tip(if info.doc.is_empty() { script } else { format!("{}\n\n{}", info.doc, script) });
                    let mut v = st.tree.objects[id].props[k].clone();
                    if prop_ui(ui, &mut v, k, &info) {
                        st.will_change(&format!("prop {:?} {}", id, k));
                        st.tree.objects[id].props.insert(k.clone(), v);
                    }
                    crate::docs::mark(ui, row.union(ui.min_rect().intersect(egui::Rect::everything_below(row.top())).intersect(egui::Rect::everything_above(row.bottom() + 4.0))), format!("prop:{}.{}", kind.name(), k));
                    ui.end_row();
                }
            });
        });
        remember(st, &okey, group, h.openness, now);
    }
    if !vars.is_empty() {
        let h = egui::CollapsingHeader::new("Script variables").id_salt(("insp", &okey, "Script variables")).default_open(st.inspector_mem.is_open(&okey, "Script variables")).show(ui, |ui| {
            egui::Grid::new("script vars").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                for k in &vars {
                    ui.label(RichText::new(format!("${}", k)).color(theme::c_event())).tip("Declared in this object's script; the value here is this instance's");
                    let mut v = st.tree.objects[id].props.get(k).cloned().unwrap_or(Variant::Num(0.0));
                    let mut changed = variant_ui(ui, &mut v, k);
                    let kind = match &v {
                        Variant::Num(_) => "Number",
                        Variant::Bool(_) => "Switch",
                        Variant::Color(_) => "Color",
                        _ => "Text",
                    };
                    egui::ComboBox::from_id_salt(("var type", k)).width(64.0).selected_text(kind).show_ui(ui, |ui| {
                        for (label, nv) in [("Number", Variant::Num(0.0)), ("Text", Variant::Text(String::new())), ("Switch", Variant::Bool(false)), ("Color", Variant::Color([1.0; 4]))] {
                            if ui.selectable_label(kind == label, label).clicked() && kind != label {
                                v = nv;
                                changed = true;
                            }
                        }
                    });
                    if changed {
                        st.will_change(&format!("prop {:?} {}", id, k));
                        st.tree.objects[id].props.insert(k.clone(), v);
                    }
                    ui.end_row();
                }
            });
        });
        remember(st, &okey, "Script variables", h.openness, now);
        crate::docs::mark(ui, h.header_response.rect.union(h.body_response.map_or(h.header_response.rect, |b| b.rect)), "ui:script_vars");
    }
    if kind == ObjectKind::TileMap2D {
        let h = egui::CollapsingHeader::new("Tiles").id_salt(("insp", &okey, "Tiles")).default_open(st.inspector_mem.is_open(&okey, "Tiles")).show(ui, |ui| tile_palette(ui, st, id));
        remember(st, &okey, "Tiles", h.openness, now);
    }
    let h = egui::CollapsingHeader::new("Groups").id_salt(("insp", &okey, "Groups")).default_open(st.inspector_mem.is_open(&okey, "Groups")).show(ui, |ui| {
        crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:groups");
        let mut groups = st.tree.objects[id].groups.join(", ");
        if ui.add(egui::TextEdit::singleline(&mut groups).hint_text("enemies, pickups").desired_width(f32::INFINITY)).changed() {
            st.will_change("groups");
            st.tree.objects[id].groups = groups.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect();
        }
    });
    remember(st, &okey, "Groups", h.openness, now);
}

/// The name the Properties panel remembers an object under: its blueprint and its path in it
/// (an instance's objects have the instance in their path, so each instance has its own).
pub fn inspector_key(st: &EditorState, id: ObjectId) -> String {
    format!("{}|{}", st.blueprint_res.as_deref().unwrap_or(""), st.tree.path_of(id))
}

/// Keeps a section's folding once it has finished opening or closing.
fn remember(st: &mut EditorState, key: &str, section: &str, openness: f32, now: f64) {
    if openness >= 1.0 {
        st.inspector_mem.set_open(key, section, true, now);
    } else if openness <= 0.0 {
        st.inspector_mem.set_open(key, section, false, now);
    }
}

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
    ("on_mouse_wheel(amount)", "the wheel turned"),
    ("on_collide_start(other)", "this object's collider or body starts touching another"),
    ("on_collide(other)", "every physics step while touching"),
    ("on_collide_end(other)", "they stop touching"),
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
fn event_label(h: &str) -> String {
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
fn broadcast_names(st: &EditorState) -> Vec<String> {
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
fn add_event_menu(ui: &mut egui::Ui, st: &EditorState) -> Option<String> {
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
                ui.add(egui::TextEdit::singleline(&mut key).hint_text("other key or action").desired_width(120.0));
                if ui.add_enabled(jlb::value::is_ident(&key), egui::Button::new("Add")).tip("A key (f, tab, pad_a...) or an input action from Project settings").clicked() {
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
        item(ui, "Clicked (a Button)", "on_pressed()");
        item(ui, "Text changed (a TextInput)", "on_text_changed(text)");
        item(ui, "Text submitted (a TextInput)", "on_text_submitted(text)");
        item(ui, "Toggled (a Checkbox)", "on_toggled(checked)");
        item(ui, "Value changed (a Slider)", "on_value_changed(value)");
        item(ui, "Timer ran out (a Timer object)", "on_timeout(name)");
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
            ui.add(egui::TextEdit::singleline(&mut custom).hint_text("new name").desired_width(120.0));
            if ui.add_enabled(jlb::value::is_ident(&custom), egui::Button::new("Add")).clicked() {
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
                crate::docs::menu(ui, "Add event", |ui| add = add_event_menu(ui, st));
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
        let mut handlers: Vec<(usize, String)> = found.into_iter().filter_map(|h| text.lines().position(|l| l.trim_start().strip_prefix("DEF ").is_some_and(|r| r.trim_start().starts_with(&format!("{}(", h)))).map(|l| (l + 1, h))).collect();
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
fn prefab_menu(ui: &mut egui::Ui, st: &mut EditorState) {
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

fn instance_menu(ui: &mut egui::Ui, st: &mut EditorState) {
    prefab_menu(ui, st);
    let files = project_files(ui, st);
    let open = st.blueprint_res.clone();
    let blueprints: Vec<&str> = files.iter().filter(|(p, d)| !d && p.ends_with(".jblueprint") && Some(p) != open.as_ref()).map(|(p, _)| p.as_str()).collect();
    if blueprints.is_empty() {
        ui.label(RichText::new("No other blueprints yet").color(theme::text_dim()));
        return;
    }
    // Folders with a blueprint somewhere in them.
    let dirs: Vec<&str> = files.iter().filter(|(p, d)| *d && blueprints.iter().any(|b| b.starts_with(&format!("{}/", p)))).map(|(p, _)| p.as_str()).collect();
    ui.set_min_width(180.0);
    egui::ScrollArea::vertical().max_height(420.0).min_scrolled_height(420.0).show(ui, |ui| instance_level(ui, st, "res://", &dirs, &blueprints));
}

fn instance_level(ui: &mut egui::Ui, st: &mut EditorState, dir: &str, dirs: &[&str], blueprints: &[&str]) {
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

// ---------------------------------------------------------------- assets

/// Right-click menu for a file or folder in the Assets panel.
fn asset_context_menu(r: &egui::Response, st: &mut EditorState, e: &gex_assets::vfs::Entry, in_project: bool) {
    // Everything has one: at least its path to copy (for scripts), also while playing.
    let playing = st.playing.is_some();
    if !in_project || playing {
        r.context_menu(|ui| {
            crate::theme::fade_in(ui);
            copy_path_button(ui, &e.path);
            if !playing && e.path.starts_with("gex://") && !e.is_dir && ui.button("Copy into project").tip("makes a copy in res://assets/placeholders you can change").clicked() {
                st.copy_builtin(&e.path);
                ui.close();
            }
        });
        return;
    }
    {
        r.context_menu(|ui| { crate::theme::fade_in(ui);
            if !e.is_dir {
                if ui.button("Open").tip(open_tip(&e.name)).clicked() {
                    open_asset(st, &e.path);
                    ui.close();
                }
                if is_text_asset(&e.name) && ui.button("Open as a window").tip("Opens it in a small window over the blueprint instead of a tab at the top").clicked() {
                    st.open_script(&e.path, None);
                    ui.close();
                }
            }
            if !e.is_dir && crate::pixel::is_pixel(&e.name) && ui.button("Edit in Sprite editor").tip("Draws on the picture pixel by pixel, with layers and frames; saving writes the picture itself (layers merged, frames as a sheet with its sprite settings). Aseprite files come in with their layers, frames and tags, and save as a .png beside them").clicked() {
                crate::pixel::edit_picture(st, &e.path);
                ui.close();
            }
            crate::materials::asset_menu(ui, st, &e.path, e.is_dir);
            if e.name.ends_with(".jblueprint") && st.blueprint_res.as_deref() != Some(e.path.as_str()) && ui.button("Place in the current blueprint").tip("Adds an instance of this blueprint to the one being edited.").clicked() {
                st.instance_blueprint(&e.path);
                ui.close();
            }
            copy_path_button(ui, &e.path);
            ui.separator();
            if e.is_dir {
                new_asset_menu(ui, st, &e.path);
                ui.separator();
            }
            if let Some(c) = theme::color_menu(ui) {
                st.set_asset_color(&e.path, c);
            }
            if ui.button("Rename…").tip("Gives it a new name. Blueprints and scripts that use it are updated.").clicked() {
                set_dialog(ui.ctx(), AssetDialog::Rename(e.path.clone(), e.name.clone()));
                ui.close();
            }
            if ui.button("Show in file manager").tip("Opens the folder it's in.").clicked() {
                if let Some(p) = st.project.res_to_path(&e.path) {
                    crate::files::reveal(&p);
                }
                ui.close();
            }
            ui.separator();
            if ui.button(RichText::new("Delete").color(theme::bad())).tip("moves it to the project's hidden .trash folder").clicked() {
                set_dialog(ui.ctx(), AssetDialog::Delete(e.path.clone()));
                ui.close();
            }
        });
    }
}

/// "Copy path": puts the file's path (res://..., gex://...) on the clipboard, to use in scripts.
fn copy_path_button(ui: &mut egui::Ui, path: &str) {
    if ui.button("Copy path").tip(format!("Copies {} to use in scripts, like SPAWN(\"{}\", x, y)", path, path)).clicked() {
        ui.ctx().copy_text(path.to_string());
        ui.close();
    }
}

fn open_tip(name: &str) -> &'static str {
    if name.ends_with(".jblueprint") {
        "Opens the blueprint in a tab of its own"
    } else if is_text_asset(name) {
        "Opens it in the script editor"
    } else {
        "Opens it in the program this computer opens it with"
    }
}

fn is_text_asset(name: &str) -> bool {
    [".jlb", ".neo", ".sfx", ".txt", ".vmt", ".wgsl", ".json", ".md"].iter().any(|x| name.ends_with(x))
}

/// Opens a project file: a blueprint in its tab, a script or text in the script editor,
/// anything else in the program the computer opens it with.
fn open_asset(st: &mut EditorState, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".jblueprint") {
        st.open_blueprint(path);
    } else if is_text_asset(name) {
        // As a tab at the top (right-click → Open as a window for a floating one).
        st.open_in_tab(path, None);
    } else if let Some(p) = st.project.res_to_path(path) {
        crate::files::open_with_system(&p);
    }
}

fn is_sound(n: &str) -> bool {
    gex_assets::formats::is_audio(n)
}

/// Everything in the project as (path, is a folder), without the project file and hidden
/// ones, looked up twice a second.
fn project_files(ui: &egui::Ui, st: &EditorState) -> std::sync::Arc<Vec<(String, bool)>> {
    // The flag: the last look found the same files as the one before. Until it has, the
    // window redraws when the list goes stale, so a new file shows up without a mouse move.
    type Cache = (f64, std::path::PathBuf, std::sync::Arc<Vec<(String, bool)>>, bool);
    let id = egui::Id::new("project files");
    let now = ui.input(|i| i.time);
    let old = ui.data(|d| d.get_temp::<Cache>(id)).filter(|c| c.1 == st.project.dir);
    if let Some((t, _, files, settled)) = &old {
        if now - t < 0.5 {
            if !settled {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.5 - (now - t) + 0.02));
            }
            return files.clone();
        }
    }
    let mut out = Vec::new();
    let mut todo = vec!["res://".to_string()];
    while let Some(dir) = todo.pop() {
        for e in st.vfs.list(&dir) {
            // (A picture's sprite settings show as part of the picture, not as a file.)
            // (Nor are the online services' secret keys: they're set in Project settings → Online.)
            if e.name.starts_with('.') || e.name == gex_core::project::PROJECT_FILE || e.name == gex_core::project::ONLINE_KEYS_FILE || e.name.ends_with(".sprite") || out.len() >= 20000 {
                continue;
            }
            if e.is_dir {
                todo.push(e.path.clone());
            }
            out.push((e.path, e.is_dir));
        }
    }
    // A script attached to anything isn't listed: it's opened from its objects (Events). Only
    // scripts no object or blueprint uses show here. Counted over every blueprint file, with
    // the open one as it is right now.
    {
        type Uses = (u64, std::sync::Arc<Vec<String>>);
        let uid = egui::Id::new("blueprint texts");
        // Open blueprints count as they are now (changes not saved yet included), the rest
        // as saved.
        let open_docs: Vec<&String> = st.docs.iter().filter_map(|d| d.blueprint_res.as_ref()).collect();
        let blueprints: Vec<&String> = out.iter().filter(|(p, d)| !d && p.ends_with(".jblueprint") && Some(p) != st.blueprint_res.as_ref() && !open_docs.contains(&p)).map(|(p, _)| p).collect();
        let stamp = blueprints.iter().fold(blueprints.len() as u64, |h, p| {
            let m = st.project.res_to_path(p).and_then(|f| std::fs::metadata(f).ok());
            let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
            h.wrapping_mul(31).wrapping_add(t ^ m.map_or(0, |m| m.len()))
        });
        let texts = match ui.data(|d| d.get_temp::<Uses>(uid)).filter(|u| u.0 == stamp) {
            Some(u) => u.1,
            None => {
                let t = std::sync::Arc::new(blueprints.iter().filter_map(|p| st.project.read_text(p).ok()).collect::<Vec<_>>());
                ui.data_mut(|d| d.insert_temp::<Uses>(uid, (stamp, t.clone())));
                t
            }
        };
        let uses = |t: &gex_core::BlueprintTree, script: &str| t.objects.iter().filter(|(_, n)| !n.from_instance && n.scripts.iter().any(|x| x == script)).count();
        let here = |script: &str| uses(&st.tree, script) + st.docs.iter().map(|d| uses(&d.tree, script)).sum::<usize>();
        out.retain(|(p, d)| {
            if *d || !gex_core::neo::is_script(p) {
                return true;
            }
            let quoted = format!("\"{}\"", p);
            here(p) == 0 && !texts.iter().any(|t| t.contains(quoted.as_str()))
        });
    }
    out.sort_by_key(|p| p.0.to_lowercase());
    let files = std::sync::Arc::new(out);
    let settled = old.is_some_and(|o| *o.2 == *files);
    if !settled {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(520));
    }
    ui.data_mut(|d| d.insert_temp::<Cache>(id, (now, st.project.dir.clone(), files.clone(), settled)));
    files
}

/// "New folder / blueprint / script" entries that make the thing in `dir` and ask for its name.
fn new_asset_menu(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) {
    let mut made = None;
    if ui.button("New folder").tip("Makes a folder here and asks for its name.").clicked() {
        made = st.new_folder(dir);
    }
    crate::docs::menu(ui, "New blueprint", |ui| { crate::theme::fade_in(ui);
        for (label, k) in [("2D", ObjectKind::Object2D), ("3D", ObjectKind::Object3D), ("UI / menu", ObjectKind::Object)] {
            if ui.button(label).clicked() {
                made = st.new_blueprint_file(dir, k);
            }
        }
    });
    for neo in script_kinds() {
        if ui.button(if neo { "New neoScript" } else { "New JLB script" }).tip(script_kind_tip(neo)).clicked() {
            made = st.new_script_file(dir, neo);
        }
    }
    if ui.button("New sprite (pixel art)").tip("A picture to draw pixel by pixel, with layers and animation frames (the Sprite editor). Saving it also writes a .png sheet for Sprite2D").clicked() {
        made = st.new_pixel_file(dir);
    }
    if ui.button("New sound effect").tip("A retro sound made from a few numbers (the Sound maker): coins, lasers, jumps, explosions...").clicked() {
        made = st.new_sound_file(dir);
    }
    if let Some(r) = made {
        made_asset(ui, st, r);
        ui.close();
    }
}

/// A file just made from Assets: a sheet opens as a tab at the top (a blueprint opens in its
/// own tab already), and its name is asked for.
fn made_asset(ui: &egui::Ui, st: &mut EditorState, r: String) {
    let name = r.rsplit('/').next().unwrap_or("").to_string();
    if is_text_asset(&name) || crate::pixel::is_pixel(&name) {
        st.open_in_tab(&r, None);
    }
    set_dialog(ui.ctx(), AssetDialog::Rename(r, name));
}

/// + Asset: what can be made, in a menu like + Object's (icons and names).
fn new_asset_rows(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) -> Option<String> {
    theme::fade_in(ui);
    let mut made = None;
    let row = |ui: &mut egui::Ui, st: &EditorState, icon: &str, label: &str, tip: &str| crate::icons::row(ui, st, &crate::icons::Icon::Silk(icon.into()), RichText::new(label), false).on_hover_text(tip).clicked();
    let place = if dir == "res://" { "the project's top folder".to_string() } else { dir.trim_start_matches("res://").to_string() };
    ui.label(RichText::new(format!("New, in {}", place)).color(theme::text_dim()));
    for (label, k, tip) in [
        ("2D Blueprint", ObjectKind::Object2D, "A level, a menu or a thing to place, in 2D (pixels)"),
        ("3D Blueprint", ObjectKind::Object3D, "A level or a thing to place, in 3D (metres)"),
        ("UI Blueprint", ObjectKind::Object, "Screens and menus made of panels, buttons and labels"),
    ] {
        if row(ui, st, crate::icons::kind(k), label, tip) {
            made = st.new_blueprint_file(dir, k);
        }
    }
    for neo in script_kinds() {
        let (icon, label) = if neo { (crate::icons::file("x.neo"), "neoScript") } else { (crate::icons::file("x.jlb"), "JLB Script") };
        if row(ui, st, icon, label, &script_kind_tip(neo)) {
            made = st.new_script_file(dir, neo);
        }
    }
    if row(ui, st, crate::icons::file("x.png"), "Sprite", "A new .png to draw pixel by pixel, with layers and animation frames (the Sprite editor)") {
        made = st.new_pixel_file(dir);
    }
    if row(ui, st, crate::icons::file("x.sfx"), "Sfx", "A retro sound made from a few numbers (the Sound maker): coins, lasers, jumps, explosions...") {
        made = st.new_sound_file(dir);
    }
    ui.separator();
    if row(ui, st, "page_white_get", "Import asset…", "Copies files from your computer into this folder (files dropped on the GEX window are imported too; a .zip is unpacked)") {
        let files = crate::appearance::dialog::open_many();
        if !files.is_empty() {
            st.import_files(&files);
        }
        ui.close();
    }
    if made.is_some() {
        ui.close();
    }
    made
}

/// The folder a path is in.
fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) if path[..i].ends_with(':') || path[..i].ends_with(":/") => &path[..i + 1],
        Some(i) => &path[..i],
        None => path,
    }
}

/// One file in the asset tree: its icon (pictures and blueprints show themselves), click to
/// select, drag to use or to move into a folder, double-click to open, right-click for more.
fn asset_row(ui: &mut egui::Ui, st: &mut EditorState, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    let sel = st.asset_selected.as_deref() == Some(path);
    let icon = if gex_assets::image_load::is_image(name) {
        crate::icons::Icon::Image(path.to_string())
    } else if name.ends_with(".jblueprint") && path.starts_with("res://") {
        crate::icons::blueprint(st, path)
    } else {
        crate::icons::Icon::Silk(crate::icons::file(name).into())
    };
    let label = name.rsplit_once('.').map_or(name, |x| x.0);
    let tint = st.asset_color(path).and_then(theme::hex);
    let r = theme::tinted(ui, tint, |ui| crate::icons::row(ui, st, &icon, RichText::new(label), sel)).tip(name);
    // Sounds: a play button at the end of the row, to hear one without selecting it.
    if is_sound(name) {
        let playing = st.previews.sound_playing(path);
        let at = egui::Rect::from_center_size(egui::pos2(ui.clip_rect().right() - 14.0, r.rect.center().y), egui::vec2(18.0, 16.0));
        let b = ui.interact(at, ui.id().with(("play sound", path)), egui::Sense::click());
        if b.hovered() || playing || r.hovered() {
            if b.hovered() {
                ui.painter().rect_filled(at, 0.0, theme::gray_light());
            }
            ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, if playing { "■" } else { "▶" }, egui::FontId::proportional(11.0), if playing { theme::accent() } else { theme::text_dim() });
        }
        if b.tip(if playing { "Stop" } else { "Play it" }).clicked() {
            st.previews.toggle_sound(&st.vfs, path);
        }
        if playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
    asset_interact(ui, st, &r, path);
}

/// What every file in the tree does: select, drag, right-click menu, double-click to open.
fn asset_interact(ui: &egui::Ui, st: &mut EditorState, r: &egui::Response, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    crate::docs::mark(ui, r.rect, format!("file:{}", path));
    r.dnd_set_drag_payload(AssetPath(path.to_string()));
    let in_project = path.starts_with("res://");
    if r.clicked() {
        st.asset_selected = Some(path.to_string());
        if in_project {
            st.asset_dir = parent_dir(path).to_string();
        }
    }
    asset_context_menu(r, st, &gex_assets::vfs::Entry { name: name.to_string(), path: path.to_string(), is_dir: false }, in_project);
    if r.double_clicked() && in_project && st.playing.is_none() && (name.ends_with(".jblueprint") || is_text_asset(name)) {
        open_asset(st, path);
    }
}

/// The pictures of a folder, as a grid of thumbnails with their names under them.
fn asset_tiles(ui: &mut egui::Ui, st: &mut EditorState, paths: &[&str]) {
    if paths.is_empty() {
        return;
    }
    const SIZE: f32 = 44.0;
    const W: f32 = 58.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for path in paths {
            let name = path.rsplit('/').next().unwrap_or(path);
            let (cell, r) = ui.allocate_exact_size(egui::vec2(W, SIZE + 14.0), egui::Sense::click_and_drag());
            let rect = egui::Rect::from_min_size(egui::pos2(cell.center().x - SIZE / 2.0, cell.top()), egui::vec2(SIZE, SIZE));
            if ui.is_rect_visible(cell) {
                let sel = st.asset_selected.as_deref() == Some(*path);
                ui.painter().rect_filled(rect, 0.0, if sel { theme::gray_light() } else if r.hovered() { theme::gray() } else { Color32::from_rgb(0x16, 0x16, 0x16) });
                if let Some(c) = st.asset_color(path).and_then(theme::hex) {
                    ui.painter().rect_filled(rect, 0.0, c.gamma_multiply(0.20));
                }
                crate::icons::paint(ui, st, &crate::icons::Icon::Image(path.to_string()), rect.shrink(3.0));
                if sel {
                    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, theme::accent()), egui::StrokeKind::Inside);
                }
                // The name, shortened to fit (the whole name shows when pointed at).
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                let short: String = if stem.chars().count() > 9 { format!("{}…", stem.chars().take(8).collect::<String>()) } else { stem.to_string() };
                ui.painter().with_clip_rect(cell).text(egui::pos2(cell.center().x, rect.bottom() + 1.0), egui::Align2::CENTER_TOP, short, egui::FontId::proportional(10.5), if sel { theme::text() } else { theme::text_dim() });
            }
            let r = r.tip(name);
            asset_interact(ui, st, &r, path);
        }
    });
    ui.add_space(2.0);
}

/// A folder in the asset tree and, when open, what's in it. Project folders take drops
/// (things dragged onto them move in) and can be dragged themselves.
fn asset_dir_row(ui: &mut egui::Ui, st: &mut EditorState, path: &str, name: &str, files: Option<&[(String, bool)]>) {
    let id = ui.make_persistent_id(("asset folder", path));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let in_project = path.starts_with("res://");
    let open = state.is_open();
    let tint = st.asset_color(path).and_then(theme::hex);
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
            crate::icons::row(ui, st, &crate::icons::Icon::Silk(if open { "folder" } else { "folder" }.into()), RichText::new(name), in_project && st.asset_dir == path && st.asset_selected.is_none())
        })
        .inner;
    if let Some(c) = tint {
        let band = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), r.rect.top()), egui::pos2(ui.clip_rect().right(), r.rect.bottom()));
        ui.painter().set(slot, egui::Shape::rect_filled(band, 0.0, c.gamma_multiply(0.20)));
    }
    crate::docs::mark(ui, r.rect, "ui:folder");
    if r.clicked() {
        state.toggle(ui);
        if in_project {
            st.asset_dir = path.to_string();
            st.asset_selected = None;
        }
    }
    if in_project {
        r.dnd_set_drag_payload(AssetPath(path.to_string()));
        take_asset_drop(ui, st, &r, path);
    }
    asset_context_menu(&r, st, &gex_assets::vfs::Entry { name: name.to_string(), path: path.to_string(), is_dir: true }, in_project);
    state.show_body_indented(&r, ui, |ui| match files {
        Some(f) => asset_level(ui, st, f, path),
        None => asset_folder(ui, st, path),
    });
}

/// Something dragged from the tree and let go on a folder moves into it.
fn take_asset_drop(ui: &egui::Ui, st: &mut EditorState, r: &egui::Response, dir: &str) {
    let ok = |p: &AssetPath| p.0.starts_with("res://") && p.0 != dir && parent_dir(&p.0) != dir && !dir.starts_with(&format!("{}/", p.0));
    if r.dnd_hover_payload::<AssetPath>().is_some_and(|p| ok(&p)) {
        ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
    }
    if let Some(p) = r.dnd_release_payload::<AssetPath>().filter(|p| ok(p)) {
        match st.move_asset(&p.0, dir) {
            Ok(new) => {
                st.asset_selected = Some(new);
                // Show where it went.
                let id = ui.make_persistent_id(("asset folder", dir));
                let mut s = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                s.set_open(true);
                s.store(ui.ctx());
            }
            Err(e) => st.status = e,
        }
    }
}

/// What's directly in a project folder: folders first, then files.
fn asset_level(ui: &mut egui::Ui, st: &mut EditorState, files: &[(String, bool)], dir: &str) {
    let here: Vec<&(String, bool)> = files.iter().filter(|(p, _)| parent_dir(p) == dir).collect();
    for (p, _) in here.iter().filter(|e| e.1) {
        asset_dir_row(ui, st, p, p.rsplit('/').next().unwrap_or(p), Some(files));
    }
    for (p, _) in here.iter().filter(|e| !e.1 && !gex_assets::image_load::is_image(&e.0)) {
        asset_row(ui, st, p);
    }
    let pictures: Vec<&str> = here.iter().filter(|e| !e.1 && gex_assets::image_load::is_image(&e.0)).map(|e| e.0.as_str()).collect();
    asset_tiles(ui, st, &pictures);
}

/// A picture's sprite settings (frames, origin, speed, mask), edited in a window of its own
/// and kept beside it in `<picture>.sprite`.
fn sprite_settings_window(ui: &mut egui::Ui, st: &mut EditorState) {
    let id = egui::Id::new("sprite settings");
    let Some((path, mut p)) = ui.data(|d| d.get_temp::<(String, gex_core::render::PictureSettings)>(id)) else { return };
    let mut open = true;
    let (mut save, mut remove) = (false, false);
    let tex = thumb(ui, st, &path);
    let size = tex.size();
    let ctx = ui.ctx().clone();
    crate::docks::show(&ctx, crate::docks::Pane::PictureSprite, &mut open, |ui| {
            ui.label(RichText::new(path.rsplit('/').next().unwrap_or("")).strong());
            egui::Grid::new("sprite settings grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label("Frames across").tip("How many frames side by side in the picture.");
                ui.add(egui::DragValue::new(&mut p.hframes).range(1..=256));
                ui.end_row();
                ui.label("Frames down").tip("How many rows of frames.");
                ui.add(egui::DragValue::new(&mut p.vframes).range(1..=256));
                ui.end_row();
                ui.label("Frame count").tip("How many frames there are, left to right then down (0 = all of them).");
                ui.add(egui::DragValue::new(&mut p.frames).range(0..=65536));
                ui.end_row();
                ui.label("Frames a second").tip("How fast it plays by itself (0 = it doesn't). A sprite's picture_speed multiplies it.");
                ui.add(egui::DragValue::new(&mut p.fps).range(0.0..=240.0).speed(0.25));
                ui.end_row();
                let fs = p.frame_size([size[0] as u32, size[1] as u32]);
                ui.label("Origin").tip("Where the sprite's position is, in pixels from a frame's top-left (click the picture to set it).");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut p.origin[0]).prefix("x ").speed(0.5));
                    ui.add(egui::DragValue::new(&mut p.origin[1]).prefix("y ").speed(0.5));
                });
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    for (label, f) in [("Top-left", [0.0, 0.0]), ("Center", [0.5, 0.5]), ("Bottom", [0.5, 1.0])] {
                        if ui.small_button(label).clicked() {
                            p.origin = [(fs.x * f[0]).floor(), (fs.y * f[1]).floor()];
                        }
                    }
                });
                ui.end_row();
                ui.label("Mouse finds it by").tip("box: the frame's rectangle; ellipse: the oval inside it; precise: only its visible pixels.");
                egui::ComboBox::from_id_salt("sprite mask").selected_text(p.mask.as_str()).show_ui(ui, |ui| {
                    for m in ["box", "ellipse", "precise"] {
                        ui.selectable_value(&mut p.mask, m.to_string(), m);
                    }
                });
                ui.end_row();
            });
            // The picture, its frames and its origin (on the first frame).
            let scale = (260.0 / size[0].max(1) as f32).min(200.0 / size[1].max(1) as f32).min(4.0);
            let (rect, r) = ui.allocate_exact_size(egui::vec2(size[0] as f32, size[1] as f32) * scale, egui::Sense::click());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Color32::from_gray(30));
            painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            let fw = rect.width() / p.hframes.max(1) as f32;
            let fh = rect.height() / p.vframes.max(1) as f32;
            for i in 1..p.hframes.max(1) {
                let x = rect.left() + fw * i as f32;
                painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, theme::accent()));
            }
            for i in 1..p.vframes.max(1) {
                let y = rect.top() + fh * i as f32;
                painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0, theme::accent()));
            }
            let o = rect.min + egui::vec2(p.origin[0], p.origin[1]) * scale;
            painter.line_segment([o - egui::vec2(6.0, 0.0), o + egui::vec2(6.0, 0.0)], egui::Stroke::new(2.0, theme::warn()));
            painter.line_segment([o - egui::vec2(0.0, 6.0), o + egui::vec2(0.0, 6.0)], egui::Stroke::new(2.0, theme::warn()));
            if let Some(at) = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged()) {
                let local = (at - rect.min) / scale;
                let fs = p.frame_size([size[0] as u32, size[1] as u32]);
                p.origin = [(local.x % fs.x).floor(), (local.y % fs.y).floor()];
            }
            ui.horizontal(|ui| {
                save = ui.button("Save").tip("Kept beside the picture; every Sprite2D showing it uses these.").clicked();
                if st.picture_meta(&path).is_some() {
                    remove = ui.button("Remove").tip("Back to a plain picture (each sprite's own frames and pivot).").clicked();
                }
            });
        });
    if save || remove {
        let file = gex_core::render::PictureSettings::file_for(&path);
        let old = st.picture_meta(&path);
        if let Some(f) = st.project.res_to_path(&file) {
            let r = if save { gex_core::project::write_if_changed(&f, p.to_text().as_bytes()).map(|_| ()) } else { std::fs::remove_file(&f) };
            match r {
                Ok(()) => {
                    st.forget_picture_meta(&file);
                    // Sprites in this blueprint showing it at one frame's old size take the new one.
                    let pic = [size[0] as u32, size[1] as u32];
                    let was = old.map(|(o, _)| o.frame_size(pic)).unwrap_or(gex_core::glam::Vec2::new(pic[0] as f32, pic[1] as f32));
                    let now = if save { p.frame_size(pic) } else { gex_core::glam::Vec2::new(pic[0] as f32, pic[1] as f32) };
                    let ids: Vec<_> = st.tree.walk().into_iter().filter(|i| st.tree.objects[*i].kind == ObjectKind::Sprite2D && st.tree.objects[*i].text("texture") == path).collect();
                    if was != now && !ids.is_empty() {
                        st.will_change("sprite settings");
                        for i in ids {
                            let n = &mut st.tree.objects[i];
                            if (n.num("width", 32.0) as f32 - was.x).abs() < 0.5 && (n.num("height", 32.0) as f32 - was.y).abs() < 0.5 {
                                n.props.insert("width".into(), Variant::Num(now.x as f64));
                                n.props.insert("height".into(), Variant::Num(now.y as f64));
                            }
                        }
                    }
                    st.status = format!("sprite settings for {} {}", path, if save { "saved" } else { "removed" });
                }
                Err(e) => st.status = format!("couldn't save the sprite settings: {}", e),
            }
        }
        open = false;
    }
    if open {
        ui.data_mut(|d| d.insert_temp(id, (path, p)));
    } else {
        ui.data_mut(|d| d.remove::<(String, gex_core::render::PictureSettings)>(id));
    }
}

fn thumb(ui: &egui::Ui, st: &mut EditorState, path: &str) -> egui::TextureHandle {
    st.ui_texture(ui.ctx(), path)
}

/// A folder outside the project (built-in art, a mounted game), listed as it's opened.
fn asset_folder(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) {
    let entries = st.vfs.list(dir);
    for e in entries.iter().filter(|e| e.is_dir).take(2000) {
        asset_dir_row(ui, st, &e.path, &e.name, None);
    }
    for e in entries.iter().filter(|e| !e.is_dir && !gex_assets::image_load::is_image(&e.name)).take(2000) {
        asset_row(ui, st, &e.path);
    }
    let pictures: Vec<&str> = entries.iter().filter(|e| !e.is_dir && gex_assets::image_load::is_image(&e.name)).take(2000).map(|e| e.path.as_str()).collect();
    asset_tiles(ui, st, &pictures);
}

/// The asset tree: the project's folders and files as they are on disk (drag things onto
/// folders to move them), then the built-in art and mounted games; a preview of the selected
/// file underneath.
pub fn assets(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:assets");
    let filter_id = egui::Id::new("assets filter");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id).unwrap_or_default());
    if !st.asset_dir.starts_with("res://") || (st.asset_dir != "res://" && !st.project.res_to_path(&st.asset_dir).is_some_and(|p| p.is_dir())) {
        st.asset_dir = "res://".into();
    }
    ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search").desired_width(f32::INFINITY));
    if st.playing.is_none() {
        ui.horizontal(|ui| {
            let dir = st.asset_dir.clone();
            let place = if dir == "res://" { "the project's top folder".to_string() } else { dir.trim_start_matches("res://").to_string() };
            let mut made = None;
            let r = crate::docs::menu(ui, "+ Asset", |ui| new_asset_rows(ui, st, &dir));
            if let Some(Some(m)) = r.inner {
                made = Some(m);
            }
            r.response.tip(format!("Makes a blueprint, script, sprite or sound in {} (or imports files).", place));
            if ui.button("+ Folder").tip(format!("Makes a new folder in {}.", place)).clicked() {
                made = st.new_folder(&dir);
            }
            if let Some(r) = made {
                made_asset(ui, st, r);
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
    let files = project_files(ui, st);
    let needle = filter.trim().to_lowercase();
    let preview = st.asset_selected.clone().filter(|s| gex_assets::image_load::is_image(s) || gex_assets::model::is_model(s) || is_sound(s));
    let preview_h = if preview.is_some() { 190.0 } else { 0.0 };
    // At the very bottom: bringing files in.
    let bottom_h = if st.playing.is_none() { 30.0 } else { 0.0 };
    if bottom_h > 0.0 {
        let panel = ui.max_rect();
        let r = egui::Rect::from_min_max(egui::pos2(panel.left(), panel.bottom() - 24.0), panel.right_bottom());
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if row.button("Import files…").tip(format!("Copies files from your computer into {}. Files dropped on the GEX window are imported too (a .zip is unpacked)", if st.asset_dir == "res://" { "the project's top folder".to_string() } else { st.asset_dir.trim_start_matches("res://").to_string() })).clicked() {
            let files = crate::appearance::dialog::open_many();
            if !files.is_empty() {
                st.import_files(&files);
            }
        }
        if row.button("Find assets online").tip("Browse Poly Haven and ambientCG (free CC0 textures, skies and models) and download them into the project; links to Kenney, Quaternius and more").clicked() {
            crate::asset_store::open();
        }
    }
    egui::ScrollArea::vertical().id_salt("asset tree").max_height((ui.available_height() - preview_h - bottom_h).max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
        if !needle.is_empty() {
            // Searching: the matching files, flat.
            let found: Vec<&(String, bool)> = files.iter().filter(|(p, d)| !d && p.rsplit('/').next().unwrap_or(p).to_lowercase().contains(&needle)).collect();
            if found.is_empty() {
                ui.label(RichText::new("Nothing matches.").color(theme::text_dim()));
            }
            for (p, _) in found {
                asset_row(ui, st, p);
            }
            return;
        }
        if files.is_empty() {
            ui.label(RichText::new("Nothing here yet. The buttons above make blueprints, scripts and folders; files dropped on the window are imported.").color(theme::text_dim()));
        }
        asset_level(ui, st, &files, "res://");
        ui.add_space(6.0);
        // What comes with the engine, and connected game installs (read in place).
        for r in st.vfs.roots().into_iter().filter(|r| !r.path.starts_with("res://")) {
            asset_dir_row(ui, st, &r.path, if r.path.starts_with("gex://") { "Built-in" } else { &r.name }, None);
        }
        // The empty space under the tree is the project's top folder.
        let rest = ui.available_rect_before_wrap();
        let bg = ui.interact(rest, ui.id().with("asset root"), egui::Sense::click());
        take_asset_drop(ui, st, &bg, "res://");
        if bg.clicked() {
            st.asset_dir = "res://".into();
            st.asset_selected = None;
        }
        if st.playing.is_none() {
            bg.context_menu(|ui| new_asset_menu(ui, st, "res://"));
        }
    });
    sprite_settings_window(ui, st);
    let Some(sel) = preview else { return };
    ui.separator();
    let w = ui.available_width().min(150.0);
    ui.label(RichText::new(sel.rsplit('/').next().unwrap_or("")).small().color(theme::text_dim()));
    let editing = st.playing.is_none();
    if gex_assets::image_load::is_image(&sel) {
        let t = thumb(ui, st, &sel);
        let size = t.size_vec2();
        let scale = (w / size.x).min(120.0 / size.y).min(4.0);
        ui.image((t.id(), size * scale));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}×{}", size.x, size.y)).small().color(theme::text_dim()));
            if let Some(id) = st.selected.filter(|i| editing && st.tree.objects.get(*i).is_some_and(|n| n.props.contains_key("texture"))) {
                if ui.small_button("Use on selected").tip("Set the selected object's texture to this").clicked() {
                    st.will_change("texture");
                    st.tree.objects[id].props.insert("texture".into(), Variant::Res(sel.clone()));
                    st.size_to_picture(id);
                }
            }
        });
        if editing && sel.starts_with("res://") {
            let has = st.picture_meta(&sel).is_some();
            if ui.small_button(if has { "Sprite settings…" } else { "Make a sprite…" }).tip("Frames, origin, speed and how the mouse finds it, kept with the picture: every Sprite2D showing it uses them (like a GameMaker sprite).").clicked() {
                let cur = st.picture_meta(&sel).map(|m| (*m.0).clone()).unwrap_or_default();
                ui.data_mut(|d| d.insert_temp(egui::Id::new("sprite settings"), (sel.clone(), cur)));
            }
        }
    } else if gex_assets::model::is_model(&sel) {
        st.previews.model(ui, &st.project, &sel, w.min(130.0));
        if let Some(id) = st.selected.filter(|i| editing && st.tree.objects.get(*i).is_some_and(|n| n.kind == ObjectKind::Mesh3D)) {
            if ui.small_button("Use on selected").tip("Sets this file on the object selected in the blueprint.").clicked() {
                st.will_change("model");
                st.tree.objects[id].props.insert("mesh".into(), Variant::Text(sel.clone()));
            }
        }
    } else {
        st.previews.sound(ui, &st.vfs, &sel);
    }
    if !st.vfs.redistributable(&sel) {
        ui.label(RichText::new("From a mounted game: read in place, never copied or exported.").small().color(theme::warn()));
    }
}

// ---------------------------------------------------------------- console

/// The debugger, while the game is stopped at a breakpoint.
fn debugger(ui: &mut egui::Ui, st: &mut EditorState) {
    let Some(p) = st.playing.as_mut() else { return };
    let Some(at) = p.handle.paused.clone() else { return };
    egui::Frame::group(ui.style()).fill(theme::warn().gamma_multiply(0.08)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⏸ paused at {} line {}", at.file.rsplit(['/', '\\']).next().unwrap_or(""), at.line)).strong().color(theme::warn()));
            if ui.button("Continue (F8)").tip("Runs the game on from the breakpoint.").clicked() {
                p.handle.resume();
            }
            if ui.button("Step (F10)").tip("Runs one more line, then stops again.").clicked() {
                p.handle.step();
            }
        });
        ui.columns(3, |c| {
            c[0].label(RichText::new("Calls").small().color(theme::text_dim()));
            for (f, l) in &at.stack {
                c[0].label(RichText::new(format!("{}  line {}", f, l)).monospace());
            }
            c[1].label(RichText::new("Local variables").small().color(theme::text_dim()));
            for (k, v) in &at.locals {
                c[1].label(RichText::new(format!("{} = {}", k, v)).monospace());
            }
            c[2].label(RichText::new("Script variables").small().color(theme::text_dim()));
            for (k, v) in &at.outside {
                c[2].label(RichText::new(format!("{} = {}", k, v)).monospace());
            }
        });
    });
    watches(ui, st, &at);
}

/// Watch expressions: worked out each time the game stops.
fn watches(ui: &mut egui::Ui, st: &mut EditorState, at: &gex_script::thread::Paused) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Watch").small().color(theme::text_dim()));
        let mut remove = None;
        for (i, w) in st.watches.iter().enumerate() {
            let shown = at.watches.iter().find(|(k, _)| k == w).map(|(_, v)| v.clone()).unwrap_or_else(|| "(at the next stop)".into());
            let color = if shown.starts_with('⚠') { theme::bad() } else { theme::text() };
            ui.label(RichText::new(format!("{} = {}", w, shown)).monospace().color(color));
            if ui.small_button("✖").clicked() {
                remove = Some(i);
            }
        }
        if let Some((_, e)) = at.watches.iter().find(|(k, _)| k == "⚠") {
            ui.label(RichText::new(e).color(theme::bad()));
        }
        let r = ui.add(egui::TextEdit::singleline(&mut st.watch_input).hint_text("+ watch: hp * 2").desired_width(140.0).font(egui::TextStyle::Monospace));
        let mut changed = false;
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !st.watch_input.trim().is_empty() {
            st.watches.push(st.watch_input.trim().to_string());
            st.watch_input.clear();
            changed = true;
        }
        if let Some(i) = remove {
            st.watches.remove(i);
            changed = true;
        }
        if changed {
            st.sync_breakpoints();
        }
    });
}

pub fn console(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:console");
    debugger(ui, st);
    ui.horizontal(|ui| {
        if !st.logs.is_empty() && ui.button("Clear").tip("Empties the console.").clicked() {
            st.logs.clear();
        }
        let errors = st.logs.iter().filter(|l| l.kind == LogKind::Error).count();
        if errors > 0 {
            ui.label(RichText::new(format!("{} error(s)", errors)).color(theme::bad()));
        }
    });
    ui.separator();
    let mut open = None;
    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        let start = st.logs.len().saturating_sub(2000);
        for l in &st.logs[start..] {
            let (c, prefix) = match l.kind {
                LogKind::Print => (theme::text(), ""),
                LogKind::Info => (theme::text_dim(), "· "),
                LogKind::Error => (theme::bad(), "✖ "),
            };
            let text = RichText::new(format!("{}{}", prefix, l.text)).monospace().color(c);
            if let Some(f) = &l.file {
                if ui.link(text).tip("open at this line").clicked() {
                    open = Some((f.clone(), l.line));
                }
            } else {
                ui.label(text);
            }
        }
    });
    if let Some((file, line)) = open {
        if let Some(res) = st.project.path_to_res(std::path::Path::new(&file)) {
            st.open_script(&res, Some(line));
        } else if let Ok(c) = std::path::Path::new(&file).canonicalize() {
            if let Some(res) = st.project.dir.canonicalize().ok().and_then(|d| c.strip_prefix(&d).ok().map(|r| format!("res://{}", r.to_string_lossy().replace('\\', "/")))) {
                st.open_script(&res, Some(line));
            }
        }
    }
}

/// A small window the Assets panel is asking something in.
#[derive(Clone)]
enum AssetDialog {
    Rename(String, String),
    Delete(String),
    /// A new script for an object: is it a neoScript, and its name so far.
    NewScript(gex_core::ObjectId, bool, String),
}

fn dialog_id() -> egui::Id {
    egui::Id::new("gex asset dialog")
}

fn set_dialog(ctx: &egui::Context, d: AssetDialog) {
    ctx.data_mut(|m| m.insert_temp(dialog_id(), Some(d)));
}

/// The rename / delete dialog, if one is open.
/// (Shown every frame from the workspace, so dialogs opened anywhere appear.)
pub fn asset_dialogs(ui: &mut egui::Ui, st: &mut EditorState) {
    // The open dialog, if any.
    let ctx = ui.ctx().clone();
    let Some(mut d) = ctx.data(|m| m.get_temp::<Option<AssetDialog>>(dialog_id())).flatten() else { return };
    let mut open = true;
    let mut done = false;
    let title = match &d {
        AssetDialog::Rename(..) => "Rename",
        AssetDialog::Delete(_) => "Delete",
        AssetDialog::NewScript(..) => "New script",
    };
    egui::Window::new(title).collapsible(false).resizable(false).open(&mut open).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(&ctx, |ui| {
        theme::fade_in(ui);
        match &mut d {
        AssetDialog::Rename(res, name) => {
            // The name is shown and typed without its ending (.jblueprint, .png...).
            let ext = res.rsplit('/').next().and_then(|n| n.rfind('.').filter(|i| *i > 0).map(|i| n[i..].to_string())).unwrap_or_default();
            if !ext.is_empty() && name.ends_with(&ext) {
                name.truncate(name.len() - ext.len());
            }
            let mut out = egui::TextEdit::singleline(name).show(ui);
            // The whole name is picked when the dialog opens, so typing replaces it.
            let fresh = egui::Id::new(("rename picked", res.as_str()));
            if !ui.data(|d| d.get_temp::<bool>(fresh).unwrap_or(false)) {
                out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()))));
                out.state.store(ui.ctx(), out.response.id);
                ui.data_mut(|d| d.insert_temp(fresh, true));
            }
            out.response.request_focus();
            ui.label(RichText::new("Blueprints and scripts that use it are updated too.").small().color(theme::text_dim()));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Rename").clicked() || enter {
                let full = format!("{}{}", name.trim(), ext);
                // The same name: nothing to do.
                if res.rsplit('/').next() == Some(full.as_str()) {
                    done = true;
                } else {
                    match st.rename_asset(res, &full) {
                        Ok(_) => done = true,
                        Err(e) => st.status = e,
                    }
                }
            }
        }
        AssetDialog::NewScript(id, neo, name) => {
            if st.tree.objects.get(*id).is_none() {
                done = true;
                return;
            }
            ui.label(format!("A new {} for {}, named:", if *neo { "neoScript" } else { "JLB script" }, st.tree.objects[*id].name));
            let mut out = egui::TextEdit::singleline(name).hint_text("player_move").show(ui);
            let fresh = egui::Id::new("new script picked");
            if !ui.data(|d| d.get_temp::<bool>(fresh).unwrap_or(false)) {
                out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()))));
                out.state.store(ui.ctx(), out.response.id);
                ui.data_mut(|d| d.insert_temp(fresh, true));
            }
            out.response.request_focus();
            ui.label(RichText::new(format!("It's made beside the blueprint, attached to the object and opened (.{}).", if *neo { "neo" } else { "jlb" })).small().color(theme::text_dim()));
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.horizontal(|ui| {
                if ui.button("Make it").clicked() || enter {
                    match st.new_script_called(*id, name, *neo) {
                        Ok(_) => done = true,
                        Err(e) => st.status = e,
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
        }
        AssetDialog::Delete(res) => {
            ui.label(format!("Move {} to the trash?", res));
            // Looked up once per dialog, not every frame.
            let uid = egui::Id::new(("asset users", res.as_str()));
            let users: Vec<String> = ui.data(|d| d.get_temp(uid)).unwrap_or_else(|| {
                let u = crate::files::users(&st.project, res);
                ui.data_mut(|d| d.insert_temp(uid, u.clone()));
                u
            });
            if !users.is_empty() {
                ui.label(RichText::new(format!("Used in {} file(s): its instances and attached scripts are taken out of those blueprints.", users.len())).color(theme::warn()));
            }
            ui.label(RichText::new("It goes to the project's hidden .trash folder, so you can get it back.").small().color(theme::text_dim()));
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Delete").color(theme::bad())).clicked() {
                    match st.delete_asset(res) {
                        Ok(()) => done = true,
                        Err(e) => st.status = e,
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
        }
    }});
    let keep = open && !done;
    if !keep {
        if let AssetDialog::Rename(res, _) = &d {
            ctx.data_mut(|m| m.remove::<bool>(egui::Id::new(("rename picked", res.as_str()))));
        }
        ctx.data_mut(|m| m.remove::<bool>(egui::Id::new("new script picked")));
    }
    ctx.data_mut(|m| m.insert_temp(dialog_id(), if keep { Some(d) } else { None }));
}
