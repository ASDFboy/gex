//! Video playback: a Sprite2D's `video` (an .mp4) is decoded on a thread of its own and shown as
//! its picture, with its sound played through the game's audio.
//!
//! Decoding: on Windows, Windows' own decoders (Media Foundation: any .mp4 Windows plays, with
//! the graphics card's help); in a browser, the browser's (any .mp4 it plays); elsewhere (macOS,
//! Linux, Android, iOS) OpenH264 (H.264 without B-frames, which most encoders can be told to
//! make: `ffmpeg -i in.mp4 -c:v libx264 -bf 0 -c:a aac out.mp4`).

use std::sync::atomic::AtomicU64;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

/// Where pictures come from: the video's frames in order, each with its time in seconds.
pub trait Frames: Send {
    /// Its length in seconds (0 when it can't tell).
    fn length(&self) -> f64;
    /// The next frame (time, width, height, RGBA), or None at the end.
    fn next(&mut self) -> Option<(f64, u32, u32, Vec<u8>)>;
    /// Goes back (or forward) to `t` seconds: the next frame is the one showing then.
    fn seek(&mut self, t: f64);
}

/// Opens a video file for its frames.
pub fn open(path: &std::path::Path) -> Result<Box<dyn Frames>, String> {
    #[cfg(windows)]
    {
        mf::Reader::open(path).map(|r| Box::new(r) as Box<dyn Frames>)
    }
    #[cfg(all(not(windows), not(target_arch = "wasm32")))]
    {
        h264::Reader::open(path).map(|r| Box::new(r) as Box<dyn Frames>)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        Err("in a browser, videos play through web::VideoPlayer".into())
    }
}

/// What the game tells the decoding thread, and what it says back.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Ctl {
    playing: AtomicBool,
    looping: AtomicBool,
    stop: AtomicBool,
    seek: Mutex<Option<f64>>,
    /// Where it is, in seconds (f64 bits).
    time: AtomicU64,
    /// It reached the end (not looping), and whether the game was told.
    ended: AtomicBool,
    reported: AtomicBool,
    /// Times it went back to the start (looping): the sound starts over with it.
    loops: AtomicU64,
}

#[cfg(target_arch = "wasm32")]
pub use web::VideoPlayer;

#[cfg(not(target_arch = "wasm32"))]
pub struct VideoPlayer {
    /// The texture name the renderer knows its frames by.
    pub key: String,
    pub length: f64,
    ctl: Arc<Ctl>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Its sound in the game's audio (0: none).
    pub sound: u64,
    loops_seen: u64,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

#[cfg(not(target_arch = "wasm32"))]
impl VideoPlayer {
    /// Each game frame (the browser's player shows its newest picture then; here a thread does).
    pub fn pump(&mut self) {}

    /// (Problems here show when it opens.)
    pub fn take_error(&mut self) -> Option<String> {
        None
    }

