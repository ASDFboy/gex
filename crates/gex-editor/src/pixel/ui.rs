//! The Sprite editor tab: its menu commands, bars, panels and palette.

use super::*;

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    if !st.scripts.contains_key(res) {
        return;
    }
    KIT.with(|kit| {
        EDS.with(|eds| {
            let mut kit = kit.borrow_mut();
            let mut eds = eds.borrow_mut();
            // Opened, or changed from outside (reloaded from disk): read it again. (Compared in
            // place: the text is the whole picture, too big to copy every frame.)
            let fresh = st.scripts.get(res).is_some_and(|s| eds.get(res).is_none_or(|e| e.synced != s.text));
            if fresh {
                let text = st.scripts.get(res).map(|s| s.text.clone()).unwrap_or_default();
                match Doc::parse(&text) {
                    Ok(d) => {
                        let keep = eds.remove(res);
                        let mut e = Ed::new(d, text.clone());
                        if let Some(k) = keep {
                            (e.zoom, e.pan, e.fitted, e.frame, e.layer, e.undo) = (k.zoom, k.pan, k.fitted, k.frame, k.layer, k.undo);
                            e.fix_indexes();
                        }
                        eds.insert(res.to_string(), e);
                    }
                    Err(err) => {
                        ui.colored_label(theme::bad(), format!("This picture can't be opened in the Sprite editor: {}", err));
                        return;
                    }
                }
            }
            // Sprites no longer open let go of their pixels and undo.
            eds.retain(|r, _| st.scripts.contains_key(r));
            let Some(ed) = eds.get_mut(res) else { return };
            take_palette(&mut kit, ed);
            tab(ui, st, res, &mut kit, ed);
            // Written when nothing's being drawn, so a stroke is one change.
            if ed.changed && ed.drag.is_none() {
                ed.changed = false;
                let t = ed.doc.to_text();
                ed.synced = t.clone();
                if let Some(s) = st.scripts.get_mut(res) {
                    s.text = t;
                }
            }
        })
    });
}

pub(super) fn take_palette(kit: &mut Kit, ed: &mut Ed) {
    while let Ok((name, r)) = kit.rx.try_recv() {
        match r {
            Ok(colors) if !colors.is_empty() => {
                ed.checkpoint();
                ed.doc.palette = colors;
                ed.touched();
                kit.lospec_note = format!("{} loaded", name);
            }
            Ok(_) => kit.lospec_note = format!("{} has no colors", name),
            Err(e) => kit.lospec_note = format!("couldn't load {}: {}", name, e),
        }
    }
}

pub(super) fn load_lospec(kit: &Kit, ctx: &egui::Context) {
    let slug: String = kit.lospec.trim().to_lowercase().replace(' ', "-").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if slug.is_empty() {
        return;
    }
    let (tx, ctx) = (kit.tx.clone(), ctx.clone());
    crate::bg::spawn(move || {
        let url = format!("https://lospec.com/palette-list/{}.json", slug);
        #[cfg(target_arch = "wasm32")]
        let got = crate::web::get(&url).map_err(|_| "not found".to_string());
        #[cfg(not(target_arch = "wasm32"))]
        let got = crate::update::curl_cmd()
            .args(["-m", "20", &url])
            .output()
            .map_err(|e| e.to_string())
            .and_then(|o| if o.status.success() { Ok(o.stdout) } else { Err("not found".into()) });
        let r = got
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).map_err(|e| e.to_string()))
            .map(|v| v["colors"].as_array().map(|a| a.iter().filter_map(|c| c.as_str().and_then(parse_hex)).collect()).unwrap_or_default());
        let _ = tx.send((slug, r));
        ctx.request_repaint();
    });
}

pub(super) fn swatch(ui: &mut egui::Ui, c: [u8; 4], size: f32, picked: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let p = ui.painter();
    checker(p, rect, 4.0);
    p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
    if picked || r.hovered() {
        p.rect_stroke(rect, 0.0, Stroke::new(if picked { 2.0 } else { 1.0 }, theme::accent()), egui::StrokeKind::Inside);
    }
    r
}

pub(super) fn checker(p: &egui::Painter, rect: Rect, cell: f32) {
    p.rect_filled(rect, 0.0, Color32::from_gray(200));
    let (nx, ny) = ((rect.width() / cell).ceil() as i32, (rect.height() / cell).ceil() as i32);
    if nx * ny > 4096 {
        return;
    }
    for y in 0..ny {
        for x in 0..nx {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(rect.min + Vec2::new(x as f32 * cell, y as f32 * cell), Vec2::splat(cell)).intersect(rect);
                p.rect_filled(r, 0.0, Color32::from_gray(150));
            }
        }
    }
}

