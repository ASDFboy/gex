//! The DRAW_* commands' shapes, kept until the frame is drawn, and canvases.

use super::*;

/// Something a script drew this frame (2D world coordinates).
#[derive(Clone, Debug)]
pub enum Draw {
    Sprite(Box<gex_core::render::Sprite>),
    Text(Box<gex_core::render::Label>),
    Line { a: [f32; 2], b: [f32; 2], color: [f32; 4] },
}

/// Draws go on top of the blueprint unless they say otherwise.
pub(super) const DRAW_LAYER: f32 = 1000.0;

/// An entry of an options table.
pub(super) fn opt(t: Option<&Rc<jlb::value::Table>>, k: &str) -> Option<Value> {
    t.and_then(|t| t.named.get(k)).map(|s| s.borrow().clone())
}
pub(super) fn opt_num(t: Option<&Rc<jlb::value::Table>>, k: &str, d: f64) -> f64 {
    opt(t, k).as_ref().and_then(as_f64).unwrap_or(d)
}
pub(super) fn opt_bool(t: Option<&Rc<jlb::value::Table>>, k: &str, d: bool) -> bool {
    match opt(t, k) {
        None | Some(Value::Null) => d,
        Some(Value::Bool(b)) => b,
        Some(v) => as_f64(&v).is_some_and(|n| n != 0.0),
    }
}
pub(super) fn opt_text(t: Option<&Rc<jlb::value::Table>>, k: &str) -> String {
    match opt(t, k) {
        Some(Value::Text(s)) => s.to_string(),
        _ => String::new(),
    }
}

/// A command's last input, when it's a table of options; the other inputs.
pub(super) fn split_opts(a: &[Value]) -> (&[Value], Option<Rc<jlb::value::Table>>) {
    match a.last() {
        Some(Value::Table(t, _)) => (&a[..a.len() - 1], Some(t.clone())),
        _ => (a, None),
    }
}

/// A 2D transform: at (x, y), turned by `rotation` degrees, scaled.
pub(super) fn place(x: f32, y: f32, rotation: f32, sx: f32, sy: f32) -> glam::Mat4 {
    glam::Mat4::from_scale_rotation_translation(glam::Vec3::new(sx, sy, 1.0), glam::Quat::from_rotation_z(rotation.to_radians()), glam::Vec3::new(x, y, 0.0))
}

/// The look options every drawn picture takes: layer, blend, effects, shader, filter, lit.
pub(super) fn look(s: &mut gex_core::render::Sprite, o: Option<&Rc<jlb::value::Table>>) {
    s.layer = opt_num(o, "layer", DRAW_LAYER as f64) as f32;
    s.blend = gex_core::render::Blend::from_name(&opt_text(o, "blend"));
    let inv = opt(o, "invert").map(|v| match v { Value::Bool(b) => b as u8 as f64, v => as_f64(&v).unwrap_or(0.0) }).unwrap_or(0.0);
    s.effects = [
        opt_num(o, "brightness", 0.0) as f32,
        (opt_num(o, "hue", 0.0) / 360.0) as f32,
        (1.0 - opt_num(o, "saturation", 1.0)).clamp(-4.0, 1.0) as f32,
        inv.clamp(0.0, 1.0) as f32,
    ];
    s.shader = opt_text(o, "shader");
    if let Some(Value::Table(v, _)) = opt(o, "values") {
        for (i, it) in v.items.iter().take(4).enumerate() {
            s.values[i] = as_f64(&it.borrow()).unwrap_or(0.0) as f32;
        }
    }
    s.pixel = match opt_text(o, "filter").as_str() {
        "pixel" => Some(true),
        "smooth" => Some(false),
        _ => None,
    };
    s.lit = opt_bool(o, "lit", true);
    s.slice = opt_num(o, "slice", 0.0).max(0.0) as f32;
    let a = opt_num(o, "alpha", 1.0) as f32;
    s.color[3] *= a;
}

/// Adds DRAW_* commands' sprites, lines and labels to the blueprint's, in layer order.
pub fn append_draws(draws: &[Draw], list: &mut gex_core::render::RenderList) {
    let (mut sprites, mut labels) = (false, false);
    for d in draws {
        match d {
            Draw::Sprite(s) => {
                list.sprites.push((**s).clone());
                sprites = true;
            }
            Draw::Text(l) => {
                list.labels.push((**l).clone());
                labels = true;
            }
            Draw::Line { a, b, color } => list.lines_2d.push((*a, *b, *color)),
        }
    }
    // (Sprites are put in layer order with the rest by render_list. Stable: the same layer
    // keeps the order things were made / drawn in.)
    let _ = sprites;
    if labels {
        list.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
    }
}

/// Screen-space draws (see WorldState::screen_fix) into the world: over everything, unlit.
pub fn append_screen_draws(draws: &[Draw], fix: glam::Mat4, list: &mut gex_core::render::RenderList) {
    const OVER: f32 = 1.0e6;
    for d in draws {
        match d {
            Draw::Sprite(s) => {
                let mut s = (**s).clone();
                s.model = fix * s.model;
                s.layer += OVER;
                s.lit = false;
                list.sprites.push(s);
            }
            Draw::Text(l) => {
                let mut l = (**l).clone();
                l.model = fix * l.model;
                l.pos = fix.transform_point3(l.pos.extend(0.0)).truncate();
                l.layer += OVER;
                list.labels.push(l);
            }
            Draw::Line { a, b, color } => {
                let p = |q: &[f32; 2]| {
                    let v = fix.transform_point3(glam::Vec3::new(q[0], q[1], 0.0));
                    [v.x, v.y]
                };
                list.lines_2d.push((p(a), p(b), *color));
            }
        }
    }
    if draws.iter().any(|d| matches!(d, Draw::Text(_))) {
        list.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
    }
}

/// Draws into a canvas, in its own pixels.
pub fn append_canvas_draws(draws: &[Draw], c: &mut gex_core::render::CanvasDraw) {
    for d in draws {
        match d {
            Draw::Sprite(s) => c.sprites.push((**s).clone()),
            Draw::Text(l) => c.labels.push((**l).clone()),
            Draw::Line { a, b, color } => c.lines.push((*a, *b, *color)),
        }
    }
    gex_core::render::sort_by_layer(&mut c.sprites);
    c.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
}

/// A canvas named by a DRAW_* target or CLEAR_CANVAS: a surface's name, or a Canvas2D (its
/// name, path or id).
pub(super) fn canvas_target(st: &WorldState, v: &Value) -> R<String> {
    if let Value::Text(t) = v {
        if t.starts_with("@surface:") {
            return if st.surfaces.contains_key(&**t) { Ok(t.to_string()) } else { err(format!("{} was let go of (SURFACE_FREE) or never made", t)) };
        }
    }
    let id = target(st, Some(v))?;
    if st.tree.objects[id].kind != gex_core::ObjectKind::Canvas2D {
        return err(format!("{} isn't a Canvas2D or a surface, so it can't be drawn into", st.tree.objects[id].name));
    }
    Ok(gex_core::render::canvas_key(id))
}
