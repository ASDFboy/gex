//! The canvas: zoom and pan, and drawing on it (drags, shapes, selection, text).

use super::*;

/// The picture with zoom and pan, and drawing on it. True while the mouse is over it.
pub(super) fn canvas_ui(ui: &mut egui::Ui, rect: Rect, kit: &mut Kit, ed: &mut Ed, typing: bool) -> bool {
    let ctx = ui.ctx().clone();
    let resp = ui.interact(rect, ui.id().with("pixel canvas"), Sense::click_and_drag());
    let (w, h) = (ed.doc.w as f32, ed.doc.h as f32);
    if !ed.user_zoom && ed.drag.is_none() && (rect.size() - ed.view_size).length() > 2.0 {
        ed.fitted = false;
    }
    ed.view_size = rect.size();
    if !ed.fitted && rect.width() > 10.0 {
        let z = ((rect.width() - 24.0) / w).min((rect.height() - 24.0) / h).max(0.25);
        ed.zoom = if z >= 1.0 { z.floor() } else { z };
        ed.pan = Vec2::ZERO;
        ed.fitted = true;
    }
    // Zoom at the mouse, in steps that keep pixels square.
    if resp.hovered() {
        let scroll: f32 = ui.input(|i| i.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).sum());
        if scroll != 0.0 {
            zoom_step(ed, rect.center(), resp.hover_pos(), if scroll > 0.0 { 1 } else { -1 });
        }
    }
    let size = Vec2::new(w, h) * ed.zoom;
    let origin = (rect.center() + ed.pan - size / 2.0).round();
    let img_rect = Rect::from_min_size(origin, size);
    let zoom = ed.zoom;
    let to_px = move |p: Pos2| -> (i32, i32) {
        let v = (p - origin) / zoom;
        (v.x.floor() as i32, v.y.floor() as i32)
    };
    // Pan: the hand, the middle button, or Space held.
    let space = !typing && ui.input(|i| i.key_down(egui::Key::Space));
    let panning = resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Primary) && (kit.tool == Tool::Hand || space));
    if panning {
        ed.pan += resp.drag_delta();
    }
    let pointer = resp.hover_pos().or(ui.input(|i| i.pointer.interact_pos()));
    let (pressed, down, alt, shift, ctrl, which) = ui.input(|i| {
        let which = if i.pointer.button_down(egui::PointerButton::Secondary) { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
        (
            i.pointer.button_pressed(egui::PointerButton::Primary) || i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.button_down(egui::PointerButton::Primary) || i.pointer.button_down(egui::PointerButton::Secondary),
            i.modifiers.alt,
            i.modifiers.shift,
            i.modifiers.command,
            which,
        )
    });
    let playing = ed.playing.is_some();
    if pressed && resp.hovered() && !panning && kit.tool != Tool::Hand && !space && !playing {
        if let Some(p) = pointer {
            let at = to_px(p);
            if kit.tool == Tool::Zoom {
                let out = alt || which == egui::PointerButton::Secondary;
                zoom_step(ed, rect.center(), Some(p), if out { -1 } else { 1 });
            } else if matches!(kit.tool, Tool::Polygon | Tool::PolyLasso) && !ctrl {
                // A corner; the first one again, or a double-click, closes it.
                let close = ed.poly.len() >= 3 && (ed.poly[0] == at || resp.double_clicked());
                if close {
                    let mode = match (shift, alt) {
                        (true, true) => SelMode::Intersect,
                        (true, false) => SelMode::Add,
                        (false, true) => SelMode::Subtract,
                        _ => kit.sel_mode,
                    };
                    finish_poly(kit, ed, mode);
                } else if ed.poly.last() != Some(&at) {
                    ed.poly.push(at);
                }
            } else if kit.tool == Tool::Text && !ctrl {
                ed.text_at = Some((at, p));
            } else if kit.tool == Tool::Slice && !ctrl && which == egui::PointerButton::Primary {
                slice_press(ed, at);
            } else if ed.tiles_mode && ed.tiles().is_some() && !ctrl && !alt && matches!(kit.tool, Tool::Pencil | Tool::Eraser | Tool::Picker | Tool::Fill) {
                tile_press(kit, ed, at, which);
            } else if ctrl && ed.drag.is_none() {
                // Ctrl held: the Move tool for this drag (as in Aseprite).
                kit.back = Some(kit.tool);
                kit.tool = Tool::Move;
                start_drag(kit, ed, at, which, false, SelMode::Replace);
            } else if (alt && !kit.tool.selects()) || kit.tool == Tool::Picker {
                if let Some(c) = ed.pixel(ed.frame, at.0, at.1) {
                    if which == egui::PointerButton::Secondary {
                        kit.color2 = c;
                    } else {
                        kit.color = c;
                    }
                }
            } else {
                let mode = match (shift, alt) {
                    (true, true) => SelMode::Intersect,
                    (true, false) if kit.tool.selects() => SelMode::Add,
                    (false, true) => SelMode::Subtract,
                    _ => kit.sel_mode,
                };
                start_drag(kit, ed, at, which, shift, mode);
            }
        }
    }
    if let Some(p) = pointer.filter(|_| ed.tile_drag.is_some()) {
        if down {
            tile_paint(kit, ed, to_px(p));
        } else {
            tile_release(ed);
        }
    } else if ed.tile_drag.is_some() && !down {
        tile_release(ed);
    }
    if let Some(p) = pointer.filter(|_| ed.slice_drag.is_some()) {
        if down {
            slice_drag(ed, to_px(p));
        } else {
            slice_release(ed);
        }
    } else if ed.slice_drag.is_some() && !down {
        slice_release(ed);
    }
    if let (Some(_), Some(p)) = (&ed.drag, pointer) {
        let at = to_px(p);
        if down {
            continue_drag(kit, ed, at, shift);
            if kit.tool == Tool::Spray {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        } else {
            end_drag(kit, ed);
        }
    } else if ed.drag.is_some() && !down {
        end_drag(kit, ed);
    }
    // Pictures: the frame (rebuilt when it changes) and onion skin.
    if let Some(t0) = ed.playing {
        let now = ui.input(|i| i.time);
        let (a, b) = play_range(ed);
        let n = b - a + 1;
        let k = ((now - t0) * ed.doc.fps.max(0.5) as f64) as usize % n;
        ed.frame = a + k;
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(1.0 / ed.doc.fps.max(0.5)));
    }
    let key = (ed.frame, ed.version);
    if ed.shown != Some(key) || ed.tex.is_none() {
        let img = egui::ColorImage::from_rgba_unmultiplied([ed.doc.w as usize, ed.doc.h as usize], &ed.doc.composite(ed.frame));
        match &mut ed.tex {
            Some(t) => t.set(img, egui::TextureOptions::NEAREST),
            None => ed.tex = Some(ctx.load_texture("pixel sprite", img, egui::TextureOptions::NEAREST)),
        }
        ed.onion_tex = None;
        ed.shown = Some(key);
    }
    if kit.onion && ed.onion_tex.is_none() && ed.doc.frames() > 1 && !playing {
        let mut px = ed.doc.blank();
        for (f, tint) in [(ed.frame.checked_sub(1), [255u8, 60, 60]), (Some(ed.frame + 1).filter(|f| *f < ed.doc.frames()), [60, 120, 255])] {
            let Some(f) = f else { continue };
            for (d, s) in px.as_chunks_mut::<4>().0.iter_mut().zip(ed.doc.composite(f).as_chunks::<4>().0.iter()) {
                if s[3] > 0 {
                    blend(d, [((s[0] as u16 + tint[0] as u16) / 2) as u8, ((s[1] as u16 + tint[1] as u16) / 2) as u8, ((s[2] as u16 + tint[2] as u16) / 2) as u8, (s[3] as u16 * 80 / 255) as u8]);
                }
            }
        }
        let img = egui::ColorImage::from_rgba_unmultiplied([ed.doc.w as usize, ed.doc.h as usize], &px);
        ed.onion_tex = Some(ctx.load_texture("pixel onion", img, egui::TextureOptions::NEAREST));
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::bg_deep());
    let shown = img_rect.intersect(rect);
    // See-through shows as a checkerboard, its squares a whole number of pixels.
    let cell = ed.zoom * (8.0 / ed.zoom).ceil().max(1.0);
    let board = kit.board.get_or_insert_with(|| {
        let img = egui::ColorImage::new([2, 2], vec![Color32::from_gray(200), Color32::from_gray(150), Color32::from_gray(150), Color32::from_gray(200)]);
        ctx.load_texture("pixel checker", img, egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::NEAREST })
    });
    let a = (shown.min - img_rect.min) / (cell * 2.0);
    let b = (shown.max - img_rect.min) / (cell * 2.0);
    p.image(board.id(), shown, Rect::from_min_max(a.to_pos2(), b.to_pos2()), Color32::WHITE);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if kit.onion && !playing {
        if let Some(t) = &ed.onion_tex {
            p.image(t.id(), img_rect, uv, Color32::WHITE);
        }
    }
    if let Some(t) = &ed.tex {
        if kit.tiled {
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let r = img_rect.translate(Vec2::new(dx as f32 * img_rect.width(), dy as f32 * img_rect.height()));
                p.image(t.id(), r, uv, Color32::from_white_alpha(150));
            }
        }
        p.image(t.id(), img_rect, uv, Color32::WHITE);
    }
    // The pixel grid, only where it's on screen and the pixels are big enough.
    if kit.grid && ed.zoom >= 6.0 {
        let line = Stroke::new(1.0, Color32::from_black_alpha(70));
        let (x0, x1) = (((shown.min.x - origin.x) / ed.zoom).floor() as i32, ((shown.max.x - origin.x) / ed.zoom).ceil() as i32);
        let (y0, y1) = (((shown.min.y - origin.y) / ed.zoom).floor() as i32, ((shown.max.y - origin.y) / ed.zoom).ceil() as i32);
        for x in x0.max(0)..=x1.min(ed.doc.w as i32) {
            let sx = origin.x + x as f32 * ed.zoom;
            p.line_segment([Pos2::new(sx, shown.min.y), Pos2::new(sx, shown.max.y)], line);
        }
        for y in y0.max(0)..=y1.min(ed.doc.h as i32) {
            let sy = origin.y + y as f32 * ed.zoom;
            p.line_segment([Pos2::new(shown.min.x, sy), Pos2::new(shown.max.x, sy)], line);
        }
    }
    p.rect_stroke(img_rect, 0.0, Stroke::new(1.0, theme::gray()), egui::StrokeKind::Outside);
    // A polygon being clicked: its corners so far, and on to the mouse.
    if !ed.poly.is_empty() {
        let c = |q: (i32, i32)| origin + (Vec2::new(q.0 as f32, q.1 as f32) + Vec2::splat(0.5)) * ed.zoom;
        let mut pts: Vec<Pos2> = ed.poly.iter().map(|q| c(*q)).collect();
        if let Some(m) = pointer.filter(|_| resp.hovered()) {
            pts.push(m);
        }
        p.add(egui::Shape::line(pts.clone(), Stroke::new(3.0, Color32::BLACK)));
        p.add(egui::Shape::line(pts, Stroke::new(1.0, Color32::WHITE)));
        p.circle_stroke(c(ed.poly[0]), 4.0, Stroke::new(1.5, Color32::WHITE));
        if kit.tool != Tool::Polygon && kit.tool != Tool::PolyLasso {
            ed.poly.clear();
        }
    }
    if let Some((sx, sy, sw, sh)) = ed.sel {
        let r = Rect::from_min_size(origin + Vec2::new(sx as f32, sy as f32) * ed.zoom, Vec2::new(sw as f32, sh as f32) * ed.zoom);
        // A shaped selection: its edge, pixel by pixel (a box around it when that's too many).
        let mut edges = Vec::new();
        if ed.mask.is_some() && sw * sh <= 512 * 512 {
            let z = ed.zoom;
            let at = |x: i32, y: i32| origin + Vec2::new(x as f32, y as f32) * z;
            'out: for y in sy..sy + sh {
                for x in sx..sx + sw {
                    if !ed.in_sel(x, y) {
                        continue;
                    }
                    for (dx, dy, a, b) in [(-1, 0, (x, y), (x, y + 1)), (1, 0, (x + 1, y), (x + 1, y + 1)), (0, -1, (x, y), (x + 1, y)), (0, 1, (x, y + 1), (x + 1, y + 1))] {
                        if !ed.in_sel(x + dx, y + dy) {
                            edges.push([at(a.0, a.1), at(b.0, b.1)]);
                        }
                    }
                    if edges.len() > 40_000 {
                        edges.clear();
                        break 'out;
                    }
                }
            }
        }
        if edges.is_empty() {
            p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
            p.add(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, Color32::WHITE), 4.0, 4.0));
        } else {
            for e in &edges {
                p.line_segment(*e, Stroke::new(3.0, Color32::BLACK));
            }
            for e in &edges {
                p.line_segment(*e, Stroke::new(1.0, Color32::WHITE));
            }
        }
    }
    draw_tile_grid(&p, ed, origin, shown, resp.hover_pos().map(to_px));
    draw_slices(&p, kit, ed, origin);
    // Where the brush lands.
    if let Some(m) = resp.hover_pos() {
        let (x, y) = to_px(m);
        let s = match kit.tool {
            Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Curve | Tool::Blur | Tool::Jumble => kit.size.max(1),
            Tool::Spray => kit.size.max(1) * 4 + 3,
            _ => 1,
        };
        let o = s / 2;
        let r = Rect::from_min_size(origin + Vec2::new((x - o) as f32, (y - o) as f32) * ed.zoom, Vec2::splat(s as f32 * ed.zoom));
        p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
        p.rect_stroke(r.expand(1.0), 0.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
        ed.hover = (x >= 0 && y >= 0 && x < ed.doc.w as i32 && y < ed.doc.h as i32).then_some((x, y));
        let icon = match kit.tool {
            Tool::Hand => egui::CursorIcon::Grab,
            Tool::Move => egui::CursorIcon::Move,
            Tool::Zoom => egui::CursorIcon::ZoomIn,
            Tool::Slice if ed.slice.and_then(|i| ed.doc.slices.get(i)).is_some_and(|sl| near_corner(sl, (x, y))) => egui::CursorIcon::ResizeNwSe,
            Tool::Slice if ed.doc.slice_at(x, y).is_some() => egui::CursorIcon::Move,
            _ if space => egui::CursorIcon::Grab,
            _ => egui::CursorIcon::Crosshair,
        };
        ctx.set_cursor_icon(icon);
    }
    if !resp.hovered() {
        ed.hover = None;
    }
    resp.hovered() || ed.drag.is_some()
}