pub(super) fn tab(ui: &mut egui::Ui, st: &mut EditorState, res: &str, kit: &mut Kit, ed: &mut Ed) {
    let ctx = ui.ctx().clone();
    let typing = ctx.text_edit_focused();
    let mut run: Vec<&'static str> = Vec::new();
    let item = |ui: &mut egui::Ui, run: &mut Vec<&'static str>, text: &str, id: &'static str| {
        if theme::menu_item(ui, text, &crate::shortcuts::label(id)).clicked() {
            run.push(id);
            ui.close();
        }
    };
    // The menus, as Aseprite's.
    ui.horizontal(|ui| {
        crate::docs::menu(ui, "File", |ui| {
            theme::fade_in(ui);
            let dirty = st.scripts.get(res).is_some_and(|s| s.dirty()) || ed.changed;
            if ui.add_enabled(dirty, egui::Button::new("Save").shortcut_text(crate::shortcuts::label("save"))).tip(format!("Writes {} (layers merged; frames as a sheet, with its sprite settings)", sheet_of(res).trim_start_matches("res://"))).clicked() {
                run.push("save");
                ui.close();
            }
            let sel_sprite = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D));
            if ui.add_enabled(sel_sprite.is_some(), egui::Button::new("Use on the selected Sprite2D")).tip("Gives the selected Sprite2D this sprite's sheet, and its tags as animations (save first)").clicked() {
                run.push("use");
                ui.close();
            }
            let sel_map = st.selected.is_some_and(|id| st.tree.objects.get(id).is_some_and(|n| n.kind == gex_core::ObjectKind::TileMap2D));
            if ed.tiles().is_some() && ui.add_enabled(sel_map, egui::Button::new("Use this tilemap layer on the selected TileMap2D")).tip("Saves the layer's tiles as a tileset picture beside this file and gives the selected TileMap2D that tileset, its tile size and this frame's tiles").clicked() {
                run.push("tiles.use");
                ui.close();
            }
            ui.separator();
            if ui.button("Export animated GIF").tip("Saves the frames as a .gif next to the file, for sharing").clicked() {
                st.status = export_gif(st, res, &ed.doc);
                ui.close();
            }
            if ui.button("Export this frame as PNG").clicked() {
                let out = format!("{}_frame{}.png", stem_of(res), ed.frame);
                let img = image::RgbaImage::from_raw(ed.doc.w, ed.doc.h, ed.doc.composite(ed.frame));
                st.status = match (img, st.project.res_to_path(&out)) {
                    (Some(i), Some(p)) => i.save(p).map(|_| format!("saved {}", out)).unwrap_or_else(|e| e.to_string()),
                    _ => "couldn't export".into(),
                };
                ui.close();
            }
        });
        crate::docs::menu(ui, "Edit", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "Undo", "sprite.undo");
            item(ui, &mut run, "Redo", "sprite.redo");
            ui.separator();
            for (text, id, key) in [("Cut", "cut", "Ctrl+X"), ("Copy", "copy", "Ctrl+C"), ("Paste", "paste", "Ctrl+V")] {
                if theme::menu_item(ui, text, key).clicked() {
                    run.push(id);
                    ui.close();
                }
            }
            item(ui, &mut run, "Clear", "sprite.clear");
            ui.separator();
            item(ui, &mut run, "Fill", "sprite.fill");
            item(ui, &mut run, "Stroke", "sprite.stroke");
            ui.separator();
            item(ui, &mut run, "Flip horizontal", "sprite.flip_h");
            item(ui, &mut run, "Flip vertical", "sprite.flip_v");
            ui.separator();
            item(ui, &mut run, "Replace color (background → foreground)", "sprite.replace_color");
            item(ui, &mut run, "Outline", "sprite.outline");
            if ui.button("Outline with corners").tip("The outline with the corners filled in too (a thicker look)").clicked() {
                ed.checkpoint();
                ed.doc.outline(ed.layer, kit.color, true);
                ed.touched();
                ui.close();
            }
            if ui.button("Adjust colors…").tip("Hue, saturation and brightness of the selection (or this layer) in this frame").clicked() {
                ed.checkpoint();
                ed.adjust = Some(([0.0; 3], ed.doc.cels[ed.frame][ed.layer].clone(), ed.frame, ed.layer));
                ui.close();
            }
        });
        crate::docs::menu(ui, "Sprite", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "Canvas size…", "sprite.canvas_size");
            for (label, k) in [("Scale ×2", 2), ("Scale ×3", 3), ("Scale ×½", -2)] {
                if ui.button(label).tip("Every frame and layer, nearest pixel").clicked() {
                    ed.checkpoint();
                    ed.doc.scale(k);
                    ed.deselect();
                    ed.fitted = false;
                    ed.touched();
                    ui.close();
                }
            }
            ui.separator();
            for (label, cw) in [("Rotate 90° clockwise", true), ("Rotate 90° counterclockwise", false)] {
                if ui.button(label).tip("The whole sprite, a quarter turn (every frame and layer)").clicked() {
                    ed.checkpoint();
                    ed.doc.rotate(cw);
                    ed.deselect();
                    ed.fitted = false;
                    ed.touched();
                    ui.close();
                }
            }
        });
        crate::docs::menu(ui, "Layer", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "New layer", "sprite.new_layer");
            if ui.button("New tilemap layer…").tip("A layer made of tiles of one size (Aseprite's tilemap layers): draw on it, or place whole tiles. Kept in .aseprite files; other pictures get it merged in").clicked() {
                run.push("tiles.new");
                ui.close();
            }
            if ed.tiles().is_some() {
                if ui.button("Convert to a normal layer").tip("Keeps its pixels, forgets its tiles").clicked() {
                    run.push("tiles.unconvert");
                    ui.close();
                }
                if ui.button("Remove unused tiles").tip("Takes tiles no cell shows out of its tileset").clicked() {
                    run.push("tiles.unused");
                    ui.close();
                }
            } else if ui.button("Convert to a tilemap layer…").tip("Cuts this layer into tiles of a size you pick (cells that look the same share a tile)").clicked() {
                run.push("tiles.convert");
                ui.close();
            }
            item(ui, &mut run, "Layer properties (rename)", "sprite.layer_rename");
            item(ui, &mut run, "Show / hide", "sprite.layer_visible");
            if ui.button("Add a picture as a layer…").tip("A picture from your computer on a new layer in this frame, at the top-left (cut to the sprite's size)").clicked() {
                run.push("picture_layer");
                ui.close();
            }
        });
        crate::docs::menu(ui, "Frame", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "New frame", "sprite.new_frame");
            item(ui, &mut run, "New empty frame", "sprite.new_empty_frame");
            item(ui, &mut run, "Delete frame", "sprite.remove_frame");
            ui.separator();
            item(ui, &mut run, "Play animation", "sprite.play");
            item(ui, &mut run, "First frame", "sprite.first_frame");
            item(ui, &mut run, "Previous frame", "sprite.prev_frame");
            item(ui, &mut run, "Next frame", "sprite.next_frame");
            item(ui, &mut run, "Last frame", "sprite.last_frame");
        });
        crate::docs::menu(ui, "Select", |ui| {
            theme::fade_in(ui);
            item(ui, &mut run, "All", "sprite.select_all");
            item(ui, &mut run, "Deselect", "sprite.deselect");
            item(ui, &mut run, "Reselect", "sprite.reselect");
            item(ui, &mut run, "Inverse", "sprite.invert");
            item(ui, &mut run, "The layer's content", "sprite.select_content");
        });
        crate::docs::menu(ui, "View", |ui| {
            theme::fade_in(ui);
            ui.checkbox(&mut kit.grid, "Pixel grid").tip(crate::shortcuts::tip("Lines between the pixels when zoomed in", "sprite.grid"));
            ui.checkbox(&mut kit.onion, "Onion skin").tip(crate::shortcuts::tip("The frames before (red) and after (blue), faintly", "sprite.onion"));
            ui.checkbox(&mut kit.tiled, "Tiled mode").tip("The sprite repeated around itself, to see how a tile joins up");
            ui.checkbox(&mut kit.timeline, "Timeline").tip(crate::shortcuts::tip("Frames, layers and tags", "sprite.timeline"));
            ui.separator();
            item(ui, &mut run, "Zoom in", "sprite.zoom_in");
            item(ui, &mut run, "Zoom out", "sprite.zoom_out");
            if ui.button("Fit on screen").clicked() {
                ed.fitted = false;
                ed.user_zoom = false;
                ui.close();
            }
            item(ui, &mut run, "Center", "sprite.center");
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sel_sprite = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D));
            if ui.add_enabled(sel_sprite.is_some(), egui::Button::new("Use on Sprite2D").small()).tip("Gives the selected Sprite2D this sprite's sheet, and its tags as animations (save first)").clicked() {
                run.push("use");
            }
            let dirty = st.scripts.get(res).is_some_and(|s| s.dirty()) || ed.changed;
            if ui.add_enabled(dirty, egui::Button::new("Save").small()).tip(crate::shortcuts::tip("Writes the picture (layers merged; frames as a sheet)", "save")).clicked() {
                run.push("save");
            }
        });
    });
    context_bar(ui, kit, ed);
    if let Some((w, h, convert)) = &mut ed.tile_size_edit {
        let (mut make, mut close) = (false, false);
        ui.horizontal(|ui| {
            ui.label(if *convert { "Convert to a tilemap layer:" } else { "New tilemap layer:" });
            ui.label("Tile width");
            ui.add(egui::DragValue::new(w).range(1..=256));
            ui.label("Height");
            ui.add(egui::DragValue::new(h).range(1..=256));
            make = ui.button(if *convert { "Convert" } else { "Make" }).clicked();
            close = ui.button("Cancel").clicked();
        });
        if make {
            let (tw, th, convert) = (*w, *h, *convert);
            ed.checkpoint();
            let tiles = Some(Tiles { w: tw, h: th, set: Vec::new() });
            if convert {
                ed.doc.layers[ed.layer].tiles = tiles;
            } else {
                let n = ed.doc.layers.len() + 1;
                let mut l = Layer::new(format!("Tilemap {}", n));
                l.tiles = tiles;
                ed.doc.layers.insert(ed.layer + 1, l);
                let blank = ed.doc.blank();
                for row in &mut ed.doc.cels {
                    row.insert(ed.layer + 1, blank.clone());
                }
                ed.layer += 1;
            }
            ed.tiles_mode = false;
            ed.tile_pick = 1;
            ed.touched();
            close = true;
        }
        if close {
            ed.tile_size_edit = None;
        }
    }
    if let Some((w, h, center)) = &mut ed.resize {
        let mut close = false;
        let mut apply = false;
        ui.horizontal(|ui| {
            ui.label("Width");
            ui.add(egui::DragValue::new(w).range(1..=MAX_SIDE));
            ui.label("Height");
            ui.add(egui::DragValue::new(h).range(1..=MAX_SIDE));
            ui.checkbox(center, "Keep it in the middle");
            apply = ui.button("Resize").clicked();
            close = ui.button("Cancel").clicked();
        });
        if apply {
            let (w, h, c) = (*w, *h, *center);
            ed.checkpoint();
            ed.doc.resize(w, h, c);
            ed.sel = None;
            ed.mask = None;
            ed.fitted = false;
            ed.touched();
            close = true;
        }
        if close {
            ed.resize = None;
        }
    }
    // Another frame or layer picked while adjusting: that adjustment is let go.
    if let Some((_, base, f, l)) = ed.adjust.clone().filter(|a| (a.2, a.3) != (ed.frame, ed.layer)) {
        if let Some(c) = ed.doc.cels.get_mut(f).and_then(|r| r.get_mut(l)) {
            *c = base;
        }
        ed.undo.pop();
        ed.adjust = None;
        ed.version += 1;
    }
    if let Some((v, base, _, _)) = &mut ed.adjust {
        let before = *v;
        let (mut ok, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut v[0], -180.0..=180.0).text("hue").suffix("°"));
            ui.add(egui::Slider::new(&mut v[1], -1.0..=1.0).text("saturation"));
            ui.add(egui::Slider::new(&mut v[2], -1.0..=1.0).text("brightness"));
            ok = ui.button("OK").clicked();
            cancel = ui.button("Cancel").clicked();
        });
        let base = base.clone();
        if *v != before || ok {
            let [hue, sat, light] = *v;
            ed.doc.cels[ed.frame][ed.layer] = base.clone();
            let (sx, sy, sw, sh) = ed.sel_or_all();
            let w = ed.doc.w as i32;
            // (Only the selected pixels of a shaped selection.)
            let inside = ed.mask.as_ref().map(|_| ed.sel_mask());
            let cel = &mut ed.doc.cels[ed.frame][ed.layer];
            for y in sy.max(0)..(sy + sh).min(ed.doc.h as i32) {
                for x in sx.max(0)..(sx + sw).min(w) {
                    let i = ((y * w + x) * 4) as usize;
                    if cel[i + 3] > 0 && inside.as_ref().is_none_or(|m| m[(y * w + x) as usize]) {
                        let c = adjust_color([cel[i], cel[i + 1], cel[i + 2], cel[i + 3]], hue, sat, light);
                        cel[i..i + 4].copy_from_slice(&c);
                    }
                }
            }
            // Shown as it changes; written when it's OK'd.
            ed.version += 1;
        }
        if ok {
            ed.adjust = None;
            ed.touched();
        } else if cancel {
            ed.doc.cels[ed.frame][ed.layer] = base;
            ed.undo.pop();
            ed.adjust = None;
            ed.version += 1;
        }
    }
    let full = ui.available_rect_before_wrap();
    let (left_w, right_w, status_h) = (156.0, 34.0, 18.0);
    let time_h = if kit.timeline { (64.0 + 22.0 * ed.doc.layers.len() as f32).clamp(110.0, 240.0) } else { 0.0 };
    let body = full.max.y - status_h - if kit.timeline { time_h + 4.0 } else { 0.0 };
    let left = Rect::from_min_max(full.min, Pos2::new(full.min.x + left_w, body));
    let right = Rect::from_min_max(Pos2::new(full.max.x - right_w, full.min.y), Pos2::new(full.max.x, body));
    let canvas = Rect::from_min_max(Pos2::new(left.max.x + 4.0, full.min.y), Pos2::new(right.min.x - 4.0, body));
    let timeline = Rect::from_min_max(Pos2::new(full.min.x, body + 4.0), Pos2::new(full.max.x, full.max.y - status_h));
    let status = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - status_h), full.max);
    // Child areas that don't add to the tab's size (else the window grows a little every frame).
    let clip = ui.clip_rect();
    let mut child = |r: Rect| {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
        c.set_clip_rect(r.intersect(clip));
        c
    };
    color_bar(&mut child(left), kit, ed);
    tool_bar(&mut child(right), kit);
    if kit.timeline {
        timeline_ui(&mut child(timeline), ed);
    }
    status_bar(&mut child(status), kit, ed);
    let hovered = canvas_ui(ui, canvas, kit, ed, typing);
    // The Text tool's box, where it was clicked.
    if let Some((at, screen)) = ed.text_at {
        let mut put = false;
        let mut keep = true;
        egui::Area::new(egui::Id::new("pixel text box")).fixed_pos(screen + Vec2::new(8.0, 8.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut kit.text).desired_width(160.0));
                // Typed into straight away (once: a click on Size still works).
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if (r.lost_focus() || r.has_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    put = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Size");
                    ui.add(egui::DragValue::new(&mut kit.text_size).range(4.0..=128.0));
                    if ui.button("Put").clicked() {
                        put = true;
                    }
                    if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        keep = false;
                    }
                });
            });
        });
        if put && !kit.text.trim().is_empty() {
            put_text(kit, ed, &st.vfs, at);
            keep = false;
        }
        if !keep || kit.tool != Tool::Text {
            ed.text_at = None;
        }
    }
    ui.allocate_rect(full, Sense::hover());
    // Its keys (Aseprite's), while the mouse is over this sprite: they win over the editor's.
    let here = hovered || ui.rect_contains_pointer(full);
    if here {
        crate::shortcuts::set_active(crate::shortcuts::Scope::Sprite, ctx.cumulative_frame_nr());
    }
    if here && !typing {
        ui.input_mut(|i| {
            for a in crate::shortcuts::ACTIONS.iter().filter(|a| a.scope == crate::shortcuts::Scope::Sprite) {
                if crate::shortcuts::consume(i, a.id) {
                    run.push(a.id);
                }
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Copy)) {
                run.push("copy");
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Cut)) {
                run.push("cut");
            }
            if i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || (i.modifiers.command && i.key_pressed(egui::Key::V)) {
                run.push("paste");
            }
        });
        run.dedup();
    }
    // (A picture chosen in the browser's file chooser: the same command again, now with it.)
    if here && crate::appearance::dialog::waiting("Pictures") {
        run.push("picture_layer");
    }
    let now = ctx.input(|i| i.time);
    for id in run {
        command(id, st, res, kit, ed, now);
    }
    ed.keep_tiles();
}

