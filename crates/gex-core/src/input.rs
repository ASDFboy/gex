//! Keyboard and mouse state, using the same key names as .jlb's own graphics
//! ("a".."z", "0".."9", "f1".., "space", "enter", "escape", "left", "shift", ...), plus a name
//! for every other key (`period`, `question`, `numpad1`, `left_shift`, `capslock`,
//! `volume_up`...). Scripts may also write a key the way it's typed ("." "?") or by another
//! common name ("esc", "cmd"): `canonical` turns those into the one name GEX uses.

use std::collections::HashSet;

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub down: HashSet<String>,
    /// Went down / up since the last frame.
    pub pressed: HashSet<String>,
    pub released: HashSet<String>,
    /// Mouse position in game coordinates (2D world pixels), and buttons
    /// ("left", "right", "middle").
    pub mouse: [f32; 2],
    pub mouse_down: HashSet<String>,
    pub mouse_pressed: HashSet<String>,
    pub mouse_released: HashSet<String>,
    /// Input actions from the project: name → keys (see ProjectConfig::actions).
    pub actions: std::collections::BTreeMap<String, Vec<String>>,
}

impl Input {
    /// Keys by name; mouse buttons as "mouse_left", "mouse_right", "mouse_middle" (so the
    /// left arrow and the left button don't get mixed up).
    pub fn key_down(&self, k: &str) -> bool {
        let k = canonical(k);
        if k == "any" {
            return self.down.iter().any(|d| !self.actions.contains_key(d)) || !self.mouse_down.is_empty();
        }
        match k.strip_prefix("mouse_") {
            Some(b) => self.mouse_down.contains(b),
            None => self.down.contains(k),
        }
    }
    pub fn key_pressed(&self, k: &str) -> bool {
        let k = canonical(k);
        if k == "any" {
            return self.pressed.iter().any(|d| !self.actions.contains_key(d)) || !self.mouse_pressed.is_empty();
        }
        match k.strip_prefix("mouse_") {
            Some(b) => self.mouse_pressed.contains(b),
            None => self.pressed.contains(k),
        }
    }
    pub fn key_released(&self, k: &str) -> bool {
        let k = canonical(k);
        if k == "any" {
            return self.released.iter().any(|d| !self.actions.contains_key(d)) || !self.mouse_released.is_empty();
        }
        match k.strip_prefix("mouse_") {
            Some(b) => self.mouse_released.contains(b),
            None => self.released.contains(k),
        }
    }
    /// Applies one frame of events: what's down now, given what was down before.
    pub fn next_frame(&mut self, mut now_down: HashSet<String>, mouse: [f32; 2], mouse_down: HashSet<String>) {
        // An action is down while any of its keys is, so it gets pressed/released like a key.
        for (name, keys) in &self.actions {
            let on = keys.iter().any(|k| match canonical(k).strip_prefix("mouse_") {
                Some(b) => mouse_down.contains(b),
                None => now_down.contains(canonical(k)),
            });
            if on {
                now_down.insert(name.clone());
            }
        }
        self.pressed = now_down.difference(&self.down).cloned().collect();
        self.released = self.down.difference(&now_down).cloned().collect();
        self.mouse_pressed = mouse_down.difference(&self.mouse_down).cloned().collect();
        self.mouse_released = self.mouse_down.difference(&mouse_down).cloned().collect();
        self.down = now_down;
        self.mouse = mouse;
        self.mouse_down = mouse_down;
    }

    /// Every key, pad button and mouse button ("mouse_left"...) held now, in name order
    /// (input actions left out): for "press a key" screens and key rebinding.
    pub fn held(&self) -> Vec<String> {
        Self::listed(&self.down, &self.mouse_down, &self.actions)
    }
    /// The ones that went down since the last frame.
    pub fn just_pressed(&self) -> Vec<String> {
        Self::listed(&self.pressed, &self.mouse_pressed, &self.actions)
    }
    fn listed(keys: &HashSet<String>, buttons: &HashSet<String>, actions: &std::collections::BTreeMap<String, Vec<String>>) -> Vec<String> {
        let mut v: Vec<String> = keys.iter().filter(|k| !actions.contains_key(*k)).cloned().chain(buttons.iter().map(|b| format!("mouse_{b}"))).collect();
        v.sort();
        v
    }
}

