//! The Sound maker: a .sfx file's numbers (gex_core::sfx) as buttons and sliders, played as
//! they change. Opens in a script tab; Save writes the file like a script's.

use std::cell::RefCell;

use eframe::egui::{self, RichText};
use gex_core::sfx::{self, Params, Wave};

use crate::docs::Tip as _;
use crate::state::EditorState;
use crate::theme;

thread_local! {
    static AUDIO: RefCell<Option<gex_script::audio::Audio>> = const { RefCell::new(None) };
}

/// Plays a sound now (stopping the one before).
fn play(p: &Params) {
    let bytes = p.wav();
    AUDIO.with(|a| {
        let mut a = a.borrow_mut();
        let audio = a.get_or_insert_with(Default::default);
        audio.stop_all();
        let _ = audio.play_bytes(bytes, 1.0, 1.0);
    });
}

fn seed() -> u64 {
    gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7)
}

pub fn new_sound_text() -> String {
    sfx::to_text(&sfx::make("coin", seed()).unwrap_or_default())
}

fn row(ui: &mut egui::Ui, label: &str, help: &str, v: &mut f32, signed: bool) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized([120.0, 18.0], egui::Label::new(label)).tip(help);
        ui.add(egui::Slider::new(v, if signed { -1.0..=1.0 } else { 0.0..=1.0 }).show_value(true)).drag_stopped()
    })
    .inner
}

