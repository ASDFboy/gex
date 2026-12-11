//! The editor's look: Monokai Black colors (black, neutral grays, Monokai's pink, green,
//! orange, yellow, purple and cyan), square corners everywhere, and gradients kept to three
//! places: the backdrop (seen faintly through the panels), header strips, and primary buttons.

use crate::docs::Tip as _;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, Visuals};

// The colors of the theme in use (see themes.rs), as functions so a new theme shows at once.
macro_rules! colors {
    ($($name:ident),*) => {
        $(#[inline] #[allow(dead_code)] pub fn $name() -> Color32 { crate::themes::palette().$name.c() })*
    };
}
colors!(pink, green, orange, yellow, purple, cyan, gray, gray_light, bg_deep, accent, accent_dim, text, text_dim, good, warn, bad);

/// The code colors of the theme in use.
macro_rules! code_colors {
    ($($f:ident => $name:ident),*) => {
        $(#[inline] #[allow(dead_code)] pub fn $f() -> Color32 { crate::code_schemes::look().$name.color.c() })*
    };
}
code_colors!(c_keyword => keyword, c_builtin => builtin, c_engine => engine, c_event => event, c_string => string, c_number => number, c_comment => comment);

/// A color with a new alpha (0-255).
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Mixes two colors (t = 0 gives a, 1 gives b).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// The see-through fill of panels.
pub fn glass_fill() -> Color32 {
    crate::themes::palette().panel.c()
}

/// The faint light edge glass has.
pub fn glass_edge() -> Stroke {
    Stroke::new(edge_width(), crate::themes::palette().edge.c())
}

/// A panel's frame: `base`, with the theme's own background for that panel if it has one.
pub fn panel_frame(base: egui::Frame, part: crate::themes::PanelPart) -> egui::Frame {
    match crate::themes::current().panels.get(&part).and_then(|p| p.back) {
        Some(c) => base.fill(c.c()),
        None => base,
    }
}

/// Inside a panel: the theme's own text color for it (if it has one), and where it is for
/// Find by clicking.
pub fn panel_inside(ui: &mut egui::Ui, part: crate::themes::PanelPart) {
    if let Some(c) = crate::themes::current().panels.get(&part).and_then(|p| p.text) {
        ui.visuals_mut().override_text_color = Some(c.c());
    }
    crate::theme_pick::note_panel(part, ui.max_rect());
}

/// A top-to-bottom gradient filling a rectangle.
pub fn vgradient(rect: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// The backdrop behind the whole window: neutral dark gray at the top fading to black.
pub fn backdrop(ctx: &egui::Context) {
    let r = ctx.content_rect();
    let p = crate::themes::palette();
    let base = vgradient(r, p.backdrop_top.c(), p.backdrop_bottom.c());
    ctx.layer_painter(egui::LayerId::background()).add(crate::effects::paint(ctx, crate::effects::Kind::Backdrop, crate::effects::surf(r, 0.0, 0), base));
}

/// A header strip (menu bar, status bar, window titles): a slight shade and a hairline.
pub fn header(ctx: &egui::Context, rect: Rect, top_edge: bool) -> Shape {
    let y = if top_edge { rect.top() + 0.5 } else { rect.bottom() - 0.5 };
    let p = crate::themes::palette();
    let base = Shape::Vec(vec![
        vgradient(rect, p.header_top.c(), p.header_bottom.c()),
        Shape::line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(edge_width(), p.header_line.c())),
    ]);
    crate::effects::paint(ctx, crate::effects::Kind::Bar, crate::effects::surf(rect, 0.0, 0), base)
}

/// A primary button (Play, Stop, Create, Open): the one place color fills a control.
pub fn primary_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let galley = egui::WidgetText::from(egui::RichText::new(text).strong()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let size = galley.size() + egui::vec2(24.0, 4.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let mut c = color;
        if resp.is_pointer_button_down_on() {
            c = mix(color, Color32::BLACK, 0.2);
        } else if resp.hovered() {
            c = mix(color, Color32::WHITE, 0.12);
        }
        let p = ui.painter();
        let base = vgradient(rect, mix(c, Color32::WHITE, 0.08), mix(c, Color32::BLACK, 0.22));
        let fl = crate::effects::flags(resp.hovered(), resp.is_pointer_button_down_on(), false);
        p.add(crate::effects::paint(ui.ctx(), crate::effects::Kind::Primary, crate::effects::surf(rect, crate::themes::current().form.button_radius, fl), base));
        let lum = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
        p.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, if lum > 150.0 { Color32::from_rgb(0x10, 0x10, 0x10) } else { Color32::WHITE });
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// "1 error", "3 errors": a count with its word (plain plural with s).
pub fn count(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {}", word) } else { format!("{} {}s", n, word) }
}

/// What happened to a dialog this frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Still open.
    Open,
    /// Its main button (or Enter, when that's safe).
    Yes,
    /// Cancel, Esc, or a click outside it.
    No,
}

/// A dialog, the same everywhere: a centred window over a dimmed GEX with a title, `body`,
/// then the main button, any `more` buttons, and Cancel. Esc or a click outside cancels;
/// Enter presses the main button unless it would delete something (`danger`). `ready` = the
/// main button can be pressed.
pub fn dialog(ctx: &egui::Context, title: &str, action: &str, danger: bool, ready: bool, body: impl FnOnce(&mut egui::Ui), more: impl FnOnce(&mut egui::Ui)) -> Answer {
    let mut answer = Answer::Open;
    let modal = egui::Modal::new(egui::Id::new(("gex dialog", title))).show(ctx, |ui| {
        fade_in(ui);
        ui.set_width(380.0);
        ui.label(egui::RichText::new(title).heading());
        ui.add_space(6.0);
        body(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let color = if danger { crate::themes::palette().stop.c() } else { accent_dim() };
            let go = ui.add_enabled_ui(ready, |ui| primary_button(ui, action, color)).inner.clicked();
            let enter = !danger && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ready && (go || enter) {
                answer = Answer::Yes;
            }
            more(ui);
            if ui.button("Cancel").clicked() {
                answer = Answer::No;
            }
        });
    });
    if answer == Answer::Open && modal.should_close() {
        answer = Answer::No;
    }
    answer
}

/// A panel or section title: small dim capitals, the same everywhere.
pub fn title(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(egui::RichText::new(text.to_uppercase()).small().strong().color(text_dim()))
}

/// A menu entry with its keyboard shortcut shown at the right.
pub fn menu_item(ui: &mut egui::Ui, text: &str, shortcut: &str) -> egui::Response {
    ui.add(egui::Button::new(text).shortcut_text(egui::RichText::new(shortcut).color(text_dim())))
}

pub fn apply(ctx: &egui::Context) {
    // Always dark, whatever the system's light/dark setting (Windows in light mode would
    // otherwise switch to egui's light look under ours).
    ctx.set_theme(egui::Theme::Dark);
    apply_fonts(ctx);
    apply_visuals(ctx);
}

/// The theme's edge (outline) width.
pub fn edge_width() -> f32 {
    crate::themes::current().form.edge_width
}

/// The theme's fonts (and text sizes).
pub fn apply_fonts(ctx: &egui::Context) {
    let t = crate::themes::current();
    let defs = crate::themes::font_definitions(&t);
    crate::text::set_base_fonts(defs.clone());
    ctx.set_fonts(defs);
    apply_text_sizes(ctx);
}

/// The theme's text sizes (and heading font).
pub fn apply_text_sizes(ctx: &egui::Context) {
    let t = crate::themes::current();
    let scale = t.fonts.scale;
    ctx.global_style_mut(|s| {
        let base = egui::Style::default().text_styles;
        let fonts = &t.fonts;
        for (k, f) in s.text_styles.iter_mut() {
            if let Some(b) = base.get(k) {
                // (egui's own small text, 9 points, is too small to read comfortably: GEX's
                // default is 10.5.)
                let size = match k {
                    egui::TextStyle::Small => fonts.small_size,
                    egui::TextStyle::Heading => fonts.heading_size,
                    egui::TextStyle::Body | egui::TextStyle::Button => fonts.text_size,
                    egui::TextStyle::Monospace => b.size * fonts.text_size / 13.0,
                    _ => b.size,
                };
                f.size = size.clamp(4.0, 72.0) * scale;
                if *k == egui::TextStyle::Heading {
                    f.family = if t.fonts.heading.is_empty() { b.family.clone() } else { egui::FontFamily::Name("gex heading".into()) };
                }
            }
        }
    });
}

/// The theme's colors and shapes on egui's own widgets.
pub fn apply_visuals(ctx: &egui::Context) {
    let t = crate::themes::current();
    let (p, f) = (&t.colors, &t.form);
    let ew = f.edge_width;
    let mut v = if t.light { Visuals::light() } else { Visuals::dark() };
    // See-through panels over the gradient backdrop.
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.window.c();
    v.extreme_bg_color = p.field.c();
    v.faint_bg_color = p.faint.c();
    v.code_bg_color = p.code_bg.c();
    v.hyperlink_color = p.link.c();
    v.selection.bg_fill = p.selection.c();
    v.selection.stroke = Stroke::new(1.0, p.selection_edge.c());
    v.override_text_color = Some(p.text.c());
    v.window_stroke = Stroke::new(ew, p.window_edge.c());
    let r = |x: f32| CornerRadius::same(x.round().clamp(0.0, 255.0) as u8);
    v.window_corner_radius = r(f.window_radius);
    let shadow = egui::epaint::Shadow {
        offset: [f.shadow_offset[0].round() as i8, f.shadow_offset[1].round() as i8],
        blur: f.shadow_blur.round().clamp(0.0, 255.0) as u8,
        spread: f.shadow_spread.round().clamp(0.0, 255.0) as u8,
        color: p.shadow.c(),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.menu_corner_radius = r(f.menu_radius);
    v.widgets.noninteractive.corner_radius = CornerRadius::ZERO;
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = Color32::TRANSPARENT;
    w.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    w.noninteractive.bg_stroke = Stroke::new(ew, p.edge.c());
    // Buttons and fields: neutral gray, lighter when hovered, with a cyan edge.
    w.inactive.bg_fill = p.button.c();
    w.inactive.weak_bg_fill = p.button_weak.c();
    w.inactive.bg_stroke = Stroke::new(ew, p.button_edge.c());
    w.hovered.bg_fill = p.button_hover.c();
    w.hovered.weak_bg_fill = p.button_hover_weak.c();
    w.hovered.bg_stroke = Stroke::new(ew, p.button_hover_edge.c());
    w.active.bg_fill = p.button_down.c();
    w.active.weak_bg_fill = p.button_down.c();
    w.open.weak_bg_fill = p.button_open.c();
    for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = r(f.button_radius);
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(f.item_spacing[0], f.item_spacing[1]);
        s.spacing.button_padding = egui::vec2(f.button_padding[0], f.button_padding[1]);
        s.spacing.scroll.bar_width = f.scroll_width;
    });
}

