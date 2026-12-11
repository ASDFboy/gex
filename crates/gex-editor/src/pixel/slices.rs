//! Slices (picture parts): drawing, moving and sizing them.

use super::*;

/// The bottom-right corner of a slice (where dragging sizes it), within a pixel.
pub(super) fn near_corner(sl: &Part, at: (i32, i32)) -> bool {
    let (cx, cy) = ((sl.rect[0] + sl.rect[2]) as i32 - 1, (sl.rect[1] + sl.rect[3]) as i32 - 1);
    (at.0 - cx).abs() <= 1 && (at.1 - cy).abs() <= 1 && (sl.rect[2] > 2 || at.0 >= cx) && (sl.rect[3] > 2 || at.1 >= cy)
}

/// The Slice tool pressed: size the picked slice by its corner, pick and move one, or start a new one.
pub(super) fn slice_press(ed: &mut Ed, at: (i32, i32)) {
    let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
    let picked = ed.slice.filter(|i| *i < ed.doc.slices.len());
    let (kind, i) = if let Some(i) = picked.filter(|i| near_corner(&ed.doc.slices[*i], at)) {
        (SliceDrag::Size, i)
    } else if let Some(i) = ed.doc.slice_at(at.0, at.1) {
        (SliceDrag::Move, i)
    } else {
        if at.0 < 0 || at.1 < 0 || at.0 >= w || at.1 >= h {
            ed.slice = None;
            return;
        }
        ed.checkpoint();
        let mut n = ed.doc.slices.len() + 1;
        while ed.doc.slices.iter().any(|p| p.name == format!("Slice {}", n)) {
            n += 1;
        }
        ed.doc.slices.push(Part { name: format!("Slice {}", n), rect: [at.0 as u32, at.1 as u32, 1, 1], ..Default::default() });
        ed.slice = Some(ed.doc.slices.len() - 1);
        ed.slice_drag = Some((SliceDrag::New, at, ed.doc.slices[ed.doc.slices.len() - 1].rect));
        ed.touched();
        return;
    };
    ed.checkpoint();
    ed.slice = Some(i);
    ed.slice_drag = Some((kind, at, ed.doc.slices[i].rect));
}

pub(super) fn slice_drag(ed: &mut Ed, at: (i32, i32)) {
    let (Some((kind, start, before)), Some(i)) = (ed.slice_drag, ed.slice) else { return };
    let Some(sl) = ed.doc.slices.get_mut(i) else { return };
    let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
    let at = (at.0.clamp(0, w - 1), at.1.clamp(0, h - 1));
    let r = match kind {
        SliceDrag::New => {
            let (x0, y0) = (start.0.min(at.0), start.1.min(at.1));
            let (x1, y1) = (start.0.max(at.0), start.1.max(at.1));
            [x0 as u32, y0 as u32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32]
        }
        SliceDrag::Move => {
            let x = (before[0] as i32 + at.0 - start.0).clamp(0, w - before[2] as i32);
            let y = (before[1] as i32 + at.1 - start.1).clamp(0, h - before[3] as i32);
            [x as u32, y as u32, before[2], before[3]]
        }
        SliceDrag::Size => {
            let sw = (at.0 - before[0] as i32 + 1).max(1);
            let sh = (at.1 - before[1] as i32 + 1).max(1);
            [before[0], before[1], sw as u32, sh as u32]
        }
    };
    if sl.rect != r {
        sl.rect = r;
        // Nine-slice edges stay inside it.
        let [l, t, rr, b] = sl.edges;
        sl.edges = [l.min(r[2]), t.min(r[3]), rr.min(r[2].saturating_sub(l)), b.min(r[3].saturating_sub(t))];
        ed.touched();
    }
}

pub(super) fn slice_release(ed: &mut Ed) {
    // A click that changed nothing makes no undo step.
    if let Some((kind, _, before)) = ed.slice_drag.take() {
        let same = ed.slice.and_then(|i| ed.doc.slices.get(i)).is_some_and(|sl| sl.rect == before);
        if same && kind != SliceDrag::New && ed.undo.last().is_some_and(|u| u.slices == ed.doc.slices) {
            ed.undo.pop();
        }
    }
}

