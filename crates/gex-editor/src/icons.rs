//! Icons: the Silk set by Mark James (famfamfam.com, CC BY 2.5) and Damien Guard's Silk
//! Companion (CC BY 2.5), and KDE's Oxygen set (LGPL 3, assets/OXYGEN-LICENSE.txt), one for
//! every kind of object and file. An object or blueprint can pick any other, or show what it
//! looks like. GEX's own icons are Silk's, or Oxygen's when that's picked in GEX settings
//! (Appearance); an Oxygen icon's name starts with "oxygen:".

use crate::docs::Tip as _;
use std::cell::RefCell;
use std::collections::HashMap;

use eframe::egui::{self, Color32};
use gex_core::{ObjectId, ObjectKind, BlueprintTree, Variant};

use crate::state::EditorState;

/// The property an object's chosen icon is kept in ("" = the usual one, "render" = its picture).
pub const PROP: &str = "editor_icon";

static SILK: &[u8] = include_bytes!("../assets/silk.bin");
static OXYGEN: &[u8] = include_bytes!("../assets/oxygen.bin");

/// A pack's icons: (name, PNG bytes, true for another name of an icon listed already).
/// Each is a name (a byte of length, then the name), a u16 of length and the PNG; a length of 0
/// is followed by the name of the icon it's another name for.
fn unpack(bin: &'static [u8]) -> Vec<(&'static str, &'static [u8], bool)> {
    let (mut out, mut aliases, mut i) = (Vec::new(), Vec::new(), 0);
    while i < bin.len() {
        let n = bin[i] as usize;
        let name = std::str::from_utf8(&bin[i + 1..i + 1 + n]).unwrap_or("");
        i += 1 + n;
        let len = u16::from_le_bytes([bin[i], bin[i + 1]]) as usize;
        i += 2;
        if len == 0 {
            let t = bin[i] as usize;
            aliases.push((name, std::str::from_utf8(&bin[i + 1..i + 1 + t]).unwrap_or("")));
            i += 1 + t;
        } else {
            out.push((name, &bin[i..i + len], false));
            i += len;
        }
    }
    for (a, t) in aliases {
        if let Some(b) = out.iter().find(|e| e.0 == t).map(|e| e.1) {
            out.push((a, b, true));
        }
    }
    out
}

thread_local! {
    static INDEX: Vec<(&'static str, &'static [u8], bool)> = unpack(SILK);
    static OXY: Vec<(&'static str, &'static [u8], bool)> = unpack(OXYGEN);
    static TEX: RefCell<HashMap<String, Option<egui::TextureHandle>>> = RefCell::new(HashMap::new());
}

/// Every Silk icon's name.
pub fn names() -> Vec<&'static str> {
    INDEX.with(|x| x.iter().map(|e| e.0).collect())
}

/// Every Oxygen icon's name (without "oxygen:"; one name for each picture).
pub fn oxygen_names() -> Vec<&'static str> {
    OXY.with(|x| x.iter().filter(|e| !e.2).map(|e| e.0).collect())
}

