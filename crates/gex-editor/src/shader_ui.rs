//! The node shader editor: a .jshader's boxes and wires on a canvas you pan and zoom. Boxes
//! come from the list on the left (or a right click, Space or Tab on the canvas); drag from an
//! output's dot to an input's dot to wire them; numbers and colors that aren't wired are typed
//! on the box. It goes wherever a .wgsl does (a Sprite2D's or Mesh3D's shader, the full-screen
//! post_shader), and the blueprint view shows it as it changes.

use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use gex_core::shader_graph::{op, Def, Graph, In, Kind, Link, Node, Op, T, OPS, OUTPUT};

use crate::docs::Tip as _;
use crate::state::EditorState;
use crate::theme;

const W: f32 = 176.0;
const HEAD: f32 = 22.0;
const ROW: f32 = 21.0;

struct Ed {
    graph: Graph,
    /// The text last read or written.
    synced: String,
    pan: Vec2,
    zoom: f32,
    selected: Option<u32>,
    /// A wire being dragged from an output: (box, output).
    wire: Option<(u32, usize)>,
    undo: Vec<Graph>,
    redo: Vec<Graph>,
    /// Where the add-a-box menu was asked for (canvas units).
    add_at: Option<Pos2>,
    find: String,
    show_code: bool,
    /// Changed since the file was last written (with "Apply as you change").
    pending: bool,
    /// A number is being dragged (its undo step is already kept).
    value_drag: bool,
}

thread_local! {
    static EDS: RefCell<HashMap<String, Ed>> = RefCell::new(HashMap::new());
}

pub fn new_shader_text() -> String {
    Graph::new(Kind::Sprite).to_text()
}

/// A wire's or dot's color, by what it carries.
fn type_color(t: T) -> Color32 {
    match t {
        T::F => Color32::from_rgb(150, 200, 110),
        T::V2 => Color32::from_rgb(110, 180, 230),
        T::V3 => Color32::from_rgb(220, 180, 90),
        T::V4 => Color32::from_rgb(220, 120, 200),
    }
}

fn group_color(g: &str) -> Color32 {
    match g {
        "Output" => Color32::from_rgb(170, 70, 70),
        "Input" => Color32::from_rgb(60, 110, 160),
        "Constant" => Color32::from_rgb(90, 120, 70),
        "Math" => Color32::from_rgb(80, 80, 95),
        "Vector" => Color32::from_rgb(100, 90, 60),
        "Color" => Color32::from_rgb(130, 70, 120),
        "UV" => Color32::from_rgb(60, 120, 120),
        _ => Color32::from_rgb(110, 90, 140),
    }
}

/// A box's rows: max(inputs, outputs), plus one for a constant's value.
fn rows(o: &Op) -> usize {
    o.inputs.len().max(o.outputs.len()) + usize::from(o.constant > 0)
}

fn box_rect(n: &Node, o: &Op, origin: Pos2, zoom: f32) -> Rect {
    let h = HEAD + ROW * rows(o) as f32 + 6.0;
    Rect::from_min_size(origin + Vec2::new(n.x, n.y) * zoom, Vec2::new(W, h) * zoom)
}

fn in_pin(r: Rect, i: usize, zoom: f32) -> Pos2 {
    Pos2::new(r.left(), r.top() + (HEAD + ROW * (i as f32 + 0.5)) * zoom)
}

fn out_pin(r: Rect, k: usize, zoom: f32) -> Pos2 {
    Pos2::new(r.right(), r.top() + (HEAD + ROW * (k as f32 + 0.5)) * zoom)
}

fn wire_shape(a: Pos2, b: Pos2, color: Color32, zoom: f32) -> egui::Shape {
    let d = ((b.x - a.x).abs() * 0.5).max(40.0 * zoom);
    egui::Shape::CubicBezier(egui::epaint::CubicBezierShape::from_points_stroke([a, a + Vec2::new(d, 0.0), b - Vec2::new(d, 0.0), b], false, Color32::TRANSPARENT, Stroke::new(2.0 * zoom.max(0.6), color)))
}

/// What a typed-in input holds now.
fn value_of(n: &Node, o: &Op, i: usize) -> Option<[f32; 4]> {
    n.values.get(i).copied().or(match o.inputs.get(i).map(|x| x.2) {
        Some(Def::N(v)) => Some(v),
        _ => None,
    })
}

