//! Properties of a TileMap2D: the tileset to paint with, and setting up its autotile types.

use crate::docs::Tip as _;
use eframe::egui::{self, Color32, RichText};
use gex_core::autotile::{self, Terrain, Terrains, Touch};
use gex_core::{ObjectId, Variant};

use crate::state::EditorState;
use crate::theme;

/// What the next click on the tileset gives a tile to.
#[derive(Clone, Debug, PartialEq)]
pub struct TileCase {
    /// The type, by name, and whose edge (another type's name) when it's the tiles for that.
    pub terrain: String,
    pub other: Option<String>,
    /// The case. None: all of them, from a block of tiles.
    pub mask: Option<u8>,
}

/// Changes a map's autotile setup, and its cells with it, in one undo step.
fn set_types(st: &mut EditorState, id: ObjectId, mode: &str, all: &Terrains, renamed: Option<(&str, &str)>) {
    let n = &st.tree.objects[id];
    let old = Terrains::of_object(n);
    let text = all.to_text();
    let new = Terrains::of(mode, &text);
    let mut grid = gex_core::tiles::parse(n.text("tiles"));
    let before = grid.clone();
    new.retile_all(&mut grid, &old, renamed);
    if n.text("autotile") == mode && n.text("terrains") == text && grid == before {
        return;
    }
    st.will_change(&format!("autotile {:?}", id));
    let props = &mut st.tree.objects[id].props;
    props.insert("autotile".into(), Variant::Text(mode.into()));
    props.insert("terrains".into(), Variant::Text(text));
    if grid != before {
        props.insert("tiles".into(), Variant::Text(grid.to_text()));
    }
}

/// Turns autotiling off, to simple or to complex. The first time, there's a type to set up.
pub fn set_autotile(st: &mut EditorState, id: ObjectId, mode: &str) {
    let mut all = Terrains::parse(st.tree.objects[id].text("terrains"));
    if mode != "off" && all.0.is_empty() {
        all.0.push(Terrain { name: "ground".into(), ..Default::default() });
    }
    if mode == "off" {
        st.tile_type = None;
    } else {
        st.tile_type = all.0.first().map(|t| t.name.clone());
        st.tile_brush = Some(all.0.first().and_then(|t| t.icon()).unwrap_or(0));
    }
    st.tile_case = None;
    set_types(st, id, mode, &all, None);
}

/// The case in words.
fn case_words(mask: u8, eight: bool) -> String {
    let list = |names: [(u8, &str); 4]| names.iter().filter(|(b, _)| mask & b != 0).map(|(_, n)| *n).collect::<Vec<_>>().join(", ");
    let sides = list([(1, "above"), (2, "right"), (4, "below"), (8, "left")]);
    if sides.is_empty() {
        return "On its own".into();
    }
    if mask == if eight { 255 } else { 15 } {
        return "All around it: the middle".into();
    }
    let corners = list([(16, "above right"), (32, "below right"), (64, "below left"), (128, "above left")]);
    if eight && !corners.is_empty() {
        format!("Goes on {}\nCorners: {}", sides, corners)
    } else {
        format!("Goes on {}", sides)
    }
}

/// The case as a picture: the cell in the middle, and where it goes on.
fn case_picture(p: &egui::Painter, rect: egui::Rect, mask: u8, eight: bool) {
    let r = rect.shrink(rect.width() * 0.12);
    let s = r.width() / 3.0;
    let cell = |c: i32, row: i32, color: Color32| {
        p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(c as f32 * s, row as f32 * s), egui::vec2(s, s)), 0.0, color);
    };
    let on = theme::text_dim();
    cell(1, 1, on);
    let full = if eight { mask } else { autotile::tidy_mask(mask | 240, true) };
    for (c, row, bit) in autotile::AROUND {
        if full & bit != 0 {
            cell(c + 1, row + 1, on.gamma_multiply(0.55));
        }
    }
}

