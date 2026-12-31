//! The blueprint view: draws the blueprint (or the running game) with gex-render, and handles
//! camera controls, picking, dragging objects and dropping assets.

use crate::docs::Tip as _;
use std::collections::HashSet;

use eframe::egui::{self, Color32, Pos2, Rect, Sense};
use gex_core::glam::{Mat4, Quat, Vec2, Vec3};
use gex_core::render::{extract, RenderList};
use gex_core::{Object, ObjectId, ObjectKind, Variant};
use gex_render::camera::ray_box;
use gex_render::{Cameras, Overlay};

use crate::panels::AssetPath;
use crate::gizmo::{Gizmo, Handle};
use crate::state::{EditorState, Tool};
use crate::theme;

const SEL: [f32; 4] = [0.4, 0.75, 0.96, 1.0];

pub use gex_player::paint::{bar_color, mouse_buttons, paint_fade, paint_list, ui_mapping, ui_visible};

fn grid_2d(o: &mut Overlay, cams: &Cameras) {
    let g = crate::view_tools::prefs().grid;
    let a = cams.screen_to_2d(Vec2::ZERO);
    let b = cams.screen_to_2d(Vec2::new(cams.size[0] as f32, cams.size[1] as f32));
    let (min, max) = (a.min(b), a.max(b));
    // Squares as set, doubled while they'd be too many lines to see.
    let step = |size: f32, span: f32| {
        let mut s = size.max(0.01);
        while span / s >= 60.0 && s < 1e7 {
            s *= 2.0;
        }
        s
    };
    let (sx, sy) = (step(g.size[0], (max.x - min.x).max(1.0)), step(g.size[1], (max.y - min.y).max(1.0)));
    let (ox, oy) = (g.offset[0], g.offset[1]);
    let c = [1.0, 1.0, 1.0, 0.07];
    // The axes through the blueprint's origin are drawn over the grid instead.
    let mut x = ((min.x - ox) / sx).floor() * sx + ox;
    while x <= max.x {
        if x.abs() > 1e-3 {
            o.line2([x, min.y], [x, max.y], c);
        }
        x += sx;
    }
    let mut y = ((min.y - oy) / sy).floor() * sy + oy;
    while y <= max.y {
        if y.abs() > 1e-3 {
            o.line2([min.x, y], [max.x, y], c);
        }
        y += sy;
    }
    if min.x <= 0.0 && max.x >= 0.0 {
        o.line2([0.0, min.y], [0.0, max.y], [0.9, 0.3, 0.3, 0.6]);
    }
    if min.y <= 0.0 && max.y >= 0.0 {
        o.line2([min.x, 0.0], [max.x, 0.0], [0.3, 0.9, 0.3, 0.6]);
    }
}

fn grid_3d(o: &mut Overlay) {
    let g = crate::view_tools::prefs().grid;
    let s = g.size_3d.max(0.001);
    let [ox, oy, oz] = g.offset;
    let n = 20;
    let (lo, hi) = (-(n as f32) * s, n as f32 * s);
    for i in -n..=n {
        let f = i as f32 * s;
        let c = if i == 0 { [0.6, 0.6, 0.6, 0.5] } else { [1.0, 1.0, 1.0, 0.09] };
        o.line3(Vec3::new(ox + f, oy, oz + lo), Vec3::new(ox + f, oy, oz + hi), if i == 0 { [0.3, 0.3, 0.9, 0.8] } else { c });
        o.line3(Vec3::new(ox + lo, oy, oz + f), Vec3::new(ox + hi, oy, oz + f), if i == 0 { [0.9, 0.3, 0.3, 0.8] } else { c });
    }
}

fn corners(m: Mat4, size: Vec2, pivot: Vec2) -> [[f32; 2]; 4] {
    let off = -pivot * size;
    [Vec2::ZERO, Vec2::new(size.x, 0.0), size, Vec2::new(0.0, size.y)].map(|p| {
        let w = m.transform_point3((p + off).extend(0.0));
        [w.x, w.y]
    })
}

/// A sphere, capsule or cylinder standing up (y), around the middle of `m`: rings at its ends
/// joined by four lines, and (rounded) arcs over the ends. `half`: its straight part's half
/// length (0 for a sphere).
fn round_lines(o: &mut Overlay, m: Mat4, r: f32, half: f32, rounded: bool, c: [f32; 4]) {
    const SEG: usize = 24;
    let p = |v: Vec3| m.transform_point3(v);
    let ring = |o: &mut Overlay, y: f32| {
        for i in 0..SEG {
            let (a, b) = (i as f32 / SEG as f32 * std::f32::consts::TAU, (i + 1) as f32 / SEG as f32 * std::f32::consts::TAU);
            o.line3(p(Vec3::new(a.cos() * r, y, a.sin() * r)), p(Vec3::new(b.cos() * r, y, b.sin() * r)), c);
        }
    };
    ring(o, half);
    if half > 0.0 {
        ring(o, -half);
    }
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        let (x, z) = (a.cos() * r, a.sin() * r);
        o.line3(p(Vec3::new(x, -half, z)), p(Vec3::new(x, half, z)), c);
    }
    if rounded {
        // Half circles over each end, in the x and z planes.
        for side in [1.0f32, -1.0] {
            for plane in [Vec3::X, Vec3::Z] {
                for i in 0..SEG / 2 {
                    let (a, b) = (i as f32 / (SEG / 2) as f32 * std::f32::consts::PI, (i + 1) as f32 / (SEG / 2) as f32 * std::f32::consts::PI);
                    let q = |t: f32| plane * t.cos() * r + Vec3::Y * (side * (half + t.sin() * r));
                    o.line3(p(q(a)), p(q(b)), c);
                }
            }
        }
    }
}

fn box_lines(o: &mut Overlay, m: Mat4, c: [f32; 4]) {
    let p = |x: f32, y: f32, z: f32| m.transform_point3(Vec3::new(x, y, z) * 0.5);
    for (a, b) in [
        ((-1., -1., -1.), (1., -1., -1.)),
        ((1., -1., -1.), (1., 1., -1.)),
        ((1., 1., -1.), (-1., 1., -1.)),
        ((-1., 1., -1.), (-1., -1., -1.)),
        ((-1., -1., 1.), (1., -1., 1.)),
        ((1., -1., 1.), (1., 1., 1.)),
        ((1., 1., 1.), (-1., 1., 1.)),
        ((-1., 1., 1.), (-1., -1., 1.)),
        ((-1., -1., -1.), (-1., -1., 1.)),
        ((1., -1., -1.), (1., -1., 1.)),
        ((1., 1., -1.), (1., 1., 1.)),
        ((-1., 1., -1.), (-1., 1., 1.)),
    ] {
        o.line3(p(a.0, a.1, a.2), p(b.0, b.1, b.2), c);
    }
}

/// The overlay for editing: grid, colliders, gizmos, selection.
/// 3D colliders and bodies outlined (in the editor and while playing).
fn colliders_3d(o: &mut Overlay, tree: &gex_core::BlueprintTree, color: [f32; 4]) {
    for id in tree.of_kinds(&[ObjectKind::Body3D, ObjectKind::Collider3D]).iter().copied() {
        let n = &tree.objects[id];
        let m = tree.content_matrix(id);
        let (r, h) = (n.num("radius", 0.5) as f32, n.num("height", 1.0) as f32);
        match n.text("shape") {
            "sphere" | "ball" => round_lines(o, m, r, 0.0, true, color),
            "capsule" => round_lines(o, m, r, (h / 2.0 - r).max(0.0), true, color),
            "cylinder" if n.kind == ObjectKind::Collider3D => round_lines(o, m, r, h / 2.0, false, color),
            _ => box_lines(o, m * Mat4::from_scale(Vec3::new(n.num("width", 1.0) as f32, n.num("height", 1.0) as f32, n.num("depth", 1.0) as f32)), color),
        }
    }
    // Solid things: Mesh3D's built-in shapes (as the game makes them: their unit box, a plane a
    // thin slab under its surface) and solid Sprite3Ds (a thin box their size). Models and
    // terrain collide by their own triangles, which aren't drawn here.
    for id in tree.of_kinds(&[ObjectKind::Mesh3D, ObjectKind::Sprite3D]).iter().copied() {
        let n = &tree.objects[id];
        let m = tree.content_matrix(id);
        if n.kind == ObjectKind::Sprite3D {
            if n.prop("solid").is_some_and(|v| v.as_bool()) {
                box_lines(o, m * Mat4::from_scale(Vec3::new(n.num("width", 1.0) as f32, n.num("height", 1.0) as f32, 0.05)), color);
            }
            continue;
        }
        if !n.prop("collision").is_some_and(|v| v.as_bool()) {
            continue;
        }
        match n.text("mesh") {
            "plane" => box_lines(o, m * Mat4::from_translation(Vec3::new(0.0, -0.025, 0.0)) * Mat4::from_scale(Vec3::new(1.0, 0.05, 1.0)), color),
            "terrain" => {}
            mesh if gex_assets::model::is_model(mesh) => {}
            _ => box_lines(o, m, color),
        }
    }
}