    /// Opens the video (on its own thread, which then decodes it) and starts it.
    pub fn start(path: std::path::PathBuf, playing: bool, looping: bool) -> Result<VideoPlayer, String> {
        let key = format!("{}{}", gex_core::video::PREFIX, NEXT.fetch_add(1, Relaxed));
        let ctl = Arc::new(Ctl::default());
        ctl.playing.store(playing, Relaxed);
        ctl.looping.store(looping, Relaxed);
        let (c, k) = (ctl.clone(), key.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("video".into())
            .spawn(move || match open(&path) {
                Ok(frames) => {
                    let _ = tx.send(Ok(frames.length()));
                    run(frames, c, gex_core::video::open(&k));
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        let length = rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "the video took too long to open".to_string())??;
        Ok(VideoPlayer { key, length, ctl, thread: Some(thread), sound: 0, loops_seen: 0 })
    }

    pub fn set_playing(&self, on: bool) {
        if on && self.ctl.ended.load(Relaxed) {
            // Played again after the end: from the start.
            self.seek(0.0);
        }
        self.ctl.playing.store(on, Relaxed);
    }

    pub fn playing(&self) -> bool {
        self.ctl.playing.load(Relaxed)
    }

    pub fn set_looping(&self, on: bool) {
        self.ctl.looping.store(on, Relaxed);
    }

    pub fn seek(&self, t: f64) {
        self.ctl.ended.store(false, Relaxed);
        self.ctl.reported.store(false, Relaxed);
        *self.ctl.seek.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(t.max(0.0));
        self.ctl.time.store(t.max(0.0).to_bits(), Relaxed);
    }

    pub fn time(&self) -> f64 {
        f64::from_bits(self.ctl.time.load(Relaxed))
    }

    /// True once when it has reached the end.
    pub fn take_ended(&self) -> bool {
        self.ctl.ended.load(Relaxed) && !self.ctl.reported.swap(true, Relaxed)
    }

    pub fn ended(&self) -> bool {
        self.ctl.ended.load(Relaxed)
    }

    /// True when it started over (looping) since the last call.
    pub fn take_looped(&mut self) -> bool {
        let n = self.ctl.loops.load(Relaxed);
        let looped = n != self.loops_seen;
        self.loops_seen = n;
        looped
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.ctl.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        gex_core::video::close(&self.key);
    }
}

/// The decoding thread: frames come out at their times (by the clock, while playing).
#[cfg(not(target_arch = "wasm32"))]
fn run(mut src: Box<dyn Frames>, ctl: Arc<Ctl>, shared: Arc<gex_core::video::Shared>) {
    let mut seq = 0u64;
    let publish = |seq: &mut u64, w: u32, h: u32, rgba: Vec<u8>| {
        *seq += 1;
        *shared.frame.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(gex_core::video::Frame { w, h, rgba, seq: *seq });
    };
    // The clock: video time `t0` at the instant `base`.
    let (mut base, mut t0) = (Instant::now(), 0.0f64);
    let mut was_playing = false;
    let mut next: Option<(f64, u32, u32, Vec<u8>)> = None;
    // The first picture shows even before it plays.
    if let Some((t, w, h, px)) = src.next() {
        publish(&mut seq, w, h, px);
        t0 = t.min(0.0);
    }
    loop {
        if ctl.stop.load(Relaxed) {
            return;
        }
        if let Some(t) = ctl.seek.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            src.seek(t);
            next = None;
            (base, t0) = (Instant::now(), t);
            // Show where it went, even while paused.
            if let Some((ft, w, h, px)) = src.next() {
                publish(&mut seq, w, h, px);
                let _ = ft;
            }
        }
        let playing = ctl.playing.load(Relaxed);
        if !playing {
            if was_playing {
                t0 += base.elapsed().as_secs_f64();
                was_playing = false;
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        if !was_playing {
            base = Instant::now();
            was_playing = true;
        }
        let now = t0 + base.elapsed().as_secs_f64();
        ctl.time.store(now.to_bits(), Relaxed);
        if next.is_none() {
            next = src.next();
            if next.is_none() {
                if ctl.looping.load(Relaxed) {
                    src.seek(0.0);
                    (base, t0) = (Instant::now(), 0.0);
                    ctl.loops.fetch_add(1, Relaxed);
                } else {
                    ctl.reported.store(false, Relaxed);
                    ctl.ended.store(true, Relaxed);
                    ctl.playing.store(false, Relaxed);
                    was_playing = false;
                    let len = src.length().max(now);
                    ctl.time.store(len.to_bits(), Relaxed);
                }
                continue;
            }
        }
        let due = next.as_ref().map(|f| f.0).unwrap_or(0.0);
        if due <= now {
            let (_, w, h, px) = next.take().unwrap();
            publish(&mut seq, w, h, px);
        } else {
            std::thread::sleep(Duration::from_secs_f64((due - now).min(0.005)));
        }
    }
}

// ---------------------------------------------------------------- the web: the browser's own

/// In a browser, a <video> element decodes (any .mp4 the browser plays, with its hardware) and
/// keeps time; each game frame its newest picture is copied out (through a canvas) to the
/// renderer. It plays muted: the sound goes through the game's audio, as everywhere.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::NEXT;
    use std::sync::atomic::Ordering::Relaxed;
    use wasm_bindgen::JsCast;

    pub struct VideoPlayer {
        pub key: String,
        pub length: f64,
        pub sound: u64,
        el: web_sys::HtmlVideoElement,
        canvas: web_sys::HtmlCanvasElement,
        ctx: web_sys::CanvasRenderingContext2d,
        url: String,
        shared: std::sync::Arc<gex_core::video::Shared>,
        seq: u64,
        shown: f64,
        last_t: f64,
        looping: bool,
        reported: std::cell::Cell<bool>,
        loops: u64,
        loops_seen: u64,
        /// What the browser said when it couldn't play it (once).
        error: std::rc::Rc<std::cell::RefCell<Option<String>>>,
        _on_error: wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>,
    }

    // The web game runs on one thread (no threads in the browser build).
    unsafe impl Send for VideoPlayer {}

    impl VideoPlayer {
        pub fn start(path: std::path::PathBuf, playing: bool, looping: bool) -> Result<VideoPlayer, String> {
            let err = |e: wasm_bindgen::JsValue| format!("{:?}", e);
            let bytes = gex_core::fs::read(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
            let doc = web_sys::window().and_then(|w| w.document()).ok_or("no page")?;
            let arr = js_sys::Array::of1(&js_sys::Uint8Array::from(&bytes[..]));
            let opts = web_sys::BlobPropertyBag::new();
            opts.set_type("video/mp4");
            let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&arr, &opts).map_err(err)?;
            let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(err)?;
            let el: web_sys::HtmlVideoElement = doc.create_element("video").map_err(err)?.dyn_into().map_err(|_| "no video element")?;
            el.set_muted(true);
            el.set_attribute("playsinline", "").map_err(err)?;
            el.set_preload("auto");
            el.set_loop(looping);
            el.set_src(&url);
            let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas").map_err(err)?.dyn_into().map_err(|_| "no canvas")?;
            // Read back every frame: the browser keeps it in memory, not on the graphics card.
            let opts = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&opts, &"willReadFrequently".into(), &true.into());
            let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context_with_context_options("2d", &opts).map_err(err)?.ok_or("no 2d canvas")?.dyn_into().map_err(|_| "no 2d canvas")?;
            let key = format!("{}{}", gex_core::video::PREFIX, NEXT.fetch_add(1, Relaxed));
            let shared = gex_core::video::open(&key);
            let error = std::rc::Rc::new(std::cell::RefCell::new(None));
            let e2 = error.clone();
            let on_error = wasm_bindgen::closure::Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(move |e: wasm_bindgen::JsValue| {
                let why = js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| "this browser can't play it".into());
                e2.borrow_mut().get_or_insert(why);
            });
            el.set_onerror(Some(on_error.as_ref().unchecked_ref()));
            let v = VideoPlayer { key, length: 0.0, sound: 0, el, canvas, ctx, url, shared, seq: 0, shown: -1.0, last_t: 0.0, looping, reported: std::cell::Cell::new(false), loops: 0, loops_seen: 0, error, _on_error: on_error };
            if playing {
                v.play();
            }
            Ok(v)
        }

        /// Plays; a browser that can't (no decoder for it) says why, kept for take_error.
        fn play(&self) {
            if let Ok(p) = self.el.play() {
                let e = self.error.clone();
                let c = wasm_bindgen::closure::Closure::once(move |x: wasm_bindgen::JsValue| {
                    let why = js_sys::Reflect::get(&x, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| format!("{:?}", x));
                    // (Pausing before it started isn't a failure.)
                    if !why.contains("pause") {
                        e.borrow_mut().get_or_insert(format!("this browser can't play it: {}", why));
                    }
                });
                let _ = p.catch(&c);
                c.forget();
            }
        }

        /// What went wrong playing it, once.
        pub fn take_error(&mut self) -> Option<String> {
            self.error.borrow_mut().take()
        }

        /// Copies out the newest picture, when there's a new one.
        pub fn pump(&mut self) {
            let d = self.el.duration();
            if d.is_finite() && d > 0.0 {
                self.length = d;
            }
            let t = self.el.current_time();
            // Back near the start while looping: it went round.
            if self.looping && t + 0.25 < self.last_t {
                self.loops += 1;
            }
            self.last_t = t;
            let (w, h) = (self.el.video_width(), self.el.video_height());
            if self.el.ready_state() < 2 || w == 0 || h == 0 || t == self.shown {
                return;
            }
            if self.canvas.width() != w || self.canvas.height() != h {
                self.canvas.set_width(w);
                self.canvas.set_height(h);
            }
            if self.ctx.draw_image_with_html_video_element(&self.el, 0.0, 0.0).is_err() {
                return;
            }
            let Ok(img) = self.ctx.get_image_data(0.0, 0.0, w as f64, h as f64) else { return };
            self.shown = t;
            self.seq += 1;
            *self.shared.frame.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(gex_core::video::Frame { w, h, rgba: img.data().0, seq: self.seq });
        }

        pub fn set_playing(&self, on: bool) {
            if on {
                if self.el.ended() {
                    self.el.set_current_time(0.0);
                    self.reported.set(false);
                }
                self.play();
            } else {
                let _ = self.el.pause();
            }
        }

        pub fn playing(&self) -> bool {
            !self.el.paused()
        }

        pub fn set_looping(&mut self, on: bool) {
            self.looping = on;
            self.el.set_loop(on);
        }

        pub fn seek(&self, t: f64) {
            self.reported.set(false);
            self.el.set_current_time(t.max(0.0));
        }

        pub fn time(&self) -> f64 {
            self.el.current_time()
        }

        pub fn take_ended(&self) -> bool {
            self.el.ended() && !self.reported.replace(true)
        }

        pub fn ended(&self) -> bool {
            self.el.ended()
        }

        pub fn take_looped(&mut self) -> bool {
            let looped = self.loops != self.loops_seen;
            self.loops_seen = self.loops;
            looped
        }
    }

    impl Drop for VideoPlayer {
        fn drop(&mut self) {
            let _ = self.el.pause();
            self.el.remove_attribute("src").ok();
            let _ = web_sys::Url::revoke_object_url(&self.url);
            gex_core::video::close(&self.key);
        }
    }
}

// ---------------------------------------------------------------- Windows: Media Foundation

#[cfg(windows)]
mod mf {
    use windows::core::{GUID, HSTRING};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    pub struct Reader {
        reader: IMFSourceReader,
        /// The decoded pictures' size (often rounded up to whole 16-pixel blocks)...
        w: u32,
        h: u32,
        /// ...and the part of them that's the video (x, y, width, height).
        shown: (u32, u32, u32, u32),
        /// Bytes from one row to the next (negative: the picture is stored bottom row first).
        stride: i32,
        length: f64,
        /// After a seek: frames before this time (from the key frame before it) are skipped.
        skip_to: f64,
    }