/// The tileset picture, cut in tiles.
struct Sheet {
    tex: egui::TextureId,
    size: egui::Vec2,
    tile: egui::Vec2,
    cols: i32,
    rows: i32,
}

impl Sheet {
    fn of(ctx: &egui::Context, st: &mut EditorState, id: ObjectId) -> Option<Sheet> {
        let n = &st.tree.objects[id];
        let path = n.text("tileset").to_string();
        let tile = egui::vec2(n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
        if path.is_empty() {
            return None;
        }
        let tex = st.ui_texture(ctx, &path);
        let size = tex.size_vec2();
        Some(Sheet { tex: tex.id(), size, tile, cols: (size.x / tile.x).floor().max(1.0) as i32, rows: (size.y / tile.y).floor().max(1.0) as i32 })
    }

    /// Where a tile is in the picture (0 to 1).
    fn uv(&self, tile: i32) -> egui::Rect {
        let at = egui::vec2((tile % self.cols) as f32 * self.tile.x, (tile / self.cols) as f32 * self.tile.y);
        egui::Rect::from_min_size((at / self.size).to_pos2(), self.tile / self.size)
    }
}

/// Picking a tile (or an autotile type) to paint with, from the TileMap2D's tileset image.
pub(crate) fn tile_palette(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId) {
    let row = ui.horizontal(|ui| {
        let doc = gex_core::props::info(gex_core::ObjectKind::TileMap2D, "autotile").doc;
        ui.label("Autotile").tip(format!("{}\n\nIn scripts: self.autotile", doc));
        let now = st.tree.objects[id].text("autotile").to_string();
        for (mode, label, tip) in [
            ("off", "Off", "Every tile is the one you paint"),
            ("simple", "Simple", "One type of tile, which looks at its 4 sides"),
            ("complex", "Complex", "Several types (walls, grass, sand...), each looking at 4 or 8 sides, and at each other"),
        ] {
            let on = now == mode || (mode == "off" && !matches!(now.as_str(), "simple" | "complex"));
            if ui.selectable_label(on, label).tip(tip).clicked() && !on {
                set_autotile(st, id, mode);
            }
        }
        if super::reset_button(ui, st, id, "autotile") {
            st.reset_to_blueprint(id, "autotile");
        }
    });
    crate::docs::mark(ui, row.response.rect, "prop:TileMap2D.autotile");
    let types = Terrains::of_object(&st.tree.objects[id]);
    ui.horizontal(|ui| {
        let painting = st.tile_brush.is_some();
        if ui.selectable_label(painting, "Paint tiles").tip("LMB paints in the blueprint view, Shift+LMB erases").clicked() {
            st.tile_brush = if painting { None } else { Some(0) };
            st.tile_type = types.0.first().filter(|_| !painting).map(|t| t.name.clone());
        }
        if ui.selectable_label(st.tile_brush == Some(-1), "Eraser").clicked() {
            st.tile_brush = Some(-1);
            st.tile_type = None;
        }
    });
    if st.tile_brush.is_some() {
        use crate::state::TileTool;
        ui.horizontal(|ui| {
            for (tool, name, tip) in [
                (TileTool::Pen, "Pen", "Paints the cells the pointer goes over"),
                (TileTool::Box, "Box", "Drag a rectangle: every cell in it"),
                (TileTool::Fill, "Fill", if types.0.is_empty() { "Click: the joined cells holding the same tile" } else { "Click: the joined cells of the same type (or holding the same tile)" }),
                (TileTool::Pick, "Pick", "Click a tile in the view to paint with it (Alt+click does this with any tool)"),
            ] {
                if ui.selectable_label(st.tile_tool == tool, name).tip(tip).clicked() {
                    st.tile_tool = tool;
                }
            }
        });
    }
    let sheet = Sheet::of(ui.ctx(), st, id);
    if !types.0.is_empty() {
        types_row(ui, st, id, &types, sheet.as_ref());
    }
    let Some(sheet) = sheet else {
        ui.label(RichText::new("Set a tileset image to pick tiles from.").color(theme::text_dim()));
        return;
    };
    let (size, tw, th, cols, rows) = (sheet.size, sheet.tile.x, sheet.tile.y, sheet.cols, sheet.rows);
    let scale = (ui.available_width() / size.x).clamp(0.25, 3.0);
    let (rect, resp) = ui.allocate_exact_size(size * scale, egui::Sense::click());
    ui.painter().image(sheet.tex, rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    for c in 0..=cols {
        let x = rect.min.x + c as f32 * tw * scale;
        ui.painter().line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.min.y + rows as f32 * th * scale)], egui::Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    for r in 0..=rows {
        let y = rect.min.y + r as f32 * th * scale;
        ui.painter().line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.min.x + cols as f32 * tw * scale, y)], egui::Stroke::new(1.0, Color32::from_black_alpha(120)));
    }
    let outline = |c: i32, r: i32, w: i32, h: i32| {
        let r0 = egui::Rect::from_min_size(rect.min + egui::vec2(c as f32 * tw, r as f32 * th) * scale, egui::vec2(w as f32 * tw, h as f32 * th) * scale);
        ui.painter().rect_stroke(r0.intersect(rect), 0.0, egui::Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
    };
    let cell = |p: egui::Pos2| {
        let local = (p - rect.min) / scale;
        let (c, r) = ((local.x / tw).floor() as i32, (local.y / th).floor() as i32);
        (c >= 0 && r >= 0 && c < cols && r < rows).then_some((c, r))
    };
    let hovered = resp.hover_pos().and_then(cell);
    let clicked = resp.interact_pointer_pos().filter(|_| resp.clicked()).and_then(cell);
    // Setting up a type: the click gives it the tile (or the block of tiles).
    let case = st.tile_case.clone().and_then(|c| types.find(&c.terrain).map(|i| (c, i)));
    if let Some((case, i)) = case {
        let eight = types.0[i].eight;
        if let Some((c, r)) = hovered {
            match case.mask {
                Some(_) => outline(c, r, 1, 1),
                None => outline(c, r, if eight { 12 } else { 4 }, 4),
            }
        }
        if let Some((c, r)) = clicked {
            give_tiles(st, id, &case, i, eight, (c, r), (cols, rows));
        }
        return;
    }
    if let Some(b) = st.tile_brush.filter(|b| *b >= 0 && st.tile_type.is_none()) {
        outline(b % cols, b / cols, 1, 1);
    }
    if let Some((c, r)) = clicked {
        st.tile_brush = Some(r * cols + c);
        st.tile_type = None;
    }
    if st.tile_type.is_none() {
        ui.label(RichText::new(format!("tile {}", st.tile_brush.unwrap_or(-1))).small().color(theme::text_dim()));
    }
}

