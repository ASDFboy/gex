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
    /// The preview: shown, its mesh (3D: sphere, cube, plane), its picture, how it's turned,
    /// and the file was written since it last drew (its shader is read again).
    preview: bool,
    mesh: usize,
    picture: String,
    yaw: f32,
    reload: bool,
}

thread_local! {
    static EDS: RefCell<HashMap<String, Ed>> = RefCell::new(HashMap::new());
}

/// Lets go of the preview's renderer and the GPU handle (on closing GEX, while the window's there).
pub fn release_gpu() {
    PREVIEW.with(|p| *p.borrow_mut() = (None, None));
    RS.with(|r| *r.borrow_mut() = None);
}

pub fn new_shader_text() -> String {
    Graph::new(Kind::Sprite).to_text()
}

/// A wire's or dot's color, by what it carries.
/// The theme's hues, so boxes and wires look like the rest of GEX in any theme.
fn type_color(t: T) -> Color32 {
    match t {
        T::F => theme::green(),
        T::V2 => theme::cyan(),
        T::V3 => theme::yellow(),
        T::V4 => theme::pink(),
    }
}

fn group_color(g: &str) -> Color32 {
    match g {
        "Output" => theme::accent(),
        "Input" => theme::cyan(),
        "Constant" => theme::green(),
        "Math" => theme::gray_light(),
        "Vector" => theme::yellow(),
        "Color" => theme::pink(),
        "UV" => theme::purple(),
        "3D" => theme::orange(),
        _ => theme::mix(theme::purple(), theme::pink(), 0.5),
    }
}

/// A glass panel like the editor's others, with a small title.
fn panel(ui: &mut egui::Ui, r: Rect, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let clip = ui.clip_rect();
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
    c.set_clip_rect(r.intersect(clip));
    egui::Frame::new().fill(theme::glass_fill()).stroke(theme::glass_edge()).inner_margin(6.0).show(&mut c, |ui| {
        ui.set_min_size(r.size() - Vec2::splat(12.0));
        if !title.is_empty() {
            theme::title(ui, title);
        }
        add(ui);
    });
}

