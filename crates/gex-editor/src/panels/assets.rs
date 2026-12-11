//! The Assets panel: the project's files, and the small windows it asks things in.

use gex_core::disk::PathExt as _;
use super::*;

// ---------------------------------------------------------------- assets

/// Right-click menu for a file or folder in the Assets panel.
pub(crate) fn asset_context_menu(r: &egui::Response, st: &mut EditorState, e: &gex_assets::vfs::Entry, in_project: bool) {
    // Everything has one: at least its path to copy (for scripts), also while playing.
    let playing = st.playing.is_some();
    if !in_project || playing {
        r.context_menu(|ui| {
            crate::theme::fade_in(ui);
            copy_path_button(ui, &e.path);
            if !playing && e.path.starts_with("gex://") && !e.is_dir && ui.button("Copy into project").tip("makes a copy in res://assets/placeholders you can change").clicked() {
                st.copy_builtin(&e.path);
                ui.close();
            }
        });
        return;
    }
    {
        r.context_menu(|ui| { crate::theme::fade_in(ui);
            if !e.is_dir {
                if ui.button("Open").tip(open_tip(&e.name)).clicked() {
                    open_asset(st, &e.path);
                    ui.close();
                }
                if is_text_asset(&e.name) && ui.button("Open as a window").tip("Opens it in a small window over the blueprint instead of a tab at the top").clicked() {
                    st.open_script(&e.path, None);
                    ui.close();
                }
            }
            if !e.is_dir && crate::pixel::is_pixel(&e.name) && ui.button("Edit in Sprite editor").tip("Draws on the picture pixel by pixel, with layers and frames; saving writes the picture itself (layers merged, frames as a sheet with its sprite settings). Aseprite files are opened and saved as Aseprite files, with their layers, frames and tags").clicked() {
                crate::pixel::edit_picture(st, &e.path);
                ui.close();
            }
            crate::materials::asset_menu(ui, st, &e.path, e.is_dir);
            if e.name.ends_with(".jblueprint") && st.blueprint_res.as_deref() != Some(e.path.as_str()) && ui.button("Place in the current blueprint").tip("Adds an instance of this blueprint to the one being edited.").clicked() {
                st.instance_blueprint(&e.path);
                ui.close();
            }
            copy_path_button(ui, &e.path);
            ui.separator();
            if e.is_dir {
                new_asset_menu(ui, st, &e.path);
                ui.separator();
            }
            if let Some(c) = theme::color_menu(ui) {
                st.set_asset_color(&e.path, c);
            }
            if ui.button("Rename…").tip("Gives it a new name. Blueprints and scripts that use it are updated.").clicked() {
                set_dialog(ui.ctx(), AssetDialog::Rename(e.path.clone(), e.name.clone()));
                ui.close();
            }
            if !e.is_dir && crate::backups::backed_up(&e.path) {
                earlier_versions_menu(ui, st, &e.path);
            }
            if ui.button("Show in file manager").tip("Opens the folder it's in.").clicked() {
                if let Some(p) = st.project.res_to_path(&e.path) {
                    crate::files::reveal(&p);
                }
                ui.close();
            }
            ui.separator();
            if ui.button(RichText::new("Delete…").color(theme::bad())).tip("moves it to the project's hidden .trash folder").clicked() {
                set_dialog(ui.ctx(), AssetDialog::Delete(e.path.clone()));
                ui.close();
            }
        });
    }
}

/// The versions GEX kept before writing over this file (see backups.rs); one picked is put back
/// (what's there now is kept as a version too, so nothing is lost).
fn earlier_versions_menu(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    let dir = st.project.dir.clone();
    let versions = crate::backups::versions(&dir, res);
    ui.add_enabled_ui(!versions.is_empty(), |ui| {
        ui.menu_button("Earlier versions", |ui| {
            ui.label(RichText::new("Kept each time it was saved over (the last 30). Click one to put it back.").small().color(theme::text_dim()));
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (path, when) in &versions {
                    if ui.button(when).tip("Puts this version back (the file as it is now is kept as a version too)").clicked() {
                        let Some(target) = st.project.res_to_path(res) else { continue };
                        match gex_core::disk::read(path) {
                            Ok(bytes) => {
                                crate::backups::keep(&dir, res, &target, &bytes);
                                match gex_core::project::write_if_changed(&target, &bytes) {
                                    // (An open copy without unsaved changes is read again by the
                                    // check for changes made outside GEX.)
                                    Ok(_) => st.status = format!("put back the version of {} from {}", res, when),
                                    Err(e) => st.log(LogKind::Error, format!("couldn't put back {}: {}", res, e)),
                                }
                            }
                            Err(e) => st.log(LogKind::Error, format!("couldn't read that version of {}: {}", res, e)),
                        }
                        ui.close();
                    }
                }
            });
        })
        .response
        .on_hover_text("Versions of this file GEX kept before saving over it");
    });
}

/// "Copy path": puts the file's path (res://..., gex://...) on the clipboard, to use in scripts.
pub(crate) fn copy_path_button(ui: &mut egui::Ui, path: &str) {
    if ui.button("Copy path").tip(format!("Copies {} to use in scripts, like SPAWN(\"{}\", x, y)", path, path)).clicked() {
        ui.ctx().copy_text(path.to_string());
        ui.close();
    }
}

pub(crate) fn open_tip(name: &str) -> &'static str {
    if name.ends_with(".jblueprint") {
        "Opens the blueprint in a tab of its own"
    } else if is_text_asset(name) {
        "Opens it in the script editor"
    } else {
        "Opens it in the program this computer opens it with"
    }
}