/// The window's own minimize, maximize and close buttons (the system title bar is off to save
/// height). Call inside a right-to-left layout.
pub fn window_buttons(ui: &mut egui::Ui) {
    // (A browser tab has its own: none here, just a margin so what's beside them, the
    // project's name, doesn't touch the page's edge.)
    if cfg!(target_arch = "wasm32") {
        ui.add_space(8.0);
        return;
    }
    let ctx = ui.ctx().clone();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ui.spacing_mut().item_spacing.x = 0.0;
    for (i, tip) in ["Close", if maximized { "Restore" } else { "Maximize" }, "Minimize"].into_iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 22.0), egui::Sense::click());
        let hot = resp.hovered();
        let p = ui.painter();
        if hot {
            p.rect_filled(rect, 0.0, if i == 0 { crate::themes::palette().close_hover.c() } else { gray_light() });
        }
        let st = Stroke::new(1.0, if hot { Color32::WHITE } else { text_dim() });
        let c = rect.center();
        match i {
            0 => {
                p.line_segment([c + egui::vec2(-4.0, -4.0), c + egui::vec2(4.5, 4.5)], st);
                p.line_segment([c + egui::vec2(-4.0, 4.0), c + egui::vec2(4.5, -4.5)], st);
            }
            1 => {
                p.rect_stroke(Rect::from_center_size(c, egui::vec2(9.0, 9.0)), 0.0, st, egui::StrokeKind::Middle);
            }
            _ => {
                p.line_segment([c + egui::vec2(-4.5, 0.5), c + egui::vec2(4.5, 0.5)], st);
            }
        }
        if resp.tip(tip).clicked() {
            ctx.send_viewport_cmd(match i {
                0 => egui::ViewportCommand::Close,
                1 => egui::ViewportCommand::Maximized(!maximized),
                _ => egui::ViewportCommand::Minimized(true),
            });
        }
    }
    ui.add_space(4.0);
}

