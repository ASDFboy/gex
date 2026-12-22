//! The Properties panel: an object's transform, built-in and custom properties.

use gex_core::disk::PathExt as _;
use super::*;

// ---------------------------------------------------------------- inspector

/// Whether a joint setting does anything for this kind of joint (the rest stay hidden).
fn joint_setting_used(joint: &str, key: &str) -> bool {
    match key {
        "joint" => true,
        _ if matches!(joint, "" | "none") => false,
        "joint_axis" => joint == "hinge",
        "joint_length" => matches!(joint, "spring" | "rope"),
        "joint_stiffness" | "joint_damping" => joint == "spring",
        _ => true,
    }
}

/// A number as people write it: up to 3 decimals, no trailing zeros ("320", "0.5", "1.25").
pub fn num_text(n: f64) -> String {
    let s = format!("{:.3}", n);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

pub(crate) fn fmt(n: f64, _: std::ops::RangeInclusive<usize>) -> String {
    num_text(n)
}

/// A built-in property's name as words: border_color → "Border color" (UV, FPS... stay capitals).
pub fn prop_label(k: &str) -> String {
    // Mesh3D's collision is the same switch every other object calls Solid.
    if k == "collision" {
        return "Solid".into();
    }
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

/// Reset (an undo arrow) beside something set on this instance: back to its blueprint's value, which it
/// follows again from then on. Gives whether it was pressed.
pub(crate) fn reset_button(ui: &mut egui::Ui, st: &EditorState, id: ObjectId, key: &str) -> bool {
    st.is_set_on_instance(id, key) && ui.add(egui::Button::image(crate::icons::image(ui.ctx(), "arrow_undo")).frame(false)).tip("Reset: set on this instance, so changing the blueprint doesn't change it here. Click to put the blueprint's value back; it follows the blueprint again.").clicked()
}

pub(crate) fn transform_ui(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId) {
    use gex_core::blueprint::{ORIGIN, ORIGIN_ROTATION, POSITION, ROTATION, SCALE};
    let kind = st.tree.objects[id].kind;
    let mut t = st.tree.objects[id].transform;
    let before = t;
    let mut reset: Option<&str> = None;
    let drag = |ui: &mut egui::Ui, v: &mut f32, speed: f64, label: &str| {
        let d = egui::DragValue::new(v).speed(speed).max_decimals(3).custom_formatter(fmt);
        // Degrees: "45°"; the rest: "x 12".
        ui.add(if label == "°" { d.suffix("°") } else { d.prefix(label) });
    };
    egui::Grid::new("xform").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        let flat = kind.is_2d();
        // Menus and buttons are placed by x and y only (their size is their width and height).
        let origin_tip = "The origin: the point of this object's own picture or box that sits at its Position, in pixels from its top-left corner. A 32 × 32 sprite with origin 16, 16 has its middle there. It turns and scales around this point, the move, turn and scale handles sit on it, and its children are placed from it (a child at 0, 0 sits on it). When its size changes, the origin keeps its place on it. Scripts: self.origin_x, origin_y, origin_z.";
        if kind.is_ui() {
            ui.label("Position");
            ui.horizontal(|ui| {
                drag(ui, &mut t.position.x, 1.0, "x ");
                drag(ui, &mut t.position.y, 1.0, "y ");
                if reset_button(ui, st, id, POSITION) {
                    reset = Some(POSITION);
                }
            });
            ui.end_row();
            ui.label("Origin").tip(origin_tip);
            ui.horizontal(|ui| {
                drag(ui, &mut t.origin.x, 1.0, "x ");
                drag(ui, &mut t.origin.y, 1.0, "y ");
                if reset_button(ui, st, id, ORIGIN) {
                    reset = Some(ORIGIN);
                }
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
            if reset_button(ui, st, id, POSITION) {
                reset = Some(POSITION);
            }
        });
        ui.end_row();
        ui.label("Rotation");
        ui.horizontal(|ui| {
            if flat {
                drag(ui, &mut t.rotation.z, 1.0, "°");
            } else {
                // 3D: y up, so turning around y is yaw, around x pitch, around z roll.
                drag(ui, &mut t.rotation.y, 1.0, "yaw ");
                drag(ui, &mut t.rotation.x, 1.0, "pitch ");
                drag(ui, &mut t.rotation.z, 1.0, "roll ");
            }
            if reset_button(ui, st, id, ROTATION) {
                reset = Some(ROTATION);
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
            if reset_button(ui, st, id, SCALE) {
                reset = Some(SCALE);
            }
        });
        ui.end_row();
        ui.label("Origin").tip(origin_tip);
        ui.horizontal(|ui| {
            drag(ui, &mut t.origin.x, speed, "x ");
            drag(ui, &mut t.origin.y, speed, "y ");
            drag(ui, &mut t.origin.z, speed, "z ");
            if let Some((min, size)) = origin_box(&st.tree.objects[id]) {
                if let Some(o) = origin_picker(ui, min, size, t.origin.truncate()) {
                    t.origin.x = o.x;
                    t.origin.y = o.y;
                }
            }
            if reset_button(ui, st, id, ORIGIN) {
                reset = Some(ORIGIN);
            }
        });
        ui.end_row();
        ui.label("Origin Rotation").tip("The origin's own rotation: its children are placed turned by it, while what this object draws stays as it is. (Turn it in the view with the Origin switch and Rotate.) Scripts: self.origin_rotation.");
        ui.horizontal(|ui| {
            if flat {
                drag(ui, &mut t.origin_rotation.z, 1.0, "°");
            } else {
                drag(ui, &mut t.origin_rotation.y, 1.0, "yaw ");
                drag(ui, &mut t.origin_rotation.x, 1.0, "pitch ");
                drag(ui, &mut t.origin_rotation.z, 1.0, "roll ");
            }
            if reset_button(ui, st, id, ORIGIN_ROTATION) {
                reset = Some(ORIGIN_ROTATION);
            }
        });
        ui.end_row();
    });
    if let Some(key) = reset {
        st.reset_to_blueprint(id, key);
    } else if t != before {
        st.will_change(&format!("xform {:?}", id));
        st.tree.objects[id].transform = t;
    }
}

/// The box an object's origin is measured in (its picture or shape, from its top-left
/// corner): what the nine-point picker places the origin on. None: it has no box.
pub(crate) fn origin_box(n: &gex_core::Object) -> Option<(gex_core::glam::Vec2, gex_core::glam::Vec2)> {
    use gex_core::glam::Vec2;
    let wh = |d: f64| Vec2::new(n.num("width", d) as f32, n.num("height", d) as f32);
    let size = match n.kind {
        ObjectKind::Sprite2D => Some(wh(32.0)),
        ObjectKind::Collider2D => Some(gex_core::shapes::collider_box(n)),
        ObjectKind::Body2D if matches!(n.text("shape"), "circle" | "ball") => Some(Vec2::splat(n.num("radius", 16.0) as f32 * 2.0)),
        ObjectKind::Body2D => Some(wh(32.0)),
        ObjectKind::Canvas2D => Some(wh(256.0)),
        ObjectKind::TileMap2D => {
            // Its cells as drawn, "@c,r" header (cells left of or above the origin) included.
            let (c0, r0, c1, r1) = gex_core::tiles::parse(n.text("tiles")).bounds();
            let t = Vec2::new(n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
            let min = Vec2::new(c0 as f32, r0 as f32) * t;
            return Some((min, Vec2::new(c1 as f32, r1 as f32) * t - min)).filter(|(_, s)| s.x > 0.0 && s.y > 0.0);
        }
        _ if n.kind.is_ui() && n.num("width", 0.0) > 0.0 => Some(wh(100.0)),
        _ => None,
    };
    size.map(|s| (Vec2::ZERO, s))
}

/// The nine-point origin picker: a small grid that opens nine boxes when hovered (top-left to
/// bottom-right of the box at `min`, `size` big); the origin picked, if one was.
fn origin_picker(ui: &mut egui::Ui, min: gex_core::glam::Vec2, size: gex_core::glam::Vec2, now: gex_core::glam::Vec2) -> Option<gex_core::glam::Vec2> {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let open_id = ui.id().with("origin picker open");
    let mut open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    let c = if r.hovered() || open { theme::accent() } else { theme::text_dim() };
    // The button: nine dots, the one nearest the origin filled.
    let at = |i: usize, j: usize| rect.min + egui::vec2(3.0 + i as f32 * 6.0, 3.0 + j as f32 * 6.0);
    let near = |v: f32, s: f32| if s <= 0.0 { 0 } else { ((v / s) * 2.0).round().clamp(0.0, 2.0) as usize };
    let (ni, nj) = (near(now.x - min.x, size.x), near(now.y - min.y, size.y));
    for j in 0..3 {
        for i in 0..3 {
            let p = at(i, j);
            if (i, j) == (ni, nj) {
                ui.painter().rect_filled(egui::Rect::from_center_size(p, egui::vec2(4.0, 4.0)), 0.0, c);
            } else {
                ui.painter().rect_stroke(egui::Rect::from_center_size(p, egui::vec2(3.0, 3.0)), 0.0, egui::Stroke::new(1.0, c), egui::StrokeKind::Inside);
            }
        }
    }
    let r = r.tip("Put the origin on a corner, an edge's middle or the middle");
    if r.hovered() || r.clicked() {
        open = true;
    }
    let mut picked = None;
    if open {
        let names = [["top left", "top middle", "top right"], ["left middle", "middle", "right middle"], ["bottom left", "bottom middle", "bottom right"]];
        let area = egui::Area::new(open_id.with("area")).order(egui::Order::Foreground).fixed_pos(rect.left_bottom() + egui::vec2(-30.0, 2.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let (all, _) = ui.allocate_exact_size(egui::vec2(3.0 * 22.0 + 2.0 * 3.0, 3.0 * 22.0 + 2.0 * 3.0), egui::Sense::hover());
                for (j, row) in names.iter().enumerate() {
                    for (i, name) in row.iter().enumerate() {
                        let cell = egui::Rect::from_min_size(all.min + egui::vec2(i as f32 * 25.0, j as f32 * 25.0), egui::vec2(22.0, 22.0));
                        let r = ui.interact(cell, open_id.with((i, j)), egui::Sense::click()).on_hover_text(*name);
                        let on = (i, j) == (ni, nj);
                        let fill = if on { theme::accent() } else if r.hovered() { theme::accent_dim() } else { Color32::TRANSPARENT };
                        ui.painter().rect_filled(cell, 2.0, fill);
                        ui.painter().rect_stroke(cell, 2.0, egui::Stroke::new(1.0, theme::text_dim()), egui::StrokeKind::Inside);
                        if r.clicked() {
                            picked = Some(min + gex_core::glam::Vec2::new(size.x * i as f32 / 2.0, size.y * j as f32 / 2.0));
                        }
                    }
                }
            });
        });
        // Closes once the pointer has left both (or after a pick).
        let over = ui.ctx().pointer_hover_pos().is_some_and(|p| area.response.rect.expand(6.0).contains(p) || rect.expand(4.0).contains(p));
        if picked.is_some() || !over {
            open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    picked
}

/// A Sprite2D's Part: a list of its picture's parts (slices). Picking one sizes the sprite to it
/// and puts its origin where the part's is (or in its middle).
fn part_ui(ui: &mut egui::Ui, st: &mut EditorState, id: gex_core::ObjectId) {
    let n = &st.tree.objects[id];
    let cur = n.text("part").to_string();
    let parts = st.picture_meta(n.text("texture")).map(|(m, _)| m.parts.clone()).unwrap_or_default();
    let mut pick: Option<Option<gex_core::render::Part>> = None;
    let text = if cur.is_empty() { "(all of it)".to_string() } else if parts.iter().any(|p| p.name == cur) { cur.clone() } else { format!("{} (not in the picture)", cur) };
    let r = egui::ComboBox::from_id_salt(("part", id)).selected_text(text).show_ui(ui, |ui| {
        if ui.selectable_label(cur.is_empty(), "(all of it)").clicked() && !cur.is_empty() {
            pick = Some(None);
        }
        for p in &parts {
            if ui.selectable_label(cur == p.name, format!("{}  {}×{}", p.name, p.rect[2], p.rect[3])).clicked() && cur != p.name {
                pick = Some(Some(p.clone()));
            }
        }
    });
    if parts.is_empty() {
        r.response.tip("Its picture has no parts yet: open it in the Sprite editor and make some with the Slice tool (C)");
    }
    let Some(p) = pick else { return };
    st.will_change(&format!("prop {:?} part", id));
    let o = &mut st.tree.objects[id];
    match p {
        Some(p) => {
            o.props.insert("part".into(), Variant::Text(p.name.clone()));
            o.props.insert("width".into(), Variant::Num(p.rect[2] as f64));
            o.props.insert("height".into(), Variant::Num(p.rect[3] as f64));
            let [x, y] = p.origin.unwrap_or([p.rect[2] as i32 / 2, p.rect[3] as i32 / 2]);
            o.transform.origin.x = x as f32;
            o.transform.origin.y = y as f32;
        }
        None => {
            o.props.insert("part".into(), Variant::Text(String::new()));
        }
    }
}

/// Edits a property value; true when it changed.
/// A built-in property's editor: a list for choices, a slider for numbers with a range,
/// otherwise the plain editor for its type.
pub(crate) fn prop_ui(ui: &mut egui::Ui, v: &mut Variant, key: &str, info: &gex_core::props::PropInfo) -> bool {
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

/// The most a TileMap2D's tiles text box grows to before it scrolls.
pub(crate) const TILES_BOX_HEIGHT: f32 = 200.0;

pub fn variant_ui(ui: &mut egui::Ui, v: &mut Variant, key: &str) -> bool {
    match v {
        Variant::Null => {
            ui.label(RichText::new("NULL").color(theme::text_dim()));
            false
        }
        Variant::Bool(b) => ui.checkbox(b, "").changed(),
        Variant::Num(n) => ui.add(egui::DragValue::new(n).speed(if key == "zoom" || key == "energy" { 0.01 } else { 0.5 }).max_decimals(3).custom_formatter(fmt)).changed(),
        // A big map's tiles text would push the tile palette (and all below) far down: it scrolls instead.
        Variant::Text(s) if key == "tiles" => egui::ScrollArea::vertical()
            .id_salt("tiles text")
            .max_height(TILES_BOX_HEIGHT)
            .min_scrolled_height(TILES_BOX_HEIGHT * 0.8)
            .auto_shrink([false, true])
            .show(ui, |ui| ui.add(egui::TextEdit::multiline(s).code_editor().desired_rows(3).desired_width(f32::INFINITY)).changed())
            .inner,
        Variant::Text(s) if key == "animations" || key == "text" && s.contains('\n') => {
            ui.add(egui::TextEdit::multiline(s).code_editor().desired_rows(3).desired_width(f32::INFINITY)).changed()
        }
        Variant::Text(s) => ui.add(egui::TextEdit::singleline(s).desired_width(f32::INFINITY)).changed(),
        Variant::Res(s) => asset_field(ui, s, "drop an asset here", f32::INFINITY, res_filter(key)),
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
pub(crate) fn show_variant(v: &Variant) -> String {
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

thread_local! {
    /// The open project's folder (for the asset pickers).
    static PROJECT_DIR: std::cell::RefCell<std::path::PathBuf> = Default::default();
}

/// Tells the asset pickers which project is open (each frame; cheap).
pub fn set_project_dir(dir: &std::path::Path) {
    PROJECT_DIR.with_borrow_mut(|d| {
        if d.as_path() != dir {
            *d = dir.to_path_buf();
        }
    });
}

/// The project's files that `keep` takes, as res:// paths (hidden folders left out).
fn project_assets(keep: fn(&str) -> bool) -> Vec<String> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, keep: fn(&str) -> bool, out: &mut Vec<String>) {
        for e in gex_core::disk::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.fs_is_dir() {
                walk(root, &path, keep, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                let res = format!("res://{}", rel.to_string_lossy().replace('\\', "/"));
                if keep(&res) {
                    out.push(res);
                }
            }
        }
    }
    let root = PROJECT_DIR.with_borrow(|d| d.clone());
    let mut out = Vec::new();
    if !root.as_os_str().is_empty() {
        walk(&root, &root, keep, &mut out);
    }
    out.sort();
    out
}

/// Which files a property's "…" list offers: pictures for a texture or a tileset, sounds for a
/// stream...
pub fn res_filter(key: &str) -> fn(&str) -> bool {
    match key {
        "shader" => |r: &str| r.ends_with(".wgsl") || r.ends_with(".jshader"),
        "font" => |r: &str| [".ttf", ".otf", ".fnt"].iter().any(|x| r.to_lowercase().ends_with(x)),
        "stream" => |r: &str| gex_assets::formats::is_audio(r) || gex_assets::formats::is_tracker(r),
        "clips" => |r: &str| r.ends_with(".anim") || r.ends_with(".janim"),
        k if k.contains("texture") || k.ends_with("_map") || k.starts_with("face_") || k == "heightmap" || k == "tileset" => gex_assets::formats::is_image,
        _ => any_asset,
    }
}

/// Any file that isn't GEX's own working data.
pub fn any_asset(res: &str) -> bool {
    !res.ends_with(".sprite") && !res.ends_with(".jproj")
}

/// A field for an asset path: type it, drop an asset from Assets on it, or pick one with the
/// button beside it (the project's files that `keep` takes). True when it changed.
pub fn asset_field(ui: &mut egui::Ui, s: &mut String, hint: &str, width: f32, keep: fn(&str) -> bool) -> bool {
    ui.horizontal(|ui| {
        let w = if width.is_finite() { width } else { (ui.available_width() - 30.0).max(60.0) };
        let r = ui.add(egui::TextEdit::singleline(s).hint_text(hint).desired_width(w));
        let mut changed = r.changed();
        if let Some(p) = r.dnd_release_payload::<AssetPath>() {
            *s = p.0.clone();
            changed = true;
        }
        let list_id = r.id.with("asset list");
        let menu = ui.menu_button("…", |ui| {
            // Looked up when the list opens, not every frame.
            let list: Vec<String> = ui.data_mut(|d| d.get_temp(list_id)).unwrap_or_else(|| {
                let l = project_assets(keep);
                ui.data_mut(|d| d.insert_temp(list_id, l.clone()));
                l
            });
            ui.set_max_height(320.0);
            if list.is_empty() {
                ui.label(RichText::new("No matching files in the project yet.").color(theme::text_dim()));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                if !s.is_empty() && ui.button(RichText::new("None").color(theme::text_dim())).clicked() {
                    s.clear();
                    changed = true;
                    ui.close();
                }
                for res in &list {
                    if ui.selectable_label(s == res, res.trim_start_matches("res://")).clicked() {
                        *s = res.clone();
                        changed = true;
                        ui.close();
                    }
                }
            });
        });
        if menu.inner.is_none() {
            ui.data_mut(|d| d.remove::<Vec<String>>(list_id));
        }
        menu.response.tip("Pick a file from the project (or drop one from Assets on the field)");
        changed
    })
    .inner
}

pub fn inspector(ui: &mut egui::Ui, st: &mut EditorState) {
    // Several selected: a change to the one shown goes to all of them (edit_like).
    let others: Vec<ObjectId> = if st.playing.is_none() { st.selection.iter().copied().filter(|o| Some(*o) != st.selected).collect() } else { Vec::new() };
    let before = st.selected.filter(|_| !others.is_empty()).and_then(|id| st.tree.get(id).cloned().map(|n| (id, n)));
    inspector_one(ui, st);
    if let Some((id, n)) = before {
        st.edit_like(id, &n, &others);
    }
}

/// Properties while the game runs: its live values, and changes go straight into the running
/// game (for this run only; the blueprint stays as it was).
fn live_inspector(ui: &mut egui::Ui, p: &mut crate::state::Playing, id: ObjectId) {
    use gex_script::thread::LiveEdit;
    let Some(n) = p.tree.get(id) else {
        ui.label("This object isn't in the running game (it was destroyed).");
        return;
    };
    let mut n = n.clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new(&n.name).strong());
        if ui.checkbox(&mut n.visible, "Visible").changed() {
            p.handle.edit(id, LiveEdit::Visible(n.visible));
        }
    });
    ui.label(RichText::new("Live values from the running game. Changes here last until it stops.").small().color(theme::good()));
    ui.separator();
    let mut edits = Vec::new();
    egui::Grid::new("live").num_columns(2).show(ui, |ui| {
        let mut t = n.transform;
        let row = |ui: &mut egui::Ui, name: &str, v: &mut gex_core::glam::Vec3, speed: f64| {
            ui.label(name);
            let r = ui.horizontal(|ui| [&mut v.x, &mut v.y, &mut v.z].into_iter().map(|f| ui.add(egui::DragValue::new(f).speed(speed)).changed()).collect::<Vec<_>>().contains(&true)).inner;
            ui.end_row();
            r
        };
        let moved = row(ui, "Position", &mut t.position, 1.0) | row(ui, "Rotation", &mut t.rotation, 1.0) | row(ui, "Scale", &mut t.scale, 0.01);
        if moved {
            edits.push(LiveEdit::Transform(t));
        }
        // The object's own look settings (editor_icon...) aren't shown.
        for (k, v) in n.props.iter().filter(|(k, _)| !k.starts_with("editor_")) {
            ui.label(prop_label(k)).tip(format!("In scripts: self.{}", k));
            let mut v = v.clone();
            let changed = match &mut v {
                Variant::Num(x) => ui.add(egui::DragValue::new(x).speed(0.1)).changed(),
                Variant::Bool(b) => ui.checkbox(b, "").changed(),
                Variant::Color(c) => ui.color_edit_button_rgba_unmultiplied(c).changed(),
                Variant::Text(s) => {
                    // (What's typed stays while the box has the keyboard; the game's value
                    // coming back each moment would undo it.)
                    let key = ui.id().with(("live text", id, k.as_str()));
                    let mut buf = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| s.clone());
                    let r = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(160.0));
                    if r.has_focus() {
                        ui.data_mut(|d| d.insert_temp(key, buf.clone()));
                    } else {
                        ui.data_mut(|d| d.remove::<String>(key));
                    }
                    if r.lost_focus() && buf != *s {
                        *s = buf;
                        true
                    } else {
                        false
                    }
                }
                other => {
                    ui.label(show_variant(other));
                    false
                }
            };
            if changed {
                edits.push(LiveEdit::Prop(k.clone(), v));
            }
            ui.end_row();
        }
    });
    // Shown changed at once (the game's own copy comes back a moment later).
    for e in edits {
        if let Some(o) = p.tree.objects.get_mut(id) {
            match &e {
                LiveEdit::Transform(t) => o.transform = *t,
                LiveEdit::Visible(v) => o.visible = *v,
                LiveEdit::Prop(k, v) => {
                    o.props.insert(k.clone(), v.clone());
                }
            }
        }
        p.handle.edit(id, e);
    }
    if let Some(o) = p.tree.objects.get_mut(id) {
        o.visible = n.visible;
    }
}