/// Silk icons GEX uses for itself, and Oxygen's for the same things.
const TO_OXYGEN: &[(&str, &str)] = &[
    ("eye", "layer-visible-on"),
    ("lock", "object-locked"),
    ("arrow_refresh", "system-software-update"),
    ("keyboard", "input-keyboard"),
    ("application", "preferences-system-windows"),
    ("application_tile_horizontal", "view-split-left-right"),
    ("application_tile_vertical", "view-split-top-bottom"),
    ("application_view_list", "view-list-details"),
    ("application_view_tile", "view-list-icons"),
    ("arrow_redo", "edit-redo"),
    ("arrow_undo", "edit-undo"),
    ("asterisk_orange", "games-hint"),
    ("asterisk_yellow", "games-hint"),
    ("book_open", "help-contents"),
    ("border_all", "games-config-tiles"),
    ("box", "view-multiple-objects"),
    ("brick", "games-config-board"),
    ("bricks", "games-config-board"),
    ("button", "insert-button"),
    ("camera", "camera-photo"),
    ("chart_bar", "office-chart-bar"),
    ("clock", "chronometer"),
    ("cog", "configure"),
    ("color", "preferences-desktop-color"),
    ("color_wheel", "kcolorchooser"),
    ("control_equalizer", "view-media-equalizer"),
    ("cut", "edit-cut"),
    ("delete", "edit-delete"),
    ("disk", "document-save"),
    ("door_out", "application-exit"),
    ("drive_web", "folder-remote"),
    ("film", "applications-multimedia"),
    ("find", "edit-find"),
    ("flag_green", "flag-green"),
    ("folder", "folder"),
    ("folder_explore", "document-open-folder"),
    ("folder_page", "folder-open"),
    ("font", "preferences-desktop-font"),
    ("group", "system-users"),
    ("image", "image-x-generic"),
    ("lightbulb", "help-hint"),
    ("link", "insert-link"),
    ("music", "audio-x-generic"),
    ("package", "package-x-generic"),
    ("package_go", "document-export"),
    ("compress", "application-zip"),
    ("page_copy", "edit-copy"),
    ("page_paintbrush", "draw-brush"),
    ("page_paste", "edit-paste"),
    ("page_white", "text-plain"),
    ("page_white_code", "text-x-script"),
    ("page_white_copy", "edit-copy"),
    ("page_white_get", "document-import"),
    ("page_white_go", "document-open"),
    ("page_white_text", "text-plain"),
    ("paintbrush", "draw-brush"),
    ("photo", "image-x-generic"),
    ("picture", "image-x-generic"),
    ("plugin", "preferences-plugin"),
    ("rainbow", "preferences-desktop-color"),
    ("rainbow_star", "preferences-desktop-color"),
    ("script", "text-x-script"),
    ("script_code", "text-x-script"),
    ("script_lightning", "dialog-scripts"),
    ("shape_3d", "draw-polygon"),
    ("shape_group", "object-group"),
    ("shape_handles", "transform-move"),
    ("shape_shade_a", "draw-rectangle"),
    ("shape_square_select", "edit-select"),
    ("sound", "speaker"),
    ("text_ab", "insert-text"),
    ("text_uppercase", "format-text-bold"),
    ("textfield", "text-field"),
    ("textfield_rename", "edit-rename"),
    ("texture", "games-config-background"),
    ("tick", "dialog-ok-apply"),
    ("weather_sun", "weather-clear"),
    ("webcam", "camera-web"),
    ("world_dawn", "weather-few-clouds"),
    ("wrench", "configure"),
];

/// The name GEX draws one of its own (Silk) icons with: Oxygen's when that's the pack picked.
fn own(name: &str) -> std::borrow::Cow<'_, str> {
    if crate::view_tools::prefs().oxygen_icons {
        if let Some((_, o)) = TO_OXYGEN.iter().find(|e| e.0 == name) {
            return format!("oxygen:{}", o).into();
        }
    }
    name.into()
}

/// What stands for an object or file in lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Icon {
    /// One of GEX's own (a Silk name: Oxygen's for the same thing when that pack is picked).
    Silk(String),
    /// One picked for an object or blueprint, drawn as it is (Silk, or "oxygen:...").
    Picked(String),
    /// A picture from the project (a sprite's texture).
    Image(String),
    /// A plain colored square (a sprite or mesh without a texture).
    Color([f32; 4]),
}

pub fn kind(k: ObjectKind) -> &'static str {
    use ObjectKind::*;
    match k {
        Object => "shape_handles",
        Sound => "sound",
        Animator => "film",
        Timer => "clock",
        Object2D => "shape_group",
        Sprite2D => "picture",
        Label2D => "font",
        Camera2D => "camera",
        Collider2D => "shape_shade_a",
        Body2D => "brick",
        TileMap2D => "border_all",
        Particles2D => "asterisk_yellow",
        Light2D => "lightbulb",
        Canvas2D => "paintbrush",
        Panel => "application",
        Button => "button",
        Label => "text_ab",
        TextInput => "textfield",
        ProgressBar => "chart_bar",
        Image => "photo",
        Row => "application_tile_horizontal",
        Column => "application_tile_vertical",
        Grid => "application_view_tile",
        ScrollBox => "application_view_list",
        Checkbox => "tick",
        Slider => "control_equalizer",
        Object3D => "box",
        Mesh3D => "package",
        Camera3D => "webcam",
        Light3D => "weather_sun",
        Body3D => "bricks",
        Collider3D => "shape_3d",
        Sprite3D => "image",
        Label3D => "text_uppercase",
        Particles3D => "asterisk_orange",
        Environment => "world_dawn",
    }
}

