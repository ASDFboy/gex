//! Retro sound effects made from a handful of numbers: sfxr's synthesizer (by DrPetter; the
//! jsfxr port is public domain), rebuilt here. A `.sfx` file keeps the numbers (RON); it plays
//! like a .wav anywhere a sound goes, and SFX("coin") makes a new one while the game runs.

use serde::{Deserialize, Serialize};

pub const EXT: &str = ".sfx";
pub const RATE: u32 = 44100;

pub fn is_sfx(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(EXT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Wave {
    #[default]
    Square,
    Saw,
    Sine,
    Noise,
}

/// The numbers a sound is made from (sfxr's, most 0..1, some -1..1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub wave: Wave,
    pub attack: f32,
    pub sustain: f32,
    pub punch: f32,
    pub decay: f32,
    pub base_freq: f32,
    pub freq_limit: f32,
    pub freq_ramp: f32,
    pub freq_dramp: f32,
    pub vib_strength: f32,
    pub vib_speed: f32,
    pub arp_mod: f32,
    pub arp_speed: f32,
    pub duty: f32,
    pub duty_ramp: f32,
    pub repeat_speed: f32,
    pub pha_offset: f32,
    pub pha_ramp: f32,
    pub lpf_freq: f32,
    pub lpf_ramp: f32,
    pub lpf_resonance: f32,
    pub hpf_freq: f32,
    pub hpf_ramp: f32,
    /// Loudness, 0..1.
    pub volume: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            wave: Wave::Square,
            attack: 0.0,
            sustain: 0.3,
            punch: 0.0,
            decay: 0.4,
            base_freq: 0.3,
            freq_limit: 0.0,
            freq_ramp: 0.0,
            freq_dramp: 0.0,
            vib_strength: 0.0,
            vib_speed: 0.0,
            arp_mod: 0.0,
            arp_speed: 0.0,
            duty: 0.0,
            duty_ramp: 0.0,
            repeat_speed: 0.0,
            pha_offset: 0.0,
            pha_ramp: 0.0,
            lpf_freq: 1.0,
            lpf_ramp: 0.0,
            lpf_resonance: 0.0,
            hpf_freq: 0.0,
            hpf_ramp: 0.0,
            volume: 0.5,
        }
    }
}

/// A small random number maker (the same seed gives the same sound).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }
    fn next(&mut self) -> u32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    /// 0..x
    pub fn frnd(&mut self, x: f32) -> f32 {
        (self.next() as f64 / u32::MAX as f64) as f32 * x
    }
    /// 0..=n
    pub fn rnd(&mut self, n: u32) -> u32 {
        self.next() % (n + 1)
    }
}

/// The kinds of sound there's a maker for (name, what it sounds like).
pub const KINDS: &[(&str, &str)] = &[
    ("coin", "a pickup: a bright blip, often rising"),
    ("laser", "a shot: a falling zap"),
    ("explosion", "noise that rumbles away"),
    ("powerup", "a rising, sometimes warbling tone"),
    ("hurt", "a short falling hit"),
    ("jump", "a quick rising boop"),
    ("blip", "a menu click"),
    ("random", "anything at all"),
];