/// The empty part of the top bar moves the window (double-click: maximize). Call before
/// the bar's own widgets so they stay clickable.
pub fn window_drag(ui: &mut egui::Ui, rect: Rect) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let r = ui.interact(rect, egui::Id::new("window drag"), egui::Sense::click_and_drag());
    if r.double_clicked() {
        let m = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!m));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Without the system frame the window's edges are ours to make resizable.
pub fn window_resize(ctx: &egui::Context) {
    use egui::viewport::ResizeDirection as D;
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let r = ctx.content_rect();
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 5.0;
    let (l, rt, t, b) = (p.x < r.left() + m, p.x > r.right() - m, p.y < r.top() + m, p.y > r.bottom() - m);
    let (dir, cur) = match (l, rt, t, b) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeNeSw),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeNwSe),
        (true, ..) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        (_, _, _, true) => (D::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cur);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// Fades in whatever is drawn in this ui from the moment it first shows (menus, dialogs,
/// windows): call at the top of its contents. Gives how far in it is (0..1).
pub fn fade_in(ui: &mut egui::Ui) -> f32 {
    let id = ui.id().with("fade in");
    let (now, frame) = (ui.input(|i| i.time), ui.ctx().cumulative_frame_nr());
    // (when it appeared, the last frame it was drawn)
    let (start, last) = ui.data(|d| d.get_temp::<(f64, u64)>(id)).unwrap_or((now, 0));
    let start = if frame > last + 1 { now } else { start };
    ui.data_mut(|d| d.insert_temp(id, (start, frame)));
    let fade = crate::themes::current().form.fade as f64;
    let t = if fade <= 0.0 { 1.0 } else { (((now - start) / fade) as f32).clamp(0.0, 1.0) };
    if t < 1.0 {
        ui.set_opacity(0.15 + 0.85 * t);
        ui.ctx().request_repaint();
    }
    t
}

