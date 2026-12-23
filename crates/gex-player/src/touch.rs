//! Fingers on a touch screen, for TOUCHES(): each finger's place while it's down. A finger that
//! lifts before the game's next frame still reaches that frame once.

use std::collections::BTreeMap;

use eframe::egui;

#[derive(Default)]
pub struct Fingers {
    /// Finger id → where it is in the window (points), and whether it has lifted already.
    down: BTreeMap<u64, (egui::Pos2, bool)>,
}

impl Fingers {
    /// Takes in this egui frame's touch events.
    pub fn read(&mut self, events: &[egui::Event]) {
        self.read_with(events, |p| p);
    }

    /// The same, keeping each finger's place as `place` makes it (window points → world).
    pub fn read_with(&mut self, events: &[egui::Event], place: impl Fn(egui::Pos2) -> egui::Pos2) {
        for e in events {
            if let egui::Event::Touch { id, phase, pos, .. } = e {
                match phase {
                    egui::TouchPhase::Start | egui::TouchPhase::Move => {
                        self.down.insert(id.0, (place(*pos), false));
                    }
                    egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                        if let Some(f) = self.down.get_mut(&id.0) {
                            f.1 = true;
                        }
                    }
                }
            }
        }
    }

    /// The fingers for the game's next frame, placed by `place` (window points → world);
    /// lifted ones are let go after this.
    pub fn take(&mut self, place: impl Fn(egui::Pos2) -> [f32; 2]) -> Vec<(u64, [f32; 2])> {
        let out = self.down.iter().map(|(id, (p, _))| (*id, place(*p))).collect();
        self.down.retain(|_, f| !f.1);
        out
    }
}

/// Where the mouse (or the finger acting as one) is in the window. It stays where it last was when
/// a finger lifts or the mouse leaves the window: egui has no place for it then, and a game would
/// see it jump to the corner (a dragged slider let go at 0, a quick tap pressed in the wrong place).
#[derive(Default)]
pub struct Pointer {
    at: Option<egui::Pos2>,
}

impl Pointer {
    /// Takes in this egui frame's events; None until the pointer has been over the window.
    pub fn read(&mut self, events: &[egui::Event]) -> Option<egui::Pos2> {
        for e in events {
            if let egui::Event::PointerMoved(p) | egui::Event::PointerButton { pos: p, .. } = e {
                self.at = Some(*p);
            }
        }
        self.at
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Event, TouchDeviceId, TouchId, TouchPhase};

    #[test]
    fn a_quick_tap_still_reaches_one_frame() {
        let t = |id: u64, phase, x: f32| Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos: egui::pos2(x, 0.0), force: None };
        let mut f = super::Fingers::default();
        f.read(&[t(1, TouchPhase::Start, 5.0), t(2, TouchPhase::Start, 9.0), t(1, TouchPhase::End, 5.0)]);
        let place = |p: egui::Pos2| [p.x * 2.0, p.y];
        assert_eq!(f.take(place), vec![(1, [10.0, 0.0]), (2, [18.0, 0.0])]);
        assert_eq!(f.take(place), vec![(2, [18.0, 0.0])]);
    }

    #[test]
    fn the_mouse_stays_where_the_finger_lifted() {
        let at = egui::pos2(30.0, 40.0);
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let mut p = super::Pointer::default();
        assert_eq!(p.read(&[]), None);
        // A whole tap in one frame, then nothing.
        assert_eq!(p.read(&[Event::PointerMoved(at), button(true), button(false), Event::PointerGone]), Some(at));
        assert_eq!(p.read(&[]), Some(at));
    }
}