/// The icon for a file by its name (pictures show themselves instead).
pub fn file(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    let ends = |l: &[&str]| l.iter().any(|e| n.ends_with(e));
    if ends(&[".jblueprint"]) {
        "plugin"
    } else if ends(&[".jlb"]) {
        "script"
    } else if ends(&[gex_core::neo::EXT]) {
        "script_lightning"
    } else if gex_assets::formats::is_audio(&n) {
        "music"
    } else if gex_assets::model::is_model(&n) {
        "package"
    } else if gex_assets::image_load::is_image(&n) {
        "picture"
    } else if ends(&[".ttf", ".otf"]) {
        "font"
    } else if ends(&[".wgsl"]) {
        "rainbow"
    } else if ends(&[gex_core::shader_graph::EXT]) {
        "rainbow_star"
    } else if ends(&[".vmt"]) {
        "page_paintbrush"
    } else if ends(&[".json"]) {
        "page_white_code"
    } else if ends(&[".txt", ".md"]) {
        "page_white_text"
    } else {
        "page_white"
    }
}

/// What an object looks like: its texture or color, or (`deep`) the first one under it.
fn render(tree: &BlueprintTree, id: ObjectId, deep: bool) -> Option<Icon> {
    let mut all = Vec::new();
    tree.walk_from(id, &mut all);
    for i in all.into_iter().take(if deep { 64 } else { 1 }) {
        let n = &tree.objects[i];
        if !matches!(n.kind, ObjectKind::Sprite2D | ObjectKind::Sprite3D | ObjectKind::Mesh3D | ObjectKind::Image) {
            continue;
        }
        match n.props.get("texture") {
            Some(Variant::Res(t) | Variant::Text(t)) if !t.is_empty() => return Some(Icon::Image(t.clone())),
            _ => {}
        }
        if let Some(Variant::Color(c)) = n.props.get("color") {
            return Some(Icon::Color(*c));
        }
    }
    None
}

/// An object's icon: the one picked for it, or its picture (sprites, meshes and blueprints holding
/// them), or its kind's.
pub fn object(tree: &BlueprintTree, id: ObjectId) -> Icon {
    let n = &tree.objects[id];
    let by_kind = || Icon::Silk(kind(n.kind).to_string());
    match n.text(PROP) {
        "" => {
            let pictured = matches!(n.kind, ObjectKind::Sprite2D | ObjectKind::Sprite3D | ObjectKind::Mesh3D | ObjectKind::Image) || n.instance_of.is_some();
            pictured.then(|| render(tree, id, false)).flatten().unwrap_or_else(by_kind)
        }
        "render" => render(tree, id, true).unwrap_or_else(by_kind),
        "kind" => by_kind(),
        name => Icon::Picked(name.to_string()),
    }
}

/// A blueprint file's icon (its root object's), read from disk and remembered until the file changes.
pub fn blueprint(st: &EditorState, res: &str) -> Icon {
    thread_local! {
        static SEEN: RefCell<HashMap<String, (Option<std::time::SystemTime>, Icon)>> = RefCell::new(HashMap::new());
    }
    let fallback = Icon::Silk(file(res).to_string());
    let Some(path) = st.project.res_to_path(res) else { return fallback };
    let stamp = gex_core::disk::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some(i) = SEEN.with(|s| s.borrow().get(res).filter(|e| e.0 == stamp).map(|e| e.1.clone())) {
        return i;
    }
    let icon = gex_core::disk::read_to_string(&path)
        .ok()
        .and_then(|t| gex_core::blueprint::load(&t, &st.reader()).ok())
        .and_then(|tree| {
            let root = tree.root?;
            // A blueprint is its file's icon unless it has a look (or a picked icon) of its own.
            match tree.objects[root].text(PROP) {
                "" => render(&tree, root, false),
                "render" => render(&tree, root, true),
                "kind" => None,
                name => Some(Icon::Picked(name.to_string())),
            }
        })
        .unwrap_or(fallback);
    SEEN.with(|s| s.borrow_mut().insert(res.to_string(), (stamp, icon.clone())));
    icon
}