    // The reader is only used by the thread it was handed to (the decoding thread); COM is set
    // up there (multithreaded) before it's made.
    unsafe impl Send for Reader {}

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    impl Reader {
        pub fn open(path: &std::path::Path) -> Result<Reader, String> {
            let e = |e: windows::core::Error| format!("{}: {}", path.display(), e.message());
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(e)?;
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 2).map_err(e)?;
                let attrs = attrs.ok_or("Media Foundation gave no attributes")?;
                // Lets it turn the video's own format into RGB.
                attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(e)?;
                let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &attrs).map_err(e)?;
                reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(e)?;
                reader.SetStreamSelection(VIDEO, true).map_err(e)?;
                let mt = MFCreateMediaType().map_err(e)?;
                mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(e)?;
                mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(e)?;
                reader.SetCurrentMediaType(VIDEO, None, &mt).map_err(|_| format!("{}: Windows can't decode this video", path.display()))?;
                let length = reader
                    .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                    .map(|pv| pv.Anonymous.Anonymous.Anonymous.uhVal as f64 / 10_000_000.0)
                    .unwrap_or(0.0);
                let mut r = Reader { reader, w: 0, h: 0, shown: (0, 0, 0, 0), stride: 0, length, skip_to: 0.0 };
                r.read_format()?;
                Ok(r)
            }
        }