/// Dragged from the box list onto the canvas: that box, put where it's let go.
#[derive(Clone, Copy)]
struct NewBox(&'static str);

/// A box's rows: max(inputs, outputs), plus one for a constant's value.
fn rows(o: &Op, kind: Kind) -> usize {
    shown_inputs(o, kind).max(o.outputs.len()) + usize::from(o.constant > 0)
}

/// The inputs a box shows: Output's emission and normal are for 3D materials only.
fn shown_inputs(o: &Op, kind: Kind) -> usize {
    if o.name == OUTPUT && kind != Kind::Material {
        1
    } else {
        o.inputs.len()
    }
}

fn box_rect(n: &Node, o: &Op, kind: Kind, origin: Pos2, zoom: f32) -> Rect {
    let h = HEAD + ROW * rows(o, kind) as f32 + 6.0;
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
    n.typed(i).or(match o.inputs.get(i).map(|x| x.2) {
        Some(Def::N(v)) => Some(v),
        _ => None,
    })
}

fn set_value(n: &mut Node, _o: &Op, i: usize, v: [f32; 4]) {
    n.set_typed(i, v);
}

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    let Some(text) = st.scripts.get(res).map(|s| s.text.clone()) else { return };
    EDS.with(|eds| {
        let mut eds = eds.borrow_mut();
        if eds.get(res).is_none_or(|e| e.synced != text) {
            match Graph::parse(&text) {
                Ok(g) => {
                    let keep = eds.remove(res);
                    let mut e = Ed { graph: g, synced: text.clone(), pan: Vec2::new(30.0, 30.0), zoom: 1.0, selected: None, wire: None, undo: Vec::new(), redo: Vec::new(), add_at: None, find: String::new(), show_code: false, pending: false, value_drag: false, preview: true, mesh: 0, picture: PICTURES[0].1.to_string(), yaw: 0.6, reload: true };
                    if let Some(k) = keep {
                        (e.pan, e.zoom, e.undo, e.show_code) = (k.pan, k.zoom, k.undo, k.show_code);
                        (e.preview, e.mesh, e.picture, e.yaw) = (k.preview, k.mesh, k.picture, k.yaw);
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
            ed.reload = true;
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
    // The tool bar, as over the blueprint view.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let dirty = st.scripts.get(res).is_some_and(|s| s.dirty());
        if ui.add_enabled(dirty, egui::Button::image_and_text(crate::icons::image(ui.ctx(), "disk"), "Save")).tip(crate::shortcuts::tip("Writes the file", "save")).clicked() {
            st.save_script(res);
            ed.pending = false;
            ed.reload = true;
        }
        ui.separator();
        let mut kind = ed.graph.kind;
        for k in Kind::ALL {
            ui.selectable_value(&mut kind, k, k.name()).on_hover_text(match k {
                Kind::Sprite => "For a Sprite2D's shader (or DRAW_SPRITE's shader:)",
                Kind::Post => "Over the whole finished picture (the graphics setting post_shader, or POST_SHADER)",
                Kind::Material => "For a Mesh3D's shader: the surface, with emission and normal for the lighting",
            });
        }
        if kind != ed.graph.kind {
            ed.undo.push(ed.graph.clone());
            ed.graph.kind = kind;
        }
        ui.separator();
        ui.checkbox(&mut apply, "Apply as you change").tip("Writes the file as you change it, so the blueprint view (and a game started from it) shows it at once. Off: Ctrl+S");
        // Put it to use.
        match ed.graph.kind {
            Kind::Sprite | Kind::Material => {
                let want = if ed.graph.kind == Kind::Sprite { gex_core::ObjectKind::Sprite2D } else { gex_core::ObjectKind::Mesh3D };
                let sel = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == want));
                if ui.add_enabled(sel.is_some(), egui::Button::new(format!("Use on the selected {}", if want == gex_core::ObjectKind::Sprite2D { "Sprite2D" } else { "Mesh3D" }))).tip("Sets its shader property to this file (select one in the blueprint first)").clicked() {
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
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(&mut ed.show_code, "WGSL").on_hover_text("The shader code the boxes make (to learn from, or to copy into a .wgsl)");
            if ui.checkbox(&mut ed.preview, "Preview").on_hover_text("The shader on a mesh (3D) or a picture, in the corner of the canvas, as it was last applied").changed() && !ed.preview {
                PREVIEW.with(|p| *p.borrow_mut() = (None, None));
            }
            match &code {
                Ok(_) => ui.label(RichText::new("Makes a shader").small().color(theme::good())),
                Err(e) => ui.label(RichText::new(e.as_str()).small().color(theme::bad())),
            };
        });
    });
    ui.data_mut(|d| d.insert_temp(apply_id, apply));
    let full = ui.available_rect_before_wrap();
    let list_w = 190.0;
    let code_w = if ed.show_code { (full.width() * 0.32).clamp(240.0, 520.0) } else { 0.0 };
    let list = Rect::from_min_max(full.min, Pos2::new(full.min.x + list_w, full.max.y));
    let canvas = Rect::from_min_max(Pos2::new(list.max.x + 4.0, full.min.y), Pos2::new(full.max.x - code_w - if ed.show_code { 4.0 } else { 0.0 }, full.max.y));
    let code_rect = Rect::from_min_max(Pos2::new(full.max.x - code_w, full.min.y), full.max);
    // The boxes to add (click, or drag onto the canvas), and what the selected one does.
    let at = Pos2::new((canvas.width() / 2.0 - ed.pan.x) / ed.zoom - W / 2.0, (canvas.height() / 2.0 - ed.pan.y) / ed.zoom - 40.0);
    let sel_help = ed.selected.and_then(|id| ed.graph.node(id)).and_then(|n| op(&n.op)).map(|o| (o.name, o.group, o.help));
    let mut picked = None;
    panel(ui, list, "Boxes", |ui| {
        ui.add(egui::TextEdit::singleline(&mut ed.find).hint_text("Find a box").desired_width(f32::INFINITY));
        ui.add_space(2.0);
        let low = if sel_help.is_some() { 96.0 } else { 0.0 };
        egui::ScrollArea::vertical().id_salt("jshader boxes").auto_shrink([false, false]).max_height((ui.available_height() - low).max(60.0)).show(ui, |ui| {
            picked = box_list(ui, &ed.find);
        });
        if let Some((name, group, help)) = sel_help {
            ui.separator();
            theme::title(ui, "Selected box");
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, group_color(group));
                ui.label(RichText::new(name).strong().color(theme::text()));
                ui.label(RichText::new(group).small().color(theme::text_dim()));
            });
            ui.label(RichText::new(help).small().color(theme::text_dim()));
        }
    });
    if let Some(o) = picked {
        add_box(ed, o, at);
    }
    if ed.show_code {
        panel(ui, code_rect, "WGSL", |ui| {
            if ui.small_button("Copy").on_hover_text("The code, to paste into a .wgsl file").clicked() {
                if let Ok(c) = &code {
                    ui.ctx().copy_text(c.clone());
                }
            }
            egui::ScrollArea::both().id_salt("jshader code").auto_shrink([false, false]).show(ui, |ui| {
                let mut t = code.clone().unwrap_or_else(|e| e);
                ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).background_color(crate::themes::palette().code_bg.c()).interactive(true));
            });
        });
    }
    canvas_ui(ui, canvas, ed, &ctx, &mut st.status);
    if ed.preview {
        preview(ui, canvas, ed, res, &st.vfs);
    }
    ui.allocate_rect(full, Sense::hover());
}