/// A click on the tileset while a case waits for a tile: gives it, and goes on to the next case
/// that has none.
fn give_tiles(st: &mut EditorState, id: ObjectId, case: &TileCase, terrain: usize, eight: bool, (c, r): (i32, i32), (cols, rows): (i32, i32)) {
    let mode = st.tree.objects[id].text("autotile").to_string();
    let mut all = Terrains::parse(st.tree.objects[id].text("terrains"));
    let other = case.other.as_deref();
    let (layout, across): (&[i16], i32) = if eight { (&autotile::SIDES_8, 12) } else { (&autotile::SIDES_4, 4) };
    match case.mask {
        Some(m) => all.assign(terrain, other, m, !eight, r * cols + c),
        None => {
            for (i, m) in layout.iter().enumerate().filter(|(_, m)| **m >= 0) {
                let (x, y) = (c + i as i32 % across, r + i as i32 / across);
                if x < cols && y < rows {
                    all.assign(terrain, other, *m as u8, !eight, y * cols + x);
                }
            }
        }
    }
    set_types(st, id, &mode, &all, None);
    let now = Terrains::of_object(&st.tree.objects[id]);
    let empty = |m: &i16| *m >= 0 && now.cases(terrain, other).is_none_or(|c| !c.contains_key(&(*m as u8)));
    let next = case.mask.and_then(|m| {
        let at = layout.iter().position(|l| *l == m as i16)? + 1;
        layout[at..].iter().chain(&layout[..at]).find(|m| empty(m)).map(|m| *m as u8)
    });
    st.tile_case = next.map(|m| TileCase { mask: Some(m), ..case.clone() });
    if st.tile_type.as_deref() == Some(case.terrain.as_str()) {
        st.tile_brush = st.tile_brush.map(|b| now.0.get(terrain).and_then(|t| t.icon()).unwrap_or(b));
    }
}