pub(super) fn start_drag(kit: &mut Kit, ed: &mut Ed, at: (i32, i32), button: egui::PointerButton, shift: bool, mode: SelMode) {
    ed.checkpoint();
    let base = ed.doc.cels[ed.frame][ed.layer].clone();
    let start = if shift && kit.tool == Tool::Pencil { ed.last_point.unwrap_or(at) } else { at };
    let before = if kit.tool.selects() { ed.sel_mask() } else { Vec::new() };
    ed.drag = Some(Drag { button, start, last: start, base, points: vec![start], sel: ed.sel, mask: ed.mask.clone(), mode, before });
    if kit.tool == Tool::Curve && ed.curve.is_some() {
        // Bending: one undo step with the line it bends.
        ed.undo.pop();
    }
    match kit.tool {
        Tool::Fill => {
            let c = if button == egui::PointerButton::Secondary { kit.color2 } else { kit.color };
            let cel = ed.doc.cels[ed.frame][ed.layer].clone();
            for (x, y) in fill_points(&cel, ed.doc.w, ed.doc.h, at, kit.fill_all) {
                ed.put(x, y, c);
            }
            ed.touched();
        }
        Tool::Wand => {
            let (w, h) = (ed.doc.w, ed.doc.h);
            let mut shape = vec![false; (w * h) as usize];
            if at.0 >= 0 && at.1 >= 0 && at.0 < w as i32 && at.1 < h as i32 {
                for (x, y) in fill_points(&ed.doc.cels[ed.frame][ed.layer], w, h, at, kit.fill_all) {
                    shape[(y * w as i32 + x) as usize] = true;
                }
            }
            let before = ed.drag.as_ref().map(|d| d.before.clone()).unwrap_or_default();
            let m = combine(&before, &shape, mode);
            if mode == SelMode::Replace {
                ed.deselect();
            }
            ed.set_mask(m);
        }
        _ => continue_drag(kit, ed, at, shift),
    }
}