fn editor_overlay(st: &EditorState, list: &RenderList, cams: &Cameras) -> Overlay {
    let mut o = Overlay { placeholders: true, ..Default::default() };
    let tree = st.view_tree();
    if st.mode_3d {
        if st.show_grid {
            grid_3d(&mut o);
        }
        for id in tree.walk() {
            let n = &tree.objects[id];
            if matches!(n.kind, ObjectKind::Camera3D | ObjectKind::Light3D | ObjectKind::Object3D) {
                let m = tree.global_matrix(id);
                let p = tree.pivot(id);
                let c = if n.kind == ObjectKind::Light3D { [1.0, 0.85, 0.3, 0.9] } else { [0.8, 0.8, 0.8, 0.8] };
                for ax in [Vec3::X, Vec3::Y, Vec3::Z] {
                    o.line3(p - ax * 0.2, p + ax * 0.2, c);
                }
                o.line3(p, p + m.transform_vector3(Vec3::NEG_Z).normalize_or_zero() * 0.8, c);
            }
        }
        if st.show_colliders {
            colliders_3d(&mut o, tree, st.collider_color);
        }
        if let Some(sel) = st.selected.filter(|s| tree.contains(*s)) {
            let m = tree.content_matrix(sel);
            if tree.objects[sel].kind == ObjectKind::Mesh3D {
                box_lines(&mut o, m * Mat4::from_scale(Vec3::splat(1.02)), SEL);
            } else {
                box_lines(&mut o, m * Mat4::from_scale(Vec3::splat(0.4)), SEL);
            }
        }
    } else {
        if st.show_grid {
            grid_2d(&mut o, cams);
        }
        // The game window, when there's no Camera2D: (0,0) to the window size.
        if list.camera2d.is_none() {
            let [w, h] = list.display.size();
            o.quad2([[0.0, 0.0], [w as f32, 0.0], [w as f32, h as f32], [0.0, h as f32]], [0.6, 0.6, 0.9, 0.5]);
        }
        for c in list.colliders.iter().filter(|_| st.show_colliders) {
            if c.outline.is_empty() {
                o.quad2(corners(c.model, c.size, Vec2::splat(0.5)), st.collider_color);
            } else {
                let w: Vec<[f32; 2]> = c.outline.iter().map(|p| c.model.transform_point3(p.extend(0.0)).truncate().into()).collect();
                for k in 0..w.len() {
                    o.line2(w[k], w[(k + 1) % w.len()], st.collider_color);
                }
            }
        }

        for sel in st.selection.iter().copied().chain(st.selected).filter(|s| tree.contains(*s)) {
            let n = &tree.objects[sel];
            let m = tree.content_matrix(sel);
            // UI is outlined over the UI layer (drawn on top of this).
            if n.kind.is_ui() {
                continue;
            }
            match n.kind {
                ObjectKind::Sprite2D | ObjectKind::Collider2D => {
                    let size = if n.kind == ObjectKind::Collider2D { gex_core::shapes::collider_box(n) } else { Vec2::new(n.num("width", 32.0) as f32, n.num("height", 32.0) as f32) };
                    let pivot = gex_core::render::pivot_of(n);
                    o.quad2(corners(m * Mat4::from_translation(((Vec2::splat(0.5) - pivot) * size).extend(0.0)), size + Vec2::splat(2.0), Vec2::splat(0.5)), SEL);
                }
                _ => {
                    // At its origin point (its position), where its handles are.
                    let p = tree.pivot(sel).truncate();
                    let r = 8.0 / (cams.view_proj_2d.x_axis.x * cams.size[0] as f32 / 2.0).abs().max(0.01);
                    o.quad2([[p.x - r, p.y - r], [p.x + r, p.y - r], [p.x + r, p.y + r], [p.x - r, p.y + r]], SEL);
                }
            }
        }
    }
    o
}

/// The 3D objects that draw nothing of their own (lights, cameras, empty objects, bodies,
/// colliders...) and where they are. Not the blueprint's root.
fn marked_3d(tree: &gex_core::BlueprintTree) -> Vec<(ObjectId, Vec3)> {
    use ObjectKind as K;
    let mark = |k: K| matches!(k, K::Camera3D | K::Light3D | K::Object3D | K::Body3D | K::Collider3D | K::Particles3D);
    tree.walk().into_iter().filter(|id| Some(*id) != tree.root && mark(tree.objects[*id].kind)).map(|id| (id, tree.pivot(id))).collect()
}

/// The object under a point in the view.
fn pick(st: &EditorState, list: &RenderList, cams: &Cameras, screen: Vec2) -> Option<ObjectId> {
    let tree = &st.tree;
    // Locked or hidden in the view: clicks pass through to what's behind.
    let free = |id: ObjectId| !st.view_flag(id, crate::panels::LOCKED_PROP) && !st.view_flag(id, crate::panels::HIDDEN_PROP);
    if st.mode_3d {
        let (o, d) = cams.ray(screen);
        let mut best: Option<(f32, ObjectId)> = None;
        for m in list.meshes.iter().filter(|m| free(m.object)) {
            let model = if gex_render::mesh::primitive(&m.mesh) == "plane" { m.model * Mat4::from_scale(Vec3::new(1.0, 0.02, 1.0)) } else { m.model };
            if let Some(t) = ray_box(o, d, model) {
                if best.is_none_or(|b| t < b.0) {
                    best = Some((t, m.object));
                }
            }
        }
        // Objects with nothing of their own to see are picked by their marker (or their middle),
        // when nothing is in front of it.
        for (id, p) in marked_3d(tree) {
            let t = (p - o).dot(d.normalize_or_zero()) / d.length().max(1e-6);
            if t > 0.0 && best.is_none_or(|b| t < b.0) && free(id) && cams.world_3d_to_screen(p).is_some_and(|s| s.distance(screen) < 10.0) {
                best = Some((t, id));
            }
        }
        return best.map(|b| b.1);
    }
    let w = cams.screen_to_2d(screen);
    let zoom = (cams.view_proj_2d.x_axis.x * cams.size[0] as f32 / 2.0).abs().max(0.01);
    // UI objects sit on top (in the editor, game-window pixels are world pixels).
    let [dw, dh] = list.display.size();
    for u in list.ui.iter().rev() {
        let tl = u.top_left(Vec2::new(dw as f32, dh as f32));
        if w.x >= tl.x && w.y >= tl.y && w.x <= tl.x + u.size.x && w.y <= tl.y + u.size.y && free(u.object) {
            return Some(u.object);
        }
    }
    // Sprites and labels from the top layer down (labels are drawn among the sprites), then
    // point-like objects.
    let label_hit = |l: &gex_core::render::Label| {
        let size = Vec2::from(st.text_size(&l.text, l.size, &l.font, l.wrap));
        let local = l.model.inverse().transform_point3(w.extend(0.0)).truncate() + l.anchor * size;
        local.x >= 0.0 && local.y >= 0.0 && local.x <= size.x && local.y <= size.y
    };
    let mut labels = list.labels.iter().rev().filter(|l| !l.text.is_empty()).peekable();
    for s in list.sprites.iter().rev() {
        while let Some(l) = labels.next_if(|l| l.layer >= s.layer) {
            if label_hit(l) && free(l.object) {
                return Some(l.object);
            }
        }
        let off = -s.pivot * s.size;
        let local = s.model.inverse().transform_point3(w.extend(0.0)).truncate() - off;
        if local.x >= 0.0 && local.y >= 0.0 && local.x <= s.size.x && local.y <= s.size.y && free(s.object) {
            return Some(s.object);
        }
    }
    if let Some(l) = labels.find(|l| label_hit(l) && free(l.object)) {
        return Some(l.object);
    }
    for c in &list.colliders {
        let local = c.model.inverse().transform_point3(w.extend(0.0)).truncate();
        if local.x.abs() <= c.size.x / 2.0 && local.y.abs() <= c.size.y / 2.0 && free(c.object) {
            return Some(c.object);
        }
    }
    tree.walk().into_iter().find(|id| {
        let n = &tree.objects[*id];
        matches!(n.kind, ObjectKind::Object2D | ObjectKind::Camera2D) && tree.pivot(*id).truncate().distance(w) * zoom < 10.0 && free(*id)
    })
}