/// The boxes by group, as rows like the hierarchy's; the one clicked. Each can also be
/// dragged onto the canvas.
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
            theme::title(ui, group);
        }
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::click_and_drag());
        let resp = resp.tip(o.help);
        if ui.is_rect_visible(r) {
            let p = ui.painter();
            if resp.hovered() || resp.dragged() {
                p.rect_filled(r, 3.0, crate::themes::palette().selection.c().gamma_multiply(0.45));
            }
            let sw = Rect::from_center_size(Pos2::new(r.left() + 9.0, r.center().y), Vec2::new(4.0, 12.0));
            p.rect_filled(sw, 1.5, group_color(o.group));
            p.text(Pos2::new(r.left() + 18.0, r.center().y), egui::Align2::LEFT_CENTER, o.name, egui::FontId::proportional(13.0), theme::text());
        }
        if resp.clicked() {
            picked = Some(o);
        }
        if resp.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), NewBox(o.name));
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(at) = ui.ctx().pointer_latest_pos() {
                let tip = Rect::from_min_size(at + Vec2::new(10.0, 6.0), Vec2::new(120.0, 20.0));
                let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.id().with("jshader drag")));
                p.rect(tip, 3.0, crate::themes::palette().window.c(), Stroke::new(1.0, group_color(o.group)), egui::StrokeKind::Inside);
                p.text(tip.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, o.name, egui::FontId::proportional(12.0), theme::text());
            }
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
    let gkind = ed.graph.kind;
    let origin = rect.min + ed.pan;
    let to_canvas = |p: Pos2| ((p - origin) / zoom).to_pos2();
    // A box dragged in from the list goes where it's let go.
    if let Some(nb) = bg.dnd_release_payload::<NewBox>() {
        if let (Some(o), Some(m)) = (op(nb.0), ui.input(|i| i.pointer.interact_pos())) {
            add_box(ed, o, to_canvas(m) - Vec2::new(W / 2.0, HEAD / 2.0));
        }
    }
    let p = ui.painter_at(rect);
    let pal = crate::themes::palette();
    p.add(theme::vgradient(rect, pal.view_top.c(), pal.view_bottom.c()));
    // A grid, as in the blueprint view (every fourth line a little stronger).
    let step = 24.0 * zoom;
    if step > 6.0 {
        let line = Stroke::new(1.0, Color32::from_white_alpha(10));
        let major = Stroke::new(1.0, Color32::from_white_alpha(20));
        let big = step * 4.0;
        let mut x = rect.left() + (ed.pan.x % big + big) % big;
        while x < rect.right() {
            p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], major);
            x += big;
        }
        let mut y = rect.top() + (ed.pan.y % big + big) % big;
        while y < rect.bottom() {
            p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], major);
            y += big;
        }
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
    let rects: HashMap<u32, Rect> = ed.graph.nodes.iter().filter_map(|n| op(&n.op).map(|o| (n.id, box_rect(n, o, gkind, origin, zoom)))).collect();
    for l in &ed.graph.links {
        let (Some(a), Some(b)) = (rects.get(&l.from), rects.get(&l.to)) else { continue };
        if ed.graph.node(l.to).and_then(|n| op(&n.op)).is_some_and(|o| l.input >= shown_inputs(o, gkind)) {
            continue;
        }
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
        // Drawn like GEX's windows: the theme's window fill and edge, a header strip, and the
        // group's colour as a thin bar along its top.
        let rad = (crate::themes::current().form.window_radius * zoom).min(8.0 * zoom);
        let cr = |nw: bool, sw: bool| egui::CornerRadius { nw: if nw { rad as u8 } else { 0 }, ne: if nw { rad as u8 } else { 0 }, sw: if sw { rad as u8 } else { 0 }, se: if sw { rad as u8 } else { 0 } };
        p.add(egui::epaint::Shadow { offset: [0, (3.0 * zoom) as i8], blur: (10.0 * zoom) as u8, spread: 0, color: pal.shadow.c() }.as_shape(r, cr(true, true)));
        p.rect_filled(r, cr(true, true), pal.window.c());
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), HEAD * zoom));
        p.rect_filled(head, cr(true, false), theme::mix(pal.header_top.c(), group_color(o.group), 0.18));
        p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, pal.header_line.c()));
        let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), (2.5 * zoom).max(1.5)));
        p.rect_filled(bar, cr(true, false), group_color(o.group));
        p.rect_stroke(r, cr(true, true), Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { theme::accent() } else { pal.window_edge.c() }), egui::StrokeKind::Outside);
        let font = egui::FontId::proportional(13.0 * zoom);
        let small = egui::FontId::proportional(11.5 * zoom);
        p.text(head.left_center() + Vec2::new(7.0 * zoom, 1.0 * zoom), egui::Align2::LEFT_CENTER, o.name, font, theme::text());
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
        for (i, (name, kind, def)) in o.inputs.iter().enumerate().take(shown_inputs(o, gkind)) {
            let at = in_pin(r, i, zoom);
            let t = match kind {
                In::Is(t) => *t,
                In::Any => own,
            };
            let wired = ed.graph.link_into(id, i);
            let dot = Rect::from_center_size(at, Vec2::splat(12.0 * zoom));
            let dr = ui.interact(dot, ui.id().with(("jshader in", id, i)), Sense::drag());
            p.circle(at, 4.5 * zoom, if wired.is_some() { type_color(t) } else { pal.field.c() }, Stroke::new(1.5, type_color(t)));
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
            let g = p.text(label_at, egui::Align2::LEFT_CENTER, *name, small.clone(), theme::text());
            if wired.is_none() && zoom >= 0.7 {
                let field = Rect::from_min_max(Pos2::new(g.right() + 5.0 * zoom, at.y - 9.0 * zoom), Pos2::new(r.center().x + 18.0 * zoom, at.y + 9.0 * zoom));
                match (def, t) {
                    (Def::Expr(e), _) if n.typed(i).is_none() => {
                        p.text(field.left_center(), egui::Align2::LEFT_CENTER, format!("({})", e), small.clone(), theme::text_dim());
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
                p.text(at - Vec2::new(9.0 * zoom, 0.0), egui::Align2::RIGHT_CENTER, *name, small.clone(), theme::text());
            }
            if dr.drag_started() {
                start_wire = Some((id, k));
            }
        }
        // A constant's value.
        if o.constant > 0 {
            let row = Rect::from_min_size(Pos2::new(r.left() + 8.0 * zoom, r.top() + (HEAD + ROW * (rows(o, gkind) as f32 - 1.0) + 1.0) * zoom), Vec2::new(r.width() - 40.0 * zoom, (ROW - 2.0) * zoom));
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
            b = b.union(box_rect(n, o, ed.graph.kind, Pos2::ZERO, 1.0));
        }
    }
    if !b.is_positive() {
        return;
    }
    let b = b.expand(30.0);
    ed.zoom = (rect.width() / b.width()).min(rect.height() / b.height()).clamp(0.3, 1.2);
    ed.pan = rect.size() / 2.0 - b.center().to_vec2() * ed.zoom;
}