/// A new sound of a kind (see KINDS), from a seed.
pub fn make(kind: &str, seed: u64) -> Option<Params> {
    let mut r = Rng::new(seed);
    let mut p = Params::default();
    match kind {
        "coin" | "pickup" => {
            p.base_freq = 0.4 + r.frnd(0.5);
            p.attack = 0.0;
            p.sustain = r.frnd(0.1);
            p.decay = 0.1 + r.frnd(0.4);
            p.punch = 0.3 + r.frnd(0.3);
            if r.rnd(1) == 1 {
                p.arp_speed = 0.5 + r.frnd(0.2);
                p.arp_mod = 0.2 + r.frnd(0.4);
            }
        }
        "laser" | "shoot" => {
            p.wave = match r.rnd(2) {
                0 => Wave::Square,
                1 => Wave::Saw,
                _ => {
                    if r.rnd(1) == 1 {
                        if r.rnd(1) == 1 { Wave::Saw } else { Wave::Square }
                    } else {
                        Wave::Sine
                    }
                }
            };
            p.base_freq = 0.5 + r.frnd(0.5);
            p.freq_limit = (p.base_freq - 0.2 - r.frnd(0.6)).max(0.2);
            p.freq_ramp = -0.15 - r.frnd(0.2);
            if r.rnd(2) == 0 {
                p.base_freq = 0.3 + r.frnd(0.6);
                p.freq_limit = r.frnd(0.1);
                p.freq_ramp = -0.35 - r.frnd(0.3);
            }
            if r.rnd(1) == 1 {
                p.duty = r.frnd(0.5);
                p.duty_ramp = r.frnd(0.2);
            } else {
                p.duty = 0.4 + r.frnd(0.5);
                p.duty_ramp = -r.frnd(0.7);
            }
            p.attack = 0.0;
            p.sustain = 0.1 + r.frnd(0.2);
            p.decay = r.frnd(0.4);
            if r.rnd(1) == 1 {
                p.punch = r.frnd(0.3);
            }
            if r.rnd(2) == 0 {
                p.pha_offset = r.frnd(0.2);
                p.pha_ramp = -r.frnd(0.2);
            }
            if r.rnd(1) == 1 {
                p.hpf_freq = r.frnd(0.3);
            }
        }
        "explosion" => {
            p.wave = Wave::Noise;
            if r.rnd(1) == 1 {
                p.base_freq = 0.1 + r.frnd(0.4);
                p.freq_ramp = -0.1 + r.frnd(0.4);
            } else {
                p.base_freq = 0.2 + r.frnd(0.7);
                p.freq_ramp = -0.2 - r.frnd(0.2);
            }
            p.base_freq *= p.base_freq;
            if r.rnd(4) == 0 {
                p.freq_ramp = 0.0;
            }
            if r.rnd(2) == 0 {
                p.repeat_speed = 0.3 + r.frnd(0.5);
            }
            p.attack = 0.0;
            p.sustain = 0.1 + r.frnd(0.3);
            p.decay = r.frnd(0.5);
            if r.rnd(1) == 0 {
                p.pha_offset = -0.3 + r.frnd(0.9);
                p.pha_ramp = -r.frnd(0.3);
            }
            p.punch = 0.2 + r.frnd(0.6);
            if r.rnd(1) == 1 {
                p.vib_strength = r.frnd(0.7);
                p.vib_speed = r.frnd(0.6);
            }
            if r.rnd(2) == 0 {
                p.arp_speed = 0.6 + r.frnd(0.3);
                p.arp_mod = 0.8 - r.frnd(1.6);
            }
        }
        "powerup" => {
            if r.rnd(1) == 1 {
                p.wave = Wave::Saw;
            } else {
                p.duty = r.frnd(0.6);
            }
            if r.rnd(1) == 1 {
                p.base_freq = 0.2 + r.frnd(0.3);
                p.freq_ramp = 0.1 + r.frnd(0.4);
                p.repeat_speed = 0.4 + r.frnd(0.4);
            } else {
                p.base_freq = 0.2 + r.frnd(0.3);
                p.freq_ramp = 0.05 + r.frnd(0.2);
                if r.rnd(1) == 1 {
                    p.vib_strength = r.frnd(0.7);
                    p.vib_speed = r.frnd(0.6);
                }
            }
            p.attack = 0.0;
            p.sustain = r.frnd(0.4);
            p.decay = 0.1 + r.frnd(0.4);
        }
        "hurt" | "hit" => {
            p.wave = match r.rnd(2) {
                0 => Wave::Square,
                1 => Wave::Saw,
                _ => Wave::Noise,
            };
            if p.wave == Wave::Square {
                p.duty = r.frnd(0.6);
            }
            p.base_freq = 0.2 + r.frnd(0.6);
            p.freq_ramp = -0.3 - r.frnd(0.4);
            p.attack = 0.0;
            p.sustain = r.frnd(0.1);
            p.decay = 0.1 + r.frnd(0.2);
            if r.rnd(1) == 1 {
                p.hpf_freq = r.frnd(0.3);
            }
        }
        "jump" => {
            p.wave = Wave::Square;
            p.duty = r.frnd(0.6);
            p.base_freq = 0.3 + r.frnd(0.3);
            p.freq_ramp = 0.1 + r.frnd(0.2);
            p.attack = 0.0;
            p.sustain = 0.1 + r.frnd(0.3);
            p.decay = 0.1 + r.frnd(0.2);
            if r.rnd(1) == 1 {
                p.hpf_freq = r.frnd(0.3);
            }
            if r.rnd(1) == 1 {
                p.lpf_freq = 1.0 - r.frnd(0.6);
            }
        }
        "blip" | "select" => {
            p.wave = if r.rnd(1) == 1 { Wave::Saw } else { Wave::Square };
            if p.wave == Wave::Square {
                p.duty = r.frnd(0.6);
            }
            p.base_freq = 0.2 + r.frnd(0.4);
            p.attack = 0.0;
            p.sustain = 0.1 + r.frnd(0.1);
            p.decay = r.frnd(0.2);
            p.hpf_freq = 0.1;
        }
        "random" => {
            let s = |r: &mut Rng| r.frnd(2.0) - 1.0;
            p.base_freq = s(&mut r).powi(2);
            if r.rnd(1) == 1 {
                p.base_freq = s(&mut r).powi(3) + 0.5;
            }
            p.freq_limit = 0.0;
            p.freq_ramp = s(&mut r).powi(5);
            if p.base_freq > 0.7 && p.freq_ramp > 0.2 {
                p.freq_ramp = -p.freq_ramp;
            }
            if p.base_freq < 0.2 && p.freq_ramp < -0.05 {
                p.freq_ramp = -p.freq_ramp;
            }
            p.freq_dramp = s(&mut r).powi(3);
            p.duty = s(&mut r);
            p.duty_ramp = s(&mut r).powi(3);
            p.vib_strength = s(&mut r).powi(3);
            p.vib_speed = s(&mut r);
            p.attack = s(&mut r).powi(3);
            p.sustain = s(&mut r).powi(2);
            p.decay = s(&mut r);
            p.punch = r.frnd(0.8).powi(2);
            if p.attack + p.sustain + p.decay < 0.2 {
                p.sustain += 0.2 + r.frnd(0.3);
                p.decay += 0.2 + r.frnd(0.3);
            }
            p.lpf_resonance = s(&mut r);
            p.lpf_freq = 1.0 - r.frnd(1.0).powi(3);
            p.lpf_ramp = s(&mut r).powi(3);
            if p.lpf_freq < 0.1 && p.lpf_ramp < -0.05 {
                p.lpf_ramp = -p.lpf_ramp;
            }
            p.hpf_freq = r.frnd(1.0).powi(5);
            p.hpf_ramp = s(&mut r).powi(5);
            p.pha_offset = s(&mut r).powi(3);
            p.pha_ramp = s(&mut r).powi(3);
            p.repeat_speed = s(&mut r);
            p.arp_speed = s(&mut r);
            p.arp_mod = s(&mut r);
            p.wave = match r.rnd(3) {
                0 => Wave::Square,
                1 => Wave::Saw,
                2 => Wave::Sine,
                _ => Wave::Noise,
            };
        }
        _ => return None,
    }
    Some(p)
}