pub(crate) fn is_text_asset(name: &str) -> bool {
    [".jlb", ".neo", ".sfx", ".txt", ".vmt", ".wgsl", ".jshader", ".json", ".md"].iter().any(|x| name.ends_with(x))
}

/// Opens a project file: a blueprint in its tab, a script or text in the script editor,
/// anything else in the program the computer opens it with.
pub(crate) fn open_asset(st: &mut EditorState, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".jblueprint") {
        st.open_blueprint(path);
    } else if is_text_asset(name) {
        // As a tab at the top (right-click → Open as a window for a floating one).
        st.open_in_tab(path, None);
    } else if let Some(p) = st.project.res_to_path(path) {
        crate::files::open_with_system(&p);
    }
}

pub(crate) fn is_sound(n: &str) -> bool {
    gex_assets::formats::is_audio(n)
}

/// Everything in the project as (path, is a folder), without the project file and hidden
/// ones, looked up twice a second.
pub(crate) fn project_files(ui: &egui::Ui, st: &EditorState) -> std::sync::Arc<Vec<(String, bool)>> {
    // The flag: the last look found the same files as the one before. Until it has, the
    // window redraws when the list goes stale, so a new file shows up without a mouse move.
    type Cache = (f64, std::path::PathBuf, std::sync::Arc<Vec<(String, bool)>>, bool);
    let id = egui::Id::new("project files");
    let now = ui.input(|i| i.time);
    let old = ui.data(|d| d.get_temp::<Cache>(id)).filter(|c| c.1 == st.project.dir);
    if let Some((t, _, files, settled)) = &old {
        if now - t < 0.5 {
            if !settled {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.5 - (now - t) + 0.02));
            }
            return files.clone();
        }
    }
    let mut out = Vec::new();
    let mut todo = vec!["res://".to_string()];
    while let Some(dir) = todo.pop() {
        for e in st.vfs.list(&dir) {
            // (A picture's sprite settings show as part of the picture, not as a file.)
            // (Nor are the online services' secret keys: they're set in Project settings → Online.)
            if e.name.starts_with('.') || e.name == gex_core::project::PROJECT_FILE || e.name == gex_core::project::ONLINE_KEYS_FILE || e.name.ends_with(".sprite") || out.len() >= 20000 {
                continue;
            }
            if e.is_dir {
                todo.push(e.path.clone());
            }
            out.push((e.path, e.is_dir));
        }
    }
    // A script attached to anything isn't listed: it's opened from its objects (Events). Only
    // scripts no object or blueprint uses show here. Counted over every blueprint file, with
    // the open one as it is right now.
    {
        type Uses = (u64, std::sync::Arc<Vec<String>>);
        let uid = egui::Id::new("blueprint texts");
        // Open blueprints count as they are now (changes not saved yet included), the rest
        // as saved.
        let open_docs: Vec<&String> = st.docs.iter().filter_map(|d| d.blueprint_res.as_ref()).collect();
        let blueprints: Vec<&String> = out.iter().filter(|(p, d)| !d && p.ends_with(".jblueprint") && Some(p) != st.blueprint_res.as_ref() && !open_docs.contains(&p)).map(|(p, _)| p).collect();
        let stamp = blueprints.iter().fold(blueprints.len() as u64, |h, p| {
            let m = st.project.res_to_path(p).and_then(|f| gex_core::disk::metadata(f).ok());
            let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
            h.wrapping_mul(31).wrapping_add(t ^ m.map_or(0, |m| m.len()))
        });
        let texts = match ui.data(|d| d.get_temp::<Uses>(uid)).filter(|u| u.0 == stamp) {
            Some(u) => u.1,
            None => {
                let t = std::sync::Arc::new(blueprints.iter().filter_map(|p| st.project.read_text(p).ok()).collect::<Vec<_>>());
                ui.data_mut(|d| d.insert_temp::<Uses>(uid, (stamp, t.clone())));
                t
            }
        };
        let uses = |t: &gex_core::BlueprintTree, script: &str| t.objects.iter().filter(|(_, n)| !n.from_instance && n.scripts.iter().any(|x| x == script)).count();
        let here = |script: &str| uses(&st.tree, script) + st.docs.iter().map(|d| uses(&d.tree, script)).sum::<usize>();
        out.retain(|(p, d)| {
            if *d || !gex_core::neo::is_script(p) {
                return true;
            }
            let quoted = format!("\"{}\"", p);
            here(p) == 0 && !texts.iter().any(|t| t.contains(quoted.as_str()))
        });
    }
    out.sort_by_key(|p| p.0.to_lowercase());
    let files = std::sync::Arc::new(out);
    let settled = old.is_some_and(|o| *o.2 == *files);
    if !settled {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(520));
    }
    ui.data_mut(|d| d.insert_temp::<Cache>(id, (now, st.project.dir.clone(), files.clone(), settled)));
    files
}

/// "New folder / blueprint / script" entries that make the thing in `dir` and ask for its name.
pub(crate) fn new_asset_menu(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) {
    let mut made = None;
    if ui.button("New folder").tip("Makes a folder here and asks for its name.").clicked() {
        made = st.new_folder(dir);
    }
    crate::docs::menu(ui, "New blueprint", |ui| { crate::theme::fade_in(ui);
        for (label, k) in [("2D", ObjectKind::Object2D), ("3D", ObjectKind::Object3D), ("UI / menu", ObjectKind::Object)] {
            if ui.button(label).clicked() {
                made = st.new_blueprint_file(dir, k);
            }
        }
    });
    for neo in script_kinds() {
        if ui.button(if neo { "New neoScript" } else { "New JLB script" }).tip(script_kind_tip(neo)).clicked() {
            made = st.new_script_file(dir, neo);
        }
    }
    if ui.button("New sprite (pixel art)").tip("A picture to draw pixel by pixel, with layers and animation frames (the Sprite editor). Saving it also writes a .png sheet for Sprite2D").clicked() {
        made = st.new_pixel_file(dir);
    }
    if ui.button("New sound effect").tip("A retro sound made from a few numbers (the Sound maker): coins, lasers, jumps, explosions...").clicked() {
        made = st.new_sound_file(dir);
    }
    if ui.button("New node shader").tip("A shader made of boxes and wires (no code): for a Sprite2D, the whole screen, or a Mesh3D. It goes wherever a .wgsl does").clicked() {
        made = st.new_shader_file(dir);
    }
    if let Some(r) = made {
        made_asset(ui, st, r);
        ui.close();
    }
}