fn silk_tex(ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
    TEX.with(|t| {
        t.borrow_mut()
            .entry(format!("silk:{}", name))
            .or_insert_with(|| {
                let bytes = match name.strip_prefix("oxygen:") {
                    Some(o) => OXY.with(|x| x.iter().find(|e| e.0 == o).map(|e| e.1))?,
                    None => INDEX.with(|x| x.iter().find(|e| e.0 == name).map(|e| e.1))?,
                };
                let img = image::load_from_memory(bytes).ok()?.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
                Some(ctx.load_texture(format!("silk:{}", name), ci, egui::TextureOptions::NEAREST))
            })
            .clone()
    })
}

fn image_tex(ctx: &egui::Context, st: &EditorState, path: &str) -> Option<egui::TextureHandle> {
    TEX.with(|t| {
        t.borrow_mut()
            .entry(path.to_string())
            .or_insert_with(|| {
                let img = gex_assets::load_image(&st.vfs, path).ok()?;
                // Small: these are only ever shown as icons.
                let rgba = image::RgbaImage::from_raw(img.width, img.height, img.pixels)?;
                let k = 48.0 / img.width.max(img.height).max(1) as f32;
                let rgba = if k < 1.0 { image::imageops::thumbnail(&rgba, ((img.width as f32 * k) as u32).max(1), ((img.height as f32 * k) as u32).max(1)) } else { rgba };
                let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba);
                Some(ctx.load_texture(format!("icon:{}", path), ci, egui::TextureOptions::LINEAR))
            })
            .clone()
    })
}

/// Pictures changed on disk are read again.
pub fn forget(path: &str) {
    TEX.with(|t| t.borrow_mut().remove(path));
}

/// Draws an icon into a square.
pub fn paint(ui: &egui::Ui, st: &EditorState, icon: &Icon, rect: egui::Rect) {
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    let tex = match icon {
        Icon::Silk(name) => silk_tex(ui.ctx(), &own(name)).or_else(|| silk_tex(ui.ctx(), name)).or_else(|| silk_tex(ui.ctx(), "page_white")),
        Icon::Picked(name) => silk_tex(ui.ctx(), name).or_else(|| silk_tex(ui.ctx(), &own("page_white"))),
        Icon::Image(path) => image_tex(ui.ctx(), st, path).or_else(|| silk_tex(ui.ctx(), &own("picture"))),
        Icon::Color(c) => {
            let r = rect.shrink(2.0);
            ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255));
            ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0, Color32::from_black_alpha(120)), egui::StrokeKind::Inside);
            None
        }
    };
    if let Some(t) = tex {
        let size = t.size_vec2();
        let k = (rect.width() / size.x).min(rect.height() / size.y);
        // Whole pixels, so 16-pixel art stays sharp.
        let r = egui::Rect::from_center_size(rect.center(), size * k);
        let r = egui::Rect::from_min_size(egui::pos2(r.min.x.round(), r.min.y.round()), r.size());
        ui.painter().image(t.id(), r, uv, Color32::WHITE);
    }
}

/// A selectable row with an icon in front of its text (lists of objects and files).
pub fn row(ui: &mut egui::Ui, st: &EditorState, icon: &Icon, text: egui::RichText, selected: bool) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let size = egui::vec2(16.0 + 5.0 + galley.size().x + pad.x * 2.0, (galley.size().y).max(16.0) + pad.y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let vis = ui.style().interact_selectable(&resp, selected);
        if selected || resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect(rect, 0.0, vis.weak_bg_fill, vis.bg_stroke, egui::StrokeKind::Inside);
        }
        paint(ui, st, icon, egui::Rect::from_min_size(egui::pos2(rect.left() + pad.x, rect.center().y - 8.0), egui::vec2(16.0, 16.0)));
        ui.painter().galley(egui::pos2(rect.left() + pad.x + 21.0, rect.center().y - galley.size().y / 2.0), galley, vis.text_color());
    }
    resp
}