fn inspector_one(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:properties");
    let Some(id) = st.selected else {
        ui.label("Select an object to see its properties.");
        return;
    };
    if let Some(p) = &mut st.playing {
        live_inspector(ui, p, id);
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
        let r = ui.add_enabled(renamable, egui::TextEdit::singleline(&mut name).desired_width(160.0));
        let (typing, naming) = (r.has_focus(), egui::Id::new("object being named"));
        if r.named("Name", "The object's name: what shows in Instances and what scripts find it by, as in OBJECT(\"../Player\"). Names inside an instance belong to its blueprint.").changed() && !name.is_empty() && !name.contains('/') {
            st.will_change(&format!("name {:?}", id));
            st.tree.objects[id].name = name;
            ui.data_mut(|d| d.insert_temp(naming, id));
        }
        // Typed: it gets a name of its own (not while typing: "Box1" on the way to "Box12").
        if let Some(n) = ui.data(|d| d.get_temp::<ObjectId>(naming)).filter(|n| !typing || *n != id) {
            ui.data_mut(|d| d.remove::<ObjectId>(naming));
            st.own_name(n);
        }
        let mut vis = st.tree.objects[id].visible;
        if ui.checkbox(&mut vis, "Visible").tip("Whether it's drawn. Hiding an object hides everything inside it too. Scripts: self.visible.").changed() {
            st.will_change("visible");
            st.tree.objects[id].visible = vis;
        }
        if reset_button(ui, st, id, gex_core::blueprint::VISIBLE) {
            st.reset_to_blueprint(id, gex_core::blueprint::VISIBLE);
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
        // A blueprint's root (not the main one's): offered as a kind of object of its own.
        let main = st.blueprint_res.as_deref().is_none_or(|r| r == st.project.config.main_blueprint);
        if Some(id) == st.tree.root && !main {
            let prop = crate::panels::OBJECT_TYPE_PROP;
            let mut on = st.tree.objects[id].prop(prop).is_some_and(|v| v.as_bool());
            if ui.checkbox(&mut on, "Object type").tip("This blueprint is offered in + Object (in a column of its own) instead of + Instance, as a kind of object of its own. Each one placed is still an instance of it, so changing this blueprint changes them all.").changed() {
                st.will_change("object type");
                if on {
                    st.tree.objects[id].props.insert(prop.into(), gex_core::Variant::Bool(true));
                } else {
                    st.tree.objects[id].props.remove(prop);
                }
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
        ui.label(RichText::new(format!("{} objects selected: a change here changes each of them that has it", n_sel)).small().color(theme::accent()));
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
        let keys: Vec<String> = st.tree.objects[id].props.keys().filter(|k| !defaults.contains(&k.as_str()) && k.as_str() != crate::icons::PROP && k.as_str() != crate::panels::OBJECT_TYPE_PROP && k.as_str() != COLOR_PROP && !k.starts_with("editor_") && !vars.contains(k)).cloned().collect();
        let mut remove = None;
        let mut reset: Option<String> = None;
        let from_blueprint: Vec<String> = st.instance_base(id).map(|b| b.props.keys().cloned().collect()).unwrap_or_default();
        // (No grid at all when there are none: an empty one leaves a gap.)
        if !keys.is_empty() {
        egui::Grid::new("custom props").num_columns(3).spacing([8.0, 4.0]).striped(true).show(ui, |ui| {
            for k in keys {
                ui.label(RichText::new(&k).color(theme::c_event()));
                let mut v = st.tree.objects[id].props[&k].clone();
                if variant_ui(ui, &mut v, &k) {
                    st.will_change(&format!("prop {:?} {}", id, k));
                    st.tree.objects[id].props.insert(k.clone(), v);
                }
                // On an instance, a property its blueprint has can be reset, not removed.
                if from_blueprint.contains(&k) {
                    if reset_button(ui, st, id, &k) {
                        reset = Some(k.clone());
                    }
                } else if ui.small_button("✖").tip("remove this property").clicked() {
                    remove = Some(k.clone());
                }
                ui.end_row();
            }
        });
        }
        if let Some(k) = remove {
            st.will_change("remove prop");
            st.tree.objects[id].props.remove(&k);
        }
        if let Some(k) = reset {
            st.reset_to_blueprint(id, &k);
        }
        // Custom properties: what scripts see as self.<name>.
        let mem_id = egui::Id::new("new prop name");
        let mut name: String = ui.data_mut(|d| d.get_temp(mem_id).unwrap_or_default());
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut name).hint_text("new_property").desired_width(120.0)).tip("Its name (scripts: self.<name>). Left empty, it gets one you can see in the list");
            let taken = |n: &str| st.tree.objects[id].props.contains_key(n) || defaults.contains(&n);
            let ok = name.is_empty() || (jlb::value::is_ident(&name) && !taken(&name));
            let r = ui.add_enabled_ui(ok, |ui| ui.menu_button("+ Property", crate::values::type_menu)).inner;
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
        let mut in_group: Vec<&String> = order.iter().filter(|k| gex_core::props::info(kind, k).group == group).collect();
        // No joint: only the switch for one (its settings would be clutter).
        if group == "Joint" {
            in_group.retain(|k| joint_setting_used(st.tree.objects[id].text("joint"), k));
        }
        // (Set up under Tiles.)
        in_group.retain(|k| kind != ObjectKind::TileMap2D || !matches!(k.as_str(), "autotile" | "terrains"));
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
                    if k == "part" {
                        part_ui(ui, st, id);
                    } else if prop_ui(ui, &mut v, k, &info) {
                        st.will_change(&format!("prop {:?} {}", id, k));
                        if let ("width" | "height" | "radius", Some(new)) = (k.as_str(), v.as_f64()) {
                            st.tree.objects[id].keep_origin_on_resize(k, new);
                        }
                        st.tree.objects[id].props.insert(k.clone(), v);
                    }
                    if reset_button(ui, st, id, k) {
                        st.reset_to_blueprint(id, k);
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
                    if reset_button(ui, st, id, k) {
                        st.reset_to_blueprint(id, k);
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
        groups_box(ui, st, id);
    });
    remember(st, &okey, "Groups", h.openness, now);
}

/// The Groups box: "enemies, pickups". What's typed stays as typed while the box is in use (the
/// comma and space on the way to a second group too); the object's groups follow it.
pub(crate) fn groups_box(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId) {
    let list = |t: &str| t.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect::<Vec<_>>();
    let key = egui::Id::new(("groups box", id));
    let now = &st.tree.objects[id].groups;
    // (Typed text that no longer says what the object has, as after Undo, is dropped.)
    let typed: Option<String> = ui.data(|d| d.get_temp(key)).filter(|t: &String| list(t) == *now);
    let mut groups = typed.unwrap_or_else(|| now.join(", "));
    let r = ui.add(egui::TextEdit::singleline(&mut groups).id_salt(key).hint_text("enemies, pickups").desired_width(f32::INFINITY));
    if r.changed() {
        let new = list(&groups);
        if new != st.tree.objects[id].groups {
            st.will_change("groups");
            st.tree.objects[id].groups = new;
        }
    }
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, groups));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
    }
}

