//! Animation clips (made in the editor's Timeline): property values keyed over time, for objects
//! around an Animator object. Saved as `.anim` files (RON).

use serde::{Deserialize, Serialize};

use crate::tree::BlueprintTree;
use crate::{ObjectId, Variant};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AnimFile {
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    /// Seconds.
    pub length: f32,
    #[serde(default)]
    pub looped: bool,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    /// The object, as a path from the Animator's parent ("" = the parent itself, "Arm/Hand").
    pub target: String,
    /// A property, or a transform part: x, y, z, rotation (rotation_x...), scale_x..., visible.
    pub prop: String,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Key {
    pub t: f32,
    pub value: Variant,
    /// How it moves on to the next key: linear, in, out, in_out, step...
    #[serde(default = "linear")]
    pub ease: String,
}

fn linear() -> String {
    "linear".into()
}

impl AnimFile {
    pub fn parse(text: &str) -> Result<AnimFile, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }
    pub fn to_text(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().struct_names(false)).unwrap_or_default()
    }
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name == name)
    }
}

fn ease(kind: &str, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match kind {
        "step" => 0.0,
        "in" => t * t * t,
        "out" => 1.0 - (1.0 - t).powi(3),
        "in_out" => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
            }
        }
        _ => t,
    }
}

impl Track {
    /// The value at a time: numbers and colors blend between keys, everything else steps.
    pub fn sample(&self, t: f32) -> Option<Variant> {
        let first = self.keys.first()?;
        if t <= first.t {
            return Some(first.value.clone());
        }
        for w in self.keys.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if t >= a.t && t < b.t {
                let k = ease(&a.ease, (t - a.t) / (b.t - a.t).max(1e-6));
                return Some(match (&a.value, &b.value) {
                    (Variant::Num(x), Variant::Num(y)) => Variant::Num(x + (y - x) * k as f64),
                    (Variant::Color(x), Variant::Color(y)) => Variant::Color([0, 1, 2, 3].map(|i| x[i] + (y[i] - x[i]) * k)),
                    _ => a.value.clone(),
                });
            }
        }
        Some(self.keys.last()?.value.clone())
    }

    pub fn sort(&mut self) {
        self.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
}

/// An object's value for a track property (transform parts included).
pub fn read(tree: &BlueprintTree, id: ObjectId, prop: &str) -> Option<Variant> {
    let n = tree.get(id)?;
    let t = &n.transform;
    let f = |x: f32| Some(Variant::Num(x as f64));
    match prop {
        "x" => f(t.position.x),
        "y" => f(t.position.y),
        "z" => f(t.position.z),
        "rotation" | "rotation_z" => f(t.rotation.z),
        "rotation_x" => f(t.rotation.x),
        "rotation_y" => f(t.rotation.y),
        "scale_x" => f(t.scale.x),
        "scale_y" => f(t.scale.y),
        "scale_z" => f(t.scale.z),
        "origin_x" => f(t.origin.x),
        "origin_y" => f(t.origin.y),
        "origin_z" => f(t.origin.z),
        "origin_rotation" => f(t.origin_rotation.z),
        "visible" => Some(Variant::Bool(n.visible)),
        _ => n.props.get(prop).cloned(),
    }
}

pub fn write(tree: &mut BlueprintTree, id: ObjectId, prop: &str, v: &Variant) {
    let Some(n) = tree.get_mut(id) else { return };
    let x = v.as_f64().unwrap_or(0.0) as f32;
    let t = &mut n.transform;
    match prop {
        "x" => t.position.x = x,
        "y" => t.position.y = x,
        "z" => t.position.z = x,
        "rotation" | "rotation_z" => t.rotation.z = x,
        "rotation_x" => t.rotation.x = x,
        "rotation_y" => t.rotation.y = x,
        "scale_x" => t.scale.x = x,
        "scale_y" => t.scale.y = x,
        "scale_z" => t.scale.z = x,
        "origin_x" => t.origin.x = x,
        "origin_y" => t.origin.y = x,
        "origin_z" => t.origin.z = x,
        "origin_rotation" => t.origin_rotation.z = x,
        "visible" => n.visible = v.as_bool(),
        _ => {
            n.props.insert(prop.to_string(), v.clone());
        }
    }
}