        /// The size of the pictures it gives (asked again when it changes).
        fn read_format(&mut self) -> Result<(), String> {
            unsafe {
                let mt = self.reader.GetCurrentMediaType(VIDEO).map_err(|e| e.message())?;
                let size = mt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| e.message())?;
                (self.w, self.h) = ((size >> 32) as u32, size as u32);
                self.stride = mt.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(self.w as i32 * 4);
                // The decoder's pictures are whole 16-pixel blocks (a 180-line video comes out
                // 192 lines): the video is the part its "aperture" says, or the size it was made.
                self.shown = (0, 0, self.w, self.h);
                let mut area = [0u8; 16];
                let aperture = [MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_GEOMETRIC_APERTURE].into_iter().find(|k| mt.GetBlob(k, &mut area, None).is_ok());
                if aperture.is_some() {
                    let x = i16::from_le_bytes([area[2], area[3]]).max(0) as u32;
                    let y = i16::from_le_bytes([area[6], area[7]]).max(0) as u32;
                    let cx = i32::from_le_bytes(area[8..12].try_into().unwrap()).max(0) as u32;
                    let cy = i32::from_le_bytes(area[12..16].try_into().unwrap()).max(0) as u32;
                    if cx > 0 && cy > 0 && x + cx <= self.w && y + cy <= self.h {
                        self.shown = (x, y, cx, cy);
                    }
                } else if let Ok(native) = self.reader.GetNativeMediaType(VIDEO, 0) {
                    if let Ok(n) = native.GetUINT64(&MF_MT_FRAME_SIZE) {
                        let (nw, nh) = ((n >> 32) as u32, n as u32);
                        if nw > 0 && nh > 0 && nw <= self.w && nh <= self.h {
                            self.shown = (0, 0, nw, nh);
                        }
                    }
                }
                Ok(())
            }
        }
    }

    impl super::Frames for Reader {
        fn length(&self) -> f64 {
            self.length
        }

        fn next(&mut self) -> Option<(f64, u32, u32, Vec<u8>)> {
            unsafe {
                for _ in 0..1000 {
                    let (mut flags, mut ts, mut sample) = (0u32, 0i64, None::<IMFSample>);
                    self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample)).ok()?;
                    if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                        self.read_format().ok()?;
                    }
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return None;
                    }
                    let Some(sample) = sample else { continue };
                    if (ts as f64 / 10_000_000.0) + 0.0005 < self.skip_to {
                        continue;
                    }
                    let buf = sample.ConvertToContiguousBuffer().ok()?;
                    let (mut p, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
                    buf.Lock(&mut p, None, Some(&mut len)).ok()?;
                    let data = std::slice::from_raw_parts(p, len as usize);
                    let (w, h) = (self.w as usize, self.h as usize);
                    let (ox, oy, vw, vh) = (self.shown.0 as usize, self.shown.1 as usize, self.shown.2 as usize, self.shown.3 as usize);
                    let row = self.stride.unsigned_abs() as usize;
                    let mut rgba = vec![255u8; vw * vh * 4];
                    if row >= w * 4 && data.len() >= row * (h - 1) + w * 4 {
                        for y in 0..vh {
                            // Bottom-up pictures (negative stride) start from the last row.
                            let sy = if self.stride < 0 { h - 1 - (y + oy) } else { y + oy };
                            let src = &data[sy * row + ox * 4..sy * row + (ox + vw) * 4];
                            let dst = &mut rgba[y * vw * 4..(y + 1) * vw * 4];
                            for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                                // RGB32 is blue, green, red, (unused).
                                d[0] = s[2];
                                d[1] = s[1];
                                d[2] = s[0];
                            }
                        }
                    }
                    let _ = buf.Unlock();
                    return Some((ts as f64 / 10_000_000.0, vw as u32, vh as u32, rgba));
                }
                None
            }
        }

        fn seek(&mut self, t: f64) {
            unsafe {
                let mut pv = PROPVARIANT::default();
                (*pv.Anonymous.Anonymous).vt = windows::Win32::System::Variant::VT_I8;
                (*pv.Anonymous.Anonymous).Anonymous.hVal = (t * 10_000_000.0) as i64;
                let _ = self.reader.SetCurrentPosition(&GUID::zeroed(), &pv);
                self.skip_to = t;
            }
        }
    }
}