impl Params {
    /// The numbers changed a little (some of them), for a variation of the same sound.
    pub fn mutate(&self, seed: u64, amount: f32) -> Params {
        let mut r = Rng::new(seed);
        let mut p = self.clone();
        let a = amount.max(0.0);
        for (v, signed) in p.fields_mut() {
            if r.rnd(1) == 1 {
                *v += r.frnd(a * 2.0) - a;
                *v = if signed { v.clamp(-1.0, 1.0) } else { v.clamp(0.0, 1.0) };
            }
        }
        p
    }

    /// Every number with whether it goes below 0 (for changing them all alike).
    fn fields_mut(&mut self) -> Vec<(&mut f32, bool)> {
        vec![
            (&mut self.attack, false),
            (&mut self.sustain, false),
            (&mut self.punch, false),
            (&mut self.decay, false),
            (&mut self.base_freq, false),
            (&mut self.freq_limit, false),
            (&mut self.freq_ramp, true),
            (&mut self.freq_dramp, true),
            (&mut self.vib_strength, false),
            (&mut self.vib_speed, false),
            (&mut self.arp_mod, true),
            (&mut self.arp_speed, false),
            (&mut self.duty, false),
            (&mut self.duty_ramp, true),
            (&mut self.repeat_speed, false),
            (&mut self.pha_offset, true),
            (&mut self.pha_ramp, true),
            (&mut self.lpf_freq, false),
            (&mut self.lpf_ramp, true),
            (&mut self.lpf_resonance, false),
            (&mut self.hpf_freq, false),
            (&mut self.hpf_ramp, true),
        ]
    }