/// The name the Properties panel remembers an object under: its blueprint and its path in it
/// (an instance's objects have the instance in their path, so each instance has its own).
pub fn inspector_key(st: &EditorState, id: ObjectId) -> String {
    format!("{}|{}", st.blueprint_res.as_deref().unwrap_or(""), st.tree.path_of(id))
}

/// Keeps a section's folding once it has finished opening or closing.
pub(crate) fn remember(st: &mut EditorState, key: &str, section: &str, openness: f32, now: f64) {
    if openness >= 1.0 {
        st.inspector_mem.set_open(key, section, true, now);
    } else if openness <= 0.0 {
        st.inspector_mem.set_open(key, section, false, now);
    }
}

#[cfg(test)]
mod joint_tests {
    #[test]
    fn only_the_joint_settings_a_kind_uses_show() {
        let shown = |j: &str| ["joint", "joint_to", "joint_axis", "joint_length", "joint_stiffness"].into_iter().filter(|k| super::joint_setting_used(j, k)).collect::<Vec<_>>();
        assert_eq!(shown("none"), ["joint"]);
        assert_eq!(shown("hinge"), ["joint", "joint_to", "joint_axis"]);
        assert_eq!(shown("ball"), ["joint", "joint_to"]);
        assert_eq!(shown("rope"), ["joint", "joint_to", "joint_length"]);
        assert_eq!(shown("spring"), ["joint", "joint_to", "joint_length", "joint_stiffness"]);
    }
}