/// The slices on the canvas: their boxes and names (the picked one with its nine-slice edges,
/// origin and the corner to size it). Faint unless the Slice tool is in hand.
pub(super) fn draw_slices(p: &egui::Painter, kit: &Kit, ed: &Ed, origin: Pos2) {
    if ed.doc.slices.is_empty() {
        return;
    }
    let active = kit.tool == Tool::Slice;
    let z = ed.zoom;
    let at = |x: f32, y: f32| origin + Vec2::new(x, y) * z;
    let col = theme::accent();
    for (i, sl) in ed.doc.slices.iter().enumerate() {
        let picked = active && ed.slice == Some(i);
        let [x, y, w, h] = sl.rect.map(|v| v as f32);
        let r = Rect::from_min_max(at(x, y), at(x + w, y + h));
        let c = if active { col } else { col.gamma_multiply(0.45) };
        p.rect_stroke(r, 0.0, Stroke::new(if picked { 2.0 } else { 1.0 }, c), egui::StrokeKind::Inside);
        if active || z >= 4.0 {
            let font = egui::FontId::proportional(11.0);
            let g = p.layout_no_wrap(sl.name.clone(), font, Color32::WHITE);
            let bg = Rect::from_min_size(r.left_top() - Vec2::new(0.0, g.size().y + 2.0), g.size() + Vec2::new(6.0, 2.0));
            p.rect_filled(bg, 2.0, c.gamma_multiply(if active { 0.9 } else { 0.6 }));
            p.galley(bg.min + Vec2::new(3.0, 1.0), g, Color32::WHITE);
        }
        if picked {
            let [l, t, rr, b] = sl.edges.map(|v| v as f32);
            let dash = Stroke::new(1.0, c.gamma_multiply(0.8));
            if l + t + rr + b > 0.0 {
                for xx in [x + l, x + w - rr] {
                    p.add(egui::Shape::dashed_line(&[at(xx, y), at(xx, y + h)], dash, 3.0, 3.0));
                }
                for yy in [y + t, y + h - b] {
                    p.add(egui::Shape::dashed_line(&[at(x, yy), at(x + w, yy)], dash, 3.0, 3.0));
                }
            }
            if let Some([ox, oy]) = sl.origin {
                let o = at(x + ox as f32, y + oy as f32);
                p.line_segment([o - Vec2::new(6.0, 0.0), o + Vec2::new(6.0, 0.0)], Stroke::new(1.5, c));
                p.line_segment([o - Vec2::new(0.0, 6.0), o + Vec2::new(0.0, 6.0)], Stroke::new(1.5, c));
            }
            p.rect_filled(Rect::from_center_size(r.right_bottom(), Vec2::splat(7.0)), 1.0, c);
        }
    }
}

/// The picked slice's name, nine-slice edges and origin (above the canvas, with the Slice tool).
pub(super) fn slice_bar(ui: &mut egui::Ui, ed: &mut Ed) {
    let Some(i) = ed.slice.filter(|i| *i < ed.doc.slices.len()) else {
        ui.label(RichText::new(if ed.doc.slices.is_empty() { "Drag a box on the canvas to make a slice" } else { "Click a slice to pick it, or drag a box for a new one" }).color(theme::text_dim()));
        return;
    };
    let mut sl = ed.doc.slices[i].clone();
    {
        ui.label("Name");
        let r = ui.add(egui::TextEdit::singleline(&mut sl.name).desired_width(110.0)).tip("What a Sprite2D's Part calls it");
        if r.gained_focus() {
            ui.data_mut(|d| d.insert_temp(egui::Id::new("slice name step"), false));
        }
        ui.label(RichText::new(format!("{}, {}  {}×{}", sl.rect[0], sl.rect[1], sl.rect[2], sl.rect[3])).color(theme::text_dim()));
        ui.separator();
        let mut nine = sl.edges != [0; 4];
        if ui.checkbox(&mut nine, "9-slice").tip("Edges that keep their size when a sprite showing it is stretched (panels, frames, buttons)").changed() {
            let e = (sl.rect[2].min(sl.rect[3]) / 3).max(1);
            sl.edges = if nine { [e; 4] } else { [0; 4] };
        }
        if nine {
            for (k, name) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
                let most = if k % 2 == 0 { sl.rect[2] } else { sl.rect[3] };
                ui.add(egui::DragValue::new(&mut sl.edges[k]).range(0..=most).prefix(format!("{} ", name.chars().next().unwrap_or(' ')))).on_hover_text(*name);
            }
        }
        ui.separator();
        let mut has = sl.origin.is_some();
        if ui.checkbox(&mut has, "Origin").tip("Where a Sprite2D showing it has its origin, from the slice's top-left").changed() {
            sl.origin = has.then(|| [sl.rect[2] as i32 / 2, sl.rect[3] as i32 / 2]);
        }
        if let Some(o) = &mut sl.origin {
            ui.add(egui::DragValue::new(&mut o[0]).prefix("x "));
            ui.add(egui::DragValue::new(&mut o[1]).prefix("y "));
        }
        ui.separator();
        if ui.button(RichText::new("Delete").color(theme::bad())).tip(format!("Takes the slice away ({})", crate::shortcuts::label("sprite.clear"))).clicked() {
            ed.checkpoint();
            ed.doc.slices.remove(i);
            ed.slice = None;
            ed.touched();
            return;
        }
    }
    if ed.doc.slices.get(i).is_some_and(|old| *old != sl) {
        // Typing a name is one undo step, not one per letter.
        let id = egui::Id::new("slice name step");
        let only_name = Part { name: sl.name.clone(), ..ed.doc.slices[i].clone() } == sl;
        let stepped = only_name && ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if !stepped {
            ed.checkpoint();
        }
        ui.data_mut(|d| d.insert_temp(id, only_name));
        ed.doc.slices[i] = sl;
        ed.touched();
    }
}