pub(super) fn constrain(a: (i32, i32), b: (i32, i32), tool: Tool) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    match tool {
        Tool::Line => {
            let (ax, ay) = (dx.abs(), dy.abs());
            if ax > ay * 2 {
                (b.0, a.1)
            } else if ay > ax * 2 {
                (a.0, b.1)
            } else {
                let m = ax.max(ay);
                (a.0 + m * dx.signum(), a.1 + m * dy.signum())
            }
        }
        _ => {
            let m = dx.abs().max(dy.abs());
            (a.0 + m * dx.signum(), a.1 + m * dy.signum())
        }
    }
}

pub(super) fn continue_drag(kit: &mut Kit, ed: &mut Ed, at: (i32, i32), shift: bool) {
    let Some(d) = &mut ed.drag else { return };
    let color = match (kit.tool, d.button) {
        (Tool::Eraser, _) => [0, 0, 0, 0],
        (_, egui::PointerButton::Secondary) => kit.color2,
        _ => kit.color,
    };
    let (start, last) = (d.start, d.last);
    match kit.tool {
        Tool::Pencil if kit.ink == Ink::Shading => {
            // Each pixel moves once per stroke, however often the brush passes over it.
            let dir: i32 = if d.button == egui::PointerButton::Secondary { -1 } else { 1 };
            let pts = if d.points.len() > 1 { line(last, at) } else { vec![at] };
            d.last = at;
            d.points.push(at);
            let base = d.base.clone();
            let pal = ed.doc.palette.clone();
            let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
            let s = kit.size.max(1);
            let o = s / 2;
            for (px, py) in pts {
                for dy in 0..s {
                    for dx in 0..s {
                        let (x, y) = (px + dx - o, py + dy - o);
                        if x < 0 || y < 0 || x >= w || y >= h || !ed.in_sel(x, y) {
                            continue;
                        }
                        let i = ((y * w + x) * 4) as usize;
                        let was: [u8; 4] = base[i..i + 4].try_into().unwrap_or([0; 4]);
                        let now: [u8; 4] = ed.doc.cels[ed.frame][ed.layer][i..i + 4].try_into().unwrap_or([0; 4]);
                        if was != now || was[3] == 0 {
                            continue;
                        }
                        if let Some(k) = pal.iter().position(|c| *c == was) {
                            let n = (k as i32 + dir).clamp(0, pal.len() as i32 - 1) as usize;
                            ed.put(x, y, pal[n]);
                        }
                    }
                }
            }
            ed.touched();
        }
        Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso => {
            let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
            if d.points.last() != Some(&at) {
                d.points.push(at);
            }
            d.last = at;
            let shape = match kit.tool {
                Tool::Lasso => polygon_mask(&d.points, w, h),
                t => {
                    let mut m = vec![false; (w * h) as usize];
                    let pts = if t == Tool::Marquee { rect_points(start, at, true) } else { ellipse_points(start, at, true) };
                    for (x, y) in pts {
                        if x >= 0 && y >= 0 && x < w && y < h {
                            m[(y * w + x) as usize] = true;
                        }
                    }
                    m
                }
            };
            let m = combine(&d.before, &shape, d.mode);
            ed.set_mask(m);
        }
        Tool::Contour => {
            if d.points.last() != Some(&at) {
                d.points.push(at);
            }
            d.last = at;
            let base = d.base.clone();
            let shape = polygon_mask(&d.points, ed.doc.w as i32, ed.doc.h as i32);
            ed.doc.cels[ed.frame][ed.layer] = base;
            let w = ed.doc.w as i32;
            for (i, on) in shape.iter().enumerate() {
                if *on {
                    ed.ink_put(kit, i as i32 % w, i as i32 / w, color);
                }
            }
            ed.touched();
        }
        Tool::Pencil | Tool::Eraser => {
            if at == last && d.points.len() > 1 {
                return;
            }
            let pts = line(last, at);
            let base = std::mem::take(&mut d.base);
            for p in pts.into_iter().skip(usize::from(d.points.len() > 1)) {
                let Some(d) = &mut ed.drag else { break };
                if d.points.last() != Some(&p) {
                    d.points.push(p);
                }
                let n = d.points.len();
                // Pixel-perfect: put the L's corner back as it was.
                let corner = (kit.perfect && kit.size == 1 && kit.tool == Tool::Pencil && n >= 3 && is_corner(d.points[n - 3], d.points[n - 2], d.points[n - 1])).then(|| d.points.remove(n - 2));
                if let Some((cx, cy)) = corner {
                    if cx >= 0 && cy >= 0 && cx < ed.doc.w as i32 && cy < ed.doc.h as i32 && ed.in_sel(cx, cy) {
                        let i = ((cy as u32 * ed.doc.w + cx as u32) * 4) as usize;
                        let old: [u8; 4] = base[i..i + 4].try_into().unwrap_or([0; 4]);
                        ed.dab(kit, cx, cy, old);
                    }
                }
                ed.dab(kit, p.0, p.1, color);
            }
            if let Some(d) = &mut ed.drag {
                d.base = base;
                d.last = at;
            }
            ed.last_point = Some(at);
            ed.touched();
        }
        Tool::Curve if ed.curve.is_some() => {
            // Bending the line drawn: a curve from its start to its end through the mouse.
            let Some((a, b, base)) = ed.curve.clone() else { return };
            if let Some(d) = &mut ed.drag {
                d.last = at;
            }
            ed.doc.cels[ed.frame][ed.layer] = base;
            for (x, y) in curve_points(a, at, b) {
                ed.dab(kit, x, y, color);
            }
            ed.touched();
        }
        Tool::Blur | Tool::Jumble => {
            let pts = if d.points.len() > 1 { line(last, at) } else { vec![at] };
            d.last = at;
            d.points.push(at);
            let jumble = kit.tool == Tool::Jumble;
            for (x, y) in pts {
                ed.soften(kit, x, y, jumble);
            }
            ed.touched();
        }
        Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Curve => {
            let end = if shift { constrain(start, at, kit.tool) } else { at };
            let base = d.base.clone();
            d.last = end;
            ed.doc.cels[ed.frame][ed.layer] = base;
            let pts = match kit.tool {
                Tool::Line | Tool::Curve => line(start, end),
                Tool::Rect => rect_points(start, end, kit.filled),
                _ => ellipse_points(start, end, kit.filled),
            };
            if kit.filled && kit.tool != Tool::Line {
                // A filled shape is the shape itself, not dabs of the brush.
                for (x, y) in pts {
                    ed.ink_put(kit, x, y, color);
                }
            } else {
                for (x, y) in pts {
                    ed.dab(kit, x, y, color);
                }
            }
            ed.last_point = Some(end);
            ed.touched();
        }
        Tool::Move => {
            let (dx, dy) = (at.0 - start.0, at.1 - start.1);
            if (dx, dy) == (last.0 - start.0, last.1 - start.1) && d.points.len() > 1 {
                return;
            }
            d.points.push(at);
            d.last = at;
            let base = d.base.clone();
            let (sel0, mask0) = (d.sel, d.mask.clone());
            // Lift the pixels from where they were and lay them down moved.
            ed.doc.cels[ed.frame][ed.layer] = base;
            ed.sel = sel0;
            ed.mask = mask0.clone();
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let (cw, chh, px) = ed.copy();
            ed.clear_sel();
            ed.sel = None;
            ed.mask = None;
            ed.stamp(sx + dx, sy + dy, cw, chh, &px);
            ed.sel = sel0.map(|_| (sx + dx, sy + dy, sw, sh));
            // A shaped selection goes along (the part still on the canvas).
            if let Some(m) = mask0 {
                let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
                let mut nm = vec![false; m.len()];
                for y in 0..h {
                    for x in 0..w {
                        let (tx, ty) = (x + dx, y + dy);
                        if m[(y * w + x) as usize] && tx >= 0 && ty >= 0 && tx < w && ty < h {
                            nm[(ty * w + tx) as usize] = true;
                        }
                    }
                }
                ed.mask = Some(nm);
            }
            ed.touched();
        }
        Tool::Spray => {
            d.last = at;
            let r = (kit.size.max(1) * 2 + 1) as f32;
            let n = (r * r / 6.0).ceil() as usize;
            for _ in 0..n {
                let (a, b) = (rand01(&mut kit.seed), rand01(&mut kit.seed));
                let (ang, dist) = (a * std::f32::consts::TAU, b.sqrt() * r);
                ed.put(at.0 + (ang.cos() * dist).round() as i32, at.1 + (ang.sin() * dist).round() as i32, color);
            }
            ed.touched();
        }
        Tool::Gradient => {
            let end = if shift { constrain(start, at, Tool::Line) } else { at };
            d.last = end;
            let base = d.base.clone();
            ed.doc.cels[ed.frame][ed.layer] = base;
            let (c0, c1) = if d.button == egui::PointerButton::Secondary { (kit.color2, kit.color) } else { (kit.color, kit.color2) };
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let (dx, dy) = ((end.0 - start.0) as f32, (end.1 - start.1) as f32);
            let len2 = (dx * dx + dy * dy).max(1.0);
            for y in sy..sy + sh {
                for x in sx..sx + sw {
                    let t = (((x - start.0) as f32 * dx + (y - start.1) as f32 * dy) / len2).clamp(0.0, 1.0);
                    let c = if kit.dither {
                        if t > bayer(x, y) { c1 } else { c0 }
                    } else {
                        let l = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
                        [l(c0[0], c1[0]), l(c0[1], c1[1]), l(c0[2], c1[2]), l(c0[3], c1[3])]
                    };
                    ed.put(x, y, c);
                }
            }
            ed.touched();
        }
        Tool::Fill | Tool::Picker | Tool::Hand | Tool::Zoom | Tool::Wand | Tool::PolyLasso | Tool::Polygon | Tool::Text | Tool::Slice => {}
    }
}