const MESHES: [&str; 3] = ["Sphere", "Cube", "Plane"];
const PICTURES: &[(&str, &str)] = &[
    ("Robot", "gex://characters/robot.png"),
    ("Slime", "gex://characters/slime.png"),
    ("Ship", "gex://characters/ship.png"),
    ("Checker", "gex://patterns/checker/bw_8.png"),
    ("Bricks", "gex://patterns/bricks/red.png"),
    ("Metal", "gex://patterns/metal/steel.png"),
];

thread_local! {
    /// The GPU, for the preview (set by the workspace each frame).
    static RS: RefCell<Option<egui_wgpu::RenderState>> = const { RefCell::new(None) };
    /// The preview's own renderer and the texture egui shows it with (made the first time).
    static PREVIEW: RefCell<(Option<gex_render::Renderer>, Option<egui::TextureId>)> = const { RefCell::new((None, None)) };
}

pub fn set_render_state(rs: Option<&egui_wgpu::RenderState>) {
    RS.with(|r| {
        if r.borrow().is_none() {
            *r.borrow_mut() = rs.cloned();
        }
    });
}

/// What the preview shows: the shader on a mesh lit by a sun (3D), or on a picture.
fn preview_scene(ed: &Ed, res: &str, px: [u32; 2]) -> (gex_core::render::RenderList, gex_render::Cameras) {
    use gex_core::glam::{Vec2 as V2, Vec3};
    use gex_core::{BlueprintTree, Object, ObjectKind, Variant};
    let mut tree = BlueprintTree::new();
    match ed.graph.kind {
        Kind::Material => {
            let root = tree.add(None, Object::new("Preview", ObjectKind::Object3D));
            tree.add(Some(root), Object::new("Sky", ObjectKind::Environment));
            let mut sun = Object::new("Sun", ObjectKind::Light3D);
            sun.transform.rotation = Vec3::new(-40.0, 35.0, 0.0);
            tree.add(Some(root), sun);
            let mut m = Object::new("Mesh", ObjectKind::Mesh3D);
            m.props.insert("mesh".into(), Variant::Text(MESHES[ed.mesh].to_lowercase()));
            m.props.insert("shader".into(), Variant::Res(res.to_string()));
            m.props.insert("texture".into(), Variant::Res(ed.picture.clone()));
            m.props.insert("color".into(), Variant::Color([1.0; 4]));
            tree.add(Some(root), m);
            let plane = ed.mesh == 2;
            let c3 = gex_render::EditorCamera3D { target: Vec3::ZERO, yaw: ed.yaw, pitch: if plane { -0.9 } else { -0.35 }, distance: match ed.mesh {
                    0 => 1.75,
                    1 => 2.3,
                    _ => 1.7,
                }, fov_deg: 45.0 };
            let list = gex_core::render::extract(&tree);
            (list, gex_render::Cameras::for_editor(true, &gex_render::EditorCamera2D::default(), &c3, px))
        }
        kind => {
            let root = tree.add(None, Object::new("Preview", ObjectKind::Object2D));
            let mut s = Object::new("Sprite", ObjectKind::Sprite2D);
            s.props.insert("texture".into(), Variant::Res(ed.picture.clone()));
            s.props.insert("width".into(), Variant::Num(64.0));
            s.props.insert("height".into(), Variant::Num(64.0));
            s.transform.origin = Vec3::new(32.0, 32.0, 0.0);
            if kind == Kind::Sprite {
                s.props.insert("shader".into(), Variant::Res(res.to_string()));
            }
            tree.add(Some(root), s);
            let mut list = gex_core::render::extract(&tree);
            let bg = crate::themes::palette().view_bottom.c();
            list.clear = [bg.r() as f32 / 255.0, bg.g() as f32 / 255.0, bg.b() as f32 / 255.0, 1.0];
            if kind == Kind::Post {
                list.graphics.post_shader = gex_core::settings::FileSetting(res.to_string());
            }
            let c2 = gex_render::EditorCamera2D { center: V2::ZERO, zoom: px[0].min(px[1]) as f32 / 84.0 };
            (list, gex_render::Cameras::for_editor(false, &c2, &gex_render::EditorCamera3D::default(), px))
        }
    }
}

