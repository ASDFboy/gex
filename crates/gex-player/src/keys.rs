//! Keys the game sees: every key on the keyboard by its GEX name (gex_core::input). A held key
//! is tracked by where it is on the keyboard, so "?" (Shift+/) lets go when that key does, even
//! if Shift went first; the character a key types counts too ("é" on a French keyboard).

use std::collections::HashSet;

use eframe::egui::{self, Event, Key};

/// GEX's name for an egui key (the one name `gex_core::input::canonical` gives).
pub fn name(k: Key) -> &'static str {
    use Key::*;
    match k {
        ArrowLeft => "left",
        ArrowRight => "right",
        ArrowUp => "up",
        ArrowDown => "down",
        Escape => "escape",
        Tab => "tab",
        Backspace => "backspace",
        Enter => "enter",
        Space => "space",
        Insert => "insert",
        Delete => "delete",
        Home => "home",
        End => "end",
        PageUp => "pageup",
        PageDown => "pagedown",
        Copy => "copy",
        Cut => "cut",
        Paste => "paste",
        Colon => "colon",
        Comma => "comma",
        Backslash => "backslash",
        Slash => "slash",
        Pipe => "pipe",
        Questionmark => "question",
        Exclamationmark => "exclaim",
        OpenBracket => "open_bracket",
        CloseBracket => "close_bracket",
        OpenCurlyBracket => "open_brace",
        CloseCurlyBracket => "close_brace",
        Backtick => "backtick",
        Minus => "minus",
        Period => "period",
        Plus => "plus",
        Equals => "equals",
        Semicolon => "semicolon",
        Quote => "quote",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        A => "a",
        B => "b",
        C => "c",
        D => "d",
        E => "e",
        F => "f",
        G => "g",
        H => "h",
        I => "i",
        J => "j",
        K => "k",
        L => "l",
        M => "m",
        N => "n",
        O => "o",
        P => "p",
        Q => "q",
        R => "r",
        S => "s",
        T => "t",
        U => "u",
        V => "v",
        W => "w",
        X => "x",
        Y => "y",
        Z => "z",
        F1 => "f1",
        F2 => "f2",
        F3 => "f3",
        F4 => "f4",
        F5 => "f5",
        F6 => "f6",
        F7 => "f7",
        F8 => "f8",
        F9 => "f9",
        F10 => "f10",
        F11 => "f11",
        F12 => "f12",
        F13 => "f13",
        F14 => "f14",
        F15 => "f15",
        F16 => "f16",
        F17 => "f17",
        F18 => "f18",
        F19 => "f19",
        F20 => "f20",
        F21 => "f21",
        F22 => "f22",
        F23 => "f23",
        F24 => "f24",
        F25 => "f25",
        F26 => "f26",
        F27 => "f27",
        F28 => "f28",
        F29 => "f29",
        F30 => "f30",
        F31 => "f31",
        F32 => "f32",
        F33 => "f33",
        F34 => "f34",
        F35 => "f35",
        BrowserBack => "browser_back",
        ShiftLeft => "left_shift",
        ShiftRight => "right_shift",
        ControlLeft => "left_ctrl",
        ControlRight => "right_ctrl",
        AltLeft => "left_alt",
        AltRight => "right_alt",
        SuperLeft => "left_super",
        SuperRight => "right_super",
        IntlBackslash => "intl_backslash",
        Numpad0 => "numpad0",
        Numpad1 => "numpad1",
        Numpad2 => "numpad2",
        Numpad3 => "numpad3",
        Numpad4 => "numpad4",
        Numpad5 => "numpad5",
        Numpad6 => "numpad6",
        Numpad7 => "numpad7",
        Numpad8 => "numpad8",
        Numpad9 => "numpad9",
        NumpadAdd => "numpad_plus",
        NumpadSubtract => "numpad_minus",
        NumpadMultiply => "numpad_multiply",
        NumpadDivide => "numpad_divide",
        NumpadDecimal => "numpad_decimal",
        NumpadEnter => "numpad_enter",
        NumpadEqual => "numpad_equals",
        NumpadComma => "numpad_comma",
        NumLock => "numlock",
        CapsLock => "capslock",
        ScrollLock => "scrolllock",
        PrintScreen => "printscreen",
        Pause => "pause",
        ContextMenu => "menu",
        Fn => "fn",
        FnLock => "fnlock",
        BrowserForward => "browser_forward",
        BrowserRefresh => "browser_refresh",
        BrowserHome => "browser_home",
        BrowserSearch => "browser_search",
        BrowserFavorites => "browser_favorites",
        BrowserStop => "browser_stop",
        MediaPlayPause => "media_play_pause",
        MediaStop => "media_stop",
        MediaTrackNext => "media_next",
        MediaTrackPrevious => "media_previous",
        MediaSelect => "media_select",
        AudioVolumeUp => "volume_up",
        AudioVolumeDown => "volume_down",
        AudioVolumeMute => "volume_mute",
        LaunchMail => "mail",
        LaunchApp1 => "my_computer",
        LaunchApp2 => "calculator",
        Power => "power",
        Sleep => "sleep",
        WakeUp => "wake",
        Eject => "eject",
        IntlRo => "intl_ro",
        IntlYen => "intl_yen",
        Convert => "convert",
        NonConvert => "nonconvert",
        KanaMode => "kana",
        Lang1 => "lang1",
        Lang2 => "lang2",
        Lang3 => "lang3",
        Lang4 => "lang4",
        Lang5 => "lang5",
        Undo => "undo",
        Again => "redo",
        Find => "find",
        Open => "open",
        Props => "props",
        Select => "select",
    }
}