/// A tilemap layer on the selected TileMap2D: its tiles saved as a tileset picture beside the
/// sprite (`<name>_<layer>_tiles.png`, a row of tiles; GEX's tile 0 is the layer's tile 1), and
/// the map given that tileset, its tile size and this frame's tiles.
pub(super) fn use_on_tilemap(st: &mut EditorState, res: &str, ed: &Ed) -> String {
    let Some(id) = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::TileMap2D)) else { return "select a TileMap2D first".into() };
    let Some(t) = ed.tiles().cloned() else { return "this layer isn't a tilemap layer".into() };
    if t.set.is_empty() {
        return "this layer has no tiles yet".into();
    }
    let across = (t.set.len() as u32).min((8192 / t.w).max(1));
    let down = (t.set.len() as u32).div_ceil(across);
    let mut img = image::RgbaImage::new(t.w * across, t.h * down);
    for (i, tile) in t.set.iter().enumerate() {
        let (ox, oy) = ((i as u32 % across) * t.w, (i as u32 / across) * t.h);
        for y in 0..t.h {
            for x in 0..t.w {
                let k = ((y * t.w + x) * 4) as usize;
                img.put_pixel(ox + x, oy + y, image::Rgba([tile[k], tile[k + 1], tile[k + 2], tile[k + 3]]));
            }
        }
    }
    let layer: String = ed.doc.layers[ed.layer].name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    let out = format!("{}_{}_tiles.png", stem_of(res), layer);
    let Some(path) = st.project.res_to_path(&out) else { return "couldn't save the tileset".into() };
    let mut bytes = std::io::Cursor::new(Vec::new());
    if let Err(e) = img.write_to(&mut bytes, image::ImageFormat::Png) {
        return e.to_string();
    }
    if let Err(e) = gex_core::project::write_if_changed(&path, bytes.get_ref()) {
        return e.to_string();
    }
    let (cols, rows) = t.grid(ed.doc.w, ed.doc.h);
    let grid: Vec<String> = (0..rows).map(|cy| (0..cols).map(|cx| (ed.doc.tile_at(ed.frame, ed.layer, cx, cy).unwrap_or(0) as i64 - 1).to_string()).collect::<Vec<_>>().join(",")).collect();
    st.will_change("sprite editor");
    let n = &mut st.tree.objects[id];
    n.props.insert("tileset".into(), gex_core::Variant::Res(out.clone()));
    n.props.insert("tile_width".into(), gex_core::Variant::Num(t.w as f64));
    n.props.insert("tile_height".into(), gex_core::Variant::Num(t.h as f64));
    n.props.insert("tiles".into(), gex_core::Variant::Text(grid.join("\n")));
    st.forget_picture_meta(&out);
    if let Some(r) = &mut st.renderer {
        r.reload_textures();
    }
    format!("{} uses {} ({} tiles)", n_name(st, id), out, t.set.len())
}