/// A number from 0 to 1 (xorshift).
/// A curve from a to b pulled toward c (it passes through c halfway).
pub(super) fn curve_points(a: (i32, i32), c: (i32, i32), b: (i32, i32)) -> Vec<(i32, i32)> {
    // The control point that makes the curve pass through c.
    let ctrl = (2.0 * c.0 as f32 - (a.0 + b.0) as f32 / 2.0, 2.0 * c.1 as f32 - (a.1 + b.1) as f32 / 2.0);
    let n = ((a.0 - c.0).abs() + (a.1 - c.1).abs() + (c.0 - b.0).abs() + (c.1 - b.1).abs()).max(2) as usize;
    let at = |t: f32| {
        let u = 1.0 - t;
        let x = u * u * a.0 as f32 + 2.0 * u * t * ctrl.0 + t * t * b.0 as f32;
        let y = u * u * a.1 as f32 + 2.0 * u * t * ctrl.1 + t * t * b.1 as f32;
        (x.round() as i32, y.round() as i32)
    };
    let mut out: Vec<(i32, i32)> = Vec::new();
    let mut prev = a;
    for k in 1..=n {
        let p = at(k as f32 / n as f32);
        for q in line(prev, p) {
            if out.last() != Some(&q) {
                out.push(q);
            }
        }
        prev = p;
    }
    out
}