#[cfg(test)]
mod picker_tests {
    #[test]
    fn the_asset_picker_lists_matching_project_files() {
        let dir = std::env::temp_dir().join(format!("gex-picker-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        gex_core::disk::create_dir_all(dir.join("art")).unwrap();
        gex_core::disk::create_dir_all(dir.join(".trash")).unwrap();
        for f in ["art/hero.png", "art/hero.png.sprite", "main.jblueprint", ".trash/old.png"] {
            gex_core::disk::write(dir.join(f), b"x").unwrap();
        }
        super::set_project_dir(&dir);
        assert_eq!(super::project_assets(gex_assets::formats::is_image), vec!["res://art/hero.png".to_string()]);
        assert_eq!(super::project_assets(super::any_asset), vec!["res://art/hero.png".to_string(), "res://main.jblueprint".to_string()]);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    /// A TileMap2D's Tileset "…" list offers pictures (it once listed scripts and blueprints).
    #[test]
    fn asset_lists_offer_the_right_files() {
        let tileset = super::res_filter("tileset");
        assert!(tileset("res://tiles.png") && !tileset("res://main.jblueprint") && !tileset("res://mover.jlb"));
        let clips = super::res_filter("clips");
        assert!(clips("res://animations/main.anim") && !clips("res://tiles.png"));
        assert!(super::res_filter("texture")("res://a.png") && !super::res_filter("stream")("res://a.png"));
    }


    /// A tile map's origin picker covers its cells as drawn, those an "@c,r" header puts left
    /// of and above the origin included.
    #[test]
    fn origin_box_of_a_tile_map_with_cells_before_the_origin() {
        use gex_core::glam::Vec2;
        let mut n = gex_core::object::Object::new("Map", gex_core::object::ObjectKind::TileMap2D);
        n.props.insert("tiles".into(), gex_core::Variant::Text("@-2,-1\n1,1,1\n1,1,1".into()));
        assert_eq!(super::origin_box(&n), Some((Vec2::new(-64.0, -32.0), Vec2::new(96.0, 64.0))));
        n.props.insert("tiles".into(), gex_core::Variant::Text("1,1\n1,1\n1,1".into()));
        assert_eq!(super::origin_box(&n), Some((Vec2::ZERO, Vec2::new(64.0, 96.0))));
    }

    /// A big map's tiles text box stops growing (it scrolls), so the tile palette below it
    /// stays in reach (it was pushed hundreds of lines down).
    #[test]
    fn a_big_tiles_text_box_scrolls_instead_of_growing() {
        let row = vec!["-1"; 80].join(",");
        let mut v = gex_core::Variant::Text(vec![row.as_str(); 40].join("\n"));
        let ctx = eframe::egui::Context::default();
        let mut h = 0.0;
        for _ in 0..3 {
            let _ = ctx.run_ui(Default::default(), |ui| {
                let top = ui.cursor().top();
                super::variant_ui(ui, &mut v, "tiles");
                h = ui.cursor().top() - top;
            });
        }
        assert!(h > 100.0 && h <= super::TILES_BOX_HEIGHT + 10.0, "the box is {} high", h);
    }
}