fn set_value(n: &mut Node, o: &Op, i: usize, v: [f32; 4]) {
    while n.values.len() <= i {
        let k = n.values.len();
        let d = match o.inputs.get(k).map(|x| x.2) {
            Some(Def::N(v)) => v,
            _ => [0.0, 0.0, 0.0, 1.0],
        };
        n.values.push(d);
    }
    n.values[i] = v;
}

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    let Some(text) = st.scripts.get(res).map(|s| s.text.clone()) else { return };
    EDS.with(|eds| {
        let mut eds = eds.borrow_mut();
        if eds.get(res).is_none_or(|e| e.synced != text) {
            match Graph::parse(&text) {
                Ok(g) => {
                    let keep = eds.remove(res);
                    let mut e = Ed { graph: g, synced: text.clone(), pan: Vec2::new(30.0, 30.0), zoom: 1.0, selected: None, wire: None, undo: Vec::new(), redo: Vec::new(), add_at: None, find: String::new(), show_code: false, pending: false, value_drag: false };
                    if let Some(k) = keep {
                        (e.pan, e.zoom, e.undo, e.show_code) = (k.pan, k.zoom, k.undo, k.show_code);
                    }
                    eds.insert(res.to_string(), e);
                }
                Err(err) => {
                    ui.colored_label(theme::bad(), format!("This node shader can't be read: {}", err));
                    if ui.button("Start it over").clicked() {
                        if let Some(s) = st.scripts.get_mut(res) {
                            s.text = new_shader_text();
                        }
                    }
                    return;
                }
            }
        }
        eds.retain(|r, _| st.scripts.contains_key(r));
        let Some(ed) = eds.get_mut(res) else { return };
        let before = ed.graph.clone();
        editor(ui, st, res, ed);
        if ed.graph != before {
            let t = ed.graph.to_text();
            ed.synced = t.clone();
            ed.pending = true;
            if let Some(s) = st.scripts.get_mut(res) {
                s.text = t;
            }
        }
        // Applied (written, so the blueprint view and the game use it) once nothing's being
        // dragged, when it makes a shader.
        let apply = ui.data(|d| d.get_temp::<bool>(egui::Id::new("jshader apply"))).unwrap_or(true);
        let dragging = ui.input(|i| i.pointer.any_down());
        if ed.pending && apply && !dragging && ed.graph.to_wgsl().is_ok() {
            ed.pending = false;
            st.save_script(res);
        }
    });
}