    /// The sound, as samples at RATE (mono, -1..1).
    pub fn synth(&self) -> Vec<f32> {
        Synth::new(self).run()
    }

    /// The sound as a .wav file's bytes (16-bit mono).
    pub fn wav(&self) -> Vec<u8> {
        wav(&self.synth(), RATE)
    }
}

pub fn parse(text: &str) -> Result<Params, String> {
    ron::from_str(text).map_err(|e| e.to_string())
}

pub fn to_text(p: &Params) -> String {
    ron::ser::to_string_pretty(p, ron::ser::PrettyConfig::default().indentor("  ")).unwrap_or_default()
}

/// A path that stands for a sound made while playing: "sfx:coin:42" (kind, seed) or
/// "sfx:coin:42:7" (made, then varied with another seed).
pub fn from_key(key: &str) -> Option<Params> {
    let mut it = key.strip_prefix("sfx:")?.split(':');
    let kind = it.next()?;
    let seed: u64 = it.next()?.parse().ok()?;
    let p = make(kind, seed)?;
    Some(match it.next().and_then(|s| s.parse::<u64>().ok()) {
        Some(m) => p.mutate(m, 0.05),
        None => p,
    })
}

/// Samples as a 16-bit mono .wav.
pub fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    b
}

/// The longest a sound can be (seconds).
const MAX_SECONDS: f32 = 10.0;

struct Synth<'a> {
    p: &'a Params,
    rng: Rng,
    phase: i32,
    fperiod: f64,
    fmaxperiod: f64,
    fslide: f64,
    fdslide: f64,
    period: i32,
    square_duty: f32,
    square_slide: f32,
    env_stage: usize,
    env_time: i32,
    env_length: [i32; 3],
    env_vol: f32,
    fphase: f32,
    fdphase: f32,
    iphase: i32,
    phaser_buffer: [f32; 1024],
    ipp: i32,
    noise_buffer: [f32; 32],
    fltp: f32,
    fltdp: f32,
    fltw: f32,
    fltw_d: f32,
    fltdmp: f32,
    fltphp: f32,
    flthp: f32,
    flthp_d: f32,
    vib_phase: f32,
    vib_speed: f32,
    vib_amp: f32,
    rep_time: i32,
    rep_limit: i32,
    arp_time: i32,
    arp_limit: i32,
    arp_mod: f64,
}

