//! Gamepads (gilrs; the browser's own in the web player): buttons become keys named "pad_a",
//! "pad_b"... and sticks become axes for AXIS("left_x") and friends, from any pad. Each pad
//! also has its own: "pad1_a", AXIS("pad2_left_x")... numbered in the order they were
//! connected (a pad that's unplugged leaves its number free for the next one). iPhone and iPad
//! read Apple's Game Controller framework instead.

use std::collections::{HashMap, HashSet};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use gilrs::{Axis, Button, GamepadId, Gilrs};

// (Android has no gamepad support here yet: no pads.)
#[cfg(target_os = "android")]
pub struct Pads;

#[cfg(target_os = "android")]
impl Pads {
    pub fn new() -> Pads {
        Pads
    }
    pub fn poll(&mut self) -> (HashSet<String>, HashMap<String, f32>) {
        (HashSet::new(), HashMap::new())
    }
}

/// iPhone and iPad: Apple's Game Controller framework (any MFi, Xbox or PlayStation pad).
#[cfg(target_os = "ios")]
pub struct Pads {
    /// Which controller has which number (index + 1), by its address while it's connected.
    slots: Vec<Option<usize>>,
}

#[cfg(target_os = "ios")]
impl Pads {
    pub fn new() -> Pads {
        Pads { slots: Vec::new() }
    }