/// A tool picked (and the tool bar button it's on shows it from now on).
pub(super) fn pick(kit: &mut Kit, t: Tool) {
    kit.tool = t;
    if let Some(g) = GROUPS.iter().position(|g| g.contains(&t)) {
        kit.shown[g] = t;
    }
}

/// Zoom by steps that keep pixels square, around a point of the view (or its middle).
pub(super) fn zoom_step(ed: &mut Ed, center: Pos2, at: Option<Pos2>, steps: i32) {
    const STEPS: [f32; 18] = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0, 256.0];
    let i = STEPS.iter().position(|s| *s >= ed.zoom - 0.01).unwrap_or(STEPS.len() - 1) as i32;
    let new = STEPS[(i + steps).clamp(0, STEPS.len() as i32 - 1) as usize];
    zoom_to(ed, center, at, new);
}

pub(super) fn zoom_to(ed: &mut Ed, center: Pos2, at: Option<Pos2>, new: f32) {
    let m = at.unwrap_or(center);
    let c = center + ed.pan;
    let rel = (m - c) / ed.zoom;
    ed.pan += (m - c) - rel * new;
    ed.zoom = new;
    ed.user_zoom = true;
}

/// Runs a Sprite editor command (from its keys or menus).
pub(super) fn command(id: &str, st: &mut EditorState, res: &str, kit: &mut Kit, ed: &mut Ed, now: f64) {
    if let Some(t) = TOOLS.iter().find(|t| t.3 == id) {
        if matches!(t.0, Tool::Rect | Tool::Ellipse) && kit.tool == t.0 {
            kit.filled = !kit.filled;
        }
        // Blur's key again: jumble (and back), as in Aseprite.
        let t = match (t.0, kit.tool) {
            (Tool::Blur, Tool::Blur) => Tool::Jumble,
            (Tool::Blur, Tool::Jumble) => Tool::Blur,
            (t, _) => t,
        };
        ed.curve = None;
        pick(kit, t);
        return;
    }
    // Enter closes a polygon being clicked; Esc lets it go.
    if !ed.poly.is_empty() && matches!(id, "sprite.play" | "sprite.deselect") {
        if id == "sprite.play" {
            finish_poly(kit, ed, kit.sel_mode);
        } else {
            ed.poly.clear();
        }
        return;
    }
    let frames = ed.doc.frames();
    let view = Pos2::ZERO + ed.view_size / 2.0;
    let new_frame = |ed: &mut Ed, empty: bool| {
        ed.checkpoint();
        let row: Vec<Vec<u8>> = if empty { ed.doc.layers.iter().map(|_| ed.doc.blank()).collect() } else { ed.doc.cels[ed.frame].clone() };
        let like = (!empty).then_some(ed.frame);
        ed.doc.insert_frame(ed.frame + 1, row, like);
        ed.frame += 1;
        ed.range_end = ed.frame;
        ed.touched();
    };
    match id {
        "save" => {
            if ed.changed {
                ed.changed = false;
                let t = ed.doc.to_text();
                ed.synced = t.clone();
                if let Some(s) = st.scripts.get_mut(res) {
                    s.text = t;
                }
            }
            st.save_script(res);
        }
        "use" => {
            let Some(id) = st.selected.filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == gex_core::ObjectKind::Sprite2D)) else { return };
            st.will_change("sprite editor");
            let sheet = sheet_of(res);
            let anims = ed.doc.animations();
            let (across, down) = ed.doc.sheet_grid();
            let n = &mut st.tree.objects[id];
            n.props.insert("texture".into(), gex_core::Variant::Res(sheet.clone()));
            n.props.insert("hframes".into(), gex_core::Variant::Num(across as f64));
            n.props.insert("vframes".into(), gex_core::Variant::Num(down as f64));
            if !anims.is_empty() {
                n.props.insert("animations".into(), gex_core::Variant::Text(anims));
                n.props.insert("anim_fps".into(), gex_core::Variant::Num(ed.doc.fps as f64));
            }
            st.forget_picture_meta(&sheet);
            st.size_to_picture(id);
            st.status = format!("{} uses {}", n_name(st, id), sheet);
        }
        "picture_layer" => {
            let Some(path) = crate::appearance::dialog::open("Pictures", &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tga"]) else { return };
            match image::open(&path) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    ed.checkpoint();
                    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Picture".into());
                    ed.doc.layers.insert(ed.layer + 1, Layer::new(name));
                    let blank = ed.doc.blank();
                    for row in &mut ed.doc.cels {
                        row.insert(ed.layer + 1, blank.clone());
                    }
                    ed.layer += 1;
                    let (w, h) = (ed.doc.w, ed.doc.h);
                    let cel = &mut ed.doc.cels[ed.frame][ed.layer];
                    for y in 0..h.min(img.height()) {
                        for x in 0..w.min(img.width()) {
                            let i = ((y * w + x) * 4) as usize;
                            cel[i..i + 4].copy_from_slice(&img.get_pixel(x, y).0);
                        }
                    }
                    ed.touched();
                }
                Err(e) => st.status = format!("couldn't open {}: {}", path.display(), e),
            }
        }
        "sprite.undo" => ed.undo(),
        "sprite.redo" => ed.redo(),
        "copy" | "cut" => {
            kit.clip = Some(ed.copy());
            if id == "cut" {
                ed.checkpoint();
                ed.clear_sel();
                ed.touched();
            }
        }
        "paste" => {
            if let Some((w, h, px)) = kit.clip.clone() {
                ed.checkpoint();
                let (x, y) = ed.sel.map(|s| (s.0, s.1)).unwrap_or((0, 0));
                ed.sel = None;
                ed.mask = None;
                ed.stamp(x, y, w, h, &px);
                ed.sel = Some((x, y, w as i32, h as i32));
                ed.set_mask(ed.sel_mask());
                pick(kit, Tool::Move);
                ed.touched();
            }
        }
        "sprite.clear" if kit.tool == Tool::Slice && ed.slice.is_some_and(|i| i < ed.doc.slices.len()) => {
            ed.checkpoint();
            if let Some(i) = ed.slice.take() {
                ed.doc.slices.remove(i);
            }
            ed.touched();
        }
        "sprite.clear" => {
            ed.checkpoint();
            ed.clear_sel();
            ed.touched();
        }
        "sprite.fill" | "sprite.stroke" => {
            ed.checkpoint();
            if id == "sprite.fill" {
                ed.fill_sel(kit.color);
            } else {
                ed.stroke(kit.color);
            }
            ed.touched();
        }
        "sprite.flip_h" | "sprite.flip_v" => {
            ed.checkpoint();
            ed.flip(id == "sprite.flip_h");
            ed.touched();
        }
        "sprite.replace_color" => {
            ed.checkpoint();
            let n = ed.doc.replace(ed.layer, kit.color2, kit.color);
            st.status = format!("{} pixel{} changed", n, if n == 1 { "" } else { "s" });
            ed.touched();
        }
        "sprite.outline" => {
            ed.checkpoint();
            ed.doc.outline(ed.layer, kit.color, false);
            ed.touched();
        }
        "sprite.canvas_size" => ed.resize = Some((ed.doc.w, ed.doc.h, true)),
        "sprite.select_all" => {
            ed.sel = Some((0, 0, ed.doc.w as i32, ed.doc.h as i32));
            ed.mask = None;
        }
        "sprite.deselect" => ed.deselect(),
        "sprite.reselect" => {
            if let Some((s, m)) = ed.last_sel.clone() {
                let (w, h) = (ed.doc.w as i32, ed.doc.h as i32);
                if m.as_ref().is_none_or(|m| m.len() == (w * h) as usize) && s.is_none_or(|(x, y, sw, sh)| x >= 0 && y >= 0 && x + sw <= w && y + sh <= h) {
                    ed.sel = s;
                    ed.mask = m;
                }
            }
        }
        "sprite.invert" => {
            let m: Vec<bool> = if ed.sel.is_none() { vec![true; (ed.doc.w * ed.doc.h) as usize] } else { ed.sel_mask().iter().map(|b| !b).collect() };
            ed.set_mask(m);
        }
        "sprite.select_content" => {
            let m: Vec<bool> = ed.doc.cels[ed.frame][ed.layer].chunks(4).map(|p| p[3] > 0).collect();
            ed.set_mask(m);
        }
        "sprite.new_layer" => {
            ed.checkpoint();
            let n = ed.doc.layers.len() + 1;
            ed.doc.layers.insert(ed.layer + 1, Layer::new(format!("Layer {}", n)));
            let blank = ed.doc.blank();
            for row in &mut ed.doc.cels {
                row.insert(ed.layer + 1, blank.clone());
            }
            ed.layer += 1;
            ed.touched();
        }
        "sprite.layer_visible" => {
            ed.checkpoint();
            let l = &mut ed.doc.layers[ed.layer];
            l.visible = !l.visible;
            ed.touched();
        }
        "sprite.layer_rename" => ed.renaming = Some((ed.layer, ed.doc.layers[ed.layer].name.clone())),
        "sprite.prev_layer" => ed.layer = ed.layer.saturating_sub(1),
        "sprite.next_layer" => ed.layer = (ed.layer + 1).min(ed.doc.layers.len() - 1),
        "sprite.new_frame" => new_frame(ed, false),
        "sprite.new_empty_frame" => new_frame(ed, true),
        "sprite.remove_frame" if frames > 1 => {
            ed.checkpoint();
            ed.doc.remove_frame(ed.frame);
            ed.fix_indexes();
            ed.range_end = ed.frame;
            ed.touched();
        }
        "sprite.prev_frame" | "sprite.next_frame" | "sprite.first_frame" | "sprite.last_frame" | "sprite.prev_tag_frame" | "sprite.next_tag_frame" => {
            let (a, b) = if id.ends_with("tag_frame") { play_range(ed) } else { (0, frames - 1) };
            let n = b - a + 1;
            ed.frame = match id {
                "sprite.first_frame" => 0,
                "sprite.last_frame" => frames - 1,
                _ if id.starts_with("sprite.prev") => a + (ed.frame.clamp(a, b) - a + n - 1) % n,
                _ => a + (ed.frame.clamp(a, b) - a + 1) % n,
            };
            ed.range_end = ed.frame;
        }
        "sprite.play" => ed.playing = if ed.playing.is_some() { None } else { Some(now) },
        "sprite.onion" => kit.onion = !kit.onion,
        "sprite.timeline" => kit.timeline = !kit.timeline,
        "sprite.tiles_mode" if ed.tiles().is_some() => ed.tiles_mode = !ed.tiles_mode,
        "tiles.new" => ed.tile_size_edit = Some((16, 16, false)),
        "tiles.convert" => ed.tile_size_edit = Some((16, 16, true)),
        "tiles.unconvert" => {
            ed.checkpoint();
            ed.doc.layers[ed.layer].tiles = None;
            ed.tiles_mode = false;
            ed.touched();
            ed.tiled_version = ed.version;
        }
        "tiles.unused" => {
            ed.checkpoint();
            let n = ed.doc.drop_unused_tiles(ed.layer);
            if n == 0 {
                ed.undo.pop();
            } else {
                ed.touched();
                ed.tiled_version = ed.version;
            }
            st.status = format!("{} unused tile{} taken out", n, if n == 1 { "" } else { "s" });
        }
        "tiles.use" => st.status = use_on_tilemap(st, res, ed),
        "sprite.grid" => kit.grid = !kit.grid,
        "sprite.zoom_in" => zoom_step(ed, view, None, 1),
        "sprite.zoom_out" => zoom_step(ed, view, None, -1),
        "sprite.center" => ed.pan = Vec2::ZERO,
        "sprite.swap_colors" => std::mem::swap(&mut kit.color, &mut kit.color2),
        "sprite.prev_color" | "sprite.next_color" if !ed.doc.palette.is_empty() => {
            let n = ed.doc.palette.len();
            kit.color = match ed.doc.palette.iter().position(|c| *c == kit.color) {
                Some(i) if id == "sprite.prev_color" => ed.doc.palette[(i + n - 1) % n],
                Some(i) => ed.doc.palette[(i + 1) % n],
                None => ed.doc.palette[0],
            };
        }
        "sprite.brush_bigger" => kit.size = (kit.size + 1).min(64),
        "sprite.brush_smaller" => kit.size = (kit.size - 1).max(1),
        z if z.starts_with("sprite.zoom_") => {
            if let Ok(pct) = z["sprite.zoom_".len()..].parse::<f32>() {
                zoom_to(ed, view, None, pct / 100.0);
            }
        }
        _ => {}
    }
}