/// A file just made from Assets: a sheet opens as a tab at the top (a blueprint opens in its
/// own tab already), and its name is asked for.
pub(crate) fn made_asset(ui: &egui::Ui, st: &mut EditorState, r: String) {
    let name = r.rsplit('/').next().unwrap_or("").to_string();
    if is_text_asset(&name) || crate::pixel::is_pixel(&name) {
        st.open_in_tab(&r, None);
    }
    set_dialog(ui.ctx(), AssetDialog::Rename(r, name));
}

/// + Asset: what can be made, in a menu like + Object's (icons and names).
pub(crate) fn new_asset_rows(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) -> Option<String> {
    theme::fade_in(ui);
    let mut made = None;
    let row = |ui: &mut egui::Ui, st: &EditorState, icon: &str, label: &str, tip: &str| crate::icons::row(ui, st, &crate::icons::Icon::Silk(icon.into()), RichText::new(label), false).on_hover_text(tip).clicked();
    let place = if dir == "res://" { "the project's top folder".to_string() } else { dir.trim_start_matches("res://").to_string() };
    ui.label(RichText::new(format!("New, in {}", place)).color(theme::text_dim()));
    for (label, k, tip) in [
        ("2D blueprint", ObjectKind::Object2D, "A level, a menu or a thing to place, in 2D (pixels)"),
        ("3D blueprint", ObjectKind::Object3D, "A level or a thing to place, in 3D (metres)"),
        ("UI blueprint", ObjectKind::Object, "Screens and menus made of panels, buttons and labels"),
    ] {
        if row(ui, st, crate::icons::kind(k), label, tip) {
            made = st.new_blueprint_file(dir, k);
        }
    }
    for neo in script_kinds() {
        let (icon, label) = if neo { (crate::icons::file("x.neo"), "neoScript") } else { (crate::icons::file("x.jlb"), "JLB script") };
        if row(ui, st, icon, label, script_kind_tip(neo)) {
            made = st.new_script_file(dir, neo);
        }
    }
    if row(ui, st, crate::icons::file("x.png"), "Sprite", "A new .png to draw pixel by pixel, with layers and animation frames (the Sprite editor)") {
        made = st.new_pixel_file(dir);
    }
    if row(ui, st, crate::icons::file("x.sfx"), "Sfx", "A retro sound made from a few numbers (the Sound maker): coins, lasers, jumps, explosions...") {
        made = st.new_sound_file(dir);
    }
    if row(ui, st, crate::icons::file("x.jshader"), "Node shader", "A shader made of boxes and wires (no code): for a Sprite2D, the whole screen, or a Mesh3D") {
        made = st.new_shader_file(dir);
    }
    ui.separator();
    if row(ui, st, "page_white_get", "Import asset…", "Copies files from your computer into this folder (files dropped on the GEX window are imported too; a .zip is unpacked)") {
        let files = crate::appearance::dialog::open_many();
        if !files.is_empty() {
            st.import_files(&files);
        }
        ui.close();
    }
    if made.is_some() {
        ui.close();
    }
    made
}

/// The folder a path is in.
pub(crate) fn parent_dir(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) if path[..i].ends_with(':') || path[..i].ends_with(":/") => &path[..i + 1],
        Some(i) => &path[..i],
        None => path,
    }
}