/// The types to paint with, and setting up the one picked.
fn types_row(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId, types: &Terrains, sheet: Option<&Sheet>) {
    let complex = st.tree.objects[id].text("autotile") == "complex";
    let mut picked: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        for t in &types.0 {
            let on = st.tile_brush.is_some() && st.tile_type.as_deref() == Some(t.name.as_str());
            let b = match (sheet, t.icon()) {
                (Some(s), Some(i)) => egui::Button::image_and_text(egui::Image::new((s.tex, egui::vec2(16.0, 16.0))).uv(s.uv(i)), &t.name),
                _ => egui::Button::new(&t.name),
            };
            if ui.add(b.selected(on)).tip("Paint with this type: its tiles pick themselves").clicked() {
                picked = Some(t.name.clone());
            }
        }
        if complex && ui.button("+ Type").tip("Another type of tile, like walls, grass or sand").clicked() {
            let mut all = Terrains::parse(st.tree.objects[id].text("terrains"));
            let name = (1..).map(|i| format!("type {}", i)).find(|n| all.find(n).is_none()).unwrap_or_default();
            let eight = all.0.last().is_some_and(|t| t.eight);
            all.0.push(Terrain { name: name.clone(), eight, ..Default::default() });
            set_types(st, id, "complex", &all, None);
            picked = Some(name);
        }
        if super::reset_button(ui, st, id, "terrains") {
            st.reset_to_blueprint(id, "terrains");
        }
    });
    if let Some(name) = picked {
        let now = Terrains::of_object(&st.tree.objects[id]);
        st.tile_brush = Some(now.find(&name).and_then(|i| now.0[i].icon()).unwrap_or(0));
        st.tile_type = Some(name);
        st.tile_case = None;
    }
    // (Set up: the type painted with, or the first.)
    let now = Terrains::of_object(&st.tree.objects[id]);
    let i = st.tile_type.as_deref().and_then(|t| now.find(t)).unwrap_or(0);
    let Some(t) = now.0.get(i) else { return };
    let head = egui::CollapsingHeader::new(format!("Set up {}", t.name)).id_salt(("autotile setup", id)).default_open(t.tiles.is_empty());
    let open = head.show(ui, |ui| type_setup(ui, st, id, &now, i, complex, sheet));
    // Closed: the tileset is for picking a tile to paint again.
    if open.body_returned.is_none() {
        st.tile_case = None;
    }
}