/// Polygon and polygonal lasso: the shape clicked, filled (or selected).
pub(super) fn finish_poly(kit: &Kit, ed: &mut Ed, mode: SelMode) {
    let pts = std::mem::take(&mut ed.poly);
    if pts.len() < 2 {
        return;
    }
    let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
    let shape = polygon_mask(&pts, w, h);
    if kit.tool == Tool::PolyLasso {
        let before = ed.sel_mask();
        if mode == SelMode::Replace {
            ed.deselect();
        }
        ed.set_mask(combine(&before, &shape, mode));
    } else {
        ed.checkpoint();
        for (i, on) in shape.iter().enumerate() {
            if *on {
                ed.ink_put(kit, i as i32 % w, i as i32 / w, kit.color);
            }
        }
        ed.touched();
    }
}

/// The Text tool's words, drawn in the foreground color where it was clicked (crisp: no
/// half-see-through pixels).
pub(super) fn put_text(kit: &Kit, ed: &mut Ed, vfs: &gex_assets::Vfs, at: (i32, i32)) {
    let mut fonts = gex_assets::text::Fonts::default();
    let style = gex_assets::text::Style { font: "", size: kit.text_size, scale: 1.0, color: [255; 4], align: 0.0, wrap: 0.0, outline: 0.0, outline_color: [0; 4] };
    let img = gex_assets::text::rasterize(&mut fonts, vfs, &kit.text, &style, &mut Vec::new());
    let pad = img.pad.round() as i32;
    ed.checkpoint();
    for y in 0..img.h as i32 {
        for x in 0..img.w as i32 {
            if img.rgba[((y * img.w as i32 + x) * 4 + 3) as usize] >= 128 {
                ed.ink_put(kit, at.0 + x - pad, at.1 + y - pad, kit.color);
            }
        }
    }
    ed.touched();
}