/// One file in the asset tree: its icon (pictures and blueprints show themselves), click to
/// select, drag to use or to move into a folder, double-click to open, right-click for more.
pub(crate) fn asset_row(ui: &mut egui::Ui, st: &mut EditorState, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    let sel = st.asset_selected.as_deref() == Some(path);
    let icon = if gex_assets::image_load::is_image(name) {
        crate::icons::Icon::Image(path.to_string())
    } else if name.ends_with(".jblueprint") && path.starts_with("res://") {
        crate::icons::blueprint(st, path)
    } else {
        crate::icons::Icon::Silk(crate::icons::file(name).into())
    };
    let label = name.rsplit_once('.').map_or(name, |x| x.0);
    let tint = st.asset_color(path).and_then(theme::hex);
    let r = theme::tinted(ui, tint, |ui| crate::icons::row(ui, st, &icon, RichText::new(label), sel)).tip(name);
    // Sounds: a play button at the end of the row, to hear one without selecting it.
    if is_sound(name) {
        let playing = st.previews.sound_playing(path);
        let at = egui::Rect::from_center_size(egui::pos2(ui.clip_rect().right() - 14.0, r.rect.center().y), egui::vec2(18.0, 16.0));
        let b = ui.interact(at, ui.id().with(("play sound", path)), egui::Sense::click());
        if b.hovered() || playing || r.hovered() {
            if b.hovered() {
                ui.painter().rect_filled(at, 0.0, theme::gray_light());
            }
            ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, if playing { "■" } else { "▶" }, egui::FontId::proportional(11.0), if playing { theme::accent() } else { theme::text_dim() });
        }
        if b.tip(if playing { "Stop" } else { "Play it" }).clicked() {
            st.previews.toggle_sound(&st.vfs, path);
        }
        if playing {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
    asset_interact(ui, st, &r, path);
}

/// What every file in the tree does: select, drag, right-click menu, double-click to open.
pub(crate) fn asset_interact(ui: &egui::Ui, st: &mut EditorState, r: &egui::Response, path: &str) {
    let name = path.rsplit('/').next().unwrap_or(path);
    crate::docs::mark(ui, r.rect, format!("file:{}", path));
    r.dnd_set_drag_payload(AssetPath(path.to_string()));
    let in_project = path.starts_with("res://");
    if r.clicked() {
        st.asset_selected = Some(path.to_string());
        if in_project {
            st.asset_dir = parent_dir(path).to_string();
        }
    }
    asset_context_menu(r, st, &gex_assets::vfs::Entry { name: name.to_string(), path: path.to_string(), is_dir: false }, in_project);
    if r.double_clicked() && in_project && st.playing.is_none() {
        if name.ends_with(".jblueprint") || is_text_asset(name) {
            open_asset(st, path);
        } else if crate::pixel::is_pixel(name) {
            // A picture: the Sprite editor, in its own tab.
            crate::pixel::edit_picture(st, path);
        }
    }
}

/// The pictures of a folder, as a grid of thumbnails with their names under them.
pub(crate) fn asset_tiles(ui: &mut egui::Ui, st: &mut EditorState, paths: &[&str]) {
    if paths.is_empty() {
        return;
    }
    const SIZE: f32 = 44.0;
    const W: f32 = 58.0;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for path in paths {
            let name = path.rsplit('/').next().unwrap_or(path);
            let (cell, r) = ui.allocate_exact_size(egui::vec2(W, SIZE + 14.0), egui::Sense::click_and_drag());
            let rect = egui::Rect::from_min_size(egui::pos2(cell.center().x - SIZE / 2.0, cell.top()), egui::vec2(SIZE, SIZE));
            if ui.is_rect_visible(cell) {
                let sel = st.asset_selected.as_deref() == Some(*path);
                ui.painter().rect_filled(rect, 0.0, if sel { theme::gray_light() } else if r.hovered() { theme::gray() } else { Color32::from_rgb(0x16, 0x16, 0x16) });
                if let Some(c) = st.asset_color(path).and_then(theme::hex) {
                    ui.painter().rect_filled(rect, 0.0, c.gamma_multiply(0.20));
                }
                crate::icons::paint(ui, st, &crate::icons::Icon::Image(path.to_string()), rect.shrink(3.0));
                if sel {
                    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, theme::accent()), egui::StrokeKind::Inside);
                }
                // The name, shortened to fit (the whole name shows when pointed at).
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                let short: String = if stem.chars().count() > 9 { format!("{}…", stem.chars().take(8).collect::<String>()) } else { stem.to_string() };
                ui.painter().with_clip_rect(cell).text(egui::pos2(cell.center().x, rect.bottom() + 1.0), egui::Align2::CENTER_TOP, short, egui::FontId::proportional(10.5), if sel { theme::text() } else { theme::text_dim() });
            }
            let r = r.tip(name);
            asset_interact(ui, st, &r, path);
        }
    });
    ui.add_space(2.0);
}

/// A folder in the asset tree and, when open, what's in it. Project folders take drops
/// (things dragged onto them move in) and can be dragged themselves.
pub(crate) fn asset_dir_row(ui: &mut egui::Ui, st: &mut EditorState, path: &str, name: &str, files: Option<&[(String, bool)]>) {
    let id = ui.make_persistent_id(("asset folder", path));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    let in_project = path.starts_with("res://");
    let open = state.is_open();
    let tint = st.asset_color(path).and_then(theme::hex);
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            state.show_toggle_button(ui, egui::collapsing_header::paint_default_icon);
            crate::icons::row(ui, st, &crate::icons::Icon::Silk(if open { "folder_page" } else { "folder" }.into()), RichText::new(name), in_project && st.asset_dir == path && st.asset_selected.is_none())
        })
        .inner;
    if let Some(c) = tint {
        let band = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), r.rect.top()), egui::pos2(ui.clip_rect().right(), r.rect.bottom()));
        ui.painter().set(slot, egui::Shape::rect_filled(band, 0.0, c.gamma_multiply(0.20)));
    }
    crate::docs::mark(ui, r.rect, "ui:folder");
    if r.clicked() {
        state.toggle(ui);
        if in_project {
            st.asset_dir = path.to_string();
            st.asset_selected = None;
        }
    }
    if in_project {
        r.dnd_set_drag_payload(AssetPath(path.to_string()));
        take_asset_drop(ui, st, &r, path);
    }
    asset_context_menu(&r, st, &gex_assets::vfs::Entry { name: name.to_string(), path: path.to_string(), is_dir: true }, in_project);
    state.show_body_indented(&r, ui, |ui| match files {
        Some(f) => asset_level(ui, st, f, path),
        None => asset_folder(ui, st, path),
    });
}