/// What a tab did this frame.
pub struct TabOut {
    pub resp: egui::Response,
    /// Its close cross was clicked.
    pub close: bool,
}

/// One tab, the same everywhere: a trapezoid, lit when it's the open one; optionally a cross
/// to close it and a dot for unsaved changes.
pub fn tab(ui: &mut egui::Ui, label: &str, active: bool, closeable: bool, dirty: bool) -> TabOut {
    let th = crate::themes::current();
    let (pal, form) = (&th.colors, &th.form);
    let h = form.tab_height;
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(13.0 * th.fonts.scale), text());
    let w = (galley.size().x + 28.0 + if closeable || dirty { 18.0 } else { 0.0 }).max(78.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click_and_drag());
    let lit = ui.ctx().animate_bool_with_time(r.id, active, 0.12);
    let hover = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), 0.1);
    // The tab showing is drawn after the rest of its row (see flush_active_tab), so it's in
    // front where neighbours' slanted edges overlap it.
    let mut shapes: Vec<Shape> = Vec::new();
    // The tab showing is the darker one (it joins the dark page under it); the others are
    // lighter, and lighter still when pointed at.
    let base = mix(pal.tab.c(), pal.tab_hover.c(), hover);
    let fill = mix(base, pal.tab_active.c(), lit);
    let edge = Stroke::new(form.edge_width, pal.tab_edge.c());
    let (top, bottom) = (rect.top() + if active { 0.0 } else { 2.0 }, rect.bottom());
    match form.tab_style {
        crate::themes::TabStyle::Slanted => {
            // Wider at the bottom, where it joins the page.
            let slant = form.tab_slant;
            let shape = vec![Pos2::new(rect.left() - slant / 2.0, bottom), Pos2::new(rect.left() + slant / 2.0, top), Pos2::new(rect.right() - slant / 2.0, top), Pos2::new(rect.right() + slant / 2.0, bottom)];
            shapes.push(Shape::convex_polygon(shape.clone(), fill, Stroke::NONE));
            shapes.push(Shape::line(shape, edge));
        }
        crate::themes::TabStyle::Square | crate::themes::TabStyle::Rounded | crate::themes::TabStyle::Pill => {
            let rr = Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), bottom));
            let cr = match form.tab_style {
                crate::themes::TabStyle::Square => CornerRadius::ZERO,
                crate::themes::TabStyle::Rounded => {
                    let k = form.tab_radius.round().clamp(0.0, 255.0) as u8;
                    CornerRadius { nw: k, ne: k, sw: 0, se: 0 }
                }
                _ => CornerRadius::same((rr.height() / 2.0).round().clamp(0.0, 255.0) as u8),
            };
            let rr = if form.tab_style == crate::themes::TabStyle::Pill { rr.shrink2(egui::vec2(0.0, 2.0)) } else { rr };
            shapes.push(Shape::rect_filled(rr, cr, fill));
            shapes.push(Shape::Rect(egui::epaint::RectShape::stroke(rr, cr, edge, egui::StrokeKind::Inside)));
        }
        crate::themes::TabStyle::Underline => {
            if lit > 0.0 {
                let y = bottom - 1.5;
                shapes.push(Shape::line_segment([Pos2::new(rect.left() + 4.0, y), Pos2::new(rect.right() - 4.0, y)], Stroke::new(2.0, alpha(accent(), (lit * 255.0) as u8))));
            }
            if hover > 0.0 {
                shapes.push(Shape::rect_filled(rect, 0.0, alpha(pal.tab_hover.c(), (hover * 120.0) as u8)));
            }
        }
    }
    crate::theme_pick::note_own(crate::effects::Kind::Tab, rect);
    if crate::effects::look(crate::effects::Kind::Tab).is_some() {
        let body = Shape::Vec(std::mem::take(&mut shapes));
        let br = Rect::from_min_max(Pos2::new(rect.left(), top), Pos2::new(rect.right(), bottom));
        let rad = match form.tab_style {
            crate::themes::TabStyle::Rounded => form.tab_radius,
            crate::themes::TabStyle::Pill => br.height() / 2.0,
            _ => 0.0,
        };
        shapes.push(crate::effects::paint(ui.ctx(), crate::effects::Kind::Tab, crate::effects::surf(br, rad, crate::effects::flags(r.hovered(), r.is_pointer_button_down_on(), active)), body));
    }
    shapes.push(Shape::galley(Pos2::new(rect.left() + 12.0, (top + bottom) / 2.0 - galley.size().y / 2.0), galley, if active { text() } else { text_dim() }));
    let x = Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y + 1.0), egui::vec2(16.0, 16.0));
    let over_x = closeable && ui.rect_contains_pointer(x);
    if closeable && (r.hovered() || !dirty) && (r.hovered() || active) {
        let c = if over_x { text() } else { text_dim() };
        if over_x {
            shapes.push(Shape::rect_filled(x, 0.0, gray_light()));
        }
        let (c0, d) = (x.center(), 3.5);
        shapes.push(Shape::line_segment([c0 + egui::vec2(-d, -d), c0 + egui::vec2(d, d)], Stroke::new(1.2, c)));
        shapes.push(Shape::line_segment([c0 + egui::vec2(-d, d), c0 + egui::vec2(d, -d)], Stroke::new(1.2, c)));
    } else if dirty {
        shapes.push(Shape::circle_filled(x.center(), 3.5, warn()));
    }
    if active {
        ui.data_mut(|d| d.insert_temp(active_tab_id(ui), shapes));
    } else {
        ui.painter().extend(shapes);
    }
    let close = over_x && r.clicked();
    TabOut { resp: r, close }
}