/// The window for picking an object's icon. Gives the pick ("" = the usual one).
pub fn picker(ui: &mut egui::Ui, st: &EditorState, current: &str) -> Option<String> {
    let mut pick = None;
    let id = egui::Id::new("icon picker filter");
    let mut filter: String = ui.data(|d| d.get_temp(id).unwrap_or_default());
    ui.horizontal(|ui| {
        for (value, label, tip) in [("", "Automatic", "Its picture for sprites, meshes and blueprints; its kind's icon otherwise"), ("render", "Its picture", "What it looks like: its texture or color, or the first one inside it"), ("kind", "Its kind", "The icon of its kind of object")] {
            if ui.selectable_label(current == value, label).tip(tip).clicked() {
                pick = Some(value.to_string());
            }
        }
    });
    let pack_id = egui::Id::new("icon picker pack");
    let mut oxygen: bool = ui.data(|d| d.get_temp(pack_id)).unwrap_or_else(|| current.starts_with("oxygen:") || (!names().contains(&current) && crate::view_tools::prefs().oxygen_icons));
    ui.horizontal(|ui| {
        crate::theme::segmented(ui, &mut oxygen, "Silk", "Oxygen", true);
        ui.add(egui::TextEdit::singleline(&mut filter).hint_text(if oxygen { "Search 1200 Oxygen icons" } else { "Search 1000 Silk icons" }).desired_width(f32::INFINITY));
    });
    ui.data_mut(|d| d.insert_temp(pack_id, oxygen));
    let needle = filter.trim().to_lowercase().replace(' ', if oxygen { "-" } else { "_" });
    let list: Vec<String> = if oxygen { oxygen_names().into_iter().map(|n| format!("oxygen:{}", n)).collect() } else { names().into_iter().map(String::from).collect() };
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        ui.set_width(13.0 * 22.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for name in list.iter().filter(|n| needle.is_empty() || n.contains(&needle)) {
                let name = name.as_str();
                let (rect, r) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if r.hovered() || current == name {
                    ui.painter().rect_filled(rect, 0.0, crate::theme::gray_light());
                }
                paint(ui, st, &Icon::Picked(name.to_string()), rect.shrink(2.0));
                if r.tip(name.trim_start_matches("oxygen:").replace(['_', '-'], " ")).clicked() {
                    pick = Some(name.to_string());
                }
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id, filter));
    pick
}

/// A Silk icon as an image for buttons and menus ("" gives an empty square, so text lines up).
pub fn image(ctx: &egui::Context, name: &str) -> egui::Image<'static> {
    let tex = if name.is_empty() {
        TEX.with(|t| {
            t.borrow_mut()
                .entry("silk:".into())
                .or_insert_with(|| Some(ctx.load_texture("silk:blank", egui::ColorImage::new([16, 16], vec![Color32::TRANSPARENT; 256]), egui::TextureOptions::NEAREST)))
                .clone()
        })
    } else {
        silk_tex(ctx, &own(name)).or_else(|| silk_tex(ctx, name))
    };
    match tex {
        Some(t) => egui::Image::new((t.id(), egui::vec2(16.0, 16.0))),
        None => egui::Image::new((egui::TextureId::default(), egui::vec2(16.0, 16.0))).tint(Color32::TRANSPARENT),
    }
}

/// A menu item with its icon and shortcut.
pub fn menu_item(ui: &mut egui::Ui, icon: &str, text: &str, shortcut: &str) -> egui::Response {
    let img = image(ui.ctx(), icon);
    ui.add(egui::Button::image_and_text(img, text).shortcut_text(egui::RichText::new(shortcut).color(crate::theme::text_dim())))
}
