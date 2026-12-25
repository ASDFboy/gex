//! Sound, with rodio. Lives on the game thread. With no sound device (a server, a test
//! machine), everything still works, silently.

use std::collections::HashMap;
use std::io::Cursor;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use rodio::Source;

/// Plays a sound in stereo with a left/right balance that can change while it plays
/// (-1 left, 0 middle, 1 right).
struct Panned<S: Source> {
    inner: S,
    pan: Arc<AtomicU32>,
    frame: [f32; 2],
    side: usize,
}

impl<S: Source> Iterator for Panned<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.side == 0 {
            let ch = self.inner.channels().get();
            let l = self.inner.next()?;
            let r = if ch >= 2 { self.inner.next().unwrap_or(l) } else { l };
            for _ in 2..ch {
                self.inner.next();
            }
            // Equal-power balance, both sides at full in the middle.
            let p = f32::from_bits(self.pan.load(Ordering::Relaxed)).clamp(-1.0, 1.0);
            let a = (p + 1.0) * std::f32::consts::FRAC_PI_4;
            let (gl, gr) = (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2);
            self.frame = [l * gl.min(1.0), r * gr.min(1.0)];
        }
        let v = self.frame[self.side];
        self.side = (self.side + 1) % 2;
        Some(v)
    }
}

impl<S: Source> Source for Panned<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(2).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        self.inner.total_duration()
    }
}

/// Tracker music (.mod, .xm, .s3m, .it), played by the module player. It plays from the
/// module it owns: the player borrows it, so the module is boxed (it never moves) and the
/// player is dropped first (fields drop in order).
struct Tracker {
    player: xmrsplayer::prelude::XmrsPlayer<'static>,
    _module: Box<xmrs::prelude::Module>,
    rate: u32,
}

impl Tracker {
    fn new(bytes: &[u8], looped: bool) -> Result<Tracker, String> {
        let module = Box::new(xmrs::prelude::Module::load(bytes).map_err(|e| format!("{:?}", e))?);
        let rate = 48_000;
        // SAFETY: the module lives in its box for as long as the player (see above).
        let m: &'static xmrs::prelude::Module = unsafe { &*(module.as_ref() as *const xmrs::prelude::Module) };
        let mut player = xmrsplayer::prelude::XmrsPlayer::new(m, rate, 0);
        // 0 loops forever; 1 plays the song once.
        player.set_max_loop_count(if looped { 0 } else { 1 });
        Ok(Tracker { player, _module: module, rate })
    }
}

impl Iterator for Tracker {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.player.next().map(|s| s as f32 / 32768.0)
    }
}

impl Source for Tracker {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(2).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(self.rate).unwrap()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Opus (.opus, or Opus in .ogg/.webm/.mka when the usual decoder can't): decoded by the
/// pure-Rust Opus decoder through Symphonia 0.6, a packet at a time.
struct Opus {
    bytes: std::sync::Arc<Vec<u8>>,
    looped: bool,
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track: u32,
    buf: Vec<f32>,
    at: usize,
    rate: u32,
    channels: u16,
}

impl Opus {
    fn open(bytes: &std::sync::Arc<Vec<u8>>) -> Result<(Box<dyn symphonia::core::formats::FormatReader>, Box<dyn symphonia::core::codecs::audio::AudioDecoder>, u32, u32, u16), String> {
        use symphonia::core::codecs::audio::AudioDecoderOptions;
        use symphonia::core::codecs::registry::CodecRegistry;
        use symphonia::core::common::Tier;
        use symphonia::core::formats::probe::Hint;
        use symphonia::core::formats::{FormatOptions, TrackType};
        use symphonia::core::io::MediaSourceStream;
        use symphonia::core::meta::MetadataOptions;
        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
        let mss = MediaSourceStream::new(Box::new(Cursor::new(Bytes(bytes.clone()))), Default::default());
        let format = symphonia::default::get_probe().probe(&Hint::new(), mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| e.to_string())?;
        let track = format.default_track(TrackType::Audio).ok_or("no sound in it")?;
        let id = track.id;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no sound in it")?.clone();
        let decoder = codecs.make_audio_decoder(&params, &AudioDecoderOptions::default()).map_err(|e| e.to_string())?;
        let rate = params.sample_rate.unwrap_or(48_000);
        let channels = params.channels.as_ref().map(|c| c.count() as u16).unwrap_or(2).max(1);
        Ok((format, decoder, id, rate, channels))
    }

    fn new(bytes: std::sync::Arc<Vec<u8>>, looped: bool) -> Result<Opus, String> {
        Opus::starting_at(bytes, looped, 0.0)
    }

    /// From `start` seconds in (a video's sound after seeking).
    fn starting_at(bytes: std::sync::Arc<Vec<u8>>, looped: bool, start: f64) -> Result<Opus, String> {
        let (mut format, mut decoder, track, rate, channels) = Opus::open(&bytes)?;
        if start > 0.0 {
            use symphonia::core::formats::{SeekMode, SeekTo};
            if let Some(time) = symphonia::core::units::Time::try_from_secs_f64(start) {
                let _ = format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(track) });
                decoder.reset();
            }
        }
        let mut o = Opus { bytes, looped, format, decoder, track, buf: Vec::new(), at: 0, rate, channels };
        // The first packet tells the real rate and channels.
        o.refill();
        Ok(o)
    }

