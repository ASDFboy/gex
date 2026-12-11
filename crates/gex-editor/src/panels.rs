//! Hierarchy, inspector, events, assets and console panels.

use crate::docs::Tip as _;
use eframe::egui::{self, Color32, RichText};
use gex_core::object::ALL_KINDS;
use gex_core::{ObjectId, ObjectKind, Variant};
use gex_script::LogKind;

use crate::state::EditorState;
use crate::theme;

mod hierarchy;
pub(crate) use hierarchy::*;
mod inspector;
pub(crate) use inspector::*;
mod events;
pub(crate) use events::*;
mod assets;
pub(crate) use assets::*;
mod console;
pub(crate) use console::*;

pub fn add_object_menu(ui: &mut egui::Ui, st: &mut EditorState) {
    add_object_menu_under(ui, st, None);
}

/// What the + Object menu picked.
#[derive(Clone)]
pub enum ObjectPick {
    Kind(ObjectKind),
    /// A Mesh3D set up as ground from a heightmap.
    Terrain,
    /// A blueprint made an object type (its root's "Object type" switch): placed as an instance.
    Custom(String),
}

/// The root property that makes a blueprint an object type of its own (+ Object, not + Instance).
pub const OBJECT_TYPE_PROP: &str = "editor_object_type";

/// Is this blueprint file an object type? Read from disk, remembered until the file changes.
pub fn is_object_type(st: &EditorState, res: &str) -> bool {
    object_type(st, res).is_some()
}

/// The kind of a blueprint's root when the blueprint is an object type.
fn object_type(st: &EditorState, res: &str) -> Option<ObjectKind> {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<String, (Option<std::time::SystemTime>, Option<ObjectKind>)>> = Default::default();
    }
    let path = st.project.res_to_path(res)?;
    let stamp = gex_core::disk::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some(v) = SEEN.with(|s| s.borrow().get(res).filter(|e| e.0 == stamp).map(|e| e.1)) {
        return v;
    }
    let v = gex_core::disk::read_to_string(&path).ok().and_then(|t| gex_core::blueprint::load(&t, &st.reader()).ok()).and_then(|t| t.root.map(|r| &t.objects[r]).filter(|n| n.prop(OBJECT_TYPE_PROP).is_some_and(|v| v.as_bool())).map(|n| n.kind));
    SEEN.with(|s| s.borrow_mut().insert(res.to_string(), (stamp, v)));
    v
}

/// Adds what the + Object menu picked under `parent` (None: where + Object puts things).
pub fn add_picked(st: &mut EditorState, pick: ObjectPick, parent: Option<ObjectId>) -> ObjectId {
    let kind = match pick {
        ObjectPick::Kind(k) => k,
        ObjectPick::Terrain => ObjectKind::Mesh3D,
        ObjectPick::Custom(ref res) => {
            // Where + Object puts things: under `parent`, or at the top of the blueprint.
            let before = st.selected;
            st.selected = parent.or(st.tree.root);
            let id = st.instance_blueprint(res);
            if id.is_none() {
                st.selected = before;
            }
            return id.or(before).or(st.tree.root).unwrap_or_default();
        }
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
    // Blueprints made object types: a column of their own.
    let files = assets::project_files(ui, st);
    let open = st.blueprint_res.clone();
    let root_kind = st.tree.root.map(|r| st.tree.objects[r].kind);
    // (Only 2D ones in a 2D blueprint and 3D ones in a 3D one, as with the kinds.)
    let fits = |k: ObjectKind| match root_kind {
        Some(r) if r.is_2d() => !k.is_3d(),
        Some(r) if r.is_3d() => !k.is_2d(),
        _ => true,
    };
    let custom: Vec<String> = files.iter().filter(|(p, d)| !d && p.ends_with(".jblueprint") && Some(p) != open.as_ref() && object_type(st, p).is_some_and(fits)).map(|(p, _)| p.clone()).collect();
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
        if !custom.is_empty() {
            ui.separator();
            ui.vertical(|ui| {
                ui.label(RichText::new("Your objects").color(theme::text_dim()));
                for res in &custom {
                    let r = crate::icons::row(ui, st, &crate::icons::blueprint(st, res), RichText::new(crate::files::blueprint_name(res)), false).tip(format!("{} (a blueprint made an object type: its root's Object type switch)", res));
                    if r.clicked() {
                        out = Some(ObjectPick::Custom(res.clone()));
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
    if st.tile_brush.is_some() {
        use crate::state::TileTool;
        ui.horizontal(|ui| {
            for (tool, name, tip) in [
                (TileTool::Pen, "Pen", "Paints the cells the pointer goes over"),
                (TileTool::Box, "Box", "Drag a rectangle: every cell in it"),
                (TileTool::Fill, "Fill", "Click: the joined cells holding the same tile"),
                (TileTool::Pick, "Pick", "Click a tile in the view to paint with it (Alt+click does this with any tool)"),
            ] {
                if ui.selectable_label(st.tile_tool == tool, name).tip(tip).clicked() {
                    st.tile_tool = tool;
                }
            }
        });
    }
    if path.is_empty() {
        ui.label(RichText::new("Set a tileset image to pick tiles from.").color(theme::text_dim()));
        return;
    }
    let tex = st.ui_texture(ui.ctx(), &path);
    let size = tex.size_vec2();
    let cols = (size.x / tw).floor().max(1.0) as i32;
    let rows = (size.y / th).floor().max(1.0) as i32;
    let scale = (ui.available_width() / size.x).clamp(0.25, 3.0);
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