// ---------------------------------------------------------------- elsewhere: OpenH264

#[cfg(all(not(windows), not(target_arch = "wasm32")))]
mod h264 {
    use std::io::BufReader;

    pub struct Reader {
        mp4: mp4::Mp4Reader<BufReader<gex_core::disk::File>>,
        track: u32,
        samples: u32,
        /// The next sample to read (from 1).
        at: u32,
        timescale: f64,
        length: f64,
        /// SPS and PPS, as start-code NAL units.
        header: Vec<u8>,
        nal_len: usize,
        decoder: openh264::decoder::Decoder,
        /// Seeking: frames before this time are decoded but not converted.
        skip_to: f64,
    }

    impl Reader {
        pub fn open(path: &std::path::Path) -> Result<Reader, String> {
            let e = |e: String| format!("{}: {}", path.display(), e);
            let f = gex_core::fs::full_path(path).and_then(gex_core::disk::File::open).map_err(|x| e(x.to_string()))?;
            let size = f.metadata().map_err(|x| e(x.to_string()))?.len();
            let mp4 = mp4::Mp4Reader::read_header(BufReader::new(f), size).map_err(|x| e(x.to_string()))?;
            let (track, t) = mp4.tracks().iter().find(|(_, t)| t.media_type().ok() == Some(mp4::MediaType::H264)).map(|(i, t)| (*i, t)).ok_or_else(|| e("no H.264 video in it".into()))?;
            let mut header = Vec::new();
            let avc = t.trak.mdia.minf.stbl.stsd.avc1.as_ref().ok_or_else(|| e("no H.264 video in it".into()))?;
            for s in avc.avcc.sequence_parameter_sets.iter().chain(&avc.avcc.picture_parameter_sets) {
                header.extend_from_slice(&[0, 0, 0, 1]);
                header.extend_from_slice(&s.bytes);
            }
            let nal_len = (avc.avcc.length_size_minus_one & 3) as usize + 1;
            let (samples, timescale, length) = (t.sample_count(), t.timescale().max(1) as f64, t.duration().as_secs_f64());
            let decoder = openh264::decoder::Decoder::new().map_err(|x| e(x.to_string()))?;
            let mut r = Reader { mp4, track, samples, at: 1, timescale, length, header, nal_len, decoder, skip_to: 0.0 };
            let h = r.header.clone();
            let _ = r.decoder.decode(&h);
            Ok(r)
        }
    }