/// Something dragged from the tree and let go on a folder moves into it.
pub(crate) fn take_asset_drop(ui: &egui::Ui, st: &mut EditorState, r: &egui::Response, dir: &str) {
    let ok = |p: &AssetPath| p.0.starts_with("res://") && p.0 != dir && parent_dir(&p.0) != dir && !dir.starts_with(&format!("{}/", p.0));
    if r.dnd_hover_payload::<AssetPath>().is_some_and(|p| ok(&p)) {
        ui.painter().rect_stroke(r.rect, 0.0, egui::Stroke::new(1.5, theme::accent()), egui::StrokeKind::Inside);
    }
    if let Some(p) = r.dnd_release_payload::<AssetPath>().filter(|p| ok(p)) {
        match st.move_asset(&p.0, dir) {
            Ok(new) => {
                st.asset_selected = Some(new);
                // Show where it went.
                let id = ui.make_persistent_id(("asset folder", dir));
                let mut s = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                s.set_open(true);
                s.store(ui.ctx());
            }
            Err(e) => st.status = e,
        }
    }
}

/// What's directly in a project folder: folders first, then files.
pub(crate) fn asset_level(ui: &mut egui::Ui, st: &mut EditorState, files: &[(String, bool)], dir: &str) {
    let here: Vec<&(String, bool)> = files.iter().filter(|(p, _)| parent_dir(p) == dir).collect();
    for (p, _) in here.iter().filter(|e| e.1) {
        asset_dir_row(ui, st, p, p.rsplit('/').next().unwrap_or(p), Some(files));
    }
    for (p, _) in here.iter().filter(|e| !e.1 && !gex_assets::image_load::is_image(&e.0)) {
        asset_row(ui, st, p);
    }
    let pictures: Vec<&str> = here.iter().filter(|e| !e.1 && gex_assets::image_load::is_image(&e.0)).map(|e| e.0.as_str()).collect();
    asset_tiles(ui, st, &pictures);
}

/// A picture's sprite settings (frames, origin, speed, mask), edited in a window of its own
/// and kept beside it in `<picture>.sprite`.
pub(crate) fn sprite_settings_window(ui: &mut egui::Ui, st: &mut EditorState) {
    let id = egui::Id::new("sprite settings");
    let Some((path, mut p)) = ui.data(|d| d.get_temp::<(String, gex_core::render::PictureSettings)>(id)) else { return };
    let mut open = true;
    let (mut save, mut remove) = (false, false);
    let tex = thumb(ui, st, &path);
    let size = tex.size();
    let ctx = ui.ctx().clone();
    crate::docks::show(&ctx, crate::docks::Pane::PictureSprite, &mut open, |ui| {
            ui.label(RichText::new(path.rsplit('/').next().unwrap_or("")).strong());
            egui::Grid::new("sprite settings grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label("Frames across").tip("How many frames side by side in the picture.");
                ui.add(egui::DragValue::new(&mut p.hframes).range(1..=256));
                ui.end_row();
                ui.label("Frames down").tip("How many rows of frames.");
                ui.add(egui::DragValue::new(&mut p.vframes).range(1..=256));
                ui.end_row();
                ui.label("Frame count").tip("How many frames there are, left to right then down (0 = all of them).");
                ui.add(egui::DragValue::new(&mut p.frames).range(0..=65536));
                ui.end_row();
                ui.label("Frames a second").tip("How fast it plays by itself (0 = it doesn't). A sprite's picture_speed multiplies it.");
                ui.add(egui::DragValue::new(&mut p.fps).range(0.0..=240.0).speed(0.25));
                ui.end_row();
                let fs = p.frame_size([size[0] as u32, size[1] as u32]);
                ui.label("Origin").tip("Where a sprite's origin starts when it's given this picture, in pixels from a frame's top-left (click the picture to set it). Sprites that still have the old one take the new one.");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut p.origin[0]).prefix("x ").speed(0.5));
                    ui.add(egui::DragValue::new(&mut p.origin[1]).prefix("y ").speed(0.5));
                });
                ui.end_row();
                ui.label("");
                ui.horizontal(|ui| {
                    for (label, f) in [("Top-left", [0.0, 0.0]), ("Center", [0.5, 0.5]), ("Bottom", [0.5, 1.0])] {
                        if ui.small_button(label).clicked() {
                            p.origin = [(fs.x * f[0]).floor(), (fs.y * f[1]).floor()];
                        }
                    }
                });
                ui.end_row();
                ui.label("Mouse finds it by").tip("box: the frame's rectangle; ellipse: the oval inside it; precise: only its visible pixels.");
                egui::ComboBox::from_id_salt("sprite mask").selected_text(p.mask.as_str()).show_ui(ui, |ui| {
                    for m in ["box", "ellipse", "precise"] {
                        ui.selectable_value(&mut p.mask, m.to_string(), m);
                    }
                });
                ui.end_row();
            });
            // The picture, its frames and its origin (on the first frame).
            let scale = (260.0 / size[0].max(1) as f32).min(200.0 / size[1].max(1) as f32).min(4.0);
            let (rect, r) = ui.allocate_exact_size(egui::vec2(size[0] as f32, size[1] as f32) * scale, egui::Sense::click());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Color32::from_gray(30));
            painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
            let fw = rect.width() / p.hframes.max(1) as f32;
            let fh = rect.height() / p.vframes.max(1) as f32;
            for i in 1..p.hframes.max(1) {
                let x = rect.left() + fw * i as f32;
                painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, theme::accent()));
            }
            for i in 1..p.vframes.max(1) {
                let y = rect.top() + fh * i as f32;
                painter.line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], egui::Stroke::new(1.0, theme::accent()));
            }
            let o = rect.min + egui::vec2(p.origin[0], p.origin[1]) * scale;
            painter.line_segment([o - egui::vec2(6.0, 0.0), o + egui::vec2(6.0, 0.0)], egui::Stroke::new(2.0, theme::warn()));
            painter.line_segment([o - egui::vec2(0.0, 6.0), o + egui::vec2(0.0, 6.0)], egui::Stroke::new(2.0, theme::warn()));
            if let Some(at) = r.interact_pointer_pos().filter(|_| r.clicked() || r.dragged()) {
                let local = (at - rect.min) / scale;
                let fs = p.frame_size([size[0] as u32, size[1] as u32]);
                p.origin = [(local.x % fs.x).floor(), (local.y % fs.y).floor()];
            }
            ui.horizontal(|ui| {
                save = ui.button("Save").tip("Kept beside the picture; every Sprite2D showing it uses its frames.").clicked();
                if st.picture_meta(&path).is_some() {
                    remove = ui.button("Remove").tip("Back to a plain picture (each sprite's own frames).").clicked();
                }
            });
        });
    if save || remove {
        let file = gex_core::render::PictureSettings::file_for(&path);
        let old = st.picture_meta(&path);
        if let Some(f) = st.project.res_to_path(&file) {
            let r = if save { gex_core::project::write_if_changed(&f, p.to_text().as_bytes()).map(|_| ()) } else { gex_core::disk::remove_file(&f) };
            match r {
                Ok(()) => {
                    st.forget_picture_meta(&file);
                    // Sprites in this blueprint showing it at one frame's old size take the new one.
                    let pic = [size[0] as u32, size[1] as u32];
                    let old_origin = old.as_ref().map(|(o, _)| o.origin);
                    let was = old.map(|(o, _)| o.frame_size(pic)).unwrap_or(gex_core::glam::Vec2::new(pic[0] as f32, pic[1] as f32));
                    let now = if save { p.frame_size(pic) } else { gex_core::glam::Vec2::new(pic[0] as f32, pic[1] as f32) };
                    let ids: Vec<_> = st.tree.walk().into_iter().filter(|i| st.tree.objects[*i].kind == ObjectKind::Sprite2D && st.tree.objects[*i].text("texture") == path).collect();
                    // Sprites whose origin was the picture's take its new one.
                    let moved: Vec<_> = ids.iter().copied().filter(|i| save && p.origin != old_origin.unwrap_or([f32::NAN; 2]) && old_origin.is_some_and(|o| st.tree.objects[*i].transform.origin.truncate() == gex_core::glam::Vec2::from(o))).collect();
                    if !moved.is_empty() {
                        st.will_change("sprite settings origin");
                        for i in moved {
                            st.tree.objects[i].transform.origin.x = p.origin[0];
                            st.tree.objects[i].transform.origin.y = p.origin[1];
                        }
                    }
                    if was != now && !ids.is_empty() {
                        st.will_change("sprite settings");
                        for i in ids {
                            let n = &mut st.tree.objects[i];
                            if (n.num("width", 32.0) as f32 - was.x).abs() < 0.5 && (n.num("height", 32.0) as f32 - was.y).abs() < 0.5 {
                                n.keep_origin_on_resize("width", now.x as f64);
                                n.keep_origin_on_resize("height", now.y as f64);
                                n.props.insert("width".into(), Variant::Num(now.x as f64));
                                n.props.insert("height".into(), Variant::Num(now.y as f64));
                            }
                        }
                    }
                    st.status = format!("sprite settings for {} {}", path, if save { "saved" } else { "removed" });
                }
                Err(e) => st.status = format!("couldn't save the sprite settings: {}", e),
            }
        }
        open = false;
    }
    if open {
        ui.data_mut(|d| d.insert_temp(id, (path, p)));
    } else {
        ui.data_mut(|d| d.remove::<(String, gex_core::render::PictureSettings)>(id));
    }
}

