//! Editing a polygon Collider2D's points in the view: a handle on each corner (drag it to move
//! it, double-click it to take it away), and a dot in the middle of each edge (drag it to add a
//! corner there). The `points` property stays the one place they're kept, so typing them in
//! Properties works the same.

use eframe::egui;
use gex_core::glam::{Mat4, Vec2};
use gex_core::{ObjectId, ObjectKind, Variant};
use gex_render::Cameras;

use crate::state::EditorState;

/// Handles are this many screen points from the pointer to be grabbed.
const GRAB: f32 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Corner(usize),
    /// The edge from corner i to the next one.
    Edge(usize),
}

/// The polygon collider the view edits: the one selected object, a Collider2D whose shape is
/// polygon. Its corners in its own box (pixels from the top-left) and its drawing's matrix.
pub fn editing(st: &EditorState) -> Option<(ObjectId, Vec<Vec2>, Mat4)> {
    if st.mode_3d || st.selection.len() > 1 {
        return None;
    }
    let id = st.selected.filter(|s| st.tree.contains(*s))?;
    let n = &st.tree.objects[id];
    if n.kind != ObjectKind::Collider2D || n.text("shape") != "polygon" || st.view_flag(id, crate::panels::LOCKED_PROP) {
        return None;
    }
    let (w, h) = (n.num("width", 32.0) as f32, n.num("height", 32.0) as f32);
    let pts = gex_core::shapes::polygon(n.text("points"), w, h).into_iter().map(|p| p + Vec2::new(w, h) / 2.0).collect();
    Some((id, pts, st.tree.content_matrix(id)))
}

/// Corners (and edge middles) on the screen, in the view's pixels.
pub fn on_screen(pts: &[Vec2], m: Mat4, cams: &Cameras) -> Vec<Vec2> {
    pts.iter().map(|p| cams.world_2d_to_screen(m.transform_point3(p.extend(0.0)).truncate())).collect()
}

/// The handle under `at` (view pixels; `ppp` pixels per point): corners first.
pub fn hit(screen: &[Vec2], at: Vec2, ppp: f32) -> Option<Hit> {
    let r = GRAB * ppp;
    let near = |p: Vec2| p.distance(at) <= r;
    if let Some(i) = (0..screen.len()).filter(|i| near(screen[*i])).min_by(|a, b| screen[*a].distance(at).total_cmp(&screen[*b].distance(at))) {
        return Some(Hit::Corner(i));
    }
    (0..screen.len()).find(|i| near((screen[*i] + screen[(i + 1) % screen.len()]) / 2.0)).map(Hit::Edge)
}

/// The points as the `points` property writes them ("0,0 32,0 16,32").
pub fn format(pts: &[Vec2]) -> String {
    let num = |v: f32| {
        let v = (v * 100.0).round() / 100.0;
        if v == 0.0 { "0".to_string() } else { format!("{}", v) }
    };
    pts.iter().map(|p| format!("{},{}", num(p.x), num(p.y))).collect::<Vec<_>>().join(" ")
}

/// A point dragged to `p` (its own box), on the snap grid when there is one, else whole pixels.
pub fn snapped(p: Vec2, snap: f32) -> Vec2 {
    if snap > 0.0 { (p / snap).round() * snap } else { p.round() }
}

/// Takes corner i away; a polygon keeps at least 3.
pub fn remove(pts: &mut Vec<Vec2>, i: usize) -> bool {
    if pts.len() <= 3 || i >= pts.len() {
        return false;
    }
    pts.remove(i);
    true
}

/// While a corner is dragged: which object, which corner, and its points before the drag.
#[derive(Clone)]
struct Dragging(ObjectId, usize, String);