/// The preview in the canvas's corner (drag it to turn a mesh).
fn preview(ui: &mut egui::Ui, canvas: Rect, ed: &mut Ed, res: &str, vfs: &gex_assets::Vfs) {
    let Some(rs) = RS.with(|r| r.borrow().clone()) else { return };
    let size = 240.0f32.min(canvas.width() * 0.4).min(canvas.height() * 0.5);
    if size < 90.0 {
        return;
    }
    // A glass panel like the editor's others: a header with what it shows on, then the picture.
    let head_h = 28.0;
    let outer = Rect::from_min_size(Pos2::new(canvas.right() - size - 22.0, canvas.bottom() - size - head_h - 22.0), Vec2::new(size + 12.0, size + head_h + 12.0));
    let rad = crate::themes::current().form.window_radius.min(8.0);
    ui.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: crate::themes::palette().shadow.c() }.as_shape(outer, rad));
    ui.painter().rect(outer, rad, theme::glass_fill(), theme::glass_edge(), egui::StrokeKind::Inside);
    let head = Rect::from_min_size(outer.min + Vec2::new(6.0, 4.0), Vec2::new(size, head_h - 4.0));
    let mut hu = ui.new_child(egui::UiBuilder::new().max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)));
    hu.spacing_mut().item_spacing.x = 4.0;
    hu.label(RichText::new("PREVIEW").small().strong().color(theme::text_dim()));
    hu.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let name = PICTURES.iter().find(|p| p.1 == ed.picture).map(|p| p.0).unwrap_or("Picture");
        egui::ComboBox::from_id_salt("jshader picture").selected_text(name).width(78.0).show_ui(ui, |ui| {
            for (n, p) in PICTURES {
                ui.selectable_value(&mut ed.picture, p.to_string(), *n);
            }
        }).response.on_hover_text("The picture the preview uses (a 3D mesh's texture, for the Picture and Triplanar boxes)");
        if ed.graph.kind == Kind::Material {
            egui::ComboBox::from_id_salt("jshader mesh").selected_text(MESHES[ed.mesh]).width(64.0).show_ui(ui, |ui| {
                for (i, m) in MESHES.iter().enumerate() {
                    ui.selectable_value(&mut ed.mesh, i, *m);
                }
            });
        }
    });
    let r = Rect::from_min_size(Pos2::new(outer.left() + 6.0, outer.top() + head_h + 6.0), Vec2::splat(size));
    let resp = ui.interact(r, ui.id().with("jshader preview"), Sense::drag());
    if resp.dragged() && ed.graph.kind == Kind::Material {
        ed.yaw -= resp.drag_delta().x * 0.01;
    }
    let ppp = ui.ctx().pixels_per_point();
    let px = [(r.width() * ppp) as u32, (r.height() * ppp) as u32];
    let (list, cams) = preview_scene(ed, res, px);
    PREVIEW.with(|p| {
        let mut p = p.borrow_mut();
        let (renderer, tex) = &mut *p;
        if std::mem::take(&mut ed.reload) {
            if let Some(r) = renderer.as_mut() {
                r.reload_textures();
            }
        }
        gex_player::paint::paint_list(ui, &rs, renderer, tex, vfs, r, &list, &cams, &gex_render::Overlay::default(), ed.graph.kind != Kind::Material);
    });
    ui.painter().rect_stroke(r, rad.min(4.0), Stroke::new(1.0, crate::themes::palette().window_edge.c()), egui::StrokeKind::Outside);
    let moved = resp.dragged();
    if ed.graph.kind == Kind::Material {
        resp.on_hover_text("Drag to turn it");
    }
    // A shader that changes over time keeps the preview going (only while it shows).
    if ed.graph.moves() || moved {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}