pub(crate) fn thumb(ui: &egui::Ui, st: &mut EditorState, path: &str) -> egui::TextureHandle {
    st.ui_texture(ui.ctx(), path)
}

/// A folder outside the project (built-in art, a mounted game), listed as it's opened.
pub(crate) fn asset_folder(ui: &mut egui::Ui, st: &mut EditorState, dir: &str) {
    let entries = st.vfs.list(dir);
    for e in entries.iter().filter(|e| e.is_dir).take(2000) {
        asset_dir_row(ui, st, &e.path, &e.name, None);
    }
    for e in entries.iter().filter(|e| !e.is_dir && !gex_assets::image_load::is_image(&e.name)).take(2000) {
        asset_row(ui, st, &e.path);
    }
    let pictures: Vec<&str> = entries.iter().filter(|e| !e.is_dir && gex_assets::image_load::is_image(&e.name)).take(2000).map(|e| e.path.as_str()).collect();
    asset_tiles(ui, st, &pictures);
}

/// The asset tree: the project's folders and files as they are on disk (drag things onto
/// folders to move them), then the built-in art and mounted games; a preview of the selected
/// file underneath.
pub fn assets(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:assets");
    let filter_id = egui::Id::new("assets filter");
    let mut filter: String = ui.data(|d| d.get_temp(filter_id).unwrap_or_default());
    if !st.asset_dir.starts_with("res://") || (st.asset_dir != "res://" && !st.project.res_to_path(&st.asset_dir).is_some_and(|p| p.fs_is_dir())) {
        st.asset_dir = "res://".into();
    }
    ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search").desired_width(f32::INFINITY));
    if st.playing.is_none() {
        ui.horizontal(|ui| {
            let dir = st.asset_dir.clone();
            let place = if dir == "res://" { "the project's top folder".to_string() } else { dir.trim_start_matches("res://").to_string() };
            let mut made = None;
            let r = crate::docs::menu(ui, "+ Asset", |ui| new_asset_rows(ui, st, &dir));
            if let Some(Some(m)) = r.inner {
                made = Some(m);
            }
            r.response.tip(format!("Makes a blueprint, script, sprite or sound in {} (or imports files).", place));
            if ui.button("+ Folder").tip(format!("Makes a new folder in {}.", place)).clicked() {
                made = st.new_folder(&dir);
            }
            if let Some(r) = made {
                made_asset(ui, st, r);
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(filter_id, filter.clone()));
    let files = project_files(ui, st);
    let needle = filter.trim().to_lowercase();
    let preview = st.asset_selected.clone().filter(|s| gex_assets::image_load::is_image(s) || gex_assets::model::is_model(s) || is_sound(s));
    let preview_h = if preview.is_some() { 190.0 } else { 0.0 };
    // At the very bottom: bringing files in.
    let bottom_h = if st.playing.is_none() { 30.0 } else { 0.0 };
    if bottom_h > 0.0 {
        let panel = ui.max_rect();
        let r = egui::Rect::from_min_max(egui::pos2(panel.left(), panel.bottom() - 24.0), panel.right_bottom());
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if row.button("Import files…").tip(format!("Copies files from your computer into {}. Files dropped on the GEX window are imported too (a .zip is unpacked)", if st.asset_dir == "res://" { "the project's top folder".to_string() } else { st.asset_dir.trim_start_matches("res://").to_string() })).clicked() || crate::appearance::dialog::waiting(crate::appearance::dialog::MANY) {
            let files = crate::appearance::dialog::open_many();
            if !files.is_empty() {
                st.import_files(&files);
            }
        }
        if row.button("Find assets online").tip("Browse Poly Haven and ambientCG (free CC0 textures, skies and models) and download them into the project; links to Kenney, Quaternius and more").clicked() {
            crate::asset_store::open();
        }
    }
    egui::ScrollArea::vertical().id_salt("asset tree").max_height((ui.available_height() - preview_h - bottom_h).max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
        if !needle.is_empty() {
            // Searching: the matching files, flat.
            let found: Vec<&(String, bool)> = files.iter().filter(|(p, d)| !d && p.rsplit('/').next().unwrap_or(p).to_lowercase().contains(&needle)).collect();
            if found.is_empty() {
                ui.label(RichText::new("Nothing matches.").color(theme::text_dim()));
            }
            for (p, _) in found {
                asset_row(ui, st, p);
            }
            return;
        }
        if files.is_empty() {
            ui.label(RichText::new("Nothing here yet. The buttons above make blueprints, scripts and folders; files dropped on the window are imported.").color(theme::text_dim()));
        }
        asset_level(ui, st, &files, "res://");
        ui.add_space(6.0);
        // What comes with the engine, and connected game installs (read in place).
        for r in st.vfs.roots().into_iter().filter(|r| !r.path.starts_with("res://")) {
            asset_dir_row(ui, st, &r.path, if r.path.starts_with("gex://") { "Built-in" } else { &r.name }, None);
        }
        // The empty space under the tree is the project's top folder.
        let rest = ui.available_rect_before_wrap();
        let bg = ui.interact(rest, ui.id().with("asset root"), egui::Sense::click());
        take_asset_drop(ui, st, &bg, "res://");
        if bg.clicked() {
            st.asset_dir = "res://".into();
            st.asset_selected = None;
        }
        if st.playing.is_none() {
            bg.context_menu(|ui| new_asset_menu(ui, st, "res://"));
        }
    });
    sprite_settings_window(ui, st);
    let Some(sel) = preview else { return };
    ui.separator();
    let w = ui.available_width().min(150.0);
    ui.label(RichText::new(sel.rsplit('/').next().unwrap_or("")).small().color(theme::text_dim()));
    let editing = st.playing.is_none();
    if gex_assets::image_load::is_image(&sel) {
        let t = thumb(ui, st, &sel);
        let size = t.size_vec2();
        let scale = (w / size.x).min(120.0 / size.y).min(4.0);
        ui.image((t.id(), size * scale));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}×{}", size.x, size.y)).small().color(theme::text_dim()));
            if let Some(id) = st.selected.filter(|i| editing && st.tree.objects.get(*i).is_some_and(|n| n.props.contains_key("texture"))) {
                if ui.small_button("Use on selected").tip("Set the selected object's texture to this").clicked() {
                    st.will_change("texture");
                    st.tree.objects[id].props.insert("texture".into(), Variant::Res(sel.clone()));
                    st.size_to_picture(id);
                }
            }
        });
        if editing && sel.starts_with("res://") {
            let has = st.picture_meta(&sel).is_some();
            if ui.small_button(if has { "Sprite settings…" } else { "Make a sprite…" }).tip("Frames, origin, speed and how the mouse finds it, kept with the picture: every Sprite2D showing it uses them (like a GameMaker sprite).").clicked() {
                let cur = st.picture_meta(&sel).map(|m| (*m.0).clone()).unwrap_or_default();
                ui.data_mut(|d| d.insert_temp(egui::Id::new("sprite settings"), (sel.clone(), cur)));
            }
        }
    } else if gex_assets::model::is_model(&sel) {
        st.previews.model(ui, &st.project, &sel, w.min(130.0));
        if let Some(id) = st.selected.filter(|i| editing && st.tree.objects.get(*i).is_some_and(|n| n.kind == ObjectKind::Mesh3D)) {
            if ui.small_button("Use on selected").tip("Sets this file on the object selected in the blueprint.").clicked() {
                st.will_change("model");
                st.tree.objects[id].props.insert("mesh".into(), Variant::Text(sel.clone()));
            }
        }
    } else {
        st.previews.sound(ui, &st.vfs, &sel);
    }
    if !st.vfs.redistributable(&sel) {
        ui.label(RichText::new("From a mounted game: read in place, never copied or exported.").small().color(theme::warn()));
    }
}