    /// Decodes the next packet into `buf`; false at the end.
    fn refill(&mut self) -> bool {
        for _ in 0..10_000 {
            match self.format.next_packet() {
                Ok(Some(p)) if p.track_id == self.track => {
                    let Ok(d) = self.decoder.decode(&p) else { continue };
                    self.rate = d.spec().rate();
                    self.channels = (d.spec().channels().count() as u16).max(1);
                    self.buf.clear();
                    d.copy_to_vec_interleaved::<f32>(&mut self.buf);
                    self.at = 0;
                    if !self.buf.is_empty() {
                        return true;
                    }
                }
                Ok(Some(_)) => {}
                _ => {
                    if !self.looped {
                        return false;
                    }
                    let Ok((f, d, t, _, _)) = Opus::open(&self.bytes) else { return false };
                    (self.format, self.decoder, self.track) = (f, d, t);
                }
            }
        }
        false
    }
}

impl Iterator for Opus {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at >= self.buf.len() && !self.refill() {
            return None;
        }
        self.at += 1;
        Some(self.buf[self.at - 1])
    }
}

impl Source for Opus {
    fn current_span_len(&self) -> Option<usize> {
        // The rate and channels hold for the rest of this packet.
        Some(self.buf.len() - self.at.min(self.buf.len()))
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(self.channels).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(self.rate.max(1)).unwrap()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// A sound that stops (instead of taking the sound thread down) if its decoder panics on a
/// broken file: some decoders do on damaged data.
struct Guarded {
    inner: Option<Box<dyn Source + Send>>,
    channels: rodio::ChannelCount,
    rate: rodio::SampleRate,
}

impl Iterator for Guarded {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let inner = self.inner.as_mut()?;
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.next())) {
            Ok(s) => s,
            Err(_) => {
                self.inner = None;
                None
            }
        }
    }
}

impl Source for Guarded {
    fn current_span_len(&self) -> Option<usize> {
        match &self.inner {
            Some(i) => i.current_span_len(),
            None => Some(0),
        }
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.as_ref().map_or(self.channels, |i| i.channels())
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.as_ref().map_or(self.rate, |i| i.sample_rate())
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Decodes a sound file (any format the audio decoders know, or tracker music).
fn decode(bytes: std::sync::Arc<Vec<u8>>, path: &str, looped: bool) -> Result<Box<dyn Source + Send>, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decode_unguarded(bytes, path, looped))) {
        Ok(Ok(src)) => {
            let (channels, rate) = (src.channels(), src.sample_rate());
            Ok(Box::new(Guarded { inner: Some(src), channels, rate }))
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err(format!("{}: a damaged sound file", path)),
    }
}

fn decode_unguarded(bytes: std::sync::Arc<Vec<u8>>, path: &str, looped: bool) -> Result<Box<dyn Source + Send>, String> {
    if gex_assets::formats::is_tracker(path) {
        return Ok(Box::new(Tracker::new(&bytes, looped).map_err(|e| format!("{}: {}", path, e))?));
    }
    let len = bytes.len() as u64;
    let bytes2 = bytes.clone();
    let b = rodio::Decoder::builder().with_data(Cursor::new(Bytes(bytes))).with_byte_len(len).with_seekable(true);
    // (Made sounds are .wav inside.)
    let ext = if path.starts_with("sfx:") || gex_core::sfx::is_sfx(path) { "wav".to_string() } else { gex_assets::formats::extension(path) };
    let b = if ext.is_empty() { b } else { b.with_hint(&ext) };
    let err = |e: rodio::decoder::DecoderError| format!("{}: {}", path, e);
    let decoded: Result<Box<dyn Source + Send>, String> = if looped { b.build_looped().map(|d| Box::new(d) as Box<dyn Source + Send>).map_err(err) } else { b.build().map(|d| Box::new(d) as Box<dyn Source + Send>).map_err(err) };
    // Opus isn't one the usual decoder knows.
    decoded.or_else(|e| match Opus::new(bytes2, looped) {
        Ok(o) => Ok(Box::new(o) as Box<dyn Source + Send>),
        Err(_) => Err(e),
    })
}

/// Extras for a sound: balance (shared, so it can move) and an echo (delay seconds, loudness).
#[derive(Default, Clone)]
pub struct SoundFx {
    pub pan: f32,
    pub echo: Option<(f32, f32)>,
}

use gex_assets::Vfs;

/// The sounds' own mixer and the sound device that plays it. When the device goes away (the
/// Linux sound server restarts, headphones are unplugged) the mixer is taken back and given to
/// the next one, so the music and the sounds carry on.
struct Output {
    mixer: rodio::mixer::Mixer,
    sink: Option<rodio::MixerDeviceSink>,
    lost: Arc<AtomicBool>,
    /// Gets the mixer's sound back when the device's stream is dropped.
    back: std::sync::mpsc::Receiver<rodio::mixer::MixerSource>,
    /// The mixer's sound while there's no device.
    parked: Option<rodio::mixer::MixerSource>,
    since: Option<gex_core::time::Instant>,
    /// When it was first opened, until the first sound (whose time is logged).
    opened: Option<gex_core::time::Instant>,
}