pub(super) fn rand01(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

/// The 4×4 ordered-dither threshold at a pixel (0 to 1).
pub(super) fn bayer(x: i32, y: i32) -> f32 {
    const M: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (M[y.rem_euclid(4) as usize][x.rem_euclid(4) as usize] as f32 + 0.5) / 16.0
}

pub(super) fn end_drag(kit: &mut Kit, ed: &mut Ed) {
    let Some(d) = ed.drag.take() else { return };
    if kit.tool == Tool::Curve {
        if ed.curve.take().is_none() && d.last != d.start {
            // The line's down; the next drag bends it.
            ed.curve = Some((d.start, d.last, d.base.clone()));
        }
        return;
    }
    // Nothing changed (a click with a selection tool, say): no undo step.
    if ed.doc.cels[ed.frame][ed.layer] == d.base && kit.tool != Tool::Fill {
        ed.undo.pop();
        // A click (no drag) with a selection tool: deselect.
        if matches!(kit.tool, Tool::Marquee | Tool::EllipseMarquee | Tool::Lasso) && d.last == d.start && d.points.len() <= 1 && d.mode == SelMode::Replace {
            ed.sel = d.sel;
            ed.mask = d.mask.clone();
            ed.deselect();
        } else if kit.tool.selects() && d.mode == SelMode::Replace && d.sel.is_some() {
            ed.last_sel = Some((d.sel, d.mask.clone()));
        }
    }
    // A selection that's all off the canvas goes.
    if let Some((x, y, w, h)) = ed.sel {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(ed.doc.w as i32), (y + h).min(ed.doc.h as i32));
        ed.sel = (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0));
        if ed.sel.is_none() {
            ed.mask = None;
        }
    }
    if let Some(t) = kit.back.take() {
        kit.tool = t;
    }
}