/// Moves the editor camera to show the selected objects and what's under them.
fn frame_selected(st: &mut EditorState, list: &RenderList, px: [u32; 2]) {
    let sel: Vec<ObjectId> = st.selection.iter().copied().chain(st.selected).filter(|i| st.tree.contains(*i) && Some(*i) != st.tree.root).collect();
    if sel.is_empty() {
        return;
    }
    let under = |o: ObjectId| sel.iter().any(|s| *s == o || st.tree.is_ancestor(*s, o));
    let mut pts: Vec<Vec3> = sel.iter().map(|i| st.tree.pivot(*i)).collect();
    if st.mode_3d {
        for m in list.meshes.iter().filter(|m| under(m.object)) {
            for i in 0..8 {
                let c = Vec3::new(if i & 1 == 0 { -0.5 } else { 0.5 }, if i & 2 == 0 { -0.5 } else { 0.5 }, if i & 4 == 0 { -0.5 } else { 0.5 });
                pts.push(m.model.transform_point3(c));
            }
        }
        let (mn, mx) = pts.iter().fold((pts[0], pts[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let r = ((mx - mn).length() / 2.0).max(0.5);
        st.cam3.target = (mn + mx) / 2.0;
        st.cam3.distance = (r / (st.cam3.fov_deg.to_radians() / 2.0).sin() * 1.1).clamp(0.5, 5000.0);
    } else {
        let [dw, dh] = list.display.size();
        for u in list.ui.iter().filter(|u| under(u.object)) {
            let tl = u.top_left(Vec2::new(dw as f32, dh as f32));
            pts.extend([tl.extend(0.0), (tl + u.size).extend(0.0)]);
        }
        for sp in list.sprites.iter().filter(|s| under(s.object)) {
            let off = -sp.pivot * sp.size;
            for c in [Vec2::ZERO, Vec2::new(sp.size.x, 0.0), sp.size, Vec2::new(0.0, sp.size.y)] {
                pts.push(sp.model.transform_point3((c + off).extend(0.0)));
            }
        }
        let (mn, mx) = pts.iter().fold((pts[0], pts[0]), |(a, b), p| (a.min(*p), b.max(*p)));
        let size = (mx - mn).truncate().max(Vec2::splat(64.0));
        st.cam2.center = ((mn + mx) / 2.0).truncate();
        st.cam2.zoom = (px[0] as f32 / (size.x * 1.4)).min(px[1] as f32 / (size.y * 1.4)).clamp(0.05, 40.0);
    }
}

/// Painting into the selected TileMap2D with the Tiles tool picked (Pen, Box, Fill, Pick; Shift
/// erases, Alt picks). `boxed`: the Box tool's rectangle while it's dragged, in world corners.
fn paint_tiles(ui: &egui::Ui, st: &mut EditorState, resp: &egui::Response, at: Option<Vec2>, boxed: &mut Option<[Vec2; 4]>) {
    use crate::state::TileTool;
    let Some(id) = st.selected else { return };
    let start_id = egui::Id::new("tile box start");
    let pen_id = egui::Id::new("tile pen last cell");
    if !ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|d| d.remove::<(i32, i32)>(pen_id));
    }
    let (down, pressed, shift, alt) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed(), i.modifiers.shift, i.modifiers.alt));
    let n = &st.tree.objects[id];
    let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
    // (Tiles are drawn from the map's origin point: content_matrix, as the renderer does.)
    let m = st.tree.content_matrix(id);
    let cell = at.map(|w| {
        let local = m.inverse().transform_point3(w.extend(0.0));
        ((local.x / tw).floor() as i32, (local.y / th).floor() as i32)
    });
    let over = resp.hovered() || resp.dragged();
    // Autotile: painting a type, and the tiles around what's painted follow.
    let types = gex_core::autotile::Terrains::of_object(n);
    let ty = if shift { None } else { st.tile_type.as_deref().and_then(|t| types.find(t)) };
    let brush = match ty.map(|t| types.0[t].icon()) {
        _ if shift => -1,
        Some(Some(icon)) => icon,
        Some(None) => return, // (The type has no tiles yet.)
        None => st.tile_brush.unwrap_or(-1),
    };
    let kinds = types.kinds();
    let mut grid = gex_core::tiles::parse(n.text("tiles"));
    let before = if types.0.is_empty() { None } else { Some(grid.clone()) };
    let tool = if alt { TileTool::Pick } else { st.tile_tool };
    let mut changed = false;
    match (tool, cell) {
        (TileTool::Pen, Some((c, r))) if down && over => {
            // From where the pointer was last frame: a quick move paints every cell it crossed.
            let from = if pressed { None } else { ui.data(|d| d.get_temp::<(i32, i32)>(pen_id)) };
            let (c0, r0) = from.unwrap_or((c, r));
            changed = (ty.is_none() || from != Some((c, r))) && grid.line(c0, r0, c, r, brush);
            ui.data_mut(|d| d.insert_temp(pen_id, (c, r)));
        }
        (TileTool::Pick, Some((c, r))) if pressed && over => {
            let t = grid.get(c, r).max(-1);
            st.tile_brush = Some(t);
            st.tile_type = kinds.get(&t).map(|k| types.0[*k].name.clone());
            if st.tile_tool == TileTool::Pick {
                st.tile_tool = TileTool::Pen;
            }
        }
        (TileTool::Fill, Some((c, r))) if pressed && over && before.is_some() => {
            // The joined cells of the same type, whichever tile of it each one shows.
            const TYPE: i32 = 1 << 30;
            let mut as_types = grid.clone();
            for (c, r, t) in grid.cells() {
                if let Some(k) = kinds.get(&t) {
                    as_types.set(c, r, TYPE + *k as i32);
                }
            }
            let was = as_types.clone();
            changed = as_types.flood(c, r, ty.map_or(brush, |t| TYPE + t as i32), 100_000) > 0;
            for (c, r) in gex_core::autotile::differing(&was, &as_types) {
                grid.set(c, r, brush);
            }
        }
        (TileTool::Fill, Some((c, r))) if pressed && over => changed = grid.flood(c, r, brush, 100_000) > 0,
        (TileTool::Box, Some((c, r))) => {
            if pressed && over {
                ui.data_mut(|d| d.insert_temp(start_id, (c, r)));
            }
            if let Some((c0, r0)) = ui.data(|d| d.get_temp::<(i32, i32)>(start_id)) {
                if !down {
                    ui.data_mut(|d| d.remove::<(i32, i32)>(start_id));
                    grid.fill_rect(c0, r0, c, r, brush);
                    changed = true;
                } else {
                    let (a, b) = ((c0.min(c) as f32 * tw, r0.min(r) as f32 * th), ((c0.max(c) + 1) as f32 * tw, (r0.max(r) + 1) as f32 * th));
                    let w = |x: f32, y: f32| m.transform_point3(Vec3::new(x, y, 0.0)).truncate();
                    *boxed = Some([w(a.0, a.1), w(b.0, a.1), w(b.0, b.1), w(a.0, b.1)]);
                }
            }
        }
        _ => {}
    }
    // Let go off the view or with another tool: no box waits to be painted on the next hover.
    if !down {
        ui.data_mut(|d| d.remove::<(i32, i32)>(start_id));
    }
    if changed {
        if let Some(before) = before {
            // (A single tile put down by hand stays; those around it follow.)
            let cells = gex_core::autotile::differing(&before, &grid);
            types.changed(&mut grid, &cells, if ty.is_some() { None } else { Some(brush) });
        }
        let text = grid.to_text();
        if text != st.tree.objects[id].text("tiles") {
            st.will_change(&format!("paint {:?}", id));
            st.tree.objects[id].props.insert("tiles".into(), Variant::Text(text));
        }
    }
}

/// Every object whose drawing overlaps a rectangle of the view (box select), in view pixels.
fn pick_box(st: &EditorState, list: &RenderList, cams: &Cameras, a: Vec2, b: Vec2) -> Vec<ObjectId> {
    let (lo, hi) = (a.min(b), a.max(b));
    let inside = crate::view_tools::prefs().box_inside;
    let mut out: Vec<ObjectId> = Vec::new();
    let mut take = |id: ObjectId, pts: &[Vec2]| {
        if pts.is_empty() || out.contains(&id) {
            return;
        }
        let (mut mn, mut mx) = (pts[0], pts[0]);
        for p in pts {
            mn = mn.min(*p);
            mx = mx.max(*p);
        }
        let hit = if inside { mn.x >= lo.x && mx.x <= hi.x && mn.y >= lo.y && mx.y <= hi.y } else { mn.x <= hi.x && mx.x >= lo.x && mn.y <= hi.y && mx.y >= lo.y };
        if hit {
            out.push(id);
        }
    };
    if st.mode_3d {
        for m in &list.meshes {
            let pts: Vec<Vec2> = (0..8)
                .filter_map(|i| {
                    let c = Vec3::new(if i & 1 == 0 { -0.5 } else { 0.5 }, if i & 2 == 0 { -0.5 } else { 0.5 }, if i & 4 == 0 { -0.5 } else { 0.5 });
                    cams.world_3d_to_screen(m.model.transform_point3(c))
                })
                .collect();
            take(m.object, &pts);
        }
        for (id, p) in marked_3d(&st.tree) {
            take(id, &cams.world_3d_to_screen(p).into_iter().collect::<Vec<_>>());
        }
    } else {
        let s2 = |p: Vec2| cams.world_2d_to_screen(p);
        let [dw, dh] = list.display.size();
        for u in &list.ui {
            let tl = u.top_left(Vec2::new(dw as f32, dh as f32));
            take(u.object, &[s2(tl), s2(tl + u.size)]);
        }
        for sp in &list.sprites {
            let off = -sp.pivot * sp.size;
            let pts: Vec<Vec2> = [Vec2::ZERO, Vec2::new(sp.size.x, 0.0), sp.size, Vec2::new(0.0, sp.size.y)].iter().map(|c| s2(sp.model.transform_point3((*c + off).extend(0.0)).truncate())).collect();
            take(sp.object, &pts);
        }
        for l in list.labels.iter().filter(|l| !l.text.is_empty()) {
            let size = Vec2::from(st.text_size(&l.text, l.size, &l.font, l.wrap));
            let off = -l.anchor * size;
            let pts: Vec<Vec2> = [Vec2::ZERO, Vec2::new(size.x, 0.0), size, Vec2::new(0.0, size.y)].iter().map(|c| s2(l.model.transform_point3((*c + off).extend(0.0)).truncate())).collect();
            take(l.object, &pts);
        }
        for c in &list.colliders {
            let h = c.size / 2.0;
            let pts: Vec<Vec2> = [-h, Vec2::new(h.x, -h.y), h, Vec2::new(-h.x, h.y)].iter().map(|p| s2(c.model.transform_point3(p.extend(0.0)).truncate())).collect();
            take(c.object, &pts);
        }
        let tree = &st.tree;
        for id in tree.walk() {
            if matches!(tree.objects[id].kind, ObjectKind::Object2D | ObjectKind::Camera2D) && Some(id) != tree.root {
                take(id, &[s2(tree.pivot(id).truncate())]);
            }
        }
    }
    // Not the blueprint's root, nothing locked or hidden in the view, and objects of the other
    // mode stay out.
    out.retain(|i| !st.view_flag(*i, crate::panels::LOCKED_PROP) && !st.view_flag(*i, crate::panels::HIDDEN_PROP));
    out.retain(|i| Some(*i) != st.tree.root && st.tree.get(*i).is_some_and(|n| n.kind.is_3d() == st.mode_3d || n.kind.is_ui()));
    out
}

#[derive(Clone)]
struct Drag {
    /// The dragged objects and their world transforms when the drag began.
    objects: Vec<(ObjectId, Mat4)>,
    /// The grabbed object's position.
    pivot: Vec3,
    screen_start: Vec2,
    /// The handle grabbed, and the gizmo as it was then.
    handle: Handle,
    giz: Gizmo,
    /// Their transforms when the drag began (for moving and turning origins).
    starts: Vec<(ObjectId, gex_core::Transform)>,
}