impl<'a> Synth<'a> {
    fn new(p: &'a Params) -> Synth<'a> {
        let mut s = Synth {
            p,
            rng: Rng::new(0x5f3759df),
            phase: 0,
            fperiod: 0.0,
            fmaxperiod: 0.0,
            fslide: 0.0,
            fdslide: 0.0,
            period: 0,
            square_duty: 0.0,
            square_slide: 0.0,
            env_stage: 0,
            env_time: 0,
            env_length: [0; 3],
            env_vol: 0.0,
            fphase: 0.0,
            fdphase: 0.0,
            iphase: 0,
            phaser_buffer: [0.0; 1024],
            ipp: 0,
            noise_buffer: [0.0; 32],
            fltp: 0.0,
            fltdp: 0.0,
            fltw: 0.0,
            fltw_d: 0.0,
            fltdmp: 0.0,
            fltphp: 0.0,
            flthp: 0.0,
            flthp_d: 0.0,
            vib_phase: 0.0,
            vib_speed: 0.0,
            vib_amp: 0.0,
            rep_time: 0,
            rep_limit: 0,
            arp_time: 0,
            arp_limit: 0,
            arp_mod: 0.0,
        };
        s.reset(false);
        s
    }

    fn reset(&mut self, restart: bool) {
        let p = self.p;
        if !restart {
            self.phase = 0;
        }
        self.fperiod = 100.0 / ((p.base_freq as f64).powi(2) + 0.001);
        self.period = self.fperiod as i32;
        self.fmaxperiod = 100.0 / ((p.freq_limit as f64).powi(2) + 0.001);
        self.fslide = 1.0 - (p.freq_ramp as f64).powi(3) * 0.01;
        self.fdslide = -(p.freq_dramp as f64).powi(3) * 0.000001;
        self.square_duty = 0.5 - p.duty * 0.5;
        self.square_slide = -p.duty_ramp * 0.00005;
        self.arp_mod = if p.arp_mod >= 0.0 { 1.0 - (p.arp_mod as f64).powi(2) * 0.9 } else { 1.0 + (p.arp_mod as f64).powi(2) * 10.0 };
        self.arp_time = 0;
        self.arp_limit = ((1.0 - p.arp_speed).powi(2) * 20000.0 + 32.0) as i32;
        if p.arp_speed >= 1.0 {
            self.arp_limit = 0;
        }
        if !restart {
            self.fltp = 0.0;
            self.fltdp = 0.0;
            self.fltw = p.lpf_freq.powi(3) * 0.1;
            self.fltw_d = 1.0 + p.lpf_ramp * 0.0001;
            self.fltdmp = (5.0 / (1.0 + p.lpf_resonance.powi(2) * 20.0) * (0.01 + self.fltw)).min(0.8);
            self.fltphp = 0.0;
            self.flthp = p.hpf_freq.powi(2) * 0.1;
            self.flthp_d = 1.0 + p.hpf_ramp * 0.0003;
            self.vib_phase = 0.0;
            self.vib_speed = p.vib_speed.powi(2) * 0.01;
            self.vib_amp = p.vib_strength * 0.5;
            self.env_vol = 0.0;
            self.env_stage = 0;
            self.env_time = 0;
            self.env_length = [(p.attack * p.attack * 100000.0) as i32, (p.sustain * p.sustain * 100000.0) as i32, (p.decay * p.decay * 100000.0) as i32];
            self.fphase = p.pha_offset.powi(2) * 1020.0;
            if p.pha_offset < 0.0 {
                self.fphase = -self.fphase;
            }
            self.fdphase = p.pha_ramp.powi(2);
            if p.pha_ramp < 0.0 {
                self.fdphase = -self.fdphase;
            }
            self.iphase = (self.fphase as i32).abs();
            self.ipp = 0;
            self.phaser_buffer = [0.0; 1024];
            for n in self.noise_buffer.iter_mut() {
                *n = self.rng.frnd(2.0) - 1.0;
            }
            self.rep_time = 0;
            self.rep_limit = ((1.0 - p.repeat_speed).powi(2) * 20000.0 + 32.0) as i32;
            if p.repeat_speed == 0.0 {
                self.rep_limit = 0;
            }
        }
    }

    fn run(mut self) -> Vec<f32> {
        let p = self.p;
        let max = (MAX_SECONDS * RATE as f32) as usize;
        let mut out = Vec::new();
        while out.len() < max {
            self.rep_time += 1;
            if self.rep_limit != 0 && self.rep_time >= self.rep_limit {
                self.rep_time = 0;
                self.reset(true);
            }
            self.arp_time += 1;
            if self.arp_limit != 0 && self.arp_time >= self.arp_limit {
                self.arp_limit = 0;
                self.fperiod *= self.arp_mod;
            }
            self.fslide += self.fdslide;
            self.fperiod *= self.fslide;
            if self.fperiod > self.fmaxperiod {
                self.fperiod = self.fmaxperiod;
                if p.freq_limit > 0.0 {
                    break;
                }
            }
            let mut rfperiod = self.fperiod as f32;
            if self.vib_amp > 0.0 {
                self.vib_phase += self.vib_speed;
                rfperiod = self.fperiod as f32 * (1.0 + self.vib_phase.sin() * self.vib_amp);
            }
            self.period = (rfperiod as i32).max(8);
            self.square_duty = (self.square_duty + self.square_slide).clamp(0.0, 0.5);
            self.env_time += 1;
            if self.env_time > self.env_length[self.env_stage] {
                self.env_time = 0;
                self.env_stage += 1;
                if self.env_stage == 3 {
                    break;
                }
            }
            let len = self.env_length[self.env_stage].max(1) as f32;
            let t = self.env_time as f32 / len;
            self.env_vol = match self.env_stage {
                0 => t,
                1 => 1.0 + (1.0 - t) * 2.0 * p.punch,
                _ => 1.0 - t,
            };
            self.fphase += self.fdphase;
            self.iphase = (self.fphase as i32).abs().min(1023);
            if self.flthp_d != 0.0 {
                self.flthp = (self.flthp * self.flthp_d).clamp(0.00001, 0.1);
            }
            let mut ssample = 0.0;
            for _ in 0..8 {
                self.phase += 1;
                if self.phase >= self.period {
                    self.phase %= self.period;
                    if p.wave == Wave::Noise {
                        for n in self.noise_buffer.iter_mut() {
                            *n = self.rng.frnd(2.0) - 1.0;
                        }
                    }
                }
                let fp = self.phase as f32 / self.period as f32;
                let mut sample = match p.wave {
                    Wave::Square => {
                        if fp < self.square_duty {
                            0.5
                        } else {
                            -0.5
                        }
                    }
                    Wave::Saw => 1.0 - fp * 2.0,
                    Wave::Sine => (fp * 2.0 * std::f32::consts::PI).sin(),
                    Wave::Noise => self.noise_buffer[((self.phase * 32 / self.period) as usize).min(31)],
                };
                // Low-pass filter.
                let pp = self.fltp;
                self.fltw = (self.fltw * self.fltw_d).clamp(0.0, 0.1);
                if p.lpf_freq != 1.0 {
                    self.fltdp += (sample - self.fltp) * self.fltw;
                    self.fltdp -= self.fltdp * self.fltdmp;
                } else {
                    self.fltp = sample;
                    self.fltdp = 0.0;
                }
                self.fltp += self.fltdp;
                // High-pass filter.
                self.fltphp += self.fltp - pp;
                self.fltphp -= self.fltphp * self.flthp;
                sample = self.fltphp;
                // Phaser.
                self.phaser_buffer[(self.ipp & 1023) as usize] = sample;
                sample += self.phaser_buffer[((self.ipp - self.iphase + 1024) & 1023) as usize];
                self.ipp = (self.ipp + 1) & 1023;
                ssample += sample * self.env_vol;
            }
            // (sfxr: master 0.05, x2 volume, x4 when written to a file.)
            let s = ssample / 8.0 * 0.05 * 2.0 * p.volume * 4.0;
            out.push(s.clamp(-1.0, 1.0));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_makes_a_sound() {
        for (k, _) in KINDS {
            for seed in 0..20 {
                let p = make(k, seed).unwrap();
                let s = p.synth();
                assert!(!s.is_empty(), "{} {}", k, seed);
                assert!(s.len() <= (MAX_SECONDS * RATE as f32) as usize);
                assert!(s.iter().all(|x| x.is_finite()));
                // Some of it is actually heard.
                if *k != "random" {
                    assert!(s.iter().any(|x| x.abs() > 0.01), "{} {} is silent", k, seed);
                }
                assert_eq!(make(k, seed).unwrap(), p, "the same seed gives the same sound");
                let back = parse(&to_text(&p)).unwrap();
                assert_eq!(back, p);
            }
        }
        let w = make("coin", 3).unwrap().wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert!(from_key("sfx:jump:5").is_some() && from_key("sfx:jump:5:2").is_some() && from_key("sfx:nope:1").is_none());
    }
}