/// The mixer's sound, lent to a device: comes back when it's dropped.
struct Lent {
    source: Option<rodio::mixer::MixerSource>,
    home: std::sync::mpsc::Sender<rodio::mixer::MixerSource>,
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(s) = self.source.take() {
            let _ = self.home.send(s);
        }
    }
}

impl Iterator for Lent {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // (An empty mixer gives nothing for now, not the end: the device plays on.)
        Some(self.source.as_mut().and_then(|s| s.next()).unwrap_or(0.0))
    }
}

impl Source for Lent {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.source.as_ref().unwrap().channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.source.as_ref().unwrap().sample_rate()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// A signal nobody hears, played for as long as a sound device is open. A laptop's speaker amplifier
/// (Realtek's, for one) sleeps until something other than silence comes, and then takes a while to
/// wake: with only silence before them, a game's first sounds went by unheard. It's a 20 Hz tone at
/// -50 dB (far below what an ear or a speaker does at 20 Hz) with a little noise at -80 dB, for
/// amplifiers that listen past the low tones. One round of the tone, worked out once.
#[cfg_attr(not(windows), allow(dead_code))]
fn wake_signal(rate: rodio::SampleRate) -> Vec<f32> {
    let n = (rate.get() / 20).max(1);
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    (0..n).map(|i| (i as f32 / n as f32 * std::f32::consts::TAU).sin() * 0.003 + noise() * 0.0001).collect()
}

/// Seconds between tries to find a sound device again.
const SOUND_RETRY: f32 = 2.0;

/// The system's sound device (or any that works), setting `lost` when it stops working.
fn open_sink(lost: &Arc<AtomicBool>) -> Option<rodio::MixerDeviceSink> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    use rodio::cpal::ErrorKind as K;
    let (lost, failures) = (lost.clone(), Arc::new(AtomicU32::new(0)));
    let on_error = move |e: rodio::cpal::Error| {
        let gone = match e.kind() {
            K::DeviceNotAvailable | K::StreamInvalidated | K::HostUnavailable => true,
            // One of these can pass; a dead device gives them without end.
            K::BackendError | K::Other => failures.fetch_add(1, Ordering::Relaxed) >= 5,
            _ => false,
        };
        if gone {
            if !lost.swap(true, Ordering::Relaxed) {
                log::warn!(target: "gex", "the sound device stopped working: {}", e);
            }
            // (The device's own thread would try again at once, using a whole CPU core.)
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let first = rodio::DeviceSinkBuilder::from_default_device().ok().and_then(|b| b.with_error_callback(on_error.clone()).open_stream().ok());
    let mut sink = first.or_else(|| {
        rodio::cpal::default_host()
            .output_devices()
            .ok()?
            .filter(|d| d.description().is_ok_and(|x| x.driver().is_some_and(|n| n != "null")))
            .find_map(|d| rodio::DeviceSinkBuilder::from_device(d).ok()?.with_error_callback(on_error.clone()).open_sink_or_fallback().ok())
    })?;
    sink.log_on_drop(false);
    Some(sink)
}

impl Output {
    fn open() -> Option<Output> {
        let lost = Arc::new(AtomicBool::new(false));
        let start = gex_core::time::Instant::now();
        let sink = open_sink(&lost)?;
        log::info!(target: "gex", "the sound device opened in {:.0} ms ({} Hz, {} channels)", start.elapsed().as_secs_f32() * 1000.0, sink.config().sample_rate(), sink.config().channel_count());
        let (mixer, source) = rodio::mixer::mixer(sink.config().channel_count(), sink.config().sample_rate());
        let mut out = Output { mixer, sink: None, lost, back: std::sync::mpsc::channel().1, parked: Some(source), since: None, opened: Some(gex_core::time::Instant::now()) };
        out.connect(sink);
        Some(out)
    }

    fn connect(&mut self, sink: rodio::MixerDeviceSink) {
        let (home, back) = std::sync::mpsc::channel();
        sink.mixer().add(Lent { source: self.parked.take(), home });
        #[cfg(windows)]
        sink.mixer().add(rodio::buffer::SamplesBuffer::new(NonZero::new(1).unwrap(), sink.config().sample_rate(), wake_signal(sink.config().sample_rate())).repeat_infinite());
        self.back = back;
        self.sink = Some(sink);
        self.since = None;
    }

    /// Finds a device again when the last one is gone. False while there's none.
    fn check(&mut self, open: impl FnOnce(&Arc<AtomicBool>) -> Option<rodio::MixerDeviceSink>) -> bool {
        if self.lost.swap(false, Ordering::Relaxed) && self.sink.take().is_some() {
            // (Dropping the stream ended its thread, which gave the mixer back.)
            #[cfg(not(target_arch = "wasm32"))]
            let back = self.back.recv_timeout(std::time::Duration::from_millis(500)).ok();
            // (Browsers can't wait on a clock like that, and have no such thread.)
            #[cfg(target_arch = "wasm32")]
            let back = self.back.try_recv().ok();
            self.parked = back;
            if self.parked.is_none() {
                let (mixer, source) = rodio::mixer::mixer(NonZero::new(2).unwrap(), NonZero::new(48000).unwrap());
                (self.mixer, self.parked) = (mixer, Some(source));
            }
        } else if self.sink.is_some() {
            return true;
        } else if self.since.is_some_and(|t| t.elapsed().as_secs_f32() < SOUND_RETRY) {
            return false;
        }
        self.since = Some(gex_core::time::Instant::now());
        self.lost = Arc::new(AtomicBool::new(false));
        if let Some(sink) = open(&self.lost) {
            self.connect(sink);
        }
        self.sink.is_some()
    }
}

/// Is there a sound in this folder or the ones in it (skipping hidden ones, like .git)?
#[cfg(not(target_arch = "wasm32"))]
fn has_sounds(dir: &std::path::Path, depth: usize) -> bool {
    let entries: Vec<_> = gex_core::fs::read_dir(dir).unwrap_or_default().into_iter().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).collect();
    let is_sound = |e: &gex_core::fs::Entry| {
        let name = e.file_name().to_string_lossy().into_owned();
        !e.is_dir() && (gex_assets::formats::is_audio(&name) || gex_core::sfx::is_sfx(&name))
    };
    entries.iter().any(is_sound) || depth < 16 && entries.iter().any(|e| e.is_dir() && has_sounds(&e.path(), depth + 1))
}

pub struct Audio {
    device: Option<Output>,
    tried: bool,
    /// The sound device being opened ahead of the first sound (see `open_early`).
    #[cfg(not(target_arch = "wasm32"))]
    opening: Option<std::sync::mpsc::Receiver<Option<Output>>>,
    /// Keeps the thread that opened it for as long as the device is used (dropped after it): on
    /// Windows a device belongs to the thread it was opened on.
    #[cfg(not(target_arch = "wasm32"))]
    opener: Option<std::sync::mpsc::Sender<()>>,
    players: HashMap<u64, rodio::Player>,
    /// Sound object → the sound it's playing.
    pub by_object: HashMap<gex_core::ObjectId, u64>,
    /// The music (MUSIC) and its id; kept apart from the other sounds.
    music: Option<(u64, rodio::Player)>,
    /// Each sound's own volume (before `master`), the music's too, so changing the master
    /// volume reaches sounds that are already playing.
    volumes: HashMap<u64, f32>,
    /// Each playing sound's pitch, when it was given one.
    pitches: HashMap<u64, f32>,
    /// Each playing sound's balance.
    pans: HashMap<u64, Arc<AtomicU32>>,
    next: u64,
    pub master: f32,
    /// Decoded-file cache: path → bytes.
    cache: HashMap<String, std::sync::Arc<Vec<u8>>>,
    /// While held (the game's window not focused): the sounds that were playing, and the music.
    held: Option<(Vec<u64>, bool)>,
}

impl Default for Audio {
    fn default() -> Self {
        Audio { device: None, tried: false, #[cfg(not(target_arch = "wasm32"))] opening: None, #[cfg(not(target_arch = "wasm32"))] opener: None, players: HashMap::new(), by_object: HashMap::new(), music: None, volumes: HashMap::new(), pitches: HashMap::new(), pans: HashMap::new(), next: 1, master: 1.0, cache: HashMap::new(), held: None }
    }
}

struct Bytes(std::sync::Arc<Vec<u8>>);
impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl Audio {
    /// Opens the sound device as the game starts, beside it, when the game has sounds. Opening
    /// can take most of a second and a sleeping speaker or headset longer still to wake: left to
    /// the first sound, that stopped the game and the first sounds weren't heard. (A game with no
    /// sounds leaves the device alone. In a browser the first sound opens it: before the player
    /// has pressed something it isn't allowed to play.)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_early(&mut self, project: &std::path::Path) {
        let project = project.to_path_buf();
        self.open_early_with(move || if has_sounds(&project, 0) { Output::open() } else { None });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_early_with(&mut self, open: impl FnOnce() -> Option<Output> + Send + 'static) {
        if self.tried || self.opening.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (opener, done) = std::sync::mpsc::channel::<()>();
        let work = move || {
            let device = open();
            let opened = device.is_some();
            if tx.send(device).is_ok() && opened {
                let _ = done.recv();
            }
        };
        if std::thread::Builder::new().name("sound device".into()).spawn(work).is_ok() {
            (self.opening, self.opener) = (Some(rx), Some(opener));
        }
    }

    /// Where sounds are played (None with no sound device, also while it's gone).
    fn device(&mut self) -> Option<&rodio::mixer::Mixer> {
        if !self.tried {
            self.tried = true;
            // (Opened already, or as good as: only what's left of it is waited for.)
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.device = self.opening.take().and_then(|o| o.recv().ok()).flatten();
            }
            if self.device.is_none() {
                self.device = Output::open();
            }
        }
        if let Some(t) = self.device.as_mut().and_then(|d| d.opened.take()) {
            log::info!(target: "gex", "the first sound came {:.0} ms after the sound device opened", t.elapsed().as_secs_f32() * 1000.0);
        }
        self.device.as_ref().filter(|d| d.sink.is_some()).map(|d| &d.mixer)
    }