pub fn viewport(ui: &mut egui::Ui, st: &mut EditorState, rs: Option<&egui_wgpu::RenderState>, textures: &mut Option<egui::TextureId>) {
    let playing = st.playing.is_some();
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:blueprint_view");
    // The view is the blueprint's: a 2D blueprint shows in 2D, a 3D one in 3D (while
    // playing, the switch only changes the view).
    if !playing {
        st.mode_3d = crate::state::blueprint_is_3d(&st.tree);
    }
    ui.horizontal(|ui| {
        let mut three = st.mode_3d;
        // A menu blueprint (its top object a plain Object or a menu item) draws over the game,
        // flat: it has no 3D to switch to.
        let menu = st.tree.root.map(|r| st.tree.objects[r].kind).is_some_and(|k| !k.is_2d() && !k.is_3d());
        let tip = if playing {
            "Switches the view between 2D and 3D"
        } else if menu {
            "A menu blueprint (its top object is an Object, not an Object2D or Object3D) draws flat over the game"
        } else {
            "Makes this a 2D blueprint or a 3D one: its top object becomes an Object2D or an Object3D (what's in it stays). Undo puts it back."
        };
        let r = crate::theme::segmented(ui, &mut three, "2D", "3D", playing || !menu).tip(tip);
        if r.changed() {
            if playing {
                st.mode_3d = three;
            } else {
                st.set_blueprint_3d(three);
            }
        }
        crate::docs::mark(ui, r.rect, "ui:2d3d");
        // While playing, the editing tools don't do anything: they step aside.
        if !playing {
            ui.separator();
            crate::theme::segmented(ui, &mut st.origin_mode, "Object", "Origin", true)
                .tip("Object: the handles move, turn and scale the selected object. Origin: they move and turn its origin instead (the point it turns around, where its children are placed), and what it draws stays where it is.");
            // An origin is a point: it has no size to scale.
            if st.origin_mode && st.tool == Tool::Scale {
                st.tool = Tool::Move;
            }
            for (t, label, key) in [(Tool::Move, "Move", "bp.move"), (Tool::Rotate, "Rotate", "bp.rotate"), (Tool::Scale, "Scale", "bp.scale")] {
                if st.origin_mode && t == Tool::Scale {
                    continue;
                }
                if crate::docs::on(ui.selectable_label(st.tool == t, label).tip(crate::shortcuts::tip(label, key)), ui, "ui:tools").clicked() {
                    st.tool = t;
                }
            }
            if ui.selectable_label(st.local_axes, "Local").tip(crate::shortcuts::tip("Move and Rotate handles follow the object's own axes (on) or the world's (off). Scale always uses the object's own.", "bp.local")).clicked() {
                st.local_axes = !st.local_axes;
            }
            ui.separator();
            let snap0 = ui.label("Snap").rect;
            let (step, unit, speed) = if st.mode_3d { (&mut st.snap3, " m", 0.05) } else { (&mut st.snap2, " px", 1.0) };
            ui.add(egui::DragValue::new(step).range(0.0..=10000.0).speed(speed).suffix(unit)).tip("Moving and scaling go in steps of this (scaling in 2D: steps of 0.25). 0 is off.\nHolding Ctrl while dragging flips snapping.");
            ui.add(egui::DragValue::new(&mut st.snap_angle).range(0.0..=180.0).speed(1.0).suffix("°")).tip("Rotating goes in steps of this. 0 is off.\nHolding Ctrl while dragging flips snapping.");
            crate::docs::mark(ui, snap0.union(ui.min_rect().intersect(egui::Rect::everything_right_of(snap0.left()))), "ui:snap");
        }
        ui.separator();
        let r = ui.checkbox(&mut st.show_grid, "Grid").tip("Shows or hides the grid in the blueprint view. It isn't part of the game.");
        crate::docs::mark(ui, r.rect, "ui:grid");
        let r = ui.checkbox(&mut st.show_colliders, "Colliders").tip("Outline colliders and bodies (in the editor and while playing)");
        crate::docs::mark(ui, r.rect, "ui:colliders");
        if st.show_colliders {
            ui.color_edit_button_rgba_unmultiplied(&mut st.collider_color).tip("The colour colliders and bodies are outlined in");
        }
        if st.playing.is_none() && st.tree.walk().into_iter().any(|i| matches!(st.tree.objects[i].kind, ObjectKind::Particles2D | ObjectKind::Particles3D)) {
            ui.checkbox(&mut st.animate_particles, "Particles").tip("Particles play here as they will in the game (at up to 30 frames a second, while GEX is the window in front). Off: they hold still.");
        }
        if let Some(p) = &mut st.playing {
            ui.separator();
            // The game may have moved on to another blueprint (CHANGE_BLUEPRINT).
            if !p.blueprint.is_empty() && st.blueprint_res.as_deref() != Some(p.blueprint.as_str()) {
                let name = p.blueprint.rsplit('/').next().unwrap_or(&p.blueprint).trim_end_matches(".jblueprint");
                ui.label(egui::RichText::new(format!("Now in: {}", name)).color(theme::good())).tip(format!("The game changed to {} (the tab is the blueprint it started in)", p.blueprint));
            }
            let r = ui.checkbox(&mut p.game_camera, "Game camera").tip("Off: look around with the editor camera while the game runs");
            crate::docs::mark(ui, r.rect, "ui:game_camera");
            let view: Option<egui::Id> = ui.ctx().data(|d| d.get_temp(egui::Id::new("gex viewport id")));
            if ui.ctx().memory(|m| m.focused()) != view || view.is_none() {
                ui.label(egui::RichText::new("Click the view to give the game the keyboard").small().color(theme::warn()));
            }
        }
    });
    let size = ui.available_size().max(egui::vec2(16.0, 16.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let Some(rs) = rs else {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "No GPU renderer (wgpu) available", egui::FontId::proportional(16.0), theme::bad());
        return;
    };
    let ppp = ui.ctx().pixels_per_point();
    let px = [(rect.width() * ppp) as u32, (rect.height() * ppp) as u32];
    if !st.cam_fitted && px[0] > 64 && px[1] > 64 {
        // Start with the whole game window in view.
        let [w, h] = st.project.config.display.size();
        st.cam2.center = Vec2::new(w as f32 / 2.0, h as f32 / 2.0);
        st.cam2.zoom = (px[0] as f32 / w as f32).min(px[1] as f32 / h as f32) * 0.9;
        st.cam_fitted = true;
    }
    let to_px = |p: Pos2| Vec2::new((p.x - rect.min.x) * ppp, (p.y - rect.min.y) * ppp);
    let game_cam = st.playing.as_ref().is_some_and(|p| p.game_camera);
    // A running game's picture is borrowed for this frame (not copied) and given back at the end.
    let taken = st.playing.as_mut().map(|p| std::mem::take(&mut p.list));
    let from_game = taken.is_some();
    let mut list = match taken {
        Some(l) => l,
        None => {
            // Objects hidden in the view (the Hierarchy's eye) aren't drawn while editing.
            let hidden: Vec<ObjectId> = st.tree.objects.iter().filter(|(_, n)| n.prop(crate::panels::HIDDEN_PROP).is_some_and(|v| v.as_bool())).map(|(i, _)| i).collect();
            let mut l = if hidden.is_empty() {
                extract(&st.tree)
            } else {
                let mut t = st.tree.clone();
                for h in hidden {
                    let mut under = Vec::new();
                    t.walk_from(h, &mut under);
                    for o in under.into_iter().chain([h]) {
                        t.objects[o].visible = false;
                    }
                }
                extract(&t)
            };
            let tree = &st.tree;
            gex_core::render::apply_picture_settings(&mut l.sprites, &|id| tree.get(id).map_or(0.0, |n| n.num("frame", 0.0)), &mut |t: &str| st.picture_meta(t));
            l.graphics = st.project.config.graphics.clone();
            l.display = st.project.config.display.clone();
            preview_particles(ui.ctx(), st, &mut l);
            l
        }
    };
    // The game's resolution, and (with the game camera) where its picture goes in the view.
    let clear_was = list.clear;
    let design = list.display.size();
    let gv = if game_cam { gex_render::GameView::new(&list.display.scale_mode, px, design) } else { gex_render::GameView { render: px, rect: [0.0, 0.0, px[0] as f32, px[1] as f32] } };
    let view_rect = Rect::from_min_size(rect.min + egui::vec2(gv.rect[0], gv.rect[1]) / ppp, egui::vec2(gv.rect[2], gv.rect[3]) / ppp);
    let cams = if game_cam { Cameras::for_game(&list, gv.render, design) } else { Cameras::for_editor(st.mode_3d, &st.cam2, &st.cam3, px) };
    // A game that draws its own pointer (SET_CURSOR) hides the system's over its picture.
    if let Some(p) = &mut st.playing {
        p.view = if game_cam { ui_visible(&list.display, Vec2::new(design[0] as f32, design[1] as f32), view_rect).into() } else { [0.0; 2] };
    }
    if game_cam && list.hide_cursor && ui.rect_contains_pointer(view_rect) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
    }

    // ---- input ----
    let (scroll, pointer, delta, secondary, middle, shift, keys) = ui.input(|i| {
        (i.smooth_scroll_delta.y, i.pointer.hover_pos(), i.pointer.delta(), i.pointer.secondary_down(), i.pointer.middle_down(), i.modifiers.shift, i.keys_down.iter().map(|k| gex_player::keys::name(*k)).collect::<HashSet<&str>>())
    });
    if resp.clicked() || resp.drag_started() {
        resp.request_focus();
    }
    // The app's shortcuts still work while the view has focus (it isn't a text field).
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("gex viewport id"), resp.id));
    if let Some(p) = &mut st.playing {
        // Every key the game can see (the tracker is fed every frame so no key lets go unseen).
        let (keys, taps) = ui.input(|i| {
            p.key_reader.read(i);
            (p.key_reader.down(i.modifiers), p.key_reader.take_taps())
        });
        // Feed the game while the view has focus (or holds the mouse).
        if (p.locked || std::mem::take(&mut p.focus_view)) && !resp.has_focus() {
            resp.request_focus();
        }
        if resp.clicked() && p.lock_suspended {
            p.lock_suspended = false;
        }
        if resp.has_focus() || resp.hovered() || p.locked {
            if game_cam && (resp.has_focus() || p.locked) {
                let d = ui.input(crate::app::mouse_motion);
                p.mouse_delta[0] += d[0];
                p.mouse_delta[1] += d[1];
            }
            if resp.has_focus() {
                // Keys tapped between two frames still count as pressed once.
                p.keys.retain(|k| keys.contains(k) || p.taps.contains(k));
                p.taps.extend(taps);
                p.keys.extend(keys.iter().cloned());
            } else {
                p.keys.clear();
            }
            p.buttons = if resp.hovered() || p.locked { ui.input(mouse_buttons) } else { HashSet::new() };
            if resp.hovered() && game_cam {
                let w = ui.input(gex_player::keys::wheel);
                p.wheel += w[1];
                p.wheel_x += w[0];
                // Fingers on a touch screen (the browser editor on a tablet), placed in the world.
                ui.input(|i| p.fingers.read_with(&i.events, |pp| {
                    let m = cams.screen_to_2d(gv.to_render(to_px(pp)));
                    egui::pos2(m.x, m.y)
                }));
            }
            if let Some(pp) = pointer {
                let m = cams.screen_to_2d(gv.to_render(to_px(pp)));
                p.mouse = [m.x, m.y];
            }
        } else {
            p.keys.clear();
            p.buttons.clear();
        }
        if resp.has_focus() {
            // Keep Tab and arrows in the game instead of moving focus around.
            ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
        }
    }
    if !game_cam && resp.hovered() {
        if scroll != 0.0 {
            if st.mode_3d {
                st.cam3.zoom(scroll / 50.0);
            } else if let Some(pp) = pointer {
                // Zoom about the pointer.
                let before = cams.screen_to_2d(to_px(pp));
                st.cam2.zoom = (st.cam2.zoom * (1.0 + scroll / 400.0)).clamp(0.05, 40.0);
                let c2 = Cameras::for_editor(false, &st.cam2, &st.cam3, px);
                let after = c2.screen_to_2d(to_px(pp));
                st.cam2.center += before - after;
            }
        }
        if st.mode_3d {
            if secondary && !shift {
                st.cam3.orbit(delta.x, delta.y);
            } else if middle || (secondary && shift) {
                st.cam3.pan(delta.x, delta.y);
            }
        } else if secondary || middle {
            st.cam2.center -= Vec2::new(delta.x, delta.y) * ppp / st.cam2.zoom;
        }
    }

    // W A S D move the editor camera while the view has the keyboard; Shift goes much faster.
    if !game_cam && resp.has_focus() && !ui.input(|i| i.modifiers.command || i.modifiers.alt) {
        let f = |k: &str| keys.contains(k) as i32 as f32;
        let (fwd, right, up) = (f("w") - f("s"), f("d") - f("a"), f("e") - f("q"));
        if fwd != 0.0 || right != 0.0 || up != 0.0 {
            let k = ui.input(|i| i.stable_dt).min(0.1) * 60.0 * if shift { 5.0 } else { 1.0 };
            if st.mode_3d {
                st.cam3.fly(fwd * k, right * k, up * k);
            } else {
                st.cam2.center += Vec2::new(right, -fwd) * 9.0 * k * ppp / st.cam2.zoom;
            }
            ui.ctx().request_repaint();
        }
    }

    // F: the view moves to show the selected objects (what they draw, or where they are).
    if std::mem::take(&mut st.frame_selected) && !game_cam {
        frame_selected(st, &list, px);
        ui.ctx().request_repaint();
    }

    // Painting tiles into the selected TileMap2D.
    let painting = !playing && !st.mode_3d && st.tile_brush.is_some() && st.selected.is_some_and(|s| st.tree.get(s).is_some_and(|n| n.kind == ObjectKind::TileMap2D));
    let mut tile_box: Option<[Vec2; 4]> = None;
    if painting {
        paint_tiles(ui, st, &resp, pointer.map(|pp| cams.screen_to_2d(to_px(pp))), &mut tile_box);
    }
    // Select, drag objects (move / rotate / scale), box select, drop assets (editing only).
    let mut gizmo_draw: Option<(Gizmo, Option<Handle>)> = None;
    let mut box_draw: Option<(Vec2, Vec2)> = None;
    if !playing && !painting {
        let drag_id = egui::Id::new("viewport drag");
        let ctrl = ui.input(|i| i.modifiers.command);
        // A polygon collider's corner handles come first.
        let poly_took = crate::poly_edit::input(ui, st, &resp, &cams, &to_px, ppp);
        // The handles on the selected object.
        // (None for UI that a Row, Column, Grid or ScrollBox places: its position isn't used.)
        let placed = |s: ObjectId| st.tree.objects[s].parent.is_some_and(|p| st.tree.objects[p].kind.is_layout());
        let giz = st.selected.filter(|s| st.tree.contains(*s) && (st.tree.objects[*s].kind.is_3d() == st.mode_3d) && !placed(*s)).and_then(|s| {
            let m = st.tree.global_matrix(s);
            Gizmo::new(&cams, st.mode_3d, st.tool, st.tree.pivot(s), m.to_scale_rotation_translation().1, ppp, st.local_axes)
        });
        let dragging = ui.data(|m| m.get_temp::<Drag>(drag_id));
        gizmo_draw = match (&dragging, giz, pointer) {
            (Some(d), _, _) => Some((d.giz, Some(d.handle))),
            (None, Some(g), Some(pp)) if resp.hovered() => Some((g, g.hit(&cams, to_px(pp), ppp))),
            (None, Some(g), _) => Some((g, None)),
            _ => None,
        };
        if resp.drag_started_by(egui::PointerButton::Primary) && !poly_took {
            // Where the button went down (the pointer may already have moved on).
            if let Some(pp) = ui.input(|i| i.pointer.press_origin()).or(pointer) {
                let grabbed = giz.and_then(|g| g.hit(&cams, to_px(pp), ppp).map(|h| (g, h)));
                let hit = if grabbed.is_some() { None } else { pick(st, &list, &cams, to_px(pp)) };
                if let Some((g, handle)) = grabbed {
                    let objects: Vec<(ObjectId, Mat4)> = st.selected_roots().into_iter().map(|i| (i, st.tree.global_matrix(i))).collect();
                    let starts = objects.iter().map(|(i, _)| (*i, st.tree.objects[*i].transform)).collect();
                    st.begin_change(if st.origin_mode { "drag origin" } else { "drag" });
                    ui.data_mut(|d| d.insert_temp(drag_id, Drag { objects, pivot: g.pivot, screen_start: to_px(pp), handle, giz: g, starts }));
                }
                if grabbed.is_none() && hit.is_none() {
                    // Empty space: a box selects what it touches (Ctrl adds to the selection).
                    ui.data_mut(|d| d.insert_temp(drag_id.with("box"), to_px(pp)));
                }
                if let Some(h) = hit {
                    if !st.is_selected(h) {
                        if ctrl {
                            st.toggle_select(h);
                        } else {
                            st.select(Some(h));
                        }
                    }
                    let objects: Vec<(ObjectId, Mat4)> = st.selected_roots().into_iter().map(|i| (i, st.tree.global_matrix(i))).collect();
                    let hm = st.tree.global_matrix(h);
                    let pivot = st.tree.pivot(h);
                    if let Some(g) = Gizmo::new(&cams, st.mode_3d, st.tool, pivot, hm.to_scale_rotation_translation().1, ppp, st.local_axes) {
                        let starts = objects.iter().map(|(i, _)| (*i, st.tree.objects[*i].transform)).collect();
                        st.begin_change(if st.origin_mode { "drag origin" } else { "drag" });
                        ui.data_mut(|d| d.insert_temp(drag_id, Drag { objects, pivot, screen_start: to_px(pp), handle: Handle::Free, giz: g, starts }));
                    }
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let (Some(d), Some(pp)) = (ui.data(|m| m.get_temp::<Drag>(drag_id)), pointer) {
                let now = to_px(pp);
                let g = d.giz;
                let drag = now - d.screen_start;
                let view = g.toward_viewer(&cams);
                // What the drag means, once for every dragged object.
                let mut move_by = Vec3::ZERO;
                let mut turn = Quat::IDENTITY;
                let mut grow = Vec3::ONE;
                match st.tool {
                    Tool::Move => {
                        move_by = match d.handle {
                            Handle::Axis(i) => g.axes[i] * g.along(&cams, i, drag),
                            // Two axes: slide on their plane. The object itself: on the plane facing the camera.
                            h => {
                                let normal = if let Handle::Plane(i) = h { g.axes[i] } else { view };
                                match (g.on_plane(&cams, d.screen_start, normal), g.on_plane(&cams, now, normal)) {
                                    (Some(a), Some(b)) => b - a,
                                    _ => Vec3::ZERO,
                                }
                            }
                        };
                        let set = if st.mode_3d { st.snap3 } else { st.snap2 };
                        if ctrl != (set > 0.0) {
                            let step = if set > 0.0 { set } else if st.mode_3d { 0.25 } else { 16.0 };
                            move_by = (move_by / step).round() * step;
                        }
                    }
                    Tool::Rotate => {
                        if let Some(c) = g.px(&cams, g.pivot) {
                            let ang = |p: Vec2| (p.y - c.y).atan2(p.x - c.x);
                            let mut a = ang(now) - ang(d.screen_start);
                            if ctrl != (st.snap_angle > 0.0) {
                                let step = (if st.snap_angle > 0.0 { st.snap_angle } else { 15.0 }).to_radians();
                                a = (a / step).round() * step;
                            }
                            let axis = if let Handle::Axis(i) = d.handle { g.axes[i] } else { view };
                            // The screen's y points down: clockwise there is a negative turn about an axis facing the viewer.
                            let sign = if !st.mode_3d { 1.0 } else if axis.dot(view) >= 0.0 { -1.0 } else { 1.0 };
                            turn = Quat::from_axis_angle(axis, a * sign);
                        }
                    }
                    Tool::Scale => {
                        let f = |amount: f32| (1.0 + amount / g.k).max(0.01);
                        match d.handle {
                            Handle::Axis(i) => grow[i] = f(g.along(&cams, i, drag)),
                            Handle::Plane(i) => {
                                let (a, b) = ((i + 1) % 3, (i + 2) % 3);
                                let k = f((g.along(&cams, a, drag) + g.along(&cams, b, drag)) / 2.0);
                                grow[a] = k;
                                grow[b] = k;
                            }
                            Handle::Free => {
                                if let Some(c) = g.px(&cams, g.pivot) {
                                    let d0 = d.screen_start.distance(c);
                                    let k = if d0 > 8.0 * ppp { (now.distance(c) / d0).max(0.01) } else { f((drag.x - drag.y) / (78.0 * ppp) * g.k) };
                                    grow = Vec3::splat(k);
                                }
                            }
                        }
                    }
                }
                if st.origin_mode {
                    // The origin moves or turns; what the object draws stays where it is, and its
                    // children go with the origin.
                    st.will_change("drag origin");
                    for (id, t0) in &d.starts {
                        if !st.tree.contains(*id) {
                            continue;
                        }
                        let parent = st.tree.objects[*id].parent.map(|p| st.tree.global_matrix(p)).unwrap_or(Mat4::IDENTITY);
                        let mut t = *t0;
                        // In the parent's space, then in the object's own (before its origin's turn).
                        let by = parent.inverse().transform_vector3(move_by);
                        let own = Mat4::from_scale_rotation_translation(t0.scale, t0.quat(), Vec3::ZERO);
                        let mut by_own = own.inverse().transform_vector3(by);
                        if !st.mode_3d {
                            by_own.z = 0.0;
                        }
                        t.position = t0.position + own.transform_vector3(by_own);
                        t.origin = t0.origin + by_own;
                        if turn != Quat::IDENTITY {
                            // The turn as seen in the object's own space.
                            let (_, pr, _) = parent.to_scale_rotation_translation();
                            let frame = pr * t0.quat();
                            let local = frame.inverse() * turn * frame;
                            let (y, x, z) = (local * t0.origin_quat()).to_euler(gex_core::glam::EulerRot::YXZ);
                            t.origin_rotation = Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees()) + Vec3::ZERO;
                        }
                        st.tree.objects[*id].transform = t;
                    }
                } else {
                    st.will_change("drag");
                    for (id, start_m) in &d.objects {
                        if !st.tree.contains(*id) {
                            continue;
                        }
                        let (s0, r0, t0) = start_m.to_scale_rotation_translation();
                        let uniform = grow.x == grow.y && grow.y == grow.z;
                        // Scaling every axis also spreads the other dragged objects out from the grabbed one.
                        let mut t = d.pivot + turn * (t0 - d.pivot) * if uniform { grow.x } else { 1.0 } + move_by;
                        let mut s1 = s0 * grow;
                        // In 2D, z is the drawing order: scaling never changes it.
                        if !st.mode_3d {
                            s1.z = s0.z;
                            t.z = t0.z;
                        }
                        let set = if st.mode_3d { st.snap3 } else { st.snap2 };
                        if st.tool == Tool::Scale && ctrl != (set > 0.0) {
                            let step = if st.mode_3d && set > 0.0 { set } else { 0.25 };
                            for i in 0..3 {
                                if grow[i] != 1.0 {
                                    s1[i] = ((s1[i] / step).round() * step).max(step);
                                }
                            }
                        }
                        let world = Mat4::from_scale_rotation_translation(s1, turn * r0, t);
                        let parent_inv = st.tree.objects[*id].parent.map(|p| st.tree.global_matrix(p).inverse()).unwrap_or(Mat4::IDENTITY);
                        st.tree.objects[*id].transform.set_from_matrix(parent_inv * world);
                    }
                }
            }
        }
        if let Some(a) = ui.data(|m| m.get_temp::<Vec2>(drag_id.with("box"))) {
            let b = ui.input(|i| i.pointer.latest_pos()).or(pointer).map(to_px).unwrap_or(a);
            if resp.drag_stopped() || !resp.dragged_by(egui::PointerButton::Primary) {
                ui.data_mut(|m| m.remove::<Vec2>(drag_id.with("box")));
                if a.distance(b) > 3.0 * ppp {
                    let found = pick_box(st, &list, &cams, a, b);
                    if !ctrl {
                        st.select(None);
                    }
                    for id in found {
                        if !st.is_selected(id) {
                            st.toggle_select(id);
                        }
                    }
                    if st.selected.is_none() && st.selection.is_empty() {
                        st.select(st.tree.root);
                    }
                }
            } else {
                box_draw = Some((a, b));
            }
        }
        if resp.drag_stopped() {
            let d = ui.data(|m| m.get_temp::<Drag>(drag_id));
            ui.data_mut(|m| m.remove::<Drag>(drag_id));
            if let Some(d) = d {
                // Only a click (or let go where it started): no undo step.
                let same = d.starts.iter().all(|(i, t)| st.tree.get(*i).is_none_or(|n| n.transform == *t));
                st.end_change(same);
            }
        }
        if resp.clicked() && !poly_took {
            if let Some(pp) = pointer.filter(|pp| giz.is_none_or(|g| g.hit(&cams, to_px(*pp), ppp).is_none())) {
                let hit = pick(st, &list, &cams, to_px(pp));
                match (hit, ctrl) {
                    (Some(h), true) => st.toggle_select(h),
                    (h, _) => st.select(h.or(st.tree.root)),
                }
            }
        }
        if let (Some(asset), Some(pp)) = (resp.dnd_release_payload::<AssetPath>(), pointer) {
            let at = pointer_world(st, &cams, to_px(pp), 0.0).unwrap_or(Vec3::ZERO);
            drop_asset(st, &asset.0, at);
        }
    }

    // ---- draw ----
    let overlay = if game_cam {
        // Colliders stay visible while playing (unless switched off), as a debugging aid.
        let mut o = Overlay::default();
        for c in list.colliders.iter().filter(|_| st.show_colliders) {
            if c.outline.is_empty() {
                o.quad2(corners(c.model, c.size, Vec2::splat(0.5)), st.collider_color);
            } else {
                let w: Vec<[f32; 2]> = c.outline.iter().map(|p| c.model.transform_point3(p.extend(0.0)).truncate().into()).collect();
                for k in 0..w.len() {
                    o.line2(w[k], w[(k + 1) % w.len()], st.collider_color);
                }
            }
        }
        if st.show_colliders {
            colliders_3d(&mut o, st.view_tree(), st.collider_color);
        }
        o
    } else {
        editor_overlay(st, &list, &cams)
    };
    st.view_anchors.clear();
    if !playing {
        for (id, n) in st.tree.objects.iter() {
            if n.scripts.is_empty() {
                continue;
            }
            // Script wires meet the object at its position (its handles), origin or not.
            let p = st.tree.pivot(id);
            let at = if st.mode_3d { cams.world_3d_to_screen(p) } else { Some(cams.world_2d_to_screen(p.truncate())) };
            if let Some(at) = at {
                let at = rect.min + egui::vec2(at.x, at.y) / ppp;
                for sc in &n.scripts {
                    st.view_anchors.entry(sc.clone()).or_insert([at.x, at.y]);
                }
            }
        }
    }
    if !game_cam {
        // While editing, what's behind the blueprint is a plain gradient: the view is drawn see-through over it.
        list.clear = [0.0; 4];
        let painter = ui.painter_at(rect);
        painter.add(theme::vgradient(rect, crate::themes::palette().view_top.c(), crate::themes::palette().view_bottom.c()));
    } else if view_rect != rect {
        ui.painter_at(rect).rect_filled(rect, 0.0, bar_color(&list.display));
    }
    let problems = paint_list(ui, rs, &mut st.renderer, textures, &st.vfs, view_rect, &list, &cams, &overlay, game_cam && list.display.scale_filter == "pixel" && list.display.scale_mode != "expand");
    if !playing {
        compass(ui, rect, st.mode_3d, &cams);
    }
    if let Some(p) = &mut st.playing {
        if p.hitch.wants_gpu() {
            p.hitch.set_gpu(&rs.adapter.get_info());
        }
        let focused = ui.input(|i| i.focused);
        p.hitch.frame(p.step.take().as_ref(), st.renderer.as_ref().map(|r| &r.stats), &p.blueprint, focused);
    }
    for p in problems.into_iter().chain(gex_player::gpu_lost::take_refused()) {
        st.log(gex_script::LogKind::Error, p);
    }
    // UI objects, in game-window pixels.
    let design = Vec2::new(design[0] as f32, design[1] as f32);
    let events = {
        let world_ui = !game_cam && !st.mode_3d;
        let map_ui = ui_mapping(&list.display, design, view_rect);
        let map = |p: Vec2| -> Pos2 {
            if world_ui {
                let s = cams.world_2d_to_screen(p);
                rect.min + egui::vec2(s.x / ppp, s.y / ppp)
            } else {
                map_ui.0(p)
            }
        };
        let scale = if world_ui { st.cam2.zoom / ppp } else { map_ui.1 };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(if game_cam { view_rect } else { rect });
        // Seen through the game camera, anchored UI sticks to the view's edges as in the game.
        let pinned = if world_ui { None } else { gex_core::render::pin_to_window(&list.ui, design, ui_visible(&list.display, design, view_rect)) };
        let ui_items = pinned.as_deref().unwrap_or(&list.ui);
        let ev = crate::ui_layer::paint_ui(&mut child, ui_items, design, &map, scale, playing && game_cam, &mut st.ui_images, &st.vfs, list.ui_focus.map(|f| (f, list.display.focus_color)));
        // Editing: on top of the UI, faint outlines of Rows, Columns, Grids and ScrollBoxes (they
        // show nothing in the game) and the selected UI objects' outlines.
        if !playing && !st.mode_3d {
            let p = child.painter();
            for u in ui_items {
                let selected = st.selected == Some(u.object) || st.selection.contains(&u.object);
                if !selected && !u.kind.is_layout() {
                    continue;
                }
                let tl = u.top_left(design);
                let r = egui::Rect::from_min_max(map(tl), map(tl + u.size));
                let (w, c) = if selected { (1.5, egui::Color32::from_rgb(0x66, 0xbf, 0xf5)) } else { (1.0, egui::Color32::from_white_alpha(50)) };
                p.rect_stroke(r.expand(if selected { 1.0 } else { 0.0 }), 0.0, egui::Stroke::new(w, c), egui::StrokeKind::Outside);
            }
        }
        ev
    };
    if game_cam {
        paint_fade(ui, rect, list.fade);
    }
    if let Some(p) = &mut st.playing {
        p.ui_events.extend(events);
    }
    // Working together: the others' mice and selections, and this mouse for them.
    if st.collab.is_some() && !game_cam {
        // Where the mouse points: in 3D, on the object under it (or the ground).
        let hover = pointer.filter(|p| rect.contains(*p) && resp.hovered()).and_then(|pp| {
            let px = to_px(pp);
            if st.mode_3d {
                let (o, d) = cams.ray(px);
                let hit = list.meshes.iter().filter_map(|m| ray_box(o, d, m.model)).fold(None, |b: Option<f32>, t| Some(b.map_or(t, |b| b.min(t))));
                hit.map(|t| o + d * t).or_else(|| pointer_world(st, &cams, px, 0.0))
            } else {
                pointer_world(st, &cams, px, 0.0)
            }
        });
        let moved = resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) || (resp.hovered() && scroll != 0.0);
        let mode3 = st.mode_3d;
        let to_screen = |w: Vec3| -> Option<Pos2> {
            let s = if mode3 { cams.world_3d_to_screen(w)? } else { cams.world_2d_to_screen(w.truncate()) };
            Some(rect.min + egui::vec2(s.x / ppp, s.y / ppp))
        };
        crate::collab::viewport(&ui.painter_at(rect), st, &to_screen, hover, moved);
    }
    if let Some((g, lit)) = gizmo_draw {
        g.paint(&ui.painter_at(rect), &cams, rect.min, ppp, lit);
    }
    if !playing {
        crate::poly_edit::paint(&ui.painter_at(rect), st, &cams, rect.min, ppp, pointer.map(to_px));
    }
    if let Some(corners) = tile_box {
        let pts: Vec<Pos2> = corners.iter().map(|p| {
            let s = cams.world_2d_to_screen(*p);
            rect.min + egui::vec2(s.x, s.y) / ppp
        }).collect();
        let c = theme::accent();
        ui.painter_at(rect).add(egui::Shape::convex_polygon(pts, c.gamma_multiply(0.15), egui::Stroke::new(1.0, c)));
    }
    if let Some((a, b)) = box_draw {
        let r = Rect::from_two_pos(rect.min + egui::vec2(a.x, a.y) / ppp, rect.min + egui::vec2(b.x, b.y) / ppp);
        let c = theme::accent();
        ui.painter_at(rect).rect(r, 0.0, c.gamma_multiply(0.12), egui::Stroke::new(1.0, c), egui::StrokeKind::Inside);
    }
    if resp.has_focus() && playing {
        ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, theme::good()), egui::StrokeKind::Inside);
    }
    // The game's picture back (unless the game sent a new one meanwhile).
    if from_game {
        if let Some(p) = &mut st.playing {
            if p.list.sprites.is_empty() && p.list.meshes.is_empty() && p.list.ui.is_empty() && p.list.labels.is_empty() {
                list.clear = clear_was;
                p.list = list;
            }
        }
    }
}

