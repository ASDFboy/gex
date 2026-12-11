//! Tilemap layers in the editor: placing, picking and filling tiles.

use super::*;

/// Tiles mode on a tilemap layer: the pencil places the picked tile (the right button, or the
/// eraser, empties cells), the eyedropper picks the tile under it, the bucket fills cells of one
/// tile with the picked one.
pub(super) fn tile_press(kit: &mut Kit, ed: &mut Ed, at: (i32, i32), button: egui::PointerButton) {
    let Some(t) = ed.tiles().cloned() else { return };
    let (cols, rows) = t.grid(ed.doc.w, ed.doc.h);
    if at.0 < 0 || at.1 < 0 {
        return;
    }
    let (cx, cy) = (at.0 as u32 / t.w, at.1 as u32 / t.h);
    if cx >= cols || cy >= rows {
        return;
    }
    match kit.tool {
        Tool::Picker => {
            if let Some(i) = ed.doc.tile_at(ed.frame, ed.layer, cx, cy) {
                ed.tile_pick = i;
            }
        }
        Tool::Fill => {
            let Some(from) = ed.doc.tile_at(ed.frame, ed.layer, cx, cy) else { return };
            let to = if button == egui::PointerButton::Secondary { 0 } else { ed.tile_pick };
            if from == to {
                return;
            }
            ed.checkpoint();
            let mut todo = vec![(cx, cy)];
            let mut seen = vec![false; (cols * rows) as usize];
            while let Some((x, y)) = todo.pop() {
                if seen[(y * cols + x) as usize] || ed.doc.tile_at(ed.frame, ed.layer, x, y) != Some(from) {
                    continue;
                }
                seen[(y * cols + x) as usize] = true;
                ed.doc.put_tile(ed.frame, ed.layer, x, y, to);
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as u32) < cols && (ny as u32) < rows {
                        todo.push((nx as u32, ny as u32));
                    }
                }
            }
            ed.touched();
        }
        _ => {
            ed.checkpoint();
            ed.tile_drag = Some(button);
            tile_paint(kit, ed, at);
        }
    }
}

pub(super) fn tile_paint(kit: &Kit, ed: &mut Ed, at: (i32, i32)) {
    let (Some(t), Some(button)) = (ed.tiles().cloned(), ed.tile_drag) else { return };
    let (cols, rows) = t.grid(ed.doc.w, ed.doc.h);
    if at.0 < 0 || at.1 < 0 || at.0 as u32 / t.w >= cols || at.1 as u32 / t.h >= rows {
        return;
    }
    let (cx, cy) = (at.0 as u32 / t.w, at.1 as u32 / t.h);
    let tile = if kit.tool == Tool::Eraser || button == egui::PointerButton::Secondary { 0 } else { ed.tile_pick.min(t.set.len() as u32) };
    if ed.doc.tile_at(ed.frame, ed.layer, cx, cy) != Some(tile) {
        ed.doc.put_tile(ed.frame, ed.layer, cx, cy, tile);
        ed.touched();
    }
}

pub(super) fn tile_release(ed: &mut Ed) {
    ed.tile_drag = None;
    if ed.undo.last().is_some_and(|u| *u == ed.doc) {
        ed.undo.pop();
    }
}

/// A tilemap layer's grid on the canvas, and in tiles mode the cell under the mouse with the
/// picked tile in it.
pub(super) fn draw_tile_grid(p: &egui::Painter, ed: &mut Ed, origin: Pos2, shown: Rect, hover: Option<(i32, i32)>) {
    let Some(t) = ed.tiles().cloned() else { return };
    let z = ed.zoom;
    let (cols, rows) = t.grid(ed.doc.w, ed.doc.h);
    let line = Stroke::new(1.0, theme::accent().gamma_multiply(if ed.tiles_mode { 0.55 } else { 0.25 }));
    if (t.w as f32 * z) >= 4.0 {
        let (w, h) = (ed.doc.w as f32 * z, ed.doc.h as f32 * z);
        for c in 1..cols {
            let x = origin.x + (c * t.w) as f32 * z;
            if x >= shown.min.x && x <= shown.max.x {
                p.line_segment([Pos2::new(x, origin.y.max(shown.min.y)), Pos2::new(x, (origin.y + h).min(shown.max.y))], line);
            }
        }
        for r in 1..rows {
            let y = origin.y + (r * t.h) as f32 * z;
            if y >= shown.min.y && y <= shown.max.y {
                p.line_segment([Pos2::new(origin.x.max(shown.min.x), y), Pos2::new((origin.x + w).min(shown.max.x), y)], line);
            }
        }
    }
    if let (true, Some((x, y))) = (ed.tiles_mode, hover) {
        if x >= 0 && y >= 0 && (x as u32 / t.w) < cols && (y as u32 / t.h) < rows {
            let (cx, cy) = (x as u32 / t.w, y as u32 / t.h);
            let r = Rect::from_min_size(origin + Vec2::new((cx * t.w) as f32, (cy * t.h) as f32) * z, Vec2::new(t.w as f32, t.h as f32) * z);
            if let Some((_, _, tex)) = &ed.tiles_tex {
                if ed.tile_pick > 0 && ed.tile_pick as usize <= t.set.len() {
                    let n = t.set.len() as f32;
                    let i = (ed.tile_pick - 1) as f32;
                    p.image(tex.id(), r, Rect::from_min_max(Pos2::new(0.0, i / n), Pos2::new(1.0, (i + 1.0) / n)), Color32::from_white_alpha(170));
                }
            }
            p.rect_stroke(r, 0.0, Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
        }
    }
}

/// The tiles panel (under the palette) for a tilemap layer: its tiles to pick from.
pub(super) fn tiles_panel(ui: &mut egui::Ui, ed: &mut Ed) {
    let Some(t) = ed.tiles().cloned() else { return };
    let key = (ed.layer, ed.version);
    if ed.tiles_tex.as_ref().is_none_or(|(l, v, _)| (*l, *v) != key) {
        ed.tiles_tex = None;
        if !t.set.is_empty() {
            let img = egui::ColorImage::from_rgba_unmultiplied([t.w as usize, (t.h as usize) * t.set.len()], &t.set.concat());
            ed.tiles_tex = Some((key.0, key.1, ui.ctx().load_texture("pixel tiles", img, egui::TextureOptions::NEAREST)));
        }
    }
    ui.add_space(6.0);
    ui.label(RichText::new(format!("Tiles ({}×{})", t.w, t.h)).small().strong());
    let size = 22.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(2.0);
        for i in 0..=t.set.len() as u32 {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
            let p = ui.painter();
            checker(p, r, 4.0);
            if i > 0 {
                if let Some((_, _, tex)) = &ed.tiles_tex {
                    let n = t.set.len() as f32;
                    let k = (i - 1) as f32;
                    p.image(tex.id(), r, Rect::from_min_max(Pos2::new(0.0, k / n), Pos2::new(1.0, (k + 1.0) / n)), Color32::WHITE);
                }
            } else {
                p.line_segment([r.left_bottom(), r.right_top()], Stroke::new(1.0, Color32::from_rgb(200, 60, 60)));
            }
            let picked = ed.tile_pick == i;
            p.rect_stroke(r, 0.0, Stroke::new(if picked { 2.0 } else { 1.0 }, if picked { theme::accent() } else { theme::gray() }), egui::StrokeKind::Inside);
            let resp = resp.tip(if i == 0 { "Empty (the eraser, or the right button, places it too)".to_string() } else { format!("Tile {}", i) });
            if resp.clicked() {
                ed.tile_pick = i;
                ed.tiles_mode = true;
            }
        }
    });
}