    /// Every frame: goes over to another sound device when this one is gone. Sounds end if
    /// there's none (nothing may wait for them forever); the music carries on once there is.
    fn check_device(&mut self) {
        if self.device.as_mut().is_some_and(|d| !d.check(open_sink)) {
            for (_, p) in self.players.drain() {
                p.stop();
            }
        }
    }

    fn bytes(&mut self, vfs: &Vfs, path: &str) -> Result<std::sync::Arc<Vec<u8>>, String> {
        // A sound made while playing (SFX): made each time (each is different), not kept.
        if path.starts_with("sfx:") {
            let p = gex_core::sfx::from_key(path).ok_or_else(|| format!("{}: not a kind of sound SFX makes", path))?;
            return Ok(std::sync::Arc::new(p.wav()));
        }
        if let Some(b) = self.cache.get(path) {
            return Ok(b.clone());
        }
        let raw = vfs.read(path)?;
        // A .sfx file: the numbers a sound is made from (Sound maker).
        let raw = if gex_core::sfx::is_sfx(path) {
            let text = String::from_utf8(raw).map_err(|_| format!("{}: not a sound effect file", path))?;
            gex_core::sfx::parse(&text).map_err(|e| format!("{}: {}", path, e))?.wav()
        } else {
            raw
        };
        let b = std::sync::Arc::new(raw);
        self.cache.insert(path.to_string(), b.clone());
        Ok(b)
    }