/// Aseprite's context bar: the tool's options.
pub(super) fn context_bar(ui: &mut egui::Ui, kit: &mut Kit, ed: &mut Ed) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(kit.tool.name()).strong());
        ui.separator();
        let t = kit.tool;
        if matches!(t, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Spray | Tool::Curve | Tool::Blur | Tool::Jumble) {
            ui.selectable_value(&mut kit.round, true, "●").on_hover_text("Round brush");
            ui.selectable_value(&mut kit.round, false, "■").on_hover_text("Square brush");
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut kit.size).range(1..=64)).tip(format!("Brush size ({} and {})", crate::shortcuts::label("sprite.brush_smaller"), crate::shortcuts::label("sprite.brush_bigger")));
        }
        if matches!(t, Tool::Pencil | Tool::Line | Tool::Rect | Tool::Ellipse | Tool::Spray | Tool::Curve | Tool::Contour | Tool::Polygon | Tool::Text) {
            ui.label("Ink");
            let name = Ink::ALL.iter().find(|i| i.0 == kit.ink).map(|i| i.1).unwrap_or("Simple");
            egui::ComboBox::from_id_salt("pixel ink").selected_text(name).show_ui(ui, |ui| {
                for (ink, name, tip) in Ink::ALL {
                    if ink != Ink::Shading || t == Tool::Pencil {
                        ui.selectable_value(&mut kit.ink, ink, name).on_hover_text(tip);
                    }
                }
            });
        }
        match t {
            Tool::Pencil => {
                ui.checkbox(&mut kit.perfect, "Pixel-perfect").tip("Smooths 1-pixel lines by leaving out L-shaped corners");
            }
            Tool::Text => {
                ui.add(egui::TextEdit::singleline(&mut kit.text).desired_width(120.0)).on_hover_text("The words to put down (click the canvas where they go)");
                ui.label("Size");
                ui.add(egui::DragValue::new(&mut kit.text_size).range(4.0..=128.0));
            }
            Tool::Rect | Tool::Ellipse => {
                ui.checkbox(&mut kit.filled, "Filled").tip(format!("Or press {} again", crate::shortcuts::label(if t == Tool::Rect { "sprite.rect" } else { "sprite.ellipse" })));
            }
            Tool::Fill | Tool::Wand => {
                let mut contiguous = !kit.fill_all;
                if ui.checkbox(&mut contiguous, "Contiguous").tip("Only the pixels touching; off: every pixel of that color").changed() {
                    kit.fill_all = !contiguous;
                }
            }
            Tool::Gradient => {
                ui.checkbox(&mut kit.dither, "Dithered").tip("Only the two colors, in a checker pattern that fades (pixel art); off: blended");
            }
            Tool::Slice => {
                slice_bar(ui, ed);
                return;
            }
            _ => {}
        }
        if t.selects() {
            for (m, label, tip) in [(SelMode::Replace, "Replace", "A new selection"), (SelMode::Add, "Add", "Adds to the selection (or hold Shift)"), (SelMode::Subtract, "Subtract", "Takes away from it (or hold Alt)"), (SelMode::Intersect, "Intersect", "Keeps where they overlap (or hold Shift+Alt)")] {
                ui.selectable_value(&mut kit.sel_mode, m, label).on_hover_text(tip);
            }
        }
        if ed.tiles().is_some() {
            ui.separator();
            let tip = crate::shortcuts::tip("Pixels: draw as on any layer (the tiles follow). Tiles: place whole tiles from the tileset (left, under the palette)", "sprite.tiles_mode");
            ui.selectable_value(&mut ed.tiles_mode, false, "Pixels").on_hover_text(tip.clone());
            ui.selectable_value(&mut ed.tiles_mode, true, "Tiles").on_hover_text(tip);
            if !ed.tiles_mode {
                egui::ComboBox::from_id_salt("tile draw mode").selected_text(if ed.tile_manual { "Manual" } else { "Auto" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut ed.tile_manual, false, "Auto").on_hover_text("Drawing on a cell changes its tile if that's the only place it's used; otherwise the cell gets a new tile");
                    ui.selectable_value(&mut ed.tile_manual, true, "Manual").on_hover_text("Drawing on a cell changes its tile, and so every cell showing it");
                });
            }
        }
        ui.separator();
        ui.label("Symmetry");
        ui.toggle_value(&mut kit.mirror_x, "↔").on_hover_text("Draws on both sides at once (across)");
        ui.toggle_value(&mut kit.mirror_y, "↕").on_hover_text("Draws on both sides at once (up and down)");
    });
}