/// The object a track's path names, from an Animator.
pub fn target(tree: &BlueprintTree, animator: ObjectId, path: &str) -> Option<ObjectId> {
    let base = tree.get(animator)?.parent.unwrap_or(animator);
    if path.is_empty() || path == "." {
        Some(base)
    } else {
        tree.find_path(Some(base), path)
    }
}

/// Puts every track of a clip at time `t`.
/// The "property" of a track whose keys call events: a key's value is a name, and when the clip
/// passes it, `on_<name>()` runs on the track's object (a footstep, a hitbox, a sound).
pub const CALL: &str = "call";

/// The event keys a clip passed moving from `from` to `to` seconds: (track's object path, event
/// name). A key counts from its own time, so one at 0 runs as the clip starts. `wrapped`: a
/// looping clip went past its end and started over; `ended`: it reached its end and stops
/// (keys at the very end count).
pub fn calls(clip: &Clip, from: f32, to: f32, wrapped: bool, ended: bool) -> Vec<(String, String)> {
    let len = clip.length.max(0.001);
    let passed = |k: f32| {
        if wrapped {
            k >= from || k < to
        } else {
            (k >= from && k < to) || (ended && k >= from && k <= len)
        }
    };
    let mut out = Vec::new();
    for tr in clip.tracks.iter().filter(|t| t.prop == CALL) {
        for k in tr.keys.iter().filter(|k| passed(k.t)) {
            if let Variant::Text(name) = &k.value {
                let name = name.trim().trim_start_matches("on_");
                if !name.is_empty() {
                    out.push((tr.target.clone(), name.to_string()));
                }
            }
        }
    }
    out
}

pub fn apply(tree: &mut BlueprintTree, animator: ObjectId, clip: &Clip, t: f32) {
    for tr in clip.tracks.iter().filter(|t| t.prop != CALL) {
        if let (Some(id), Some(v)) = (target(tree, animator, &tr.target), tr.sample(t)) {
            write(tree, id, &tr.prop, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_keys_run_once_as_the_clip_passes_them() {
        let key = |t: f32, n: &str| Key { t, value: Variant::Text(n.into()), ease: "linear".into() };
        let clip = Clip { name: "walk".into(), length: 1.0, looped: true, tracks: vec![Track { target: String::new(), prop: CALL.into(), keys: vec![key(0.0, "start"), key(0.5, "on_step_sound"), key(1.0, "end")] }] };
        let names = |v: Vec<(String, String)>| v.into_iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!(names(calls(&clip, 0.0, 0.1, false, false)), ["start"], "a key at 0 runs as it starts");
        assert!(calls(&clip, 0.1, 0.4, false, false).is_empty());
        assert_eq!(names(calls(&clip, 0.4, 0.6, false, false)), ["step_sound"], "on_ is optional");
        assert_eq!(names(calls(&clip, 0.9, 0.05, true, false)), ["start", "end"], "looping: past the end to the start again");
        assert!(calls(&clip, 0.6, 0.9, false, false).is_empty());
        assert_eq!(names(calls(&clip, 0.9, 1.0, false, true)), ["end"], "the last key when it ends");
    }

    #[test]
    fn tracks_blend_and_step() {
        let tr = Track {
            target: String::new(),
            prop: "x".into(),
            keys: vec![
                Key { t: 0.0, value: Variant::Num(0.0), ease: "linear".into() },
                Key { t: 1.0, value: Variant::Num(10.0), ease: "step".into() },
                Key { t: 2.0, value: Variant::Num(20.0), ease: "linear".into() },
            ],
        };
        assert_eq!(tr.sample(0.5), Some(Variant::Num(5.0)));
        assert_eq!(tr.sample(1.5), Some(Variant::Num(10.0)), "step holds");
        assert_eq!(tr.sample(9.0), Some(Variant::Num(20.0)));
        let f = AnimFile { clips: vec![Clip { name: "walk".into(), length: 2.0, looped: true, tracks: vec![tr] }] };
        let back = AnimFile::parse(&f.to_text()).unwrap();
        assert_eq!(back.clips[0].tracks[0].keys.len(), 3);
    }
}