/// Where the pointer is in the world: 2D world pixels, or on the horizontal plane y = plane_y in 3D.
fn pointer_world(st: &EditorState, cams: &Cameras, screen: Vec2, plane_y: f32) -> Option<Vec3> {
    if st.mode_3d {
        let (o, d) = cams.ray(screen);
        if d.y.abs() < 1e-5 {
            return None;
        }
        let t = (plane_y - o.y) / d.y;
        (t > 0.0).then(|| o + d * t)
    } else {
        Some(cams.screen_to_2d(screen).extend(0.0))
    }
}

fn drop_asset(st: &mut EditorState, path: &str, at: Vec3) {
    let lower = path.to_ascii_lowercase();
    let place = |st: &mut EditorState, id: ObjectId| {
        let parent_inv = st.tree.objects[id].parent.map(|p| st.tree.global_matrix(p).inverse()).unwrap_or(Mat4::IDENTITY);
        st.tree.objects[id].transform.position = parent_inv.transform_point3(at);
    };
    if lower.ends_with(".jblueprint") {
        if let Some(id) = st.instance_blueprint(path) {
            place(st, id);
        }
    } else if gex_assets::model::is_model(&lower) {
        st.will_change("drop");
        let name: String = path.rsplit('/').next().unwrap_or("Model").split('.').next().unwrap_or("Model").to_string();
        let mut n = Object::new(name, ObjectKind::Mesh3D);
        n.props.insert("mesh".into(), Variant::Text(path.to_string()));
        n.props.insert("color".into(), Variant::Color([1.0; 4]));
        if lower.ends_with(".bsp") {
            n.props.insert("collision".into(), Variant::Bool(true));
        }
        let id = st.tree.add(st.tree.root, n);
        // A model makes a 2D blueprint a 3D one (it would be out of sight).
        if !crate::state::blueprint_is_3d(&st.tree) {
            st.set_blueprint_3d(true);
        }
        place(st, id);
        st.select(Some(id));
        st.mode_3d = true;
    } else if gex_assets::formats::is_audio(&lower) {
        st.will_change("drop");
        let mut n = Object::new("Sound", ObjectKind::Sound);
        n.props.insert("stream".into(), Variant::Res(path.to_string()));
        let id = st.tree.add(st.tree.root, n);
        st.select(Some(id));
    } else if gex_assets::image_load::is_image(&lower) {
        st.will_change("drop");
        let name: String = path.rsplit('/').next().unwrap_or("Sprite").split('.').next().unwrap_or("Sprite").to_string();
        let id = if st.mode_3d {
            let mut n = Object::new(name, ObjectKind::Mesh3D);
            n.props.insert("texture".into(), Variant::Res(path.to_string()));
            st.tree.add(st.tree.root, n)
        } else {
            let mut n = Object::new(name, ObjectKind::Sprite2D);
            n.props.insert("texture".into(), Variant::Res(path.to_string()));
            let id = st.tree.add(st.tree.root, n);
            st.size_to_picture(id);
            id
        };
        place(st, id);
        st.select(Some(id));
    } else {
        st.status = format!("{} can't be placed in a blueprint yet", path);
    }
}