/// Keys whose place on the keyboard is what matters (digits, the numpad, left/right
/// modifiers): their own name counts too when the key types something else (Shift+1 is "!"
/// and still "1"; the numpad's 1 is "1" and "numpad1"). Letters and punctuation go by what
/// they type, since keyboards put them in different places.
fn by_place(k: Key) -> bool {
    use Key::*;
    matches!(
        k,
        Num0 | Num1
            | Num2
            | Num3
            | Num4
            | Num5
            | Num6
            | Num7
            | Num8
            | Num9
            | ShiftLeft
            | ShiftRight
            | ControlLeft
            | ControlRight
            | AltLeft
            | AltRight
            | SuperLeft
            | SuperRight
    ) || name(k).starts_with("numpad")
}

struct Held {
    /// The key's place (physical key), or its logical key when there's no place.
    at: Key,
    logical: Key,
    names: Vec<String>,
    /// Made from Copy/Cut/Paste (the key itself never came as a key): egui doesn't hold it.
    from_clipboard: bool,
}

/// Keys held and tapped, from egui's events. Feed it every frame (`read`).
#[derive(Default)]
pub struct Keys {
    held: Vec<Held>,
    taps: HashSet<String>,
}

impl Keys {
    /// Takes in this egui frame's keyboard events.
    pub fn read(&mut self, i: &egui::InputState) {
        self.read_events(&i.events);
        // A key egui no longer holds (its release went to another window) lets go here too.
        self.held.retain(|h| {
            h.from_clipboard || i.keys_down.contains(&h.logical) || i.keys_down.contains(&h.at)
        });
        if !i.focused {
            self.held.clear();
        }
    }

    fn read_events(&mut self, ev: &[Event]) {
        for (n, e) in ev.iter().enumerate() {
            match e {
                Event::Key {
                    key,
                    physical_key,
                    pressed,
                    ..
                } => {
                    let at = physical_key.unwrap_or(*key);
                    if !*pressed {
                        self.held.retain(|h| h.at != at && h.logical != *key);
                        continue;
                    }
                    let mut names = vec![name(*key).to_string()];
                    if let Some(p) = physical_key.filter(|p| *p != *key && by_place(*p)) {
                        names.push(name(p).to_string());
                    }
                    // The character it typed: the browser sends it just before the key, a
                    // desktop window just after.
                    let typed = if cfg!(target_arch = "wasm32") {
                        n.checked_sub(1).and_then(|j| ev.get(j))
                    } else {
                        ev.get(n + 1)
                    };
                    if let Some(Event::Text(t)) = typed {
                        let mut c = t.chars();
                        if let (Some(ch), None) = (c.next(), c.next()) {
                            let low: String = ch.to_lowercase().collect();
                            let k = gex_core::input::canonical(&low).to_string();
                            if !names.contains(&k) {
                                names.push(k);
                            }
                        }
                    }
                    self.press(at, *key, names, false);
                }
                // Ctrl+C/X/V come as Copy/Cut/Paste instead of keys on a desktop.
                Event::Copy => self.press(Key::C, Key::C, vec!["c".into()], true),
                Event::Cut => self.press(Key::X, Key::X, vec!["x".into()], true),
                Event::Paste(_) => self.press(Key::V, Key::V, vec!["v".into()], true),
                Event::WindowFocused(false) => self.held.clear(),
                _ => {}
            }
        }
    }

    fn press(&mut self, at: Key, logical: Key, names: Vec<String>, from_clipboard: bool) {
        self.taps.extend(names.iter().cloned());
        match self.held.iter_mut().find(|h| h.at == at) {
            Some(h) => {
                for n in names {
                    if !h.names.contains(&n) {
                        h.names.push(n);
                    }
                }
            }
            None => self.held.push(Held {
                at,
                logical,
                names,
                from_clipboard,
            }),
        }
    }