/// The color bar on the left, as Aseprite's: the palette, then the foreground and background colors.
pub(super) fn color_bar(ui: &mut egui::Ui, kit: &mut Kit, ed: &mut Ed) {
    egui::ScrollArea::vertical().id_salt("pixel colors").auto_shrink([false, false]).show(ui, |ui| {
        tiles_panel(ui, ed);
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(1.0);
            for (i, c) in ed.doc.palette.iter().enumerate() {
                let r = swatch(ui, *c, 16.0, *c == kit.color || *c == kit.color2).tip(format!("{}: left click for the foreground, right click for the background, middle click takes it off", hex(*c)));
                if r.clicked() {
                    kit.color = *c;
                }
                if r.secondary_clicked() {
                    kit.color2 = *c;
                }
                if r.middle_clicked() {
                    remove = Some(i);
                }
            }
            if ui.add_sized([16.0, 16.0], egui::Button::new("+")).tip("Adds the foreground color to the palette (kept in the file)").clicked() && !ed.doc.palette.contains(&kit.color) {
                ed.checkpoint();
                ed.doc.palette.push(kit.color);
                ed.touched();
            }
        });
        if let Some(i) = remove {
            ed.checkpoint();
            ed.doc.palette.remove(i);
            ed.touched();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba_unmultiplied(&mut kit.color).tip("Foreground color (left button)");
            if ui.small_button("⇄").tip(crate::shortcuts::tip("Swap the colors", "sprite.swap_colors")).clicked() {
                std::mem::swap(&mut kit.color, &mut kit.color2);
            }
            ui.color_edit_button_srgba_unmultiplied(&mut kit.color2).tip("Background color (right button)");
        });
        ui.label(RichText::new(format!("{}  ·  {}", hex(kit.color), hex(kit.color2))).small().color(theme::text_dim()));
        ui.add_space(4.0);
        ui.label(RichText::new("Palette from Lospec").small());
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut kit.lospec).hint_text("sweetie-16").desired_width(90.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.small_button("Load").tip("A palette's name from lospec.com/palette-list (like endesga-32)").clicked() || enter {
                kit.lospec_note = "loading…".into();
                load_lospec(kit, ui.ctx());
            }
        });
        if !kit.lospec_note.is_empty() {
            ui.label(RichText::new(&kit.lospec_note).small().color(theme::text_dim()));
        }
        // The sprite at its real size (and twice that while small), as the game shows it.
        if let Some(t) = &ed.tex {
            ui.add_space(6.0);
            ui.label(RichText::new("Preview").small());
            let (w, h) = (ed.doc.w as f32, ed.doc.h as f32);
            let k = if w.max(h) <= 64.0 { 2.0 } else { 1.0 };
            let fit = (140.0 / (w * k)).min(140.0 / (h * k)).min(1.0);
            let size = Vec2::new(w, h) * k * fit;
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            checker(ui.painter(), r, 4.0);
            ui.painter().image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
    });
}