/// Particles2D objects play in the editor too, so their look can be tuned without running the game.
fn preview_particles(ctx: &egui::Context, st: &mut EditorState, list: &mut gex_core::render::RenderList) {
    let now = gex_core::time::Instant::now();
    // Held still: no time passes for them.
    let dt = if st.animate_particles { now.duration_since(st.particle_clock).as_secs_f32().min(0.1) } else { 0.0 };
    st.particle_clock = now;
    let any = st.tree.walk().into_iter().any(|i| matches!(st.tree.objects[i].kind, ObjectKind::Particles2D | ObjectKind::Particles3D));
    if !any && st.preview_particles.is_empty() && st.preview_particles_3d.is_empty() {
        return;
    }
    gex_script::particles::update(&st.tree, &mut st.preview_particles, dt, &[], st.project.config.graphics.particles as f64);
    gex_script::particles::draw(&st.tree, &st.preview_particles, list);
    gex_script::particles::update_3d(&st.tree, &mut st.preview_particles_3d, dt, &[], st.project.config.graphics.particles as f64);
    gex_script::particles::draw_3d(&st.tree, &st.preview_particles_3d, list);
    // Played at up to 30 frames a second, and only while GEX is the window in front: a
    // blueprint with particles doesn't keep the computer busy otherwise.
    if st.animate_particles && ctx.input(|i| i.focused) && (st.preview_particles.values().any(|e| e.count() > 0) || st.preview_particles_3d.values().any(|e| e.count() > 0)) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// The little see-through cube in the view's corner: which way X, Y and Z point, and which
/// side of the world you're looking at.
fn compass(ui: &egui::Ui, view: Rect, mode_3d: bool, cams: &Cameras) {
    let p = ui.painter_at(view);
    let c = Pos2::new(view.right() - 58.0, view.top() + 62.0);
    let font = egui::FontId::proportional(10.0);
    let axis_colors = [Color32::from_rgb(0xf9, 0x26, 0x72), Color32::from_rgb(0xa6, 0xe2, 0x2e), Color32::from_rgb(0x66, 0xd9, 0xef)];
    if !mode_3d {
        // 2D: x goes right, y goes down.
        let o = c + egui::vec2(-18.0, -18.0);
        for (d, name, col) in [(egui::vec2(36.0, 0.0), "X", axis_colors[0]), (egui::vec2(0.0, 36.0), "Y", axis_colors[1])] {
            p.arrow(o, d, egui::Stroke::new(1.5, col));
            p.text(o + d * 1.28, egui::Align2::CENTER_CENTER, name, font.clone(), col);
        }
        return;
    }
    let f = (cams.focus - cams.eye).normalize_or_zero();
    let right = f.cross(Vec3::Y).normalize_or_zero();
    let up = right.cross(f);
    let h = 24.0;
    let c = Pos2::new(view.right() - 70.0, view.top() + 72.0);
    let flat = |v: Vec3| c + egui::vec2(v.dot(right), -v.dot(up)) * h;
    // A solid cube, seen the way the camera looks: each side that faces you is drawn, lit
    // from above, with its name written on it (lying on the side, turning with it).
    // Faces: the way they face, their name, and the name's "right" and "up" on the face.
    let faces = [
        (Vec3::X, "Right", Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, "Left", Vec3::Z, Vec3::Y),
        (Vec3::Y, "Top", Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, "Bottom", Vec3::X, Vec3::Z),
        (Vec3::Z, "Front", Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, "Back", Vec3::NEG_X, Vec3::Y),
    ];
    // The axes, out of the cube's sides: those pointing away are drawn first (behind it).
    let axes = [(Vec3::X, "X", axis_colors[0]), (Vec3::Y, "Y", axis_colors[1]), (Vec3::Z, "Z", axis_colors[2])];
    let axis = |d: Vec3, name: &str, col: Color32| {
        if d.dot(f).abs() < 0.95 {
            p.line_segment([flat(d), flat(d * 1.75)], egui::Stroke::new(2.0, col));
            p.text(flat(d * 2.05), egui::Align2::CENTER_CENTER, name, font.clone(), col);
        }
    };
    for (d, name, col) in axes {
        if d.dot(f) > 0.0 {
            axis(d, name, col);
        }
    }
    let atlas = ui.ctx().fonts(|f| f.font_image_size());
    let edge = egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120));
    for (n, name, a, b) in faces {
        let facing = -n.dot(f);
        if facing <= 0.02 {
            continue;
        }
        let quad: Vec<Pos2> = [a + b, a - b, -a - b, -a + b].iter().map(|k| flat(n + *k)).collect();
        let light = (0.62 + 0.30 * n.y + 0.10 * n.z - 0.06 * n.x).clamp(0.3, 1.0);
        let g = (light * 235.0) as u8;
        p.add(egui::Shape::convex_polygon(quad, Color32::from_rgba_unmultiplied(g, g, (g as f32 * 1.04).min(255.0) as u8, 225), edge));
        // The name: the text's own triangles, laid onto the side.
        let galley = p.layout_no_wrap(name.to_string(), egui::FontId::proportional(22.0), Color32::from_rgb(0x18, 0x18, 0x1c));
        let size = galley.size();
        let k = 1.5 / size.x.max(52.0);
        let mut mesh = egui::Mesh::default();
        for row in &galley.rows {
            let base = mesh.vertices.len() as u32;
            for v in &row.row.visuals.mesh.vertices {
                let q = row.pos + v.pos.to_vec2();
                let at = n * 1.001 + a * ((q.x - size.x / 2.0) * k) - b * ((q.y - size.y / 2.0) * k);
                mesh.vertices.push(egui::epaint::Vertex { pos: flat(at), uv: Pos2::new(v.uv.x / atlas[0] as f32, v.uv.y / atlas[1] as f32), color: Color32::from_rgba_unmultiplied(0x18, 0x18, 0x1c, (facing.min(1.0) * 400.0).min(255.0) as u8) });
            }
            mesh.indices.extend(row.row.visuals.mesh.indices.iter().map(|i| base + i));
        }
        p.add(egui::Shape::mesh(mesh));
    }
    for (d, name, col) in axes {
        if d.dot(f) <= 0.0 {
            axis(d, name, col);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box let go off the view isn't painted later when the pointer comes back over the map.
    #[test]
    fn a_box_let_go_off_the_view_is_dropped() {
        let dir = std::env::temp_dir().join(format!("gex-tilebox-{}", std::process::id()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        let root = st.tree.root;
        let map = st.tree.add(root, gex_core::object::Object::new("Map", gex_core::object::ObjectKind::TileMap2D));
        st.selected = Some(map);
        st.tile_tool = crate::state::TileTool::Box;
        st.tile_brush = Some(0);
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
        let frame = |st: &mut EditorState, events: Vec<egui::Event>, at: Option<Vec2>| {
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                let resp = ui.interact(screen, egui::Id::new("view"), egui::Sense::click_and_drag());
                paint_tiles(ui, st, &resp, at, &mut None);
            });
        };
        let button = |pressed| egui::Event::PointerButton { pos: egui::pos2(40.0, 40.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut st, vec![egui::Event::PointerMoved(egui::pos2(40.0, 40.0))], Some(Vec2::new(40.0, 40.0)));
        frame(&mut st, vec![button(true)], Some(Vec2::new(40.0, 40.0)));
        frame(&mut st, vec![egui::Event::PointerMoved(egui::pos2(500.0, 500.0)), button(false)], None);
        frame(&mut st, vec![egui::Event::PointerMoved(egui::pos2(200.0, 200.0))], Some(Vec2::new(200.0, 200.0)));
        assert_eq!(st.tree.objects[map].text("tiles"), "", "nothing painted");
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// Painting an autotile type: its tiles pick themselves, Fill goes by type, a tile painted by
    /// hand stays, and Alt picks the type.
    #[test]
    fn painting_a_type() {
        use crate::state::TileTool;
        let dir = std::env::temp_dir().join(format!("gex-painttype-{}", std::process::id()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        let root = st.tree.root;
        let map = st.tree.add(root, gex_core::object::Object::new("Map", gex_core::object::ObjectKind::TileMap2D));
        st.selected = Some(map);
        let cases = |from: i32| (0..16).map(|m| format!("{}:{}", m, m + from)).collect::<Vec<_>>().join(",");
        let props = &mut st.tree.objects[map].props;
        props.insert("autotile".into(), Variant::Text("complex".into()));
        props.insert("terrains".into(), Variant::Text(format!("terrain=wall\ntiles={}\nterrain=sand\ntiles={}", cases(0), cases(100))));
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0));
        let frame = |st: &mut EditorState, x: f32, y: f32, down: Option<bool>, alt: bool| {
            let modifiers = egui::Modifiers { alt, ..Default::default() };
            let mut events = vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(egui::pos2(x, y))];
            events.extend(down.map(|pressed| egui::Event::PointerButton { pos: egui::pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers }));
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                let resp = ui.interact(screen, egui::Id::new("view"), egui::Sense::click_and_drag());
                paint_tiles(ui, st, &resp, Some(Vec2::new(x, y)), &mut None);
            });
        };
        let drag = |st: &mut EditorState, a: (i32, i32), b: (i32, i32), alt: bool| {
            let at = |c: (i32, i32)| (c.0 as f32 * 32.0 + 16.0, c.1 as f32 * 32.0 + 16.0);
            frame(st, at(a).0, at(a).1, None, alt);
            frame(st, at(a).0, at(a).1, Some(true), alt);
            frame(st, at(b).0, at(b).1, None, alt);
            frame(st, at(b).0, at(b).1, Some(false), alt);
        };
        let tiles = |st: &EditorState| st.tree.objects[map].text("tiles").to_string();
        st.tile_brush = Some(15);
        st.tile_type = Some("wall".into());
        drag(&mut st, (0, 0), (2, 0), false);
        assert_eq!(tiles(&st), "2,10,8");
        st.tile_tool = TileTool::Box;
        drag(&mut st, (0, 0), (2, 1), false);
        assert_eq!(tiles(&st), "6,14,12\n3,11,9");
        // Fill: all of the wall, whatever tile each cell shows.
        st.tile_tool = TileTool::Fill;
        st.tile_type = Some("sand".into());
        drag(&mut st, (1, 1), (1, 1), false);
        assert_eq!(tiles(&st), "106,114,112\n103,111,109");
        // A tile by hand: it stays, the sand around it gets an edge.
        st.tile_tool = TileTool::Pen;
        (st.tile_type, st.tile_brush) = (None, Some(50));
        drag(&mut st, (1, 0), (1, 0), false);
        assert_eq!(tiles(&st), "104,50,104\n103,110,109");
        drag(&mut st, (2, 1), (2, 1), true);
        assert_eq!((st.tile_type.as_deref(), st.tile_brush), (Some("sand"), Some(109)));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// Lights and other objects that draw nothing are picked by their marker, unless something
    /// is in front of them.
    #[test]
    fn lights_and_empty_objects_are_picked_in_3d() {
        use gex_core::ObjectKind as K;
        let dir = std::env::temp_dir().join(format!("gex-pick3d-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = crate::state::EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        st.new_blueprint_file("res://blueprints", K::Object3D).unwrap();
        st.mode_3d = true;
        let root = st.tree.root;
        let cams = Cameras::for_editor(true, &st.cam2, &st.cam3, [800, 600]);
        let at = |st: &crate::state::EditorState, p: Vec2| pick(st, &gex_core::render::extract(&st.tree), &cams, p);
        let (o, d) = cams.ray(Vec2::new(200.0, 150.0));
        for k in [K::Light3D, K::Object3D, K::Body3D] {
            let id = st.add_child(root, k);
            st.tree.objects[id].transform.position = o + d.normalize() * 5.0;
            assert_eq!(at(&st, Vec2::new(204.0, 150.0)), Some(id), "{:?}", k);
            assert_eq!(at(&st, Vec2::new(300.0, 150.0)), None);
            let wall = st.add_child(root, K::Mesh3D);
            st.tree.objects[wall].transform.position = o + d.normalize() * 3.0;
            assert_eq!(at(&st, Vec2::new(200.0, 150.0)), Some(wall), "what's in front");
            for i in [id, wall] {
                st.select(Some(i));
                st.delete_selected();
            }
        }
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