    pub fn poll(&mut self) -> (HashSet<String>, HashMap<String, f32>) {
        use objc2_game_controller::{GCController, GCControllerButtonInput, GCControllerDirectionPad};
        let mut keys = HashSet::new();
        let mut axes = HashMap::new();
        // SAFETY: plain reads of Game Controller state on the main thread, as Apple's
        // documentation does them.
        unsafe {
            let all = GCController::controllers();
            let pads: Vec<_> = all.iter().filter_map(|c| c.extendedGamepad().map(|g| (objc2::rc::Retained::as_ptr(&c) as usize, g))).collect();
            number_pads(&mut self.slots, &pads.iter().map(|p| p.0).collect::<Vec<_>>());
            let dead = |v: f32| if v.abs() < 0.12 { 0.0 } else { v };
            for (i, slot) in self.slots.iter().enumerate() {
                let Some(g) = slot.and_then(|id| pads.iter().find(|p| p.0 == id)).map(|p| &p.1) else { continue };
                let own = format!("pad{}_", i + 1);
                let dpad: objc2::rc::Retained<GCControllerDirectionPad> = g.dpad();
                let buttons: [(Option<objc2::rc::Retained<GCControllerButtonInput>>, &str); 16] = [
                    (Some(g.buttonA()), "a"),
                    (Some(g.buttonB()), "b"),
                    (Some(g.buttonX()), "x"),
                    (Some(g.buttonY()), "y"),
                    (Some(g.leftShoulder()), "lb"),
                    (Some(g.rightShoulder()), "rb"),
                    (Some(g.leftTrigger()), "lt"),
                    (Some(g.rightTrigger()), "rt"),
                    (g.buttonOptions(), "select"),
                    (Some(g.buttonMenu()), "start"),
                    (g.leftThumbstickButton(), "ls"),
                    (g.rightThumbstickButton(), "rs"),
                    (Some(dpad.up()), "up"),
                    (Some(dpad.down()), "down"),
                    (Some(dpad.left()), "left"),
                    (Some(dpad.right()), "right"),
                ];
                for (b, name) in &buttons {
                    if b.as_ref().is_some_and(|b| b.isPressed()) {
                        keys.insert(format!("pad_{name}"));
                        keys.insert(format!("{own}{name}"));
                    }
                }
                let mut put = |name: &str, v: f32, biggest: bool| {
                    axes.insert(format!("{own}{name}"), v);
                    let e = axes.entry(name.to_string()).or_insert(0.0f32);
                    if if biggest { v.abs() > e.abs() } else { v > *e } {
                        *e = v;
                    }
                };
                // (Apple's y grows upward; GEX's downward, like the 2D world.)
                let (l, r) = (g.leftThumbstick(), g.rightThumbstick());
                put("left_x", dead(l.xAxis().value()), true);
                put("left_y", -dead(l.yAxis().value()), true);
                put("right_x", dead(r.xAxis().value()), true);
                put("right_y", -dead(r.yAxis().value()), true);
                put("lt", g.leftTrigger().value(), false);
                put("rt", g.rightTrigger().value(), false);
            }
        }
        (keys, axes)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct Pads {
    gilrs: Option<Gilrs>,
    /// Which pad has which number (index + 1).
    slots: Vec<Option<GamepadId>>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const BUTTONS: &[(Button, &str)] = &[
    (Button::South, "pad_a"),
    (Button::East, "pad_b"),
    (Button::West, "pad_x"),
    (Button::North, "pad_y"),
    (Button::LeftTrigger, "pad_lb"),
    (Button::RightTrigger, "pad_rb"),
    (Button::LeftTrigger2, "pad_lt"),
    (Button::RightTrigger2, "pad_rt"),
    (Button::Select, "pad_select"),
    (Button::Start, "pad_start"),
    (Button::LeftThumb, "pad_ls"),
    (Button::RightThumb, "pad_rs"),
    (Button::DPadUp, "pad_up"),
    (Button::DPadDown, "pad_down"),
    (Button::DPadLeft, "pad_left"),
    (Button::DPadRight, "pad_right"),
];

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Pads {
    pub fn new() -> Pads {
        Pads { gilrs: Gilrs::new().ok(), slots: Vec::new() }
    }

    /// What's held now, and the sticks/triggers (y grows downward, like the 2D world).
    pub fn poll(&mut self) -> (HashSet<String>, HashMap<String, f32>) {
        let mut keys = HashSet::new();
        let mut axes = HashMap::new();
        let Some(g) = &mut self.gilrs else { return (keys, axes) };
        while g.next_event().is_some() {}
        let connected: Vec<GamepadId> = g.gamepads().map(|(id, _)| id).collect();
        number_pads(&mut self.slots, &connected);
        let dead = |v: f32| if v.abs() < 0.12 { 0.0 } else { v };
        for (i, slot) in self.slots.iter().enumerate() {
            let Some(pad) = slot.and_then(|id| g.connected_gamepad(id)) else { continue };
            let own = format!("pad{}_", i + 1);
            for (b, name) in BUTTONS {
                if pad.is_pressed(*b) {
                    keys.insert(name.to_string());
                    keys.insert(format!("{own}{}", &name[4..]));
                }
            }
            let mut put = |name: &str, v: f32, biggest: bool| {
                axes.insert(format!("{own}{name}"), v);
                let e = axes.entry(name.to_string()).or_insert(0.0f32);
                if if biggest { v.abs() > e.abs() } else { v > *e } {
                    *e = v;
                }
            };
            for (a, name, flip) in [(Axis::LeftStickX, "left_x", 1.0), (Axis::LeftStickY, "left_y", -1.0), (Axis::RightStickX, "right_x", 1.0), (Axis::RightStickY, "right_y", -1.0)] {
                put(name, dead(pad.value(a)) * flip, true);
            }
            for (b, name) in [(Button::LeftTrigger2, "lt"), (Button::RightTrigger2, "rt")] {
                put(name, pad.button_data(b).map(|d| d.value()).unwrap_or(0.0), false);
            }
        }
        (keys, axes)
    }
}

/// Gives each connected pad a number (its slot): it keeps it while connected, a new one takes
/// the first free number.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn number_pads<T: PartialEq + Copy>(slots: &mut Vec<Option<T>>, connected: &[T]) {
    for s in slots.iter_mut() {
        if s.is_some_and(|id| !connected.contains(&id)) {
            *s = None;
        }
    }
    for id in connected {
        if !slots.contains(&Some(*id)) {
            match slots.iter_mut().find(|s| s.is_none()) {
                Some(free) => *free = Some(*id),
                None => slots.push(Some(*id)),
            }
        }
    }
}

impl Default for Pads {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pads_keep_their_numbers_and_reuse_free_ones() {
        let mut slots = Vec::new();
        super::number_pads(&mut slots, &[7, 3]);
        assert_eq!(slots, vec![Some(7), Some(3)]);
        // Pad 1 unplugged: pad 2 stays 2; the next one plugged in becomes 1.
        super::number_pads(&mut slots, &[3]);
        assert_eq!(slots, vec![None, Some(3)]);
        super::number_pads(&mut slots, &[3, 9]);
        assert_eq!(slots, vec![Some(9), Some(3)]);
    }
}