    impl super::Frames for Reader {
        fn length(&self) -> f64 {
            self.length
        }

        fn next(&mut self) -> Option<(f64, u32, u32, Vec<u8>)> {
            use openh264::formats::YUVSource;
            while self.at <= self.samples {
                let s = self.mp4.read_sample(self.track, self.at).ok()??;
                self.at += 1;
                let t = (s.start_time as f64 + s.rendering_offset as f64) / self.timescale;
                // Length-prefixed NAL units to start codes.
                let (b, mut i, mut nal) = (&s.bytes[..], 0usize, Vec::with_capacity(s.bytes.len() + 16));
                while i + self.nal_len <= b.len() {
                    let n = b[i..i + self.nal_len].iter().fold(0usize, |a, x| a << 8 | *x as usize);
                    i += self.nal_len;
                    if i + n > b.len() {
                        break;
                    }
                    nal.extend_from_slice(&[0, 0, 0, 1]);
                    nal.extend_from_slice(&b[i..i + n]);
                    i += n;
                }
                let Ok(Some(img)) = self.decoder.decode(&nal) else { continue };
                if t + 0.0005 < self.skip_to {
                    continue;
                }
                let (w, h) = img.dimensions();
                let mut rgba = vec![0u8; w * h * 4];
                img.write_rgba8(&mut rgba);
                return Some((t, w as u32, h as u32, rgba));
            }
            None
        }

        fn seek(&mut self, t: f64) {
            // From the start (the first sample is a key frame), skipping to `t`.
            if let Ok(d) = openh264::decoder::Decoder::new() {
                self.decoder = d;
                let h = self.header.clone();
                let _ = self.decoder.decode(&h);
            }
            self.at = 1;
            self.skip_to = t;
        }
    }
}

#[cfg(test)]
mod tests {
    /// A short test video (160×96, 1 second at 30 frames a second, top half red and bottom
    /// half blue, with B-frames on Windows' test; without, elsewhere) decodes to the right
    /// pictures at the right times.
    #[test]
    fn decodes_a_video() {
        let name = if cfg!(windows) { "test_b.mp4" } else { "test.mp4" };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name);
        let mut f = super::open(&path).unwrap();
        assert!((f.length() - 1.0).abs() < 0.1, "length {}", f.length());
        let mut n = 0;
        let mut last = -1.0;
        while let Some((t, w, h, px)) = f.next() {
            assert_eq!((w, h), (160, 96));
            assert!(t > last, "frames in order: {} after {}", t, last);
            last = t;
            let at = |x: usize, y: usize| &px[(y * w as usize + x) * 4..(y * w as usize + x) * 4 + 3];
            let (top, bottom) = (at(80, 10), at(80, 80));
            assert!(top[0] > 180 && top[2] < 80, "top is red: {:?}", top);
            assert!(bottom[2] > 180 && bottom[0] < 80, "bottom is blue: {:?}", bottom);
            n += 1;
        }
        assert_eq!(n, 30);
        // Back to the middle.
        f.seek(0.5);
        let (t, ..) = f.next().unwrap();
        assert!((t - 0.5).abs() < 0.05, "seeked to {}", t);
    }

    /// CI's check clip (x264, Constrained Baseline, as the docs tell people to encode): every
    /// frame comes out, and they differ (it moves).
    #[test]
    fn decodes_the_check_clip() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/ci/check-game/clip.mp4");
        let mut f = super::open(&path).unwrap();
        let mut frames = Vec::new();
        while let Some((_, w, h, px)) = f.next() {
            assert_eq!((w, h), (320, 180));
            frames.push(px);
        }
        assert_eq!(frames.len(), 60);
        assert!(frames[0] != frames[30]);
    }
}
