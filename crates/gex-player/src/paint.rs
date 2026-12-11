//! Drawing a game into an egui window: the render list through gex-render, then the picture,
//! 3D labels and the fade; and the keys and buttons the game sees.

use std::collections::HashSet;

use eframe::egui::{self, Color32, Pos2, Rect};
use egui_wgpu::wgpu;
use gex_core::glam::Vec2;
use gex_core::render::RenderList;
use gex_render::{Cameras, Overlay, Renderer};

/// egui key → the key names .jlb uses.
pub fn key_name(k: egui::Key) -> Option<String> {
    use egui::Key::*;
    Some(match k {
        ArrowLeft => "left".into(),
        ArrowRight => "right".into(),
        ArrowUp => "up".into(),
        ArrowDown => "down".into(),
        Space => "space".into(),
        Enter => "enter".into(),
        Escape => "escape".into(),
        Tab => "tab".into(),
        Backspace => "backspace".into(),
        Delete => "delete".into(),
        Insert => "insert".into(),
        Home => "home".into(),
        End => "end".into(),
        PageUp => "pageup".into(),
        PageDown => "pagedown".into(),
        _ => {
            let n = k.name();
            if (n.len() == 1 && n.chars().all(|c| c.is_ascii_alphanumeric())) || (n.starts_with('F') && n[1..].parse::<u32>().is_ok()) {
                n.to_ascii_lowercase()
            } else {
                return None;
            }
        }
    })
}

pub fn input_keys(i: &egui::InputState) -> HashSet<String> {
    let mut keys: HashSet<String> = i.keys_down.iter().filter_map(|k| key_name(*k)).collect();
    if i.modifiers.shift {
        keys.insert("shift".into());
    }
    if i.modifiers.ctrl {
        keys.insert("ctrl".into());
    }
    if i.modifiers.alt {
        keys.insert("alt".into());
    }
    keys
}

pub fn mouse_buttons(i: &egui::InputState) -> HashSet<String> {
    let mut b = HashSet::new();
    if i.pointer.primary_down() {
        b.insert("left".to_string());
    }
    if i.pointer.secondary_down() {
        b.insert("right".to_string());
    }
    if i.pointer.middle_down() {
        b.insert("middle".to_string());
    }
    b
}

/// Renders a list into the viewport texture and paints it (plus labels) into `rect`.
/// The color of the bars around a scaled game picture.
pub fn bar_color(d: &gex_core::settings::Display) -> Color32 {
    let c = d.bar_color;
    Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8)
}

/// Where UI objects (laid out in the game's resolution) go on screen: a point mapping and
/// points per game pixel. `view` is where the game's picture is shown.
/// How much of the window shows, in the game's own pixels (`ui_mapping`'s box is `design`):
/// bigger than `design` only with scale mode expand on a window of another shape.
pub fn ui_visible(d: &gex_core::settings::Display, design: Vec2, view: Rect) -> Vec2 {
    if d.scale_mode != "expand" {
        return design;
    }
    let size = Vec2::new(view.width(), view.height());
    let f = (size.x / design.x).min(size.y / design.y);
    if f > 0.0 { size / f } else { design }
}

pub fn ui_mapping(d: &gex_core::settings::Display, design: Vec2, view: Rect) -> (impl Fn(Vec2) -> Pos2, f32) {
    let size = Vec2::new(view.width(), view.height());
    let (k, fit) = if d.scale_mode == "expand" {
        // The picture is the window's size: UI keeps its shape, centred and scaled to fit.
        let f = (size.x / design.x).min(size.y / design.y);
        (Vec2::splat(f), f)
    } else {
        let k = size / design;
        (k, k.x.min(k.y))
    };
    let center = Vec2::new(view.center().x, view.center().y);
    (move |p: Vec2| { let s = (p - design / 2.0) * k + center; Pos2::new(s.x, s.y) }, fit)
}

/// Draws a render list into `rect` (the picture is drawn at `cams.size` pixels and scaled
/// to fill the rect; `nearest` keeps scaled pixels sharp).
pub fn paint_list(ui: &egui::Ui, rs: &egui_wgpu::RenderState, renderer: &mut Option<Renderer>, tex_id: &mut Option<egui::TextureId>, vfs: &gex_assets::Vfs, rect: Rect, list: &RenderList, cams: &Cameras, overlay: &Overlay, nearest: bool) -> Vec<String> {
    let r = renderer.get_or_insert_with(|| Renderer::new(&rs.device, &rs.queue));
    let new_target = r.render(&rs.device, &rs.queue, vfs, cams.size, list, cams, overlay);
    if r.loading() {
        // Pictures loading in the background show as soon as they're ready.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
    let view = r.target_view().unwrap();
    let filter = if nearest { wgpu::FilterMode::Nearest } else { wgpu::FilterMode::Linear };
    {
        let mut egui_r = rs.renderer.write();
        match tex_id {
            None => *tex_id = Some(egui_r.register_native_texture(&rs.device, view, filter)),
            Some(id) => {
                let key = egui::Id::new(("gex texture filter", *id));
                let was = ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                if new_target || was != nearest {
                    egui_r.update_egui_texture_from_wgpu_texture(&rs.device, view, filter, *id);
                }
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("gex texture filter", tex_id.unwrap())), nearest));
    }
    let painter = ui.painter_at(rect);
    painter.image(tex_id.unwrap(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    // Drawn pixels → points on screen.
    let ky = rect.height() / cams.size[1].max(1) as f32;
    // (2D labels are drawn by the renderer, in layer order with the sprites.)
    // Label3D: text at a 3D point, facing the screen.
    if cams.draw_3d {
        for l in &list.labels_3d {
            let c = cams.view_proj_3d * l.pos.extend(1.0);
            if c.w <= 0.01 {
                continue;
            }
            let ndc = c.truncate() / c.w;
            if ndc.x.abs() > 1.2 || ndc.y.abs() > 1.2 || ndc.z > 1.0 {
                continue;
            }
            let at = Pos2::new(rect.min.x + (ndc.x * 0.5 + 0.5) * rect.width(), rect.min.y + (0.5 - ndc.y * 0.5) * rect.height());
            let cl = l.color;
            let color = Color32::from_rgba_unmultiplied((cl[0] * 255.0) as u8, (cl[1] * 255.0) as u8, (cl[2] * 255.0) as u8, (cl[3] * 255.0) as u8);
            let fam = crate::text::family(ui.ctx(), vfs, &l.font);
            crate::text::paint(&painter, at, egui::Align2::CENTER_BOTTOM, &l.text, egui::FontId::new((l.size * ky).max(4.0), fam), color, ky);
        }
    }
    std::mem::take(&mut r.problems)
}

/// A blueprint-change fade over the whole game view.
pub fn paint_fade(ui: &egui::Ui, rect: Rect, c: [f32; 4]) {
    if c[3] > 0.0 {
        let to = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        ui.painter().with_clip_rect(rect).rect_filled(rect, 0.0, egui::Color32::from_rgba_unmultiplied(to(c[0]), to(c[1]), to(c[2]), to(c[3])));
    }
}