/// Every box, everywhere (with each change kept for undo).
fn editor(ui: &mut egui::Ui, st: &mut EditorState, res: &str, ed: &mut Ed) {
    let ctx = ui.ctx().clone();
    let code = ed.graph.to_wgsl();
    let apply_id = egui::Id::new("jshader apply");
    let mut apply: bool = ui.data(|d| d.get_temp(apply_id)).unwrap_or(true);
    // The top bar.
    ui.horizontal(|ui| {
        let dirty = st.scripts.get(res).is_some_and(|s| s.dirty());
        if ui.add_enabled(dirty, egui::Button::image_and_text(crate::icons::image(ui.ctx(), "disk"), "Save")).tip(crate::shortcuts::tip("Writes the file", "save")).clicked() {
            st.save_script(res);
            ed.pending = false;
        }
        ui.checkbox(&mut apply, "Apply as you change").tip("Writes the file as you change it, so the blueprint view (and a game started from it) shows it at once");
        ui.separator();
        ui.label("For");
        let mut kind = ed.graph.kind;
        egui::ComboBox::from_id_salt("jshader kind").selected_text(kind.name()).show_ui(ui, |ui| {
            for k in Kind::ALL {
                ui.selectable_value(&mut kind, k, k.name()).on_hover_text(match k {
                    Kind::Sprite => "A Sprite2D's shader (or DRAW_SPRITE's shader:)",
                    Kind::Post => "Over the whole finished picture (the graphics setting post_shader, or POST_SHADER)",
                    Kind::Material => "A Mesh3D's shader: the surface before lighting",
                });
            }
        });
        if kind != ed.graph.kind {
            ed.undo.push(ed.graph.clone());
            ed.graph.kind = kind;
        }
        // Put it to use.
        match ed.graph.kind {
            Kind::Sprite | Kind::Material => {
                let want = if ed.graph.kind == Kind::Sprite { gex_core::ObjectKind::Sprite2D } else { gex_core::ObjectKind::Mesh3D };
                let sel = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == want));
                if ui.add_enabled(sel.is_some(), egui::Button::new(format!("Use on the selected {}", if want == gex_core::ObjectKind::Sprite2D { "Sprite2D" } else { "Mesh3D" }))).tip("Sets its shader property to this file").clicked() {
                    if let Some(id) = sel {
                        st.will_change("shader");
                        st.tree.objects[id].props.insert("shader".into(), gex_core::Variant::Res(res.to_string()));
                        st.status = format!("{} uses {}", st.tree.objects[id].name, res);
                    }
                }
            }
            Kind::Post => {
                let on = st.project.config.graphics.post_shader.0 == res;
                if ui.add_enabled(!on, egui::Button::new(if on { "The game's full-screen shader" } else { "Use for the whole game" })).tip("Sets the graphics setting post_shader to this file (Project settings → Graphics)").clicked() {
                    st.project.config.graphics.post_shader = gex_core::settings::FileSetting(res.to_string());
                    st.status = match st.project.save() {
                        Ok(_) => format!("the game's full-screen shader is {}", res),
                        Err(e) => format!("couldn't save the project settings: {}", e),
                    };
                }
            }
        }
        ui.separator();
        match &code {
            Ok(_) => ui.label(RichText::new("✔ makes a shader").small().color(theme::text_dim())),
            Err(e) => ui.label(RichText::new(format!("✖ {}", e)).small().color(theme::bad())),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.toggle_value(&mut ed.show_code, "WGSL").on_hover_text("The shader code the boxes make (to learn from, or to copy into a .wgsl)");
        });
    });
    ui.data_mut(|d| d.insert_temp(apply_id, apply));
    let full = ui.available_rect_before_wrap();
    let list_w = 170.0;
    let code_w = if ed.show_code { (full.width() * 0.35).clamp(220.0, 520.0) } else { 0.0 };
    let list = Rect::from_min_max(full.min, Pos2::new(full.min.x + list_w, full.max.y));
    let canvas = Rect::from_min_max(Pos2::new(list.max.x + 4.0, full.min.y), Pos2::new(full.max.x - code_w - if ed.show_code { 4.0 } else { 0.0 }, full.max.y));
    let code_rect = Rect::from_min_max(Pos2::new(full.max.x - code_w, full.min.y), full.max);
    let clip = ui.clip_rect();
    let mut child = |r: Rect| {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
        c.set_clip_rect(r.intersect(clip));
        c
    };
    // The boxes to add.
    {
        let mut ui = child(list);
        ui.add(egui::TextEdit::singleline(&mut ed.find).hint_text("Find a box").desired_width(list_w - 8.0));
        let at = Pos2::new((canvas.width() / 2.0 - ed.pan.x) / ed.zoom - W / 2.0, (canvas.height() / 2.0 - ed.pan.y) / ed.zoom - 40.0);
        egui::ScrollArea::vertical().id_salt("jshader boxes").auto_shrink([false, false]).show(&mut ui, |ui| {
            if let Some(o) = box_list(ui, &ed.find) {
                add_box(ed, o, at);
            }
        });
    }
    if ed.show_code {
        let mut ui = child(code_rect);
        egui::ScrollArea::both().id_salt("jshader code").auto_shrink([false, false]).show(&mut ui, |ui| {
            let mut t = code.clone().unwrap_or_else(|e| e);
            ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).interactive(true));
        });
    }
    canvas_ui(ui, canvas, ed, &ctx, &mut st.status);
    ui.allocate_rect(full, Sense::hover());
}

/// The boxes by group; the one clicked.
fn box_list(ui: &mut egui::Ui, find: &str) -> Option<&'static Op> {
    let q = find.to_lowercase();
    let mut picked = None;
    let mut group = "";
    for o in OPS.iter().filter(|o| o.name != OUTPUT) {
        if !q.is_empty() && !o.name.to_lowercase().contains(&q) && !o.help.to_lowercase().contains(&q) {
            continue;
        }
        if o.group != group {
            group = o.group;
            ui.add_space(4.0);
            ui.label(RichText::new(group).small().color(theme::text_dim()));
        }
        let r = ui.add(egui::Button::new(RichText::new(o.name)).fill(theme::alpha(group_color(o.group), 70)).min_size(Vec2::new(150.0, 0.0))).tip(o.help);
        if r.clicked() {
            picked = Some(o);
        }
    }
    picked
}