/// Setting up a type: its name, its sides, what it does against the others, a tile for each case.
fn type_setup(ui: &mut egui::Ui, st: &mut EditorState, id: ObjectId, types: &Terrains, i: usize, complex: bool, sheet: Option<&Sheet>) {
    let mode = if complex { "complex" } else { "simple" };
    let t = &types.0[i];
    let mut all = Terrains::parse(st.tree.objects[id].text("terrains"));
    if all.0.get(i).is_none_or(|a| a.name != t.name) {
        return;
    }
    let name_id = egui::Id::new(("autotile name", id, i));
    let mut renamed: Option<String> = None;
    let mut changed = false;
    let mut delete = false;
    ui.horizontal(|ui| {
        ui.label("Name");
        let mut name = ui.data(|d| d.get_temp::<String>(name_id)).unwrap_or_else(|| t.name.clone());
        let r = ui.add(egui::TextEdit::singleline(&mut name).id(name_id.with("box")).desired_width(110.0)).tip("What scripts and Solid tiles call it");
        if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(name_id, name));
        } else {
            if r.lost_focus() && autotile::clean_name(&name) != t.name {
                renamed = Some(autotile::clean_name(&name));
            }
            ui.data_mut(|d| d.remove::<String>(name_id));
        }
        if complex {
            let del = ui.add(egui::Button::image(crate::icons::image(ui.ctx(), "delete")).frame(false)).tip("Removes this type (cells painted with it keep their tiles)");
            delete = del.clicked();
        }
    });
    if complex {
        ui.horizontal(|ui| {
            ui.label("Looks at");
            for (eight, label, tip) in [(false, "4 sides", "Above, right, below and left: 16 tiles"), (true, "8 sides", "The corners too: 47 tiles, so inner corners have tiles of their own")] {
                if ui.selectable_label(t.eight == eight, label).tip(tip).clicked() && t.eight != eight {
                    all.0[i].eight = eight;
                    st.tile_case = None;
                    changed = true;
                }
            }
        });
        for o in types.0.iter().filter(|o| o.name != t.name) {
            ui.horizontal(|ui| {
                ui.label(format!("Touching {}", o.name));
                let now = t.touch.get(&o.name).cloned().unwrap_or_default();
                let says = |h: &Touch| match h {
                    Touch::Edge => "Edge",
                    Touch::Join => "No edge",
                    Touch::Tiles(_) => "Own tiles",
                };
                egui::ComboBox::from_id_salt(("touch", id, i, &o.name)).width(90.0).selected_text(says(&now)).show_ui(ui, |ui| {
                    for (h, tip) in [
                        (Touch::Edge, format!("{} ends there, as it does at empty cells", t.name)),
                        (Touch::Join, format!("{} goes on as if {} were {} too", t.name, o.name, t.name)),
                        (Touch::Tiles(Default::default()), format!("Tiles made for where {} meets {}", t.name, o.name)),
                    ] {
                        let same = says(&h) == says(&now);
                        if ui.selectable_label(same, says(&h)).tip(tip).clicked() && !same {
                            st.tile_case = None;
                            all.0[i].touch.insert(o.name.clone(), h);
                            changed = true;
                        }
                    }
                });
            });
        }
    }
    cases_ui(ui, st, "", None, t, &t.tiles, sheet, &mut all, i, &mut changed);
    for (o, h) in &t.touch {
        if let (Touch::Tiles(c), true) = (h, types.find(o).is_some()) {
            cases_ui(ui, st, &format!("Where it meets {}", o), Some(o), t, c, sheet, &mut all, i, &mut changed);
        }
    }
    if let Some(new) = renamed {
        let old = t.name.clone();
        if all.rename(i, &new) {
            set_types(st, id, mode, &all, Some((&old, &new)));
            st.tile_case = None;
            if st.tile_type.as_deref() == Some(old.as_str()) {
                st.tile_type = Some(new);
            }
        }
    } else if delete {
        all.remove(i);
        st.tile_case = None;
        st.tile_type = all.0.first().map(|t| t.name.clone());
        if all.0.is_empty() {
            all.0.push(Terrain { name: "ground".into(), ..Default::default() });
            st.tile_type = Some("ground".into());
        }
        set_types(st, id, mode, &all, None);
    } else if changed {
        set_types(st, id, mode, &all, None);
    }
}