/// The tool bar on the right, as Aseprite's: one button for each group of tools (right click
/// for the others in it).
pub(super) fn tool_bar(ui: &mut egui::Ui, kit: &mut Kit) {
    egui::ScrollArea::vertical().id_salt("pixel tool bar").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (g, group) in GROUPS.iter().enumerate() {
            let t = if group.contains(&kit.tool) { kit.tool } else { kit.shown[g] };
            let on = group.contains(&kit.tool);
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            let vis = ui.style().interact_selectable(&resp, on);
            if on || resp.hovered() {
                ui.painter().rect_filled(r, 3.0, if on { ui.visuals().selection.bg_fill } else { vis.weak_bg_fill });
            }
            tool_icon(ui.painter(), r.shrink(7.0), t, vis.text_color(), kit.filled);
            if group.len() > 1 {
                let c = r.right_bottom() - Vec2::new(4.0, 4.0);
                ui.painter().add(egui::Shape::convex_polygon(vec![c, c - Vec2::new(5.0, 0.0), c - Vec2::new(0.0, 5.0)], vis.text_color(), Stroke::NONE));
            }
            let name = TOOLS.iter().find(|x| x.0 == t).map(|x| (x.1, x.2, x.3)).unwrap_or(("", "", ""));
            let resp = resp.tip(format!("{}\n{}{}", crate::shortcuts::tip(name.0, name.2), name.1, if group.len() > 1 { "\nRight click: the other tools here" } else { "" }));
            if resp.clicked() {
                pick(kit, t);
            }
            if group.len() > 1 {
                resp.context_menu(|ui| {
                    for t in group.iter() {
                        let (_, name, _, id) = TOOLS.iter().find(|x| x.0 == *t).copied().unwrap_or((*t, "", "", ""));
                        if ui.add(egui::Button::new(name).shortcut_text(crate::shortcuts::label(id)).selected(kit.tool == *t)).clicked() {
                            pick(kit, *t);
                            ui.close();
                        }
                    }
                });
            }
        }
    });
}