/// Two choices side by side, the chosen one lit ("2D | 3D"): `on` is the second.
pub fn segmented(ui: &mut egui::Ui, on: &mut bool, off_label: &str, on_label: &str, enabled: bool) -> egui::Response {
    let r = ui
        .add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let a = ui.add(egui::Button::selectable(!*on, egui::RichText::new(off_label).strong()));
                let b = ui.add(egui::Button::selectable(*on, egui::RichText::new(on_label).strong()));
                let mut r = a.union(b.clone());
                if a.clicked() && *on {
                    *on = false;
                    r.mark_changed();
                }
                if b.clicked() && !*on {
                    *on = true;
                    r.mark_changed();
                }
                r
            })
            .inner
        })
        .inner;
    r
}

fn active_tab_id(ui: &egui::Ui) -> egui::Id {
    egui::Id::new(("gex active tab", ui.layer_id()))
}

/// Draws the row's showing tab, held back by `tab` so it goes in front of the others: call
/// after a row of tabs (tab_row and tab_reorder do).
pub fn flush_active_tab(ui: &egui::Ui) {
    if let Some(shapes) = ui.data_mut(|d| d.remove_temp::<Vec<Shape>>(active_tab_id(ui))) {
        ui.painter().extend(shapes);
    }
}

/// A row of tabs that only switch between pages (no closing): gives the page picked.
pub fn tab_row(ui: &mut egui::Ui, labels: &[&str], current: &mut usize) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add_space(6.0);
        for (i, l) in labels.iter().enumerate() {
            let r = tab(ui, l, *current == i, false, false).resp;
            // (The tutorials point at tabs by this.)
            crate::docs::mark(ui, r.rect, format!("tab:{}", l));
            if r.clicked() {
                *current = i;
            }
        }
        flush_active_tab(ui);
    });
    // The line the tabs sit on.
    let y = row.response.rect.bottom();
    ui.painter().line_segment([Pos2::new(ui.max_rect().left(), y), Pos2::new(ui.max_rect().right(), y)], Stroke::new(edge_width(), crate::themes::palette().tab_edge.c()));
    ui.add_space(4.0);
}

