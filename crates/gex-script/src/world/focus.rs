//! Moving through the game's UI with keys and gamepads: arrows, the d-pad or the left stick
//! move the focus between Buttons, Checkboxes and Sliders; Enter, Space or A presses (a
//! Slider takes left/right itself). On when the project's Display → ui_navigation is, or once
//! a script calls FOCUS.

use super::*;

/// UI kinds the focus can sit on.
fn focusable(k: ObjectKind) -> bool {
    matches!(k, ObjectKind::Button | ObjectKind::Checkbox | ObjectKind::Slider)
}

/// The UI that can take the focus now, with each one's middle (design pixels).
pub(crate) fn targets(tree: &BlueprintTree) -> Vec<(ObjectId, glam::Vec2, gex_core::render::UiItem)> {
    let list = gex_core::render::extract(tree);
    let design = glam::Vec2::ZERO;
    list.ui
        .into_iter()
        .filter(|it| focusable(it.kind) && !it.props.get("disabled").is_some_and(|v| v.as_bool()) && it.props.get("clickable").is_none_or(|v| v.as_bool()))
        .map(|it| (it.object, it.top_left(design) + it.size / 2.0, it))
        .collect()
}

/// The best next target from `from` going `dir` (a unit step: right is +x, down is +y): the
/// nearest one that way, sideways distance counting double.
pub(crate) fn next(from: glam::Vec2, dir: glam::Vec2, all: &[(ObjectId, glam::Vec2)], skip: ObjectId) -> Option<ObjectId> {
    all.iter()
        .filter(|(id, _)| *id != skip)
        .filter_map(|(id, c)| {
            let d = *c - from;
            let along = d.dot(dir);
            (along > 0.5).then(|| (*id, along + 2.0 * (d - dir * along).length()))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

impl Game {
    /// One frame's UI navigation (before the frame's other input events).
    pub(super) fn ui_navigate(&mut self) {
        let (dirs, press, on) = {
            let mut st = self.st.borrow_mut();
            let on = st.project.config.display.ui_navigation || st.ui_focus.is_some();
            if !on {
                return;
            }
            let pressed = |k: &str| st.input.pressed.contains(k);
            let mut dirs = Vec::new();
            for (keys, d) in [(["left", "pad_left"], glam::Vec2::NEG_X), (["right", "pad_right"], glam::Vec2::X), (["up", "pad_up"], glam::Vec2::NEG_Y), (["down", "pad_down"], glam::Vec2::Y)] {
                if keys.iter().any(|k| pressed(k)) {
                    dirs.push(d);
                }
            }
            // The left stick: a step each time it's pushed past half way.
            let stick = glam::Vec2::new(st.axes.get("left_x").copied().unwrap_or(0.0), st.axes.get("left_y").copied().unwrap_or(0.0));
            let now = if stick.length() > 0.5 { if stick.x.abs() > stick.y.abs() { glam::Vec2::new(stick.x.signum(), 0.0) } else { glam::Vec2::new(0.0, stick.y.signum()) } } else { glam::Vec2::ZERO };
            if now != glam::Vec2::ZERO && now != st.nav_stick {
                dirs.push(now);
            }
            let press = ["enter", "space", "pad_a"].iter().any(|k| pressed(k));
            st.nav_stick = now;
            (dirs, press, on)
        };
        if !on || (dirs.is_empty() && !press) {
            return;
        }
        let all = targets(&self.st.borrow().tree);
        let focus = self.st.borrow().ui_focus.filter(|f| all.iter().any(|t| t.0 == *f));
        let Some(f) = focus else {
            // Nothing focused yet: a direction starts at the top-left one.
            if !dirs.is_empty() {
                let first = all.iter().min_by(|a, b| (a.1.y, a.1.x).partial_cmp(&(b.1.y, b.1.x)).unwrap_or(std::cmp::Ordering::Equal)).map(|t| t.0);
                self.st.borrow_mut().ui_focus = first;
            }
            return;
        };
        let (_, at, item) = all.iter().find(|t| t.0 == f).unwrap();
        let points: Vec<(ObjectId, glam::Vec2)> = all.iter().map(|t| (t.0, t.1)).collect();
        for d in dirs {
            // A Slider takes left and right itself.
            if item.kind == ObjectKind::Slider && d.y == 0.0 {
                let (min, max) = (item.num("min", 0.0), item.num("max", 1.0));
                let step = item.num("step", 0.0);
                let step = if step > 0.0 { step } else { (max - min) / 20.0 };
                let v = (item.num("value", 0.5) + step * d.x as f64).clamp(min.min(max), min.max(max));
                self.ui_event(UiEvent::Slid(f, v));
                continue;
            }
            if let Some(n) = next(*at, d, &points, f) {
                self.st.borrow_mut().ui_focus = Some(n);
                return;
            }
        }
        if press {
            match item.kind {
                ObjectKind::Button => self.ui_event(UiEvent::Pressed(f)),
                ObjectKind::Checkbox => {
                    let on = item.props.get("checked").is_some_and(|v| v.as_bool());
                    self.ui_event(UiEvent::Toggled(f, !on));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_focus_goes_to_the_nearest_one_that_way() {
        use glam::Vec2;
        let mut ids = slotmap::SlotMap::<gex_core::ObjectId, ()>::with_key();
        let (a, b, c) = (ids.insert(()), ids.insert(()), ids.insert(()));
        // a at the top, b below it, c below and far to the right.
        let all = [(a, Vec2::new(100.0, 0.0)), (b, Vec2::new(100.0, 50.0)), (c, Vec2::new(400.0, 40.0))];
        assert_eq!(super::next(Vec2::new(100.0, 0.0), Vec2::Y, &all, a), Some(b));
        assert_eq!(super::next(Vec2::new(100.0, 50.0), Vec2::NEG_Y, &all, b), Some(a));
        assert_eq!(super::next(Vec2::new(100.0, 50.0), Vec2::X, &all, b), Some(c));
        assert_eq!(super::next(Vec2::new(100.0, 50.0), Vec2::NEG_X, &all, b), None);
    }
}