fn add_box(ed: &mut Ed, o: &Op, at: Pos2) {
    ed.undo.push(ed.graph.clone());
    ed.redo.clear();
    let id = ed.graph.next_id();
    let values = if o.constant > 0 { vec![if o.name == "Color" { [1.0, 1.0, 1.0, 1.0] } else { [0.0; 4] }] } else { Vec::new() };
    ed.graph.nodes.push(Node { id, op: o.name.to_string(), x: at.x, y: at.y, values });
    ed.selected = Some(id);
}

fn canvas_ui(ui: &mut egui::Ui, rect: Rect, ed: &mut Ed, ctx: &egui::Context, status: &mut String) {
    let bg = ui.interact(rect, ui.id().with("jshader canvas"), Sense::click_and_drag());
    let here = ui.rect_contains_pointer(rect) || ed.wire.is_some();
    let typing = ctx.text_edit_focused();
    if here {
        crate::shortcuts::set_active(crate::shortcuts::Scope::Nodes, ctx.cumulative_frame_nr());
    }
    // Pan (the middle button, or dragging the background) and zoom (the wheel, at the mouse).
    if bg.dragged_by(egui::PointerButton::Middle) || bg.dragged_by(egui::PointerButton::Primary) {
        ed.pan += bg.drag_delta();
    }
    if bg.hovered() {
        let scroll: f32 = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).sum());
        if scroll != 0.0 {
            let old = ed.zoom;
            ed.zoom = (ed.zoom * if scroll > 0.0 { 1.12 } else { 1.0 / 1.12 }).clamp(0.3, 2.0);
            if let Some(m) = bg.hover_pos() {
                let rel = m - rect.min - ed.pan;
                ed.pan += rel - rel * (ed.zoom / old);
            }
        }
    }
    if bg.clicked() {
        ed.selected = None;
    }
    let zoom = ed.zoom;
    let origin = rect.min + ed.pan;
    let to_canvas = |p: Pos2| ((p - origin) / zoom).to_pos2();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::bg_deep());
    // A grid, as in the blueprint view.
    let step = 24.0 * zoom;
    if step > 6.0 {
        let line = Stroke::new(1.0, theme::alpha(theme::gray(), 18));
        let mut x = rect.left() + (ed.pan.x % step + step) % step;
        while x < rect.right() {
            p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], line);
            x += step;
        }
        let mut y = rect.top() + (ed.pan.y % step + step) % step;
        while y < rect.bottom() {
            p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], line);
            y += step;
        }
    }
    // Wires.
    let rects: HashMap<u32, Rect> = ed.graph.nodes.iter().filter_map(|n| op(&n.op).map(|o| (n.id, box_rect(n, o, origin, zoom)))).collect();
    for l in &ed.graph.links {
        let (Some(a), Some(b)) = (rects.get(&l.from), rects.get(&l.to)) else { continue };
        let t = ed.graph.out_type(l.from, l.out);
        p.add(wire_shape(out_pin(*a, l.out, zoom), in_pin(*b, l.input, zoom), type_color(t), zoom));
    }
    // Boxes.
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let released = ui.input(|i| i.pointer.primary_released());
    let mut drop_on: Option<(u32, usize)> = None;
    let mut start_wire: Option<(u32, usize)> = None;
    let mut unhook: Option<(u32, usize)> = None;
    let mut change: Option<Graph> = None;
    let mut remove: Option<u32> = None;
    let mut dup: Option<u32> = None;
    let ids: Vec<u32> = ed.graph.nodes.iter().map(|n| n.id).collect();
    for id in ids {
        let Some(n) = ed.graph.node(id).cloned() else { continue };
        let Some(o) = op(&n.op) else { continue };
        let r = rects[&id];
        if !rect.intersects(r) {
            continue;
        }
        let selected = ed.selected == Some(id);
        p.rect_filled(r, 5.0 * zoom, theme::alpha(Color32::from_gray(28), 245));
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), HEAD * zoom));
        p.rect_filled(head, egui::CornerRadius { nw: (5.0 * zoom) as u8, ne: (5.0 * zoom) as u8, sw: 0, se: 0 }, group_color(o.group));
        p.rect_stroke(r, 5.0 * zoom, Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { theme::accent() } else { Color32::from_gray(70) }), egui::StrokeKind::Outside);
        let font = egui::FontId::proportional(13.0 * zoom);
        let small = egui::FontId::proportional(11.5 * zoom);
        p.text(head.left_center() + Vec2::new(7.0 * zoom, 0.0), egui::Align2::LEFT_CENTER, o.name, font, Color32::WHITE);
        // Moving it by its title.
        let hr = ui.interact(head, ui.id().with(("jshader head", id)), Sense::click_and_drag()).on_hover_text(o.help);
        if hr.drag_started() {
            ed.undo.push(ed.graph.clone());
            ed.redo.clear();
        }
        if hr.dragged() {
            if let Some(m) = ed.graph.nodes.iter_mut().find(|m| m.id == id) {
                m.x += hr.drag_delta().x / zoom;
                m.y += hr.drag_delta().y / zoom;
            }
        }
        if hr.clicked() || hr.drag_started() {
            ed.selected = Some(id);
        }
        if o.name != OUTPUT {
            hr.context_menu(|ui| {
                if ui.button("Duplicate").clicked() {
                    dup = Some(id);
                    ui.close();
                }
                if ui.button(RichText::new("Delete").color(theme::bad())).clicked() {
                    remove = Some(id);
                    ui.close();
                }
            });
        }
        // Inputs: a dot to wire into, and the number or color typed in when nothing is.
        let own = ed.graph.out_type(id, 0);
        for (i, (name, kind, def)) in o.inputs.iter().enumerate() {
            let at = in_pin(r, i, zoom);
            let t = match kind {
                In::Is(t) => *t,
                In::Any => own,
            };
            let wired = ed.graph.link_into(id, i);
            let dot = Rect::from_center_size(at, Vec2::splat(12.0 * zoom));
            let dr = ui.interact(dot, ui.id().with(("jshader in", id, i)), Sense::drag());
            p.circle(at, 4.5 * zoom, if wired.is_some() { type_color(t) } else { Color32::from_gray(40) }, Stroke::new(1.5, type_color(t)));
            if dr.drag_started() {
                if let Some(l) = wired {
                    // Picking a wire up by its end.
                    unhook = Some((id, i));
                    start_wire = Some((l.from, l.out));
                }
            }
            if ed.wire.is_some() && released && pointer.is_some_and(|m| dot.expand(6.0 * zoom).contains(m)) {
                drop_on = Some((id, i));
            }
            let label_at = at + Vec2::new(9.0 * zoom, 0.0);
            let g = p.text(label_at, egui::Align2::LEFT_CENTER, *name, small.clone(), Color32::from_gray(200));
            if wired.is_none() && zoom >= 0.7 {
                let field = Rect::from_min_max(Pos2::new(g.right() + 5.0 * zoom, at.y - 9.0 * zoom), Pos2::new(r.center().x + 18.0 * zoom, at.y + 9.0 * zoom));
                match (def, t) {
                    (Def::Expr(e), _) if n.values.get(i).is_none() => {
                        p.text(field.left_center(), egui::Align2::LEFT_CENTER, format!("({})", e), small.clone(), Color32::from_gray(130));
                    }
                    (_, T::V4) => {
                        let v = value_of(&n, o, i).unwrap_or([1.0; 4]);
                        let mut c = egui::Rgba::from_rgba_unmultiplied(v[0], v[1], v[2], v[3]);
                        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(field));
                        if egui::color_picker::color_edit_button_rgba(&mut ui2, &mut c, egui::color_picker::Alpha::OnlyBlend).changed() {
                            change.get_or_insert_with(|| ed.graph.clone());
                            if let Some(m) = ed.graph.nodes.iter_mut().find(|m| m.id == id) {
                                let [r, g, b, a] = c.to_rgba_unmultiplied();
                                set_value(m, o, i, [r, g, b, a]);
                            }
                        }
                    }
                    (_, t) => {
                        let mut v = value_of(&n, o, i).unwrap_or([0.0; 4]);
                        let parts = if t == T::V2 { 2 } else { 1 };
                        let w = (field.width() / parts as f32).max(20.0);
                        let mut changed = false;
                        for (k, x) in v.iter_mut().take(parts).enumerate() {
                            let fr = Rect::from_min_size(field.min + Vec2::new(w * k as f32, 0.0), Vec2::new(w - 2.0, field.height()));
                            changed |= ui.put(fr, egui::DragValue::new(x).speed(0.01).max_decimals(3)).changed();
                        }
                        if changed {
                            change.get_or_insert_with(|| ed.graph.clone());
                            if parts == 1 && t == T::F {
                                v = [v[0]; 4];
                            }
                            if let Some(m) = ed.graph.nodes.iter_mut().find(|m| m.id == id) {
                                set_value(m, o, i, v);
                            }
                        }
                    }
                }
            }
        }
        // Outputs: a dot to wire from.
        for (k, (name, t, _)) in o.outputs.iter().enumerate() {
            let t = t.unwrap_or(own);
            let at = out_pin(r, k, zoom);
            let dot = Rect::from_center_size(at, Vec2::splat(12.0 * zoom));
            let dr = ui.interact(dot, ui.id().with(("jshader out", id, k)), Sense::drag()).on_hover_text(format!("{} ({})", if name.is_empty() { "result" } else { name }, t.label()));
            p.circle(at, 4.5 * zoom, type_color(t), Stroke::new(1.5, type_color(t)));
            if !name.is_empty() {
                p.text(at - Vec2::new(9.0 * zoom, 0.0), egui::Align2::RIGHT_CENTER, *name, small.clone(), Color32::from_gray(200));
            }
            if dr.drag_started() {
                start_wire = Some((id, k));
            }
        }
        // A constant's value.
        if o.constant > 0 {
            let row = Rect::from_min_size(Pos2::new(r.left() + 8.0 * zoom, r.top() + (HEAD + ROW * (rows(o) as f32 - 1.0) + 1.0) * zoom), Vec2::new(r.width() - 40.0 * zoom, (ROW - 2.0) * zoom));
            let mut v = n.values.first().copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let before = v;
            let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
            if o.constant == 4 {
                let mut c = egui::Rgba::from_rgba_unmultiplied(v[0], v[1], v[2], v[3]);
                if egui::color_picker::color_edit_button_rgba(&mut ui2, &mut c, egui::color_picker::Alpha::OnlyBlend).changed() {
                    v = c.to_rgba_unmultiplied();
                }
            } else {
                for x in v.iter_mut().take(o.constant) {
                    ui2.add(egui::DragValue::new(x).speed(0.01).max_decimals(3));
                }
            }
            if v != before {
                change.get_or_insert_with(|| ed.graph.clone());
                if let Some(m) = ed.graph.nodes.iter_mut().find(|m| m.id == id) {
                    m.values = vec![v];
                }
            }
        }
    }
    // One undo step for a drag of a number (not one per frame of it).
    let down = ui.input(|i| i.pointer.any_down());
    if let Some(g) = change {
        if !ed.value_drag {
            ed.undo.push(g);
        }
        ed.redo.clear();
        ed.value_drag = down;
    } else if !down {
        ed.value_drag = false;
    }
    if let Some((id, i)) = unhook {
        ed.undo.push(ed.graph.clone());
        ed.graph.links.retain(|l| !(l.to == id && l.input == i));
    }
    if let Some(w) = start_wire {
        ed.wire = Some(w);
    }
    // The wire being dragged.
    if let (Some((from, out)), Some(m)) = (ed.wire, pointer) {
        if let Some(a) = rects.get(&from) {
            p.add(wire_shape(out_pin(*a, out, zoom), m, type_color(ed.graph.out_type(from, out)), zoom));
        }
        ctx.request_repaint();
        if released || !ui.input(|i| i.pointer.primary_down()) {
            if let Some((to, input)) = drop_on.filter(|(to, _)| *to != from) {
                let mut g = ed.graph.clone();
                g.links.retain(|l| !(l.to == to && l.input == input));
                g.links.push(Link { from, out, to, input });
                if g.to_wgsl().is_err_and(|e| e.contains("loop")) {
                    *status = "that wire would make a loop".into();
                } else {
                    ed.undo.push(std::mem::replace(&mut ed.graph, g));
                    ed.redo.clear();
                }
            } else if drop_on.is_none() && rect.contains(m) && !rects.values().any(|r| r.contains(m)) {
                // Let go on the empty canvas: pick a box to wire into.
                ed.add_at = Some(to_canvas(m));
                ui.data_mut(|d| d.insert_temp(egui::Id::new("jshader wire from"), (from, out)));
            }
            ed.wire = None;
        }
    }
    // Keys, while the mouse is over the canvas.
    let mut add_menu = false;
    if here && !typing {
        let (undo, redo, del, dupk, add, frame) = ui.input_mut(|i| {
            use crate::shortcuts::consume;
            (consume(i, "nodes.undo"), consume(i, "nodes.redo"), consume(i, "nodes.delete"), consume(i, "nodes.duplicate"), consume(i, "nodes.add"), consume(i, "nodes.frame"))
        });
        if undo {
            if let Some(g) = ed.undo.pop() {
                ed.redo.push(std::mem::replace(&mut ed.graph, g));
            }
        }
        if redo {
            if let Some(g) = ed.redo.pop() {
                ed.undo.push(std::mem::replace(&mut ed.graph, g));
            }
        }
        if del {
            remove = ed.selected;
        }
        if dupk {
            dup = ed.selected;
        }
        if add {
            add_menu = true;
            ed.add_at = Some(pointer.filter(|m| rect.contains(*m)).map(to_canvas).unwrap_or(Pos2::new(100.0, 100.0)));
        }
        if frame {
            frame_all(ed, rect);
        }
    }
    if let Some(id) = remove.filter(|id| ed.graph.node(*id).is_some_and(|n| n.op != OUTPUT)) {
        ed.undo.push(ed.graph.clone());
        ed.graph.nodes.retain(|n| n.id != id);
        ed.graph.links.retain(|l| l.from != id && l.to != id);
        ed.selected = None;
    }
    if let Some(id) = dup {
        if let Some(n) = ed.graph.node(id).cloned().filter(|n| n.op != OUTPUT) {
            ed.undo.push(ed.graph.clone());
            let nid = ed.graph.next_id();
            ed.graph.nodes.push(Node { id: nid, x: n.x + 30.0, y: n.y + 30.0, ..n });
            ed.selected = Some(nid);
        }
    }
    // Right click on the canvas: the boxes, to add there.
    if bg.secondary_clicked() {
        ed.add_at = bg.interact_pointer_pos().map(to_canvas);
        add_menu = true;
    }
    let popup_id = ui.id().with("jshader add");
    if add_menu {
        egui::Popup::open_id(ctx, popup_id);
    }
    if let Some(at) = ed.add_at {
        let screen = origin + at.to_vec2() * zoom;
        let mut picked = None;
        let shown = egui::Popup::new(popup_id, ctx.clone(), egui::PopupAnchor::Position(screen), ui.layer_id()).kind(egui::PopupKind::Menu).open_memory(None).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_max_height(360.0);
            let fid = egui::Id::new("jshader add find");
            let mut f: String = ui.data(|d| d.get_temp(fid)).unwrap_or_default();
            let r = ui.add(egui::TextEdit::singleline(&mut f).hint_text("Find a box").desired_width(150.0));
            r.request_focus();
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                picked = box_list(ui, &f);
            });
            ui.data_mut(|d| d.insert_temp(fid, f));
        });
        if let Some(o) = picked {
            add_box(ed, o, at);
            // From a wire let go on the canvas: joined to the new box's first input.
            if let Some((from, out)) = ui.data_mut(|d| d.remove_temp::<(u32, usize)>(egui::Id::new("jshader wire from"))) {
                if let Some(id) = ed.selected.filter(|_| !o.inputs.is_empty()) {
                    ed.graph.links.push(Link { from, out, to: id, input: 0 });
                }
            }
            egui::Popup::close_id(ctx, popup_id);
            ed.add_at = None;
        } else if shown.is_none() && !add_menu {
            ed.add_at = None;
            ui.data_mut(|d| d.remove_temp::<(u32, usize)>(egui::Id::new("jshader wire from")));
        }
    }
    if ed.graph.nodes.is_empty() {
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "Right click to add a box", egui::FontId::proportional(14.0), theme::text_dim());
    }
}

/// Pans and zooms so every box shows.
fn frame_all(ed: &mut Ed, rect: Rect) {
    let mut b = Rect::NOTHING;
    for n in &ed.graph.nodes {
        if let Some(o) = op(&n.op) {
            b = b.union(box_rect(n, o, Pos2::ZERO, 1.0));
        }
    }
    if !b.is_positive() {
        return;
    }
    let b = b.expand(30.0);
    ed.zoom = (rect.width() / b.width()).min(rect.height() / b.height()).clamp(0.3, 1.2);
    ed.pan = rect.size() / 2.0 - b.center().to_vec2() * ed.zoom;
}