/// A tool's picture, drawn in lines (in the spirit of Aseprite's).
pub(super) fn tool_icon(p: &egui::Painter, r: Rect, t: Tool, c: Color32, filled: bool) {
    let s = Stroke::new(1.5, c);
    let at = |x: f32, y: f32| r.min + Vec2::new(x, y) * r.width() / 16.0;
    let dashed = |p: &egui::Painter, pts: &[Pos2]| {
        p.add(egui::Shape::dashed_line(pts, Stroke::new(1.5, c), 2.5, 2.0));
    };
    match t {
        Tool::Marquee => dashed(p, &[at(1.0, 2.0), at(15.0, 2.0), at(15.0, 14.0), at(1.0, 14.0), at(1.0, 2.0)]),
        Tool::EllipseMarquee => {
            let pts: Vec<Pos2> = (0..=24).map(|k| {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                at(8.0 + 7.0 * a.cos(), 8.0 + 6.0 * a.sin())
            }).collect();
            dashed(p, &pts);
        }
        Tool::Lasso => {
            let pts: Vec<Pos2> = (0..=20).map(|k| {
                let a = k as f32 / 20.0 * std::f32::consts::TAU;
                at(8.0 + 6.5 * a.cos(), 6.5 + 4.5 * a.sin())
            }).collect();
            p.add(egui::Shape::line(pts, s));
            p.line_segment([at(5.0, 10.5), at(3.0, 15.0)], s);
        }
        Tool::Wand => {
            p.line_segment([at(2.0, 15.0), at(10.0, 7.0)], Stroke::new(2.5, c));
            for (a, b) in [((12.0, 1.0), (12.0, 7.0)), ((9.0, 4.0), (15.0, 4.0)), ((10.0, 2.0), (14.0, 6.0)), ((14.0, 2.0), (10.0, 6.0))] {
                p.line_segment([at(a.0, a.1), at(b.0, b.1)], Stroke::new(1.0, c));
            }
        }
        Tool::Pencil => {
            p.line_segment([at(4.0, 12.0), at(13.0, 3.0)], Stroke::new(3.5, c));
            p.add(egui::Shape::convex_polygon(vec![at(2.0, 14.0), at(3.0, 10.5), at(5.5, 13.0)], c, Stroke::NONE));
        }
        Tool::Spray => {
            p.rect_stroke(Rect::from_min_max(at(2.0, 7.0), at(8.0, 15.0)), 1.0, s, egui::StrokeKind::Middle);
            p.line_segment([at(4.0, 7.0), at(4.0, 4.5)], s);
            for (x, y) in [(11.0, 3.0), (14.0, 5.0), (12.0, 7.0), (15.0, 2.0), (14.5, 8.5)] {
                p.circle_filled(at(x, y), 1.0, c);
            }
        }
        Tool::Eraser => {
            let body = vec![at(1.5, 10.0), at(7.5, 4.0), at(14.5, 11.0), at(8.5, 15.0)];
            p.add(egui::Shape::convex_polygon(vec![at(1.5, 10.0), at(4.5, 7.0), at(11.5, 13.0), at(8.5, 15.0)], c, Stroke::NONE));
            p.add(egui::Shape::closed_line(body, s));
        }
        Tool::Picker => {
            p.line_segment([at(2.5, 13.5), at(10.0, 6.0)], Stroke::new(2.0, c));
            p.circle_filled(at(12.0, 4.0), 3.0, c);
            p.line_segment([at(8.0, 3.0), at(13.0, 8.0)], Stroke::new(1.5, c));
        }
        Tool::Zoom => {
            p.circle_stroke(at(6.5, 6.5), r.width() / 16.0 * 4.5, s);
            p.line_segment([at(10.0, 10.0), at(15.0, 15.0)], Stroke::new(2.5, c));
        }
        Tool::Hand => {
            for (k, top) in [3.5f32, 2.0, 2.5, 4.0].iter().enumerate() {
                let x = 4.5 + k as f32 * 2.6;
                p.line_segment([at(x, *top), at(x, 9.0)], Stroke::new(2.0, c));
            }
            p.rect_filled(Rect::from_min_max(at(3.5, 8.0), at(13.5, 14.0)), 3.0, c);
            p.line_segment([at(3.5, 11.0), at(1.5, 8.0)], Stroke::new(2.0, c));
        }
        Tool::Move => {
            p.line_segment([at(8.0, 1.0), at(8.0, 15.0)], s);
            p.line_segment([at(1.0, 8.0), at(15.0, 8.0)], s);
            for (tip, a, b) in [((8.0, 1.0), (6.0, 3.5), (10.0, 3.5)), ((8.0, 15.0), (6.0, 12.5), (10.0, 12.5)), ((1.0, 8.0), (3.5, 6.0), (3.5, 10.0)), ((15.0, 8.0), (12.5, 6.0), (12.5, 10.0))] {
                p.add(egui::Shape::convex_polygon(vec![at(tip.0, tip.1), at(a.0, a.1), at(b.0, b.1)], c, Stroke::NONE));
            }
        }
        Tool::Fill => {
            p.add(egui::Shape::closed_line(vec![at(2.0, 7.0), at(7.0, 2.0), at(13.0, 8.0), at(8.0, 13.0)], s));
            p.add(egui::Shape::convex_polygon(vec![at(2.0, 7.0), at(13.0, 8.0), at(8.0, 13.0)], c, Stroke::NONE));
            p.circle_filled(at(14.0, 12.5), 1.6, c);
        }
        Tool::Gradient => {
            for k in 0..6 {
                let x = 2.0 + k as f32 * 2.0;
                p.rect_filled(Rect::from_min_max(at(x, 3.0), at(x + 2.0, 13.0)), 0.0, theme::alpha(c, (40 + k * 43) as u8));
            }
            p.rect_stroke(Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0)), 0.0, Stroke::new(1.0, c), egui::StrokeKind::Middle);
        }
        Tool::Line => {
            p.line_segment([at(2.0, 14.0), at(14.0, 2.0)], Stroke::new(2.0, c));
        }
        Tool::Rect => {
            let b = Rect::from_min_max(at(2.0, 3.0), at(14.0, 13.0));
            if filled {
                p.rect_filled(b, 0.0, c);
            } else {
                p.rect_stroke(b, 0.0, s, egui::StrokeKind::Middle);
            }
        }
        Tool::Ellipse => {
            let rad = r.width() / 16.0 * 6.0;
            if filled {
                p.circle_filled(at(8.0, 8.0), rad, c);
            } else {
                p.circle_stroke(at(8.0, 8.0), rad, s);
            }
        }
        Tool::PolyLasso => dashed(p, &[at(2.0, 4.0), at(10.0, 2.0), at(14.0, 9.0), at(7.0, 14.0), at(3.0, 10.0), at(2.0, 4.0)]),
        Tool::Curve => {
            let pts: Vec<Pos2> = (0..=16).map(|k| {
                let t = k as f32 / 16.0;
                let u = 1.0 - t;
                at(u * u * 2.0 + 2.0 * u * t * 3.0 + t * t * 14.0, u * u * 14.0 + 2.0 * u * t * 1.0 + t * t * 4.0)
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0, c)));
        }
        Tool::Polygon => {
            p.add(egui::Shape::closed_line(vec![at(3.0, 3.0), at(13.0, 5.0), at(11.0, 14.0), at(2.0, 11.0)], s));
            for q in [at(3.0, 3.0), at(13.0, 5.0), at(11.0, 14.0), at(2.0, 11.0)] {
                p.rect_filled(Rect::from_center_size(q, Vec2::splat(r.width() / 16.0 * 2.5)), 0.0, c);
            }
        }
        Tool::Blur => {
            p.circle_filled(at(8.0, 10.0), r.width() / 16.0 * 4.5, c);
            p.add(egui::Shape::convex_polygon(vec![at(8.0, 1.0), at(12.0, 8.0), at(4.0, 8.0)], c, Stroke::NONE));
        }
        Tool::Jumble => {
            for (x, y) in [(2.0, 2.0), (9.0, 3.0), (5.0, 7.0), (12.0, 9.0), (3.0, 12.0), (9.0, 12.0)] {
                p.rect_filled(Rect::from_min_size(at(x, y), Vec2::splat(r.width() / 16.0 * 3.0)), 0.0, c);
            }
        }
        Tool::Text => {
            p.line_segment([at(2.5, 3.0), at(13.5, 3.0)], Stroke::new(2.5, c));
            p.line_segment([at(8.0, 3.0), at(8.0, 14.0)], Stroke::new(2.5, c));
        }
        Tool::Contour => {
            let pts = vec![at(3.0, 4.0), at(9.0, 2.0), at(14.0, 6.0), at(11.0, 10.0), at(13.0, 14.0), at(5.0, 13.0), at(2.0, 9.0)];
            p.add(egui::Shape::closed_line(pts, s));
        }
        Tool::Slice => {
            // A box with a knife across it.
            p.rect_stroke(Rect::from_min_max(at(1.5, 5.0), at(11.0, 14.5)), 0.0, s, egui::StrokeKind::Middle);
            p.add(egui::Shape::convex_polygon(vec![at(7.0, 9.0), at(14.5, 1.5), at(15.0, 4.0), at(9.0, 10.0)], c, Stroke::NONE));
        }
    }
}

/// Aseprite's status bar: the tool, where the mouse is, the selection, the frame and the zoom.
pub(super) fn status_bar(ui: &mut egui::Ui, kit: &Kit, ed: &Ed) {
    ui.horizontal(|ui| {
        let dim = |t: String| RichText::new(t).small().color(theme::text_dim());
        ui.label(dim(kit.tool.name().to_string()));
        if let Some((x, y)) = ed.hover {
            ui.label(dim(format!("Pos {} {}", x, y)));
        }
        if let Some((_, _, w, h)) = ed.sel {
            ui.label(dim(format!("Selection {}×{}", w, h)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(dim(format!("{}%", (ed.zoom * 100.0).round())));
            ui.label(dim(format!("Frame {} of {}", ed.frame + 1, ed.doc.frames())));
            ui.label(dim(format!("{}×{}", ed.doc.w, ed.doc.h)));
        });
    });
}

pub(super) fn n_name(st: &EditorState, id: gex_core::ObjectId) -> String {
    st.tree.objects.get(id).map(|n| n.name.clone()).unwrap_or_default()
}