    /// Starts a sound. Gives its id (0 when there's no sound device).
    pub fn play(&mut self, vfs: &Vfs, path: &str, volume: f32, pitch: f32, looped: bool) -> Result<u64, String> {
        self.play_fx(vfs, path, volume, pitch, looped, SoundFx::default())
    }

    /// Like `play`, with balance and echo.
    pub fn play_fx(&mut self, vfs: &Vfs, path: &str, volume: f32, pitch: f32, looped: bool, fx: SoundFx) -> Result<u64, String> {
        let bytes = self.bytes(vfs, path)?;
        let master = self.master;
        let Some(dev) = self.device() else {
            // No sound device: still check the file can be decoded, so problems show up.
            decode(bytes, path, false)?;
            return Ok(0);
        };
        let player = rodio::Player::connect_new(dev);
        let src = decode(bytes, path, looped)?;
        let src: Box<dyn Source + Send> = match fx.echo {
            Some((delay, amount)) if amount > 0.0 => Box::new(src.buffered().reverb(std::time::Duration::from_secs_f32(delay.clamp(0.01, 2.0)), amount.clamp(0.0, 0.95))),
            _ => src,
        };
        let pan = Arc::new(AtomicU32::new(fx.pan.to_bits()));
        player.append(Panned { inner: src, pan: pan.clone(), frame: [0.0; 2], side: 0 });
        player.set_volume(volume * master);
        player.set_speed(pitch.max(0.01));
        let id = self.next;
        self.next += 1;
        self.players.insert(id, player);
        self.volumes.insert(id, volume);
        self.pans.insert(id, pan);
        self.pitches.insert(id, pitch);
        Ok(id)
    }

    /// Plays a sound from its bytes (a .wav), like `play` (the Sound maker's preview).
    pub fn play_bytes(&mut self, bytes: Vec<u8>, volume: f32, pitch: f32) -> Result<u64, String> {
        let master = self.master;
        let Some(dev) = self.device() else { return Ok(0) };
        let player = rodio::Player::connect_new(dev);
        player.append(decode(std::sync::Arc::new(bytes), "sound.wav", false)?);
        player.set_volume(volume * master);
        player.set_speed(pitch.max(0.01));
        let id = self.next;
        self.next += 1;
        self.players.insert(id, player);
        self.volumes.insert(id, volume);
        Ok(id)
    }

    /// A video's sound (the sound track of an .mp4), from `start` seconds in.
    pub fn play_track(&mut self, vfs: &Vfs, path: &str, volume: f32, start: f64) -> Result<u64, String> {
        let bytes = self.bytes(vfs, path)?;
        let master = self.master;
        let Some(dev) = self.device() else { return Ok(0) };
        let player = rodio::Player::connect_new(dev);
        let src = Opus::starting_at(bytes, false, start).map_err(|e| format!("{}: {}", path, e))?;
        let (channels, rate) = (src.channels(), src.sample_rate());
        player.append(Guarded { inner: Some(Box::new(src)), channels, rate });
        player.set_volume(volume * master);
        let id = self.next;
        self.next += 1;
        self.players.insert(id, player);
        self.volumes.insert(id, volume);
        Ok(id)
    }

    /// Holds a sound where it is (false) or carries it on (true).
    pub fn set_playing(&mut self, id: u64, on: bool) {
        if let Some(p) = self.players.get(&id) {
            if on {
                p.play();
            } else {
                p.pause();
            }
        }
    }

