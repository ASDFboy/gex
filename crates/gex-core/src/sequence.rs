//! The order a frame runs in (Assets → Sequence): which script events come first, and which
//! scripts' objects go first within each event. Kept in the project file; the default is the
//! order GEX has always used, so a project that never changed it runs exactly as before.

use serde::{Deserialize, Serialize};

/// A part of the frame that runs scripts and can be moved.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Stage {
    /// UI clicks and changes, keys, mouse buttons, the wheel, mouse over objects.
    Input,
    /// on_physics before each fixed physics step, then collision events.
    Physics,
    Step,
    Draw,
    DrawGui,
    /// TIMER and Timer objects running out.
    Timers,
    /// Tweens moving, on_tween_end.
    Tweens,
    /// Scripts waiting in WAIT going on.
    Waits,
    /// `when_x()` checks (on_x when one turns true).
    Conditions,
}

/// Work the engine does at a fixed place in the frame (it doesn't move with the stages).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// Messages from other players and online services (Play together's events, on_online).
    Network,
    /// Sprite animations and particles move on (on_animation_end).
    Animation,
    /// Videos play on (on_video_end).
    Videos,
    /// Animator clips play on (their key events, on_clip_end).
    Clips,
    /// The camera, fades and sound volumes.
    CameraSound,
    /// Spawned and removed objects (on_create, on_destroy) and SEND/EMIT events.
    Queue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Script(Stage),
    Engine(Engine),
}

/// The default order of the stages.
pub const STAGES: [Stage; 9] = [Stage::Input, Stage::Physics, Stage::Step, Stage::Draw, Stage::DrawGui, Stage::Timers, Stage::Tweens, Stage::Waits, Stage::Conditions];

/// The whole frame by default: stages in their places, engine work at its fixed places.
pub const FRAME: [Slot; 15] = [
    Slot::Engine(Engine::Network),
    Slot::Script(Stage::Input),
    Slot::Script(Stage::Physics),
    Slot::Script(Stage::Step),
    Slot::Script(Stage::Draw),
    Slot::Script(Stage::DrawGui),
    Slot::Engine(Engine::Animation),
    Slot::Script(Stage::Timers),
    Slot::Engine(Engine::Videos),
    Slot::Script(Stage::Tweens),
    Slot::Engine(Engine::Clips),
    Slot::Script(Stage::Waits),
    Slot::Engine(Engine::CameraSound),
    Slot::Script(Stage::Conditions),
    Slot::Engine(Engine::Queue),
];

impl Stage {
    /// Its name in the Sequence tab.
    pub fn title(self) -> &'static str {
        match self {
            Stage::Input => "Input",
            Stage::Physics => "Physics",
            Stage::Step => "Step",
            Stage::Draw => "Draw",
            Stage::DrawGui => "Draw GUI",
            Stage::Timers => "Timers",
            Stage::Tweens => "Tweens",
            Stage::Waits => "WAITs",
            Stage::Conditions => "Conditions",
        }
    }
    /// The events it runs.
    pub fn events(self) -> &'static str {
        match self {
            Stage::Input => "on_pressed, on_key_pressed, on_press_<key>, on_mouse_..., on_clicked",
            Stage::Physics => "on_physics(dt) each physics step, on_collide_start / on_collide / on_collide_end",
            Stage::Step => "on_step(dt)",
            Stage::Draw => "on_draw()",
            Stage::DrawGui => "on_draw_gui()",
            Stage::Timers => "on_timer, on_timer_<name>, on_timeout, on_timeout_<name>",
            Stage::Tweens => "on_tween_end",
            Stage::Waits => "scripts going on after WAIT",
            Stage::Conditions => "when_<x>() checks, then on_<x>()",
        }
    }
}

impl Engine {
    pub fn title(self) -> &'static str {
        match self {
            Engine::Network => "Network messages",
            Engine::Animation => "Animations and particles",
            Engine::Videos => "Videos",
            Engine::Clips => "Animator clips",
            Engine::CameraSound => "Camera, fades and sounds",
            Engine::Queue => "New and removed objects, sent events",
        }
    }
    pub fn events(self) -> &'static str {
        match self {
            Engine::Network => "NET_EMIT events from other players, on_online",
            Engine::Animation => "on_animation_end",
            Engine::Videos => "on_video_end",
            Engine::Clips => "clip key events, on_clip_end",
            Engine::CameraSound => "",
            Engine::Queue => "on_create, on_destroy, SEND and EMIT events",
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sequence {
    /// The stages in the order they run (empty: the default order). Stages it leaves out
    /// keep their default places among the rest; unknown or repeated ones are ignored.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<Stage>,
    /// Scripts (res:// paths) whose objects run first in every event, in this order. The
    /// rest follow in the scene tree's order (parents first, top to bottom).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub first: Vec<String>,
}

impl Sequence {
    pub fn is_default(&self) -> bool {
        self.order() == STAGES && self.first.is_empty()
    }

    /// The stages in the order they run.
    pub fn order(&self) -> [Stage; 9] {
        let mut out = STAGES;
        let mut n = 0;
        for s in &self.stages {
            if !out[..n].contains(s) {
                out[n] = *s;
                n += 1;
            }
        }
        // Left out: in their default order after the ones given.
        for s in STAGES {
            if !out[..n].contains(&s) {
                out[n] = s;
                n += 1;
            }
        }
        out
    }

    /// The whole frame: the stages fill the stage places of FRAME in this order.
    pub fn frame(&self) -> [Slot; 15] {
        if self.stages.is_empty() {
            return FRAME;
        }
        let order = self.order();
        let mut next = order.iter();
        FRAME.map(|s| match s {
            Slot::Script(_) => Slot::Script(*next.next().unwrap_or(&Stage::Step)),
            e => e,
        })
    }

    /// Where an object with these scripts goes in an event (lower first; `first.len()` for
    /// objects with none of the listed scripts).
    pub fn rank<'a>(&self, scripts: impl IntoIterator<Item = &'a str>) -> usize {
        scripts.into_iter().filter_map(|s| self.first.iter().position(|f| f == s)).min().unwrap_or(self.first.len())
    }
}