/// The one name GEX uses for a key, from any way a script may write it: the character a key
/// types ("." → "period", "?" → "question"), or another common name ("esc" → "escape",
/// "cmd" → "super", "lshift" → "left_shift", "numpad+" → "numpad_plus"). Names GEX already
/// uses come back as they are. Expects lowercase.
pub fn canonical(k: &str) -> &str {
    match k {
        "." => "period",
        "," => "comma",
        "/" => "slash",
        "?" | "questionmark" | "question_mark" => "question",
        ";" => "semicolon",
        ":" => "colon",
        "'" | "apostrophe" => "quote",
        "\"" | "double_quote" => "doublequote",
        "\\" => "backslash",
        "|" => "pipe",
        "-" | "dash" | "hyphen" => "minus",
        "_" => "underscore",
        "+" => "plus",
        "=" | "equal" => "equals",
        "`" | "grave" => "backtick",
        "~" => "tilde",
        "[" => "open_bracket",
        "]" => "close_bracket",
        "{" => "open_brace",
        "}" => "close_brace",
        "(" => "open_paren",
        ")" => "close_paren",
        "<" => "less",
        ">" => "greater",
        "!" | "exclamation" | "exclamationmark" => "exclaim",
        "@" => "at",
        "#" => "hash",
        "$" => "dollar",
        "%" => "percent",
        "^" => "caret",
        "&" => "ampersand",
        "*" => "asterisk",
        " " => "space",
        "dot" => "period",
        "esc" => "escape",
        "return" => "enter",
        "pgup" | "page_up" => "pageup",
        "pgdn" | "page_down" => "pagedown",
        "del" => "delete",
        "ins" => "insert",
        "control" => "ctrl",
        "option" | "opt" => "alt",
        "cmd" | "command" | "win" | "windows" | "meta" | "os" => "super",
        "lshift" | "shift_left" => "left_shift",
        "rshift" | "shift_right" => "right_shift",
        "lctrl" | "ctrl_left" | "lcontrol" | "control_left" | "left_control" => "left_ctrl",
        "rctrl" | "ctrl_right" | "rcontrol" | "control_right" | "right_control" => "right_ctrl",
        "lalt" | "alt_left" | "left_option" => "left_alt",
        "ralt" | "alt_right" | "altgr" | "alt_gr" | "right_option" => "right_alt",
        "lsuper" | "super_left" | "left_cmd" | "left_win" | "left_meta" => "left_super",
        "rsuper" | "super_right" | "right_cmd" | "right_win" | "right_meta" => "right_super",
        "caps" | "caps_lock" => "capslock",
        "num_lock" => "numlock",
        "scroll_lock" => "scrolllock",
        "print" | "print_screen" | "prtsc" | "prtscn" => "printscreen",
        "break" | "pause_break" => "pause",
        "apps" | "context_menu" | "contextmenu" => "menu",
        "kp0" | "numpad_0" => "numpad0",
        "kp1" | "numpad_1" => "numpad1",
        "kp2" | "numpad_2" => "numpad2",
        "kp3" | "numpad_3" => "numpad3",
        "kp4" | "numpad_4" => "numpad4",
        "kp5" | "numpad_5" => "numpad5",
        "kp6" | "numpad_6" => "numpad6",
        "kp7" | "numpad_7" => "numpad7",
        "kp8" | "numpad_8" => "numpad8",
        "kp9" | "numpad_9" => "numpad9",
        "numpad+" | "numpad_add" | "kp_plus" => "numpad_plus",
        "numpad-" | "numpad_subtract" | "kp_minus" => "numpad_minus",
        "numpad*" | "kp_multiply" => "numpad_multiply",
        "numpad/" | "kp_divide" => "numpad_divide",
        "numpad." | "numpad_period" | "numpad_dot" | "kp_decimal" => "numpad_decimal",
        "numpad=" | "numpad_equal" => "numpad_equals",
        "numpad," => "numpad_comma",
        "kp_enter" => "numpad_enter",
        "play_pause" | "media_play" | "playpause" => "media_play_pause",
        "mute" => "volume_mute",
        "mouse_x1" | "mouse4" | "mouse_4" => "mouse_back",
        "mouse_x2" | "mouse5" | "mouse_5" => "mouse_forward",
        "pad_guide" | "pad_mode" => "pad_home",
        _ => k,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_and_mouse_names() {
        let mut i = Input::default();
        i.actions.insert("jump".into(), vec!["space".into(), "pad_a".into(), "mouse_right".into()]);
        i.next_frame(["pad_a".to_string()].into(), [0.0; 2], HashSet::new());
        assert!(i.key_down("jump") && i.key_pressed("jump"));
        i.next_frame(["space".to_string()].into(), [0.0; 2], HashSet::new());
        assert!(i.key_down("jump") && !i.key_pressed("jump"), "still held through another key");
        i.next_frame(HashSet::new(), [0.0; 2], ["right".to_string()].into());
        assert!(i.key_down("jump") && i.key_down("mouse_right") && !i.key_down("right"), "the right button isn't the right arrow");
        i.next_frame(HashSet::new(), [0.0; 2], HashSet::new());
        assert!(i.key_released("jump") && i.key_released("mouse_right"));
    }

    #[test]
    fn keys_by_character_or_other_names_and_any() {
        let mut i = Input::default();
        i.actions.insert("wait".into(), vec![".".into(), "kp5".into()]);
        i.next_frame(["period".to_string(), "question".to_string()].into(), [0.0; 2], HashSet::new());
        for k in [".", "period", "dot", "?", "question", "wait", "any"] {
            assert!(i.key_down(k) && i.key_pressed(k), "{k}");
        }
        assert!(!i.key_down("/") && !i.key_down("numpad_decimal"));
        assert_eq!(i.held(), vec!["period", "question"], "actions aren't keys");
        i.next_frame(["numpad5".to_string()].into(), [0.0; 2], ["back".to_string()].into());
        assert!(i.key_down("wait") && !i.key_pressed("wait"), "still held through the numpad's 5");
        assert!(i.key_down("mouse_x1") && i.key_pressed("mouse_back") && i.key_released("?"));
        assert_eq!(i.just_pressed(), vec!["mouse_back", "numpad5"]);
        i.next_frame(HashSet::new(), [0.0; 2], HashSet::new());
        assert!(!i.key_down("any") && i.key_released("any") && !i.key_pressed("any"));
        for (a, b) in [("esc", "escape"), ("cmd", "super"), ("lshift", "left_shift"), ("altgr", "right_alt"), ("numpad+", "numpad_plus"), ("space", "space"), ("é", "é")] {
            assert_eq!(canonical(a), b);
        }
    }
}