/// A small window the Assets panel is asking something in.
#[derive(Clone)]
pub(crate) enum AssetDialog {
    Rename(String, String),
    Delete(String),
    /// A new script for an object: is it a neoScript, and its name so far.
    NewScript(gex_core::ObjectId, bool, String),
}

pub(crate) fn dialog_id() -> egui::Id {
    egui::Id::new("gex asset dialog")
}

pub(crate) fn set_dialog(ctx: &egui::Context, d: AssetDialog) {
    ctx.data_mut(|m| m.insert_temp(dialog_id(), Some(d)));
}

/// The rename / delete dialog, if one is open.
/// (Shown every frame from the workspace, so dialogs opened anywhere appear.)
pub fn asset_dialogs(ui: &mut egui::Ui, st: &mut EditorState) {
    // The open dialog, if any.
    let ctx = ui.ctx().clone();
    let Some(mut d) = ctx.data(|m| m.get_temp::<Option<AssetDialog>>(dialog_id())).flatten() else { return };
    let mut done = false;
    let answer = match &mut d {
        AssetDialog::Rename(res, name) => {
            // The name is shown and typed without its ending (.jblueprint, .png...).
            let ext = res.rsplit('/').next().and_then(|n| n.rfind('.').filter(|i| *i > 0).map(|i| n[i..].to_string())).unwrap_or_default();
            if !ext.is_empty() && name.ends_with(&ext) {
                name.truncate(name.len() - ext.len());
            }
            let ready = !name.trim().is_empty();
            let res_now = res.clone();
            let a = theme::dialog(&ctx, "Rename", "Rename", false, ready, |ui| {
                let mut out = egui::TextEdit::singleline(name).desired_width(f32::INFINITY).show(ui);
                // The whole name is picked when the dialog opens, so typing replaces it.
                let fresh = egui::Id::new(("rename picked", res_now.as_str()));
                if !ui.data(|d| d.get_temp::<bool>(fresh).unwrap_or(false)) {
                    out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()))));
                    out.state.store(ui.ctx(), out.response.id);
                    ui.data_mut(|d| d.insert_temp(fresh, true));
                }
                out.response.request_focus();
                ui.label(RichText::new("Blueprints and scripts that use it are updated too.").small().color(theme::text_dim()));
            }, |_| {});
            if a == theme::Answer::Yes {
                let full = format!("{}{}", name.trim(), ext);
                // The same name: nothing to do.
                if res.rsplit('/').next() == Some(full.as_str()) {
                    done = true;
                } else {
                    match st.rename_asset(res, &full) {
                        Ok(_) => done = true,
                        Err(e) => st.status = e,
                    }
                }
            }
            a
        }
        AssetDialog::NewScript(id, neo, name) => {
            if st.tree.objects.get(*id).is_none() {
                theme::Answer::No
            } else {
                let object = st.tree.objects[*id].name.clone();
                let kind = if *neo { "neoScript" } else { "JLB script" };
                let ending = if *neo { "neo" } else { "jlb" };
                let ready = !name.trim().is_empty();
                let a = theme::dialog(&ctx, "New script", "Make the script", false, ready, |ui| {
                    ui.label(format!("A new {} for {}, named:", kind, object));
                    let mut out = egui::TextEdit::singleline(name).hint_text("player_move").desired_width(f32::INFINITY).show(ui);
                    let fresh = egui::Id::new("new script picked");
                    if !ui.data(|d| d.get_temp::<bool>(fresh).unwrap_or(false)) {
                        out.state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()))));
                        out.state.store(ui.ctx(), out.response.id);
                        ui.data_mut(|d| d.insert_temp(fresh, true));
                    }
                    out.response.request_focus();
                    ui.label(RichText::new(format!("It's made beside the blueprint, attached to the object and opened (.{}).", ending)).small().color(theme::text_dim()));
                }, |_| {});
                if a == theme::Answer::Yes {
                    match st.new_script_called(*id, name, *neo) {
                        Ok(_) => done = true,
                        Err(e) => st.status = e,
                    }
                }
                a
            }
        }
        AssetDialog::Delete(res) => {
            // Looked up once per dialog, not every frame.
            let uid = egui::Id::new(("asset users", res.as_str()));
            let users: Vec<String> = ctx.data(|d| d.get_temp(uid)).unwrap_or_else(|| {
                let u = crate::files::users(&st.project, res);
                ctx.data_mut(|d| d.insert_temp(uid, u.clone()));
                u
            });
            let a = theme::dialog(&ctx, "Delete", "Move to trash", true, true, |ui| {
                ui.label(format!("Move {} to the trash?", res.strip_prefix("res://").unwrap_or(res)));
                if !users.is_empty() {
                    ui.label(RichText::new(format!("Used in {}: its instances and attached scripts are taken out of those blueprints.", theme::count(users.len(), "file"))).color(theme::warn()));
                }
                ui.label(RichText::new("It goes to the project's hidden .trash folder, so you can get it back.").small().color(theme::text_dim()));
            }, |_| {});
            if a == theme::Answer::Yes {
                match st.delete_asset(res) {
                    Ok(()) => done = true,
                    Err(e) => st.status = e,
                }
            }
            a
        }
    };
    let open = answer != theme::Answer::No;
    let keep = open && !done;
    if !keep {
        if let AssetDialog::Rename(res, _) = &d {
            ctx.data_mut(|m| m.remove::<bool>(egui::Id::new(("rename picked", res.as_str()))));
        }
        ctx.data_mut(|m| m.remove::<bool>(egui::Id::new("new script picked")));
    }
    ctx.data_mut(|m| m.insert_temp(dialog_id(), if keep { Some(d) } else { None }));
}