pub fn sheet_ui(ui: &mut egui::Ui, st: &mut EditorState, res: &str) {
    let Some(text) = st.scripts.get(res).map(|s| s.text.clone()) else { return };
    let mut p = match sfx::parse(&text) {
        Ok(p) => p,
        Err(e) => {
            ui.colored_label(theme::bad(), format!("This sound effect file can't be read: {}", e));
            if ui.button("Start it over as a new sound").clicked() {
                if let Some(s) = st.scripts.get_mut(res) {
                    s.text = new_sound_text();
                }
            }
            return;
        }
    };
    let before = p.clone();
    let auto_id = egui::Id::new("sfx auto play");
    let mut auto: bool = ui.data(|d| d.get_temp(auto_id)).unwrap_or(true);
    let mut play_now = false;
    let dirty = st.scripts.get(res).is_some_and(|s| s.dirty());
    ui.horizontal(|ui| {
        if theme::primary_button(ui, "▶  Play", crate::themes::palette().play.c()).tip("Plays the sound (Space)").clicked() {
            play_now = true;
        }
        if ui.add_enabled(dirty, egui::Button::new("Save")).tip(crate::shortcuts::tip("Writes the file", "save")).clicked() {
            st.save_script(res);
        }
        if ui.button("Export .wav").tip("Saves the sound as a .wav next to this file (for other programs)").clicked() {
            let wav_res = format!("{}.wav", res.trim_end_matches(sfx::EXT));
            if let Some(path) = st.project.res_to_path(&wav_res) {
                match gex_core::disk::write(&path, p.wav()) {
                    Ok(()) => st.status = format!("saved {}", wav_res),
                    Err(e) => st.status = format!("couldn't save {}: {}", wav_res, e),
                }
            }
        }
        ui.checkbox(&mut auto, "Play on change").tip("Plays it each time you change something");
    });
    ui.data_mut(|d| d.insert_temp(auto_id, auto));
    ui.label(RichText::new("Pick a kind to make a new one; each click is different. Then change the numbers, or Vary for a close variation. In a script: PLAY_SOUND(\"this file\") or SFX(\"this file\") (a little different each time).").small().color(theme::text_dim()));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (k, help) in sfx::KINDS {
            let label = format!("{}{}", k[..1].to_uppercase(), &k[1..]);
            if ui.button(label).tip(*help).clicked() {
                if let Some(n) = sfx::make(k, seed()) {
                    p = Params { volume: p.volume, ..n };
                    play_now = true;
                }
            }
        }
        ui.separator();
        if ui.button("Vary").tip("Changes the numbers a little").clicked() {
            p = p.mutate(seed(), 0.05);
            play_now = true;
        }
    });
    ui.separator();
    let mut stopped = false;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_sized([120.0, 18.0], egui::Label::new("Wave")).tip("The basic tone: square (8-bit), saw (buzzy), sine (soft), noise (hiss and booms)");
            for (w, n) in [(Wave::Square, "Square"), (Wave::Saw, "Saw"), (Wave::Sine, "Sine"), (Wave::Noise, "Noise")] {
                if ui.selectable_label(p.wave == w, n).clicked() {
                    p.wave = w;
                    play_now = true;
                }
            }
        });
        stopped |= row(ui, "Volume", "How loud", &mut p.volume, false);
        let mut group = |ui: &mut egui::Ui, title: &str, f: &mut dyn FnMut(&mut egui::Ui) -> bool| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).strong());
            stopped |= f(ui);
        };
        group(ui, "Loudness over time", &mut |ui| {
            let mut s = row(ui, "Attack", "How long it takes to get loud", &mut p.attack, false);
            s |= row(ui, "Sustain", "How long it stays loud", &mut p.sustain, false);
            s |= row(ui, "Punch", "A loud kick at the start of the sustain", &mut p.punch, false);
            s |= row(ui, "Decay", "How long it takes to fade out", &mut p.decay, false);
            s
        });
        group(ui, "Pitch", &mut |ui| {
            let mut s = row(ui, "Start pitch", "How high it starts", &mut p.base_freq, false);
            s |= row(ui, "Lowest pitch", "It stops if it slides down to this (0: never)", &mut p.freq_limit, false);
            s |= row(ui, "Slide", "Pitch going up (+) or down (-)", &mut p.freq_ramp, true);
            s |= row(ui, "Slide change", "The slide speeding up or slowing", &mut p.freq_dramp, true);
            s
        });
        group(ui, "Vibrato", &mut |ui| {
            let mut s = row(ui, "Depth", "How much the pitch wobbles", &mut p.vib_strength, false);
            s |= row(ui, "Speed", "How fast it wobbles", &mut p.vib_speed, false);
            s
        });
        group(ui, "Jump in pitch", &mut |ui| {
            let mut s = row(ui, "Amount", "Pitch jumps up (+) or down (-) partway through (a coin's ding-ding)", &mut p.arp_mod, true);
            s |= row(ui, "When", "How soon the jump comes", &mut p.arp_speed, false);
            s
        });
        group(ui, "Square wave shape", &mut |ui| {
            let mut s = row(ui, "Duty", "Square waves only: thinner (buzzier) or fuller", &mut p.duty, false);
            s |= row(ui, "Duty sweep", "The duty changing as it plays", &mut p.duty_ramp, true);
            s
        });
        group(ui, "Repeat", &mut |ui| row(ui, "Speed", "Starts the pitch over and over (0: no)", &mut p.repeat_speed, false));
        group(ui, "Phaser", &mut |ui| {
            let mut s = row(ui, "Offset", "A swooshing echo of itself", &mut p.pha_offset, true);
            s |= row(ui, "Sweep", "The swoosh moving", &mut p.pha_ramp, true);
            s
        });
        group(ui, "Filters", &mut |ui| {
            let mut s = row(ui, "Low-pass", "Takes away the highs (1: none): muffled", &mut p.lpf_freq, false);
            s |= row(ui, "Low-pass sweep", "", &mut p.lpf_ramp, true);
            s |= row(ui, "Resonance", "A ring at the low-pass's edge", &mut p.lpf_resonance, false);
            s |= row(ui, "High-pass", "Takes away the lows: thin, tinny", &mut p.hpf_freq, false);
            s |= row(ui, "High-pass sweep", "", &mut p.hpf_ramp, true);
            s
        });
    });
    if ui.input(|i| i.key_pressed(egui::Key::Space)) && ui.ctx().memory(|m| m.focused().is_none()) {
        play_now = true;
    }
    if p != before {
        if let Some(s) = st.scripts.get_mut(res) {
            s.text = sfx::to_text(&p);
        }
    }
    if play_now || (auto && stopped) {
        play(&p);
    }
}