    /// Every key held now, with "shift", "ctrl", "alt" and "super" for either side.
    pub fn down(&self, m: egui::Modifiers) -> HashSet<String> {
        let mut keys: HashSet<String> = self
            .held
            .iter()
            .flat_map(|h| h.names.iter().cloned())
            .collect();
        for (on, n) in [
            (m.shift, "shift"),
            (m.ctrl, "ctrl"),
            (m.alt, "alt"),
            (
                m.mac_cmd || keys.contains("left_super") || keys.contains("right_super"),
                "super",
            ),
        ] {
            if on {
                keys.insert(n.to_string());
            }
        }
        keys
    }

    /// Keys that went down since the last call (so a tap between two game frames still counts).
    pub fn take_taps(&mut self) -> HashSet<String> {
        std::mem::take(&mut self.taps)
    }

    /// Lets go of everything (the game lost the keyboard).
    pub fn clear(&mut self) {
        self.held.clear();
        self.taps.clear();
    }
}

/// Mouse buttons held: "left", "right", "middle", "back", "forward" (KEY_DOWN("mouse_back")).
pub fn mouse_buttons(i: &egui::InputState) -> HashSet<String> {
    let mut b = HashSet::new();
    for (p, n) in BUTTONS {
        if i.pointer.button_down(*p) {
            b.insert(n.to_string());
        }
    }
    b
}

/// GEX's name for a mouse button.
pub fn button_name(b: egui::PointerButton) -> &'static str {
    BUTTONS
        .iter()
        .find(|(p, _)| *p == b)
        .map(|(_, n)| *n)
        .unwrap_or("left")
}

const BUTTONS: &[(egui::PointerButton, &str)] = &[
    (egui::PointerButton::Primary, "left"),
    (egui::PointerButton::Secondary, "right"),
    (egui::PointerButton::Middle, "middle"),
    (egui::PointerButton::Extra1, "back"),
    (egui::PointerButton::Extra2, "forward"),
];

/// The mouse wheel this frame as [sideways, up], in GEX's wheel steps (a notch is about 1),
/// straight from the wheel: Shift or Ctrl held doesn't turn it sideways or into zooming, and
/// it isn't spread over later frames.
pub fn wheel(i: &egui::InputState) -> [f32; 2] {
    let mut d = egui::Vec2::ZERO;
    for e in &i.events {
        if let Event::MouseWheel { unit, delta, .. } = e {
            d += match unit {
                egui::MouseWheelUnit::Point => *delta,
                egui::MouseWheelUnit::Line => {
                    *delta * egui::InputOptions::default().line_scroll_speed
                }
                egui::MouseWheelUnit::Page => *delta * i.viewport_rect().height(),
            };
        }
    }
    [d.x / 50.0, d.y / 50.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, physical: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(physical),
            pressed,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn every_key_has_a_gex_name() {
        let mut seen = HashSet::new();
        for k in Key::ALL {
            let n = name(*k);
            assert_eq!(
                gex_core::input::canonical(n),
                n,
                "{k:?}'s name is the one scripts get"
            );
            assert!(seen.insert(n), "two keys called {n}");
            assert_eq!(
                Key::from_name(k.name()),
                Some(*k),
                "the browser's name for {k:?} finds it"
            );
        }
    }

    #[test]
    fn question_mark_lets_go_with_its_key_and_numpad_counts_twice() {
        let mut k = Keys::default();
        // Shift, then / typing "?", then Shift lets go first, then the key (now a "/").
        k.read_events(&[
            key(Key::ShiftLeft, Key::ShiftLeft, true),
            key(Key::Questionmark, Key::Slash, true),
            Event::Text("?".into()),
        ]);
        let down = k.down(egui::Modifiers::SHIFT);
        for n in ["left_shift", "shift", "question"] {
            assert!(down.contains(n), "{n} in {down:?}");
        }
        assert!(!down.contains("slash"), "a / key typing ? isn't /");
        k.read_events(&[
            key(Key::ShiftLeft, Key::ShiftLeft, false),
            key(Key::Slash, Key::Slash, false),
        ]);
        assert!(k.down(egui::Modifiers::NONE).is_empty(), "nothing stuck");
        assert!(k.take_taps().contains("question"));
        k.read_events(&[
            key(Key::Num1, Key::Numpad1, true),
            key(Key::Exclamationmark, Key::Num1, true),
            Event::Text("é".into()),
        ]);
        let down = k.down(egui::Modifiers::NONE);
        for n in ["1", "numpad1", "exclaim"] {
            assert!(down.contains(n), "{n} in {down:?}");
        }
        assert_eq!(
            down.contains("é"),
            !cfg!(target_arch = "wasm32"),
            "the typed character goes with its key"
        );
    }

    #[test]
    fn ctrl_c_is_still_c() {
        let mut k = Keys::default();
        k.read_events(&[key(Key::ControlLeft, Key::ControlLeft, true), Event::Copy]);
        assert!(k.down(egui::Modifiers::CTRL).contains("c"));
        k.read_events(&[key(Key::C, Key::C, false)]);
        assert!(!k.down(egui::Modifiers::CTRL).contains("c"));
    }
}