    /// Holds every sound and the music where they are (true), or carries on the ones that
    /// were playing (false); ones the game had paused itself stay paused.
    pub fn hold(&mut self, on: bool) {
        if on && self.held.is_none() {
            let ids: Vec<u64> = self.players.iter().filter(|(_, p)| !p.is_paused()).map(|(id, _)| *id).collect();
            for id in &ids {
                self.players[id].pause();
            }
            let music = self.music.as_ref().is_some_and(|m| !m.1.is_paused());
            if music {
                self.music.as_ref().unwrap().1.pause();
            }
            self.held = Some((ids, music));
        } else if !on {
            if let Some((ids, music)) = self.held.take() {
                for id in ids {
                    if let Some(p) = self.players.get(&id) {
                        p.play();
                    }
                }
                if let (true, Some(m)) = (music, &self.music) {
                    m.1.play();
                }
            }
        }
    }

    pub fn stop(&mut self, id: u64) {
        if let Some(p) = self.players.remove(&id) {
            p.stop();
        }
        if self.music.as_ref().is_some_and(|(m, _)| *m == id) {
            self.music.take().unwrap().1.stop();
        }
        self.volumes.remove(&id);
    }

    pub fn stop_all(&mut self) {
        for (_, p) in self.players.drain() {
            p.stop();
        }
        if let Some((_, m)) = self.music.take() {
            m.stop();
        }
        self.volumes.clear();
        self.by_object.clear();
    }

    pub fn playing(&self, id: u64) -> bool {
        self.players.get(&id).is_some_and(|p| !p.empty())
    }

    pub fn set_pan(&mut self, id: u64, pan: f32) {
        if let Some(p) = self.pans.get(&id) {
            p.store(pan.to_bits(), Ordering::Relaxed);
        }
    }

    /// A playing sound's pitch (a Sound object's `pitch`, changed while it plays).
    pub fn set_pitch(&mut self, id: u64, pitch: f32) {
        let Some(was) = self.pitches.get_mut(&id).filter(|p| **p != pitch) else { return };
        *was = pitch;
        if let Some(p) = self.players.get(&id) {
            p.set_speed(pitch.max(0.01));
        }
    }

    /// Moving to the next blueprint: the music plays on, and so do the sounds of the objects
    /// that come along (`moved`: which object each is now). The rest stop.
    pub fn next_blueprint(&mut self, moved: &HashMap<gex_core::ObjectId, gex_core::ObjectId>) {
        self.by_object = std::mem::take(&mut self.by_object).into_iter().filter_map(|(o, s)| Some((*moved.get(&o)?, s))).collect();
        let kept: std::collections::HashSet<u64> = self.by_object.values().copied().collect();
        self.players.retain(|id, p| {
            let keep = kept.contains(id);
            if !keep {
                p.stop();
            }
            keep
        });
        self.tidy();
    }

    /// A sound's own volume (the music's too, by its id); the master volume multiplies it.
    pub fn set_volume(&mut self, id: u64, v: f32) {
        if !self.volumes.contains_key(&id) {
            return;
        }
        self.volumes.insert(id, v);
        let p = self.players.get(&id).or(self.music.as_ref().filter(|(m, _)| *m == id).map(|(_, p)| p));
        if let Some(p) = p {
            p.set_volume(v * self.master);
        }
    }

    /// A playing sound's own volume (NULL-like None when it isn't playing).
    pub fn volume_of(&self, id: u64) -> Option<f32> {
        self.volumes.get(&id).copied()
    }

    /// The music's id (0 when none is playing).
    pub fn music_id(&self) -> u64 {
        self.music.as_ref().map(|(m, _)| *m).unwrap_or(0)
    }

    /// The master volume, for every sound: also the ones already playing and the music.
    pub fn set_master(&mut self, m: f32) {
        self.master = m;
        for (id, p) in self.players.iter().chain(self.music.as_ref().map(|(i, p)| (i, p))) {
            p.set_volume(self.volumes.get(id).copied().unwrap_or(1.0) * m);
        }
    }

    /// Plays a looping music track, replacing the last one ("" stops the music).
    pub fn music(&mut self, vfs: &Vfs, path: &str, volume: f32) -> Result<u64, String> {
        if let Some((old, m)) = self.music.take() {
            m.stop();
            self.volumes.remove(&old);
        }
        if path.is_empty() {
            return Ok(0);
        }
        let id = self.play(vfs, path, volume, 1.0, true)?;
        if let Some(p) = self.players.remove(&id) {
            self.music = Some((id, p));
        }
        Ok(id)
    }