/// The view's handling of the polygon's handles, before anything else in the view sees the
/// pointer. True when it took the pointer (a handle was grabbed, dragged, let go or
/// double-clicked): the view then doesn't select, box-select or move objects with it.
pub fn input(ui: &egui::Ui, st: &mut EditorState, resp: &egui::Response, cams: &Cameras, to_px: &dyn Fn(egui::Pos2) -> Vec2, ppp: f32) -> bool {
    let id = egui::Id::new("polygon point drag");
    let drag = ui.data(|d| d.get_temp::<Dragging>(id));
    let Some((obj, mut pts, m)) = editing(st) else {
        ui.data_mut(|d| d.remove::<Dragging>(id));
        return false;
    };
    let write = |st: &mut EditorState, pts: &[Vec2]| {
        st.tree.objects[obj].props.insert("points".into(), Variant::Text(format(pts)));
    };
    if let Some(Dragging(o, i, before)) = drag {
        if o == obj && i < pts.len() {
            if let Some(pp) = ui.input(|i| i.pointer.latest_pos()) {
                let world = cams.screen_to_2d(to_px(pp));
                let local = m.inverse().transform_point3(world.extend(0.0)).truncate();
                let p = snapped(local, st.snap2);
                if pts[i] != p {
                    pts[i] = p;
                    write(st, &pts);
                }
            }
        }
        if resp.drag_stopped() || !resp.dragged_by(egui::PointerButton::Primary) {
            ui.data_mut(|d| d.remove::<Dragging>(id));
            // Grabbed and let go where it was: no undo step.
            let same = st.tree.get(obj).is_some_and(|n| n.text("points") == before);
            st.end_change(same);
        }
        return true;
    }
    let screen = on_screen(&pts, m, cams);
    let at = |p: Option<egui::Pos2>| p.and_then(|p| hit(&screen, to_px(p), ppp));
    if resp.drag_started_by(egui::PointerButton::Primary) {
        if let Some(h) = at(ui.input(|i| i.pointer.press_origin())) {
            let before = st.tree.objects[obj].text("points").to_string();
            st.begin_change("polygon point");
            let i = match h {
                Hit::Corner(i) => i,
                Hit::Edge(i) => {
                    let mid = (pts[i] + pts[(i + 1) % pts.len()]) / 2.0;
                    pts.insert(i + 1, snapped(mid, st.snap2));
                    // (Written now, so the drag's end sees a change even if it doesn't move.)
                    write(st, &pts);
                    i + 1
                }
            };
            ui.data_mut(|d| d.insert_temp(id, Dragging(obj, i, before)));
            return true;
        }
    }
    if resp.double_clicked() {
        if let Some(Hit::Corner(i)) = at(resp.interact_pointer_pos()) {
            if remove(&mut pts, i) {
                st.will_change("polygon point removed");
                write(st, &pts);
            }
            return true;
        }
    }
    resp.clicked() && at(resp.interact_pointer_pos()).is_some()
}

/// Draws the handles (the one under the pointer brighter).
pub fn paint(p: &egui::Painter, st: &EditorState, cams: &Cameras, origin: egui::Pos2, ppp: f32, pointer: Option<Vec2>) {
    let Some((_, pts, m)) = editing(st) else { return };
    let screen = on_screen(&pts, m, cams);
    let lit = pointer.and_then(|at| hit(&screen, at, ppp));
    let pos = |v: Vec2| origin + egui::vec2(v.x, v.y) / ppp;
    let c = crate::theme::accent();
    for (i, s) in screen.iter().enumerate() {
        let fill = if lit == Some(Hit::Corner(i)) { egui::Color32::WHITE } else { c };
        p.rect(egui::Rect::from_center_size(pos(*s), egui::vec2(8.0, 8.0)), 1.0, fill, egui::Stroke::new(1.0, egui::Color32::BLACK), egui::StrokeKind::Middle);
        let mid = (*s + screen[(i + 1) % screen.len()]) / 2.0;
        let fill = if lit == Some(Hit::Edge(i)) { egui::Color32::WHITE } else { c.gamma_multiply(0.6) };
        p.circle(pos(mid), 3.0, fill, egui::Stroke::new(1.0, egui::Color32::BLACK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_are_found_corners_first() {
        let s = [Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0)];
        assert_eq!(hit(&s, Vec2::new(98.0, 3.0), 1.0), Some(Hit::Corner(1)));
        assert_eq!(hit(&s, Vec2::new(50.0, 2.0), 1.0), Some(Hit::Edge(0)));
        assert_eq!(hit(&s, Vec2::new(50.0, 50.0), 1.0), Some(Hit::Edge(2)));
        assert_eq!(hit(&s, Vec2::new(30.0, 60.0), 1.0), None);
    }

    #[test]
    fn points_round_trip_and_keep_three() {
        let mut p = vec![Vec2::new(0.0, 0.0), Vec2::new(40.5, 0.0), Vec2::new(40.0, -2.25), Vec2::new(0.0, 40.0)];
        assert_eq!(format(&p), "0,0 40.5,0 40,-2.25 0,40");
        assert_eq!(gex_core::shapes::parse_points(&format(&p)), p);
        assert!(remove(&mut p, 1) && !remove(&mut p, 0) && p.len() == 3);
        assert_eq!(snapped(Vec2::new(13.0, 4.4), 8.0), Vec2::new(16.0, 8.0));
        assert_eq!(snapped(Vec2::new(13.4, 4.6), 0.0), Vec2::new(13.0, 5.0));
    }
}