/// The colors a row can be highlighted with (right-click > Color).
pub const HIGHLIGHTS: [(&str, &str); 12] = [
    ("Red", "#f92672"), ("Orange", "#fd971f"), ("Yellow", "#e6db74"), ("Green", "#a6e22e"), ("Teal", "#35c9a5"), ("Blue", "#66d9ef"),
    ("Indigo", "#5c7cfa"), ("Purple", "#ae81ff"), ("Pink", "#ff79c6"), ("Brown", "#a5714e"), ("Gray", "#8f908a"), ("White", "#f8f8f2"),
];

/// "#rrggbb" as a color.
pub fn hex(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// The "Color" entry of a right-click menu: a grid of swatches and "None". Gives the pick
/// (Some(None) = take the color away).
pub fn color_menu(ui: &mut egui::Ui) -> Option<Option<String>> {
    let mut pick = None;
    ui.menu_button("Color", |ui| {
        fade_in(ui);
        egui::Grid::new("highlights").min_col_width(20.0).spacing(egui::vec2(3.0, 3.0)).show(ui, |ui| {
            for (i, (name, h)) in HIGHLIGHTS.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, hex(h).unwrap());
                if r.hovered() {
                    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
                }
                if r.on_hover_text(*name).clicked() {
                    pick = Some(Some(h.to_string()));
                }
                if i % 6 == 5 {
                    ui.end_row();
                }
            }
        });
        if ui.button("None").clicked() {
            pick = Some(None);
        }
        if pick.is_some() {
            ui.close();
        }
    });
    pick
}

/// Draws a row with a highlight color behind it, across the panel.
pub fn tinted(ui: &mut egui::Ui, color: Option<Color32>, row: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    let Some(c) = color else { return row(ui) };
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = row(ui);
    let rect = Rect::from_min_max(egui::pos2(r.rect.left(), r.rect.top()), egui::pos2(ui.clip_rect().right(), r.rect.bottom()));
    ui.painter().set(slot, egui::Shape::rect_filled(rect, 0.0, c.gamma_multiply(0.20)));
    r
}

/// Dragging tabs of a row into another order. Call after drawing the row, with each tab's
/// rect and the tab a drag just started on (if any); gives the two places to swap. The tab
/// held is remembered by place, so it's followed through swaps, and a swap only happens once
/// the pointer would still be over the tab afterwards (no trading back and forth).
pub fn tab_reorder(ui: &egui::Ui, salt: &str, rects: &[Rect], started: Option<usize>) -> Option<(usize, usize)> {
    flush_active_tab(ui);
    let id = egui::Id::new(("tab reorder", salt));
    if let Some(i) = started {
        ui.data_mut(|d| d.insert_temp(id, i));
    }
    let held: Option<usize> = ui.data(|d| d.get_temp(id));
    let (down, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    let i = held.filter(|i| *i < rects.len())?;
    if !down {
        ui.data_mut(|d| d.remove::<usize>(id));
        return None;
    }
    let x = pos?.x;
    let w = rects[i].width();
    let to = if i > 0 && x < rects[i - 1].center().x.min(rects[i - 1].left() + w) {
        i - 1
    } else if i + 1 < rects.len() && x > rects[i + 1].center().x.max(rects[i + 1].right() - w) {
        i + 1
    } else {
        return None;
    };
    ui.data_mut(|d| d.insert_temp(id, to));
    Some((i, to))
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_read_as_words() {
        assert_eq!(super::count(1, "error"), "1 error");
        assert_eq!(super::count(0, "file"), "0 files");
        assert_eq!(super::count(3, "object"), "3 objects");
    }
}