    /// Drops finished sounds (and finds a sound device again when it's gone).
    pub fn tidy(&mut self) {
        self.check_device();
        self.players.retain(|_, p| !p.empty());
        let mut live: std::collections::HashSet<u64> = self.players.keys().copied().collect();
        live.insert(self.music_id());
        self.pans.retain(|k, _| live.contains(k));
        self.pitches.retain(|k, _| live.contains(k));
        self.volumes.retain(|k, _| live.contains(k));
        self.by_object.retain(|_, id| live.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sound with no device behind it (rodio's own queue), as `play` or `music` keep it.
    fn fake(a: &mut Audio, volume: f32, music: bool) -> u64 {
        let (p, _out) = rodio::Player::new();
        std::mem::forget(_out);
        p.set_volume(volume * a.master);
        let id = a.next;
        a.next += 1;
        a.volumes.insert(id, volume);
        if music {
            a.music = Some((id, p));
        } else {
            a.players.insert(id, p);
        }
        id
    }

    #[test]
    fn the_next_blueprint_keeps_the_music_and_the_sounds_that_come_along() {
        let mut a = Audio::default();
        a.set_master(0.5);
        let mut ids = gex_core::BlueprintTree::new();
        let mut object = || ids.add(None, gex_core::Object::new("S", gex_core::ObjectKind::Sound));
        let (kept, gone, now) = (object(), object(), object());
        let (s, t, m) = (fake(&mut a, 0.8, false), fake(&mut a, 0.8, false), fake(&mut a, 0.5, true));
        for i in [s, t] {
            a.players[&i].append(rodio::source::Zero::new(2.try_into().unwrap(), 44100.try_into().unwrap())); // (still playing)
        }
        a.by_object.insert(kept, s);
        a.by_object.insert(gone, t);
        a.next_blueprint(&[(kept, now)].into());
        assert_eq!((a.players.contains_key(&s), a.players.contains_key(&t), a.music_id(), a.master), (true, false, m, 0.5));
        assert_eq!(a.by_object.get(&now), Some(&s));
        // A Sound's pitch, changed while it plays.
        a.pitches.insert(s, 1.0);
        a.set_pitch(s, 1.5);
        assert_eq!(a.players[&s].speed(), 1.5);
    }

    /// The sound device goes away: the mixer comes back from it with its sounds where they
    /// were, and looking for another device isn't tried every frame.
    #[test]
    fn a_lost_device_gives_the_mixer_back() {
        let (mixer, source) = rodio::mixer::mixer(1.try_into().unwrap(), 1000.try_into().unwrap());
        let player = rodio::Player::connect_new(&mixer);
        player.append(rodio::buffer::SamplesBuffer::new(1.try_into().unwrap(), 1000.try_into().unwrap(), (0..1000).map(|i| i as f32 / 1000.0).collect::<Vec<_>>()));
        let (home, back) = std::sync::mpsc::channel();
        let mut lent = Lent { source: Some(source), home };
        let heard = (&mut lent).take(300).fold(0.0, f32::max);
        drop(lent);
        let source = back.try_recv().expect("the mixer came back");
        let mut out = Output { mixer, sink: None, lost: Default::default(), back, parked: Some(source), since: None, opened: None };
        let tries = std::cell::Cell::new(0);
        for _ in 0..5 {
            assert!(!out.check(|_| { tries.set(tries.get() + 1); None }), "no device yet");
        }
        assert_eq!(tries.get(), 1, "one try, then a wait");
        let on = out.parked.as_mut().unwrap().next().unwrap();
        assert!(heard > 0.2 && on >= heard && on < heard + 0.01, "carries on where it was: {heard} then {on}");
    }

    /// What keeps a speaker's amplifier awake is never silent for long, and never loud enough to
    /// hear: outside its low tone there's next to nothing. It joins up with itself.
    #[test]
    fn the_wake_signal_is_there_but_cant_be_heard() {
        for rate in [44_100, 48_000, 192_000] {
            let w = wake_signal(NonZero::new(rate).unwrap());
            assert_eq!(w.len() as u32, rate / 20, "a 20 Hz tone");
            assert!(w.iter().all(|v| v.abs() < 0.0032));
            assert!(w.chunks(rate as usize / 100).all(|c| c.iter().any(|v| v.abs() > 0.001)), "something in every 10 ms");
            let steps = w.iter().zip(w.iter().cycle().skip(1)).map(|(a, b)| (a - b).abs());
            assert!(steps.fold(0.0, f32::max) < 0.0003, "no clicks, also where it starts again");
        }
    }

    /// The first sound plays through the device opened as the game started, and a game with no
    /// sounds in it doesn't open one.
    #[test]
    fn the_device_is_opened_before_the_first_sound() {
        let mut a = Audio::default();
        a.open_early_with(|| {
            let (mixer, source) = rodio::mixer::mixer(2.try_into().unwrap(), 12345.try_into().unwrap());
            // (A device that's there: rodio's own, without a stream, can't be made.)
            Some(Output { mixer, sink: None, lost: Default::default(), back: std::sync::mpsc::channel().1, parked: Some(source), since: None, opened: None })
        });
        assert!(a.opening.is_some(), "it's on its way before any sound");
        a.device();
        assert_eq!(a.device.as_ref().and_then(|d| d.parked.as_ref()).map(|s| s.sample_rate().get()), Some(12345), "the one opened early is used");
        let dir = std::env::temp_dir().join(format!("gex-sounds-{}", gex_core::disk::pid()));
        gex_core::disk::create_dir_all(dir.join("assets/sounds")).unwrap();
        gex_core::disk::write(dir.join("assets/a.png"), "").unwrap();
        assert!(!has_sounds(&dir, 0));
        gex_core::disk::write(dir.join("assets/sounds/coin.wav"), "").unwrap();
        assert!(has_sounds(&dir, 0));
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    /// Through the sounds' own mixer and a device's: the same pitch and loudness.
    #[test]
    fn lent_to_a_device_a_sound_stays_as_it_is() {
        let n = |x: u32| x.try_into().unwrap();
        let (mixer, source) = rodio::mixer::mixer(2.try_into().unwrap(), n(48000));
        let (device, heard) = rodio::mixer::mixer(2.try_into().unwrap(), n(48000));
        let player = rodio::Player::connect_new(&mixer);
        player.append(rodio::source::SineWave::new(440.0).take_duration(std::time::Duration::from_secs(3)));
        device.add(Lent { source: Some(source), home: std::sync::mpsc::channel().0 });
        let left: Vec<f32> = heard.skip(9600).take(96000).step_by(2).collect();
        let ups = left.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((439..=441).contains(&ups), "440 a second, heard {ups}");
        assert!((left.iter().fold(0.0, |a: f32, b| a.max(*b)) - 1.0).abs() < 0.01);
    }

    #[test]
    fn master_volume_reaches_playing_sounds_and_the_music() {
        let mut a = Audio::default();
        let s = fake(&mut a, 0.8, false);
        let m = fake(&mut a, 0.5, true);
        a.set_master(0.5);
        assert!((a.players[&s].volume() - 0.4).abs() < 1e-5, "a playing sound follows VOLUME");
        assert!((a.music.as_ref().unwrap().1.volume() - 0.25).abs() < 1e-5, "so does the music");
        // Each keeps its own volume, which can change while it plays.
        a.set_volume(m, 1.0);
        assert!((a.music.as_ref().unwrap().1.volume() - 0.5).abs() < 1e-5);
        assert_eq!((a.volume_of(s), a.volume_of(m), a.music_id()), (Some(0.8), Some(1.0), m));
        a.stop(m);
        assert_eq!((a.music_id(), a.volume_of(m)), (0, None));
    }

    #[test]
    fn panning_moves_sound_between_sides() {
        let mono = rodio::buffer::SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(44100).unwrap(), vec![0.5f32; 4]);
        let pan = Arc::new(AtomicU32::new((-1.0f32).to_bits()));
        let mut p = Panned { inner: mono, pan: pan.clone(), frame: [0.0; 2], side: 0 };
        assert_eq!(p.channels().get(), 2);
        let (l, r) = (p.next().unwrap(), p.next().unwrap());
        assert!((l - 0.5).abs() < 1e-4 && r.abs() < 1e-4, "hard left: {} {}", l, r);
        pan.store(0.0f32.to_bits(), Ordering::Relaxed);
        let (l, r) = (p.next().unwrap(), p.next().unwrap());
        assert!((l - 0.5).abs() < 1e-3 && (r - 0.5).abs() < 1e-3, "middle: {} {}", l, r);
    }
}

#[cfg(test)]
mod format_tests {
    /// Decodes every sound file under $GEX_AUDIO (a second's worth each):
    /// `GEX_AUDIO=dir cargo test --release -p gex-script audio_corpus -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn audio_corpus() {
        let Ok(dir) = std::env::var("GEX_AUDIO") else { return };
        let mut names: Vec<_> = gex_core::disk::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        names.sort();
        for p in names {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !gex_assets::formats::is_audio(&name) {
                println!("skip {} (not a sound GEX knows)", name);
                continue;
            }
            let bytes = std::sync::Arc::new(gex_core::disk::read(&p).unwrap());
            match super::decode(bytes, &name, false) {
                Ok(src) => {
                    let (rate, ch) = (src.sample_rate().get(), src.channels().get());
                    let n = src.take(48_000 * 2).filter(|s| s.abs() > 0.001).count();
                    println!("ok   {}: {} Hz, {} ch, {} loud samples in the first second", name, rate, ch, n);
                }
                Err(e) => println!("FAIL {}: {}", name, e),
            }
        }
    }

    /// Broken sound files give an error or silence, never a crash.
    #[test]
    #[ignore]
    fn audio_fuzz() {
        let Ok(dir) = std::env::var("GEX_AUDIO") else { return };
        let mut seed = 99u64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let (mut tries, mut panics) = (0, 0);
        for p in gex_core::disk::read_dir(&dir).unwrap().flatten().map(|e| e.path()) {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !gex_assets::formats::is_audio(&name) {
                continue;
            }
            let bytes = gex_core::disk::read(&p).unwrap();
            let mut variants: Vec<Vec<u8>> = [0.0, 0.05, 0.2, 0.5, 0.9].iter().map(|k| bytes[..(bytes.len() as f64 * k) as usize].to_vec()).collect();
            for _ in 0..15 {
                let mut b = bytes.clone();
                for _ in 0..1 + rnd() % 10 {
                    let i = (rnd() as usize) % b.len();
                    b[i] = rnd() as u8;
                }
                variants.push(b);
            }
            for (i, v) in variants.into_iter().enumerate() {
                tries += 1;
                let r = std::panic::catch_unwind(|| {
                    if let Ok(src) = super::decode(std::sync::Arc::new(v), &name, false) {
                        let _ = src.take(200_000).count();
                    }
                });
                if r.is_err() {
                    panics += 1;
                    println!("PANIC {} variant {}", name, i);
                }
            }
        }
        println!("{} tries, {} panics", tries, panics);
        assert_eq!(panics, 0);
    }
}
