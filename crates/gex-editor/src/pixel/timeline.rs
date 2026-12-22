//! The timeline under the canvas: frames, layers and tags.

use super::*;

pub(super) fn play_range(ed: &Ed) -> (usize, usize) {
    // A tag the current frame is in plays alone; otherwise every frame.
    ed.doc
        .tags
        .iter()
        .find(|t| ed.frame >= t.from.min(t.to) && ed.frame <= t.to.max(t.from))
        .map(|t| (t.from.min(t.to), t.to.max(t.from).min(ed.doc.frames() - 1)))
        .unwrap_or((0, ed.doc.frames() - 1))
}

pub(super) fn timeline_ui(ui: &mut egui::Ui, ed: &mut Ed) {
    let frames = ed.doc.frames();
    ui.horizontal(|ui| {
        let playing = ed.playing.is_some();
        if ui.button(if playing { "■ Stop" } else { "▶ Play" }).tip("Plays the frames, or the tag the current frame is in (Enter)").clicked() {
            ed.playing = if playing { None } else { Some(ui.input(|i| i.time)) };
        }
        let r = ui.add(egui::DragValue::new(&mut ed.doc.fps).range(0.5..=60.0).speed(0.1).suffix(" fps")).tip("Frames a second (every frame the same; written to the picture's sprite settings, or into an Aseprite file)");
        if r.changed() {
            ed.doc.durations.clear();
        }
        if r.changed() {
            ed.version += 1;
        }
        // Written when the drag or typing ends, not on every step.
        if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus()) {
            ed.touched();
        }
        ui.separator();
        if ui.button("+ Frame").tip("A new empty frame after this one").clicked() {
            ed.checkpoint();
            let blank: Vec<Vec<u8>> = ed.doc.layers.iter().map(|_| ed.doc.blank()).collect();
            ed.doc.insert_frame(ed.frame + 1, blank, None);
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.button("Copy frame").tip("A copy of this frame after it").clicked() {
            ed.checkpoint();
            let c = ed.doc.cels[ed.frame].clone();
            ed.doc.insert_frame(ed.frame + 1, c, Some(ed.frame));
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(frames > 1, egui::Button::new("Delete frame")).clicked() {
            ed.checkpoint();
            ed.doc.remove_frame(ed.frame);
            ed.fix_indexes();
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(ed.frame > 0, egui::Button::new("◀")).tip("Moves this frame earlier").clicked() {
            ed.checkpoint();
            ed.doc.swap_frames(ed.frame, ed.frame - 1);
            ed.frame -= 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        if ui.add_enabled(ed.frame + 1 < frames, egui::Button::new("▶")).tip("Moves this frame later").clicked() {
            ed.checkpoint();
            ed.doc.swap_frames(ed.frame, ed.frame + 1);
            ed.frame += 1;
            ed.range_end = ed.frame;
            ed.touched();
        }
        ui.separator();
        let (a, b) = (ed.frame.min(ed.range_end), ed.frame.max(ed.range_end));
        if ui.button("+ Tag").tip(format!("Names frames {}-{} as an animation (Shift+click frame numbers to pick several)", a, b)).clicked() {
            ed.checkpoint();
            let n = ed.doc.tags.len() + 1;
            ed.doc.tags.push(Tag { name: format!("anim{}", n), from: a, to: b, order: Vec::new() });
            ed.tag_edit = Some((ed.doc.tags.len() - 1, format!("anim{}", n)));
            ed.touched();
        }
    });
    ui.horizontal(|ui| {
        if ui.button("+ Layer").clicked() {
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
        if ui.button("Copy layer").clicked() {
            ed.checkpoint();
            let mut l = ed.doc.layers[ed.layer].clone();
            l.name = format!("{} copy", l.name);
            ed.doc.layers.insert(ed.layer + 1, l);
            for row in &mut ed.doc.cels {
                let c = row[ed.layer].clone();
                row.insert(ed.layer + 1, c);
            }
            ed.layer += 1;
            ed.touched();
        }
        let many = ed.doc.layers.len() > 1;
        if ui.add_enabled(many, egui::Button::new("Delete layer")).clicked() {
            ed.checkpoint();
            ed.doc.layers.remove(ed.layer);
            for row in &mut ed.doc.cels {
                row.remove(ed.layer);
            }
            ed.fix_indexes();
            ed.touched();
        }
        if ui.add_enabled(ed.layer + 1 < ed.doc.layers.len(), egui::Button::new("Up")).tip("Moves the layer up (in front)").clicked() {
            ed.checkpoint();
            ed.doc.layers.swap(ed.layer, ed.layer + 1);
            for row in &mut ed.doc.cels {
                row.swap(ed.layer, ed.layer + 1);
            }
            ed.layer += 1;
            ed.touched();
        }
        if ui.add_enabled(ed.layer > 0, egui::Button::new("Down")).tip("Moves the layer down (behind)").clicked() {
            ed.checkpoint();
            ed.doc.layers.swap(ed.layer, ed.layer - 1);
            for row in &mut ed.doc.cels {
                row.swap(ed.layer, ed.layer - 1);
            }
            ed.layer -= 1;
            ed.touched();
        }
        if ui.add_enabled(ed.layer > 0, egui::Button::new("Merge down")).tip("Puts this layer onto the one below, in every frame").clicked() {
            ed.checkpoint();
            let (l, op) = (ed.layer, ed.doc.layers[ed.layer].opacity);
            for row in &mut ed.doc.cels {
                let top = row.remove(l);
                for (d, s) in row[l - 1].as_chunks_mut::<4>().0.iter_mut().zip(top.as_chunks::<4>().0.iter()) {
                    let a = s[3] as u32 * op as u32 / 255;
                    if a > 0 {
                        blend(d, [s[0], s[1], s[2], a as u8]);
                    }
                }
            }
            ed.doc.layers.remove(l);
            ed.layer = l - 1;
            ed.touched();
        }
        let r = ui.add(egui::Slider::new(&mut ed.doc.layers[ed.layer].opacity, 0..=255).text("opacity")).tip("How see-through this layer is");
        if r.changed() {
            ed.version += 1;
        }
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            ed.touched();
        }
    });
    // Tags, frame numbers, then a row of cels for each layer (the top layer first). (Counted
    // again: the buttons above may have added or deleted a frame.)
    let frames = ed.doc.frames();
    egui::ScrollArea::both().id_salt("pixel timeline").auto_shrink([false, false]).show(ui, |ui| {
        let cell = 22.0;
        let name_w = 150.0;
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        let (row, _) = ui.allocate_exact_size(Vec2::new(name_w + frames as f32 * (cell + 2.0), 16.0), Sense::hover());
        let p = ui.painter().clone();
        let mut edit_tag = None;
        for (i, t) in ed.doc.tags.iter().enumerate() {
            let (a, b) = (t.from.min(t.to), t.to.max(t.from));
            let r = Rect::from_min_max(Pos2::new(row.min.x + name_w + a as f32 * (cell + 2.0), row.min.y), Pos2::new(row.min.x + name_w + (b + 1) as f32 * (cell + 2.0) - 2.0, row.max.y));
            let hue = [theme::purple(), theme::cyan(), theme::orange(), theme::green(), theme::pink(), theme::yellow()][i % 6];
            p.rect_filled(r, 3.0, theme::alpha(hue, 120));
            p.text(r.left_center() + Vec2::new(3.0, 0.0), egui::Align2::LEFT_CENTER, &t.name, egui::FontId::proportional(11.0), theme::text());
            let resp = ui.interact(r, ui.id().with(("tag", i)), Sense::click()).tip("A tag: an animation of these frames. Double-click to rename, right-click to delete");
            if resp.double_clicked() {
                edit_tag = Some((i, t.name.clone()));
            }
            if resp.clicked() {
                ed.frame = a;
                ed.range_end = b;
            }
            resp.context_menu(|ui| {
                if ui.button("Rename").clicked() {
                    edit_tag = Some((i, ed.doc.tags[i].name.clone()));
                    ui.close();
                }
                if ui.button("Delete tag").clicked() {
                    edit_tag = Some((usize::MAX - i, String::new()));
                    ui.close();
                }
            });
        }
        match edit_tag {
            Some((i, _)) if i > usize::MAX / 2 => {
                ed.checkpoint();
                ed.doc.tags.remove(usize::MAX - i);
                ed.touched();
            }
            Some(e) => ed.tag_edit = Some(e),
            None => {}
        }
        if let Some((i, name)) = &mut ed.tag_edit {
            let mut done = false;
            ui.horizontal(|ui| {
                ui.label("Tag name");
                let r = ui.add(egui::TextEdit::singleline(name).desired_width(140.0));
                focus_once(ui, &r);
                done = r.lost_focus() || ui.button("OK").clicked();
            });
            if done {
                let (i, name) = (*i, name.trim().replace([' ', ';', '=', ','], "_"));
                if let Some(t) = ed.doc.tags.get_mut(i) {
                    if !name.is_empty() && t.name != name {
                        t.name = name;
                    }
                }
                ed.tag_edit = None;
                ed.touched();
            }
        }
        ui.horizontal(|ui| {
            ui.add_space(name_w - 2.0);
            let (a, b) = (ed.frame.min(ed.range_end), ed.frame.max(ed.range_end));
            for f in 0..frames {
                let on = f >= a && f <= b;
                let r = ui.add_sized([cell, 16.0], egui::Button::selectable(on, RichText::new(f.to_string()).small()));
                if r.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        ed.range_end = f;
                    } else {
                        ed.frame = f;
                        ed.range_end = f;
                        ed.playing = None;
                    }
                }
            }
        });
        let mut rename_done = None;
        for l in (0..ed.doc.layers.len()).rev() {
            ui.horizontal(|ui| {
                let mut vis = ed.doc.layers[l].visible;
                if ui.checkbox(&mut vis, "").tip("Shown").changed() {
                    ed.doc.layers[l].visible = vis;
                    ed.touched();
                }
                let w = name_w - 30.0;
                if let Some((rl, name)) = &mut ed.renaming {
                    if *rl == l {
                        let r = ui.add_sized([w, 18.0], egui::TextEdit::singleline(name));
                        focus_once(ui, &r);
                        if r.lost_focus() {
                            rename_done = Some((l, name.clone()));
                        }
                    }
                }
                if ed.renaming.as_ref().is_none_or(|(rl, _)| *rl != l) {
                    let r = ui.add_sized([w, 18.0], egui::Button::selectable(l == ed.layer, &ed.doc.layers[l].name)).tip("Double-click to rename");
                    if r.clicked() {
                        ed.layer = l;
                    }
                    if r.double_clicked() {
                        ed.renaming = Some((l, ed.doc.layers[l].name.clone()));
                    }
                }
                for f in 0..frames {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                    let here = f == ed.frame && l == ed.layer;
                    let p = ui.painter();
                    let fill = if here { theme::accent_dim() } else if f == ed.frame || l == ed.layer { theme::alpha(theme::gray(), 70) } else { theme::alpha(theme::gray(), 35) };
                    p.rect_filled(rect, 2.0, fill);
                    if ed.doc.cels[f][l].iter().skip(3).step_by(4).any(|a| *a > 0) {
                        p.circle_filled(rect.center(), 3.5, theme::text());
                    } else {
                        p.circle_stroke(rect.center(), 3.0, Stroke::new(1.0, theme::text_dim()));
                    }
                    if r.clicked() {
                        ed.frame = f;
                        ed.layer = l;
                        ed.range_end = f;
                        ed.playing = None;
                    }
                }
            });
        }
        if let Some((l, name)) = rename_done {
            let name = name.trim().to_string();
            if !name.is_empty() && ed.doc.layers[l].name != name {
                ed.checkpoint();
                ed.doc.layers[l].name = name;
                ed.touched();
            }
            ed.renaming = None;
        }
    });
}

/// A name box takes the keys when it first shows (and lets go on Enter, unlike asking for
/// them every frame).
pub(super) fn focus_once(ui: &egui::Ui, r: &egui::Response) {
    let asked = r.id.with("asked focus");
    if !ui.data(|d| d.get_temp::<bool>(asked).unwrap_or(false)) {
        r.request_focus();
        ui.data_mut(|d| d.insert_temp(asked, true));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<bool>(asked));
    }
}

/// Tags after a frame put in (+1) or taken out (-1) at `at` move with their frames.
pub(super) fn shift_tags(tags: &mut [Tag], at: usize, by: i32) {
    for t in tags {
        let mv = |v: &mut usize| {
            if *v >= at {
                *v = (*v as i64 + by as i64).max(0) as usize;
            }
        };
        mv(&mut t.from);
        mv(&mut t.to);
    }
}