/// The cases of a type, each with its tile (or its picture until it has one).
#[allow(clippy::too_many_arguments)]
fn cases_ui(ui: &mut egui::Ui, st: &mut EditorState, title: &str, other: Option<&str>, t: &Terrain, cases: &autotile::Cases, sheet: Option<&Sheet>, all: &mut Terrains, i: usize, changed: &mut bool) {
    if !title.is_empty() {
        ui.label(title);
    }
    let (layout, across): (&[i16], usize) = if t.eight { (&autotile::SIDES_8, 12) } else { (&autotile::SIDES_4, 4) };
    let gap = if t.eight { 2.0 } else { 4.0 };
    let side = ((ui.available_width() - gap * (across - 1) as f32) / across as f32).floor().clamp(14.0, 34.0);
    let waits = |st: &EditorState, mask: Option<u8>| st.tile_case.as_ref().is_some_and(|c| c.terrain == t.name && c.other.as_deref() == other && c.mask == mask);
    let case = |mask: Option<u8>| TileCase { terrain: t.name.clone(), other: other.map(String::from), mask };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(across as f32 * (side + gap) - gap, 4.0 * (side + gap) - gap), egui::Sense::hover());
    for (n, m) in layout.iter().enumerate().filter(|(_, m)| **m >= 0) {
        let mask = *m as u8;
        let r = egui::Rect::from_min_size(rect.min + egui::vec2((n % across) as f32, (n / across) as f32) * (side + gap), egui::vec2(side, side));
        let resp = ui.interact(r, ui.id().with(("case", other, n)), egui::Sense::click());
        let p = ui.painter();
        p.rect_filled(r, 0.0, ui.visuals().extreme_bg_color);
        let tile = cases.get(&mask).copied();
        match (sheet, tile) {
            (Some(s), Some(tile)) => {
                p.image(s.tex, r, s.uv(tile), Color32::WHITE);
            }
            _ => case_picture(p, r, mask, t.eight),
        }
        if waits(st, Some(mask)) || resp.hovered() {
            let w = if waits(st, Some(mask)) { 2.0 } else { 1.0 };
            p.rect_stroke(r, 0.0, egui::Stroke::new(w, theme::accent()), egui::StrokeKind::Outside);
        }
        let words = case_words(mask, t.eight);
        let resp = resp.on_hover_ui(|ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                case_picture(ui.painter(), r, mask, t.eight);
                ui.vertical(|ui| {
                    ui.label(&words);
                    let more = match tile {
                        Some(id) => format!("Tile {}. Click to change it, right-click to clear it.", id),
                        None => "No tile yet: the nearest case's is used. Click, then click its tile in the tileset.".into(),
                    };
                    ui.label(RichText::new(more).small().color(theme::text_dim()));
                });
            });
        });
        if resp.clicked() {
            st.tile_case = if waits(st, Some(mask)) { None } else { Some(case(Some(mask))) };
        }
        if resp.secondary_clicked() && tile.is_some() {
            all.clear(i, other, mask, !t.eight);
            *changed = true;
        }
    }
    ui.horizontal_wrapped(|ui| {
        let block = if t.eight { "12 across, 4 down" } else { "4 across, 4 down" };
        if ui.selectable_label(waits(st, None), "Fill from a block").tip(format!("For a tileset laid out like the pictures above ({}): click its top left tile and every case gets its tile", block)).clicked() {
            st.tile_case = if waits(st, None) { None } else { Some(case(None)) };
        }
        let hint = match &st.tile_case {
            Some(c) if c.terrain == t.name && c.other.as_deref() == other => match c.mask {
                None => "Click its top left tile".to_string(),
                Some(_) => "Click its tile below".to_string(),
            },
            _ => {
                let n = layout.iter().filter(|m| **m >= 0).count();
                format!("{} of {} tiles set", cases.len().min(n), n)
            }
        };
        ui.label(RichText::new(hint).small().color(theme::text_dim()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(name: &str) -> (std::path::PathBuf, EditorState, ObjectId) {
        let dir = std::env::temp_dir().join(format!("gex-autotile-{}-{}", name, std::process::id()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
        let root = st.tree.root;
        let map = st.tree.add(root, gex_core::object::Object::new("Map", gex_core::object::ObjectKind::TileMap2D));
        st.selected = Some(map);
        (dir, st, map)
    }

    /// Setting up a type from a block or a tile at a time, changing the setup and undoing it: the
    /// map's cells follow.
    #[test]
    fn setting_up_types_redoes_the_map() {
        let (dir, mut st, map) = editor("setup");
        let tiles = |st: &EditorState| st.tree.objects[map].text("tiles").to_string();
        // The whole 4 by 4 block: tile 0 is the case "goes on below".
        set_autotile(&mut st, map, "simple");
        assert_eq!(st.tile_type.as_deref(), Some("ground"));
        st.tree.objects[map].props.insert("tiles".into(), Variant::Text("10,10\n10,10".into()));
        let block = TileCase { terrain: "ground".into(), other: None, mask: None };
        give_tiles(&mut st, map, &block, 0, false, (0, 0), (8, 8));
        assert_eq!(tiles(&st), "1,3\n17,19", "a 2 by 2 square's corners");
        assert_eq!(st.tile_brush, Some(10), "the middle stands for the type");
        // One case at a time goes on to the next empty one.
        let mut all = Terrains::parse(st.tree.objects[map].text("terrains"));
        all.clear(0, None, 14, true);
        set_types(&mut st, map, "simple", &all, None);
        give_tiles(&mut st, map, &TileCase { mask: Some(6), ..block.clone() }, 0, false, (7, 7), (8, 8));
        assert_eq!(tiles(&st), "63,3\n17,19");
        assert_eq!(st.tile_case.as_ref().and_then(|c| c.mask), Some(14));
        // Undone in one step; off leaves the tiles alone.
        st.undo();
        assert_ne!(tiles(&st), "63,3\n17,19");
        let before = tiles(&st);
        set_autotile(&mut st, map, "off");
        assert_eq!((tiles(&st), st.tile_type.clone()), (before, None));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// The Tiles section draws in every mode, and the types' text isn't in the properties list.
    #[test]
    fn the_tiles_section_draws() {
        let (dir, mut st, map) = editor("draw");
        st.tree.objects[map].props.insert("tileset".into(), Variant::Res("res://assets/tiles.png".into()));
        let ctx = egui::Context::default();
        for mode in ["off", "simple", "complex"] {
            set_autotile(&mut st, map, mode);
            if mode == "complex" {
                let mut all = Terrains::parse(st.tree.objects[map].text("terrains"));
                all.0.push(Terrain { name: "sand".into(), eight: true, ..Default::default() });
                all.0[0].touch.insert("sand".into(), Touch::Tiles(Default::default()));
                set_types(&mut st, map, "complex", &all, None);
            }
            for ty in ["ground", "sand"] {
                st.tile_type = Some(ty.into());
                let _ = ctx.run_ui(Default::default(), |ui| tile_palette(ui, &mut st, map));
            }
        }
        assert_eq!(Terrains::of_object(&st.tree.objects[map]).0.len(), 2);
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// Several maps selected: they get the setup, and keep their own tiles.
    #[test]
    fn several_maps_get_the_setup_and_keep_their_tiles() {
        let (dir, mut st, map) = editor("several");
        let root = st.tree.root;
        let other = st.tree.add(root, gex_core::object::Object::new("Other", gex_core::object::ObjectKind::TileMap2D));
        st.tree.objects[map].props.insert("tiles".into(), Variant::Text("15".into()));
        st.tree.objects[other].props.insert("tiles".into(), Variant::Text("15,15,40".into()));
        let before = st.tree.objects[map].clone();
        let tiles = (0..16).map(|m| (m as u8, m)).collect();
        set_types(&mut st, map, "simple", &Terrains(vec![Terrain { name: "wall".into(), tiles, ..Default::default() }]), None);
        st.edit_like(map, &before, &[other]);
        assert_eq!((st.tree.objects[map].text("tiles"), st.tree.objects[other].text("tiles")), ("0", "2,8,40"));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    #[test]
    fn cases_in_words() {
        assert_eq!(case_words(0, false), "On its own");
        assert_eq!(case_words(15, false), "All around it: the middle");
        assert_eq!(case_words(6, false), "Goes on right, below");
        assert_eq!(case_words(38, true), "Goes on right, below\nCorners: below right");
    }
}
