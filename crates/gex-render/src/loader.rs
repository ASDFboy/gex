//! Pictures decoded on other threads, so a big texture showing for the first time doesn't
//! freeze the frame. The renderer asks for what it needs now (first in line) and what a game
//! will need soon (PRELOAD, after); finished pictures are uploaded at the start of a frame.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Decoded pictures waiting to be uploaded may take this much memory before preloads wait
/// (pictures needed now never wait).
const BACKLOG: usize = 192 << 20;

/// Where a job's bytes come from: a file the worker reads itself, or bytes read already.
pub enum Src {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// Big pictures kept BC7-compressed in video memory: a quarter of the memory, and almost no
/// visible change. Compressing takes a while, so it's done once and kept in a cache.
pub struct Compress {
    /// The cache folder.
    pub dir: PathBuf,
    /// Pictures with fewer pixels stay as they are (they hardly take any memory).
    pub min_pixels: u32,
}

pub struct Job {
    pub key: (String, bool),
    pub path: String,
    pub src: Src,
    /// Make mipmaps too (smooth textures).
    pub mips: bool,
    /// The renderer's texture generation when asked (reloads start a new one).
    pub generation: u64,
    /// Needed for this frame (not a preload).
    pub urgent: bool,
    /// Compress it (when it's big and comes from a file).
    pub compress: Option<Arc<Compress>>,
}

/// A decoded picture: its size and its mip levels (largest first).
pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub levels: Vec<Vec<u8>>,
    /// The levels are BC7 blocks of a picture padded out to whole 4×4 blocks (`padded`: its
    /// size then; the picture is the top-left w×h of it). Otherwise `padded` is the texture's
    /// size: smaller than w×h for a picture the graphics card can't take whole (see `fit`).
    pub bc7: bool,
    pub padded: [u32; 2],
}

impl Decoded {
    /// How much of the texture the picture covers.
    pub fn uv_k(&self) -> [f32; 2] {
        if self.bc7 { [self.w as f32 / self.padded[0] as f32, self.h as f32 / self.padded[1] as f32] } else { [1.0, 1.0] }
    }
}

pub struct Done {
    pub key: (String, bool),
    /// Bytes of memory its levels take (counted in the loader's backlog until handed back).
    pub bytes: usize,
    pub path: String,
    pub generation: u64,
    pub result: Result<Decoded, String>,
}

struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    /// Pictures needed at once that were shown uncompressed: compressed into the cache when
    /// there's nothing else to do, for next time.
    later: Mutex<Vec<(PathBuf, String, bool, Arc<Compress>)>>,
    ready: Condvar,
    /// Bytes decoded and not uploaded yet.
    backlog: AtomicUsize,
}

pub struct Loader {
    queue: Arc<Queue>,
    pub done: Receiver<Done>,
    /// Where there are no threads (a browser), `pump` does the work, a little each frame.
    tx: Sender<Done>,
}

impl Loader {
    pub fn new() -> Loader {
        let queue = Arc::new(Queue { jobs: Mutex::new(VecDeque::new()), later: Mutex::new(Vec::new()), ready: Condvar::new(), backlog: AtomicUsize::new(0) });
        let (tx, done) = channel::<Done>();
        // Leave a core for the game and one for drawing.
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(2).clamp(1, 6);
        if !cfg!(target_arch = "wasm32") {
            for i in 0..n {
                let (q, tx): (Arc<Queue>, Sender<Done>) = (queue.clone(), tx.clone());
                let _ = std::thread::Builder::new().name(format!("textures {}", i)).spawn(move || work(q, tx));
            }
        }
        Loader { queue, done, tx }
    }

    /// Without worker threads (a browser): decodes pictures for up to `budget`, the ones
    /// needed now first.
    pub fn pump(&self, budget: std::time::Duration) {
        let start = gex_core::time::Instant::now();
        while start.elapsed() < budget {
            let Some(job) = self.queue.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pop_front() else { return };
            if !do_job(&self.queue, job, &self.tx) {
                return;
            }
        }
    }

    /// Asks for a picture: `urgent` ones (needed for this frame) go first in line.
    pub fn ask(&self, mut job: Job, urgent: bool) {
        job.urgent = urgent;
        let mut q = self.queue.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if urgent {
            q.push_front(job);
        } else {
            q.push_back(job);
        }
        self.queue.ready.notify_one();
    }

    /// Moves a picture asked for earlier (as a preload) to the front of the line.
    pub fn hurry(&self, key: &(String, bool)) {
        let mut q = self.queue.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(i) = q.iter().position(|j| &j.key == key) {
            let mut j = q.remove(i).unwrap();
            j.urgent = true;
            q.push_front(j);
            self.queue.ready.notify_all();
        }
    }

    /// A decoded picture was uploaded or dropped: its memory no longer counts.
    pub fn handed_back(&self, bytes: usize) {
        let was = self.queue.backlog.fetch_sub(bytes.min(self.queue.backlog.load(Ordering::Relaxed)), Ordering::Relaxed);
        if was >= BACKLOG {
            self.queue.ready.notify_all();
        }
    }

    /// Forgets pictures not started yet (a reload).
    pub fn clear(&self) {
        self.queue.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    }

    /// Forgets the backlog too (everything decoded was dropped).
    pub fn reset_backlog(&self) {
        self.queue.backlog.store(0, Ordering::Relaxed);
        self.queue.ready.notify_all();
    }
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

fn work(q: Arc<Queue>, tx: Sender<Done>) {
    loop {
        let job = {
            let mut jobs = q.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                // Preloads wait while plenty is decoded already (so they don't pile up in memory).
                let full = q.backlog.load(Ordering::Relaxed) >= BACKLOG;
                if jobs.front().is_some_and(|j| j.urgent || !full) {
                    break Some(jobs.pop_front().unwrap());
                }
                if jobs.is_empty() && !full {
                    if let Some(l) = q.later.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pop() {
                        drop(jobs);
                        cache_later(l);
                        jobs = q.jobs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        continue;
                    }
                }
                jobs = if full { q.ready.wait_timeout(jobs, std::time::Duration::from_millis(20)).unwrap_or_else(std::sync::PoisonError::into_inner).0 } else { q.ready.wait(jobs).unwrap_or_else(std::sync::PoisonError::into_inner) };
            }
        };
        let Some(job) = job else { continue };
        if !do_job(&q, job, &tx) {
            return;
        }
    }
}

/// Decodes one picture and hands it over. False when nobody's listening any more.
fn do_job(q: &Queue, job: Job, tx: &Sender<Done>) -> bool {
    {
        let result = (|| -> Result<Decoded, String> {
            let file = match &job.src {
                Src::File(p) => Some(p.clone()),
                Src::Bytes(_) => None,
            };
            let compress = job.compress.as_ref().zip(file.as_ref());
            if let Some((c, f)) = compress {
                if let Some(d) = cache_read(c, f, job.mips) {
                    return Ok(d);
                }
            }
            let bytes = match job.src {
                Src::File(p) => gex_core::fs::read(&p).map_err(|e| format!("{}: {}", job.path, e))?,
                Src::Bytes(b) => b,
            };
            let img = gex_assets::decode_image(&job.path, &bytes)?;
            if let Some((c, f)) = compress.filter(|(c, _)| img.width as u64 * img.height as u64 >= c.min_pixels as u64 && img.width.max(img.height) <= max_side() / 4 * 4) {
                if job.urgent {
                    // On screen now: shown as it is, compressed for next time.
                    q.later.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((f.clone(), job.path.clone(), job.mips, c.clone()));
                } else {
                    let d = bc7(img.width, img.height, img.pixels, job.mips);
                    cache_write(c, f, &d, job.mips);
                    return Ok(d);
                }
            }
            Ok(decoded(img.width, img.height, img.pixels, job.mips))
        })();
        let bytes = result.as_ref().map(|d| d.levels.iter().map(|l| l.len()).sum()).unwrap_or(0);
        q.backlog.fetch_add(bytes, Ordering::Relaxed);
        tx.send(Done { key: job.key, path: job.path, bytes, generation: job.generation, result }).is_ok()
    }
}

/// The longest side a texture can have on this graphics card (set by the renderer): 4096 on some
/// phones, 8192 in most browsers.
pub(crate) static MAX_SIDE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(8192);

fn max_side() -> u32 {
    MAX_SIDE.load(Ordering::Relaxed).max(1)
}

/// `fit` for pictures drawn some other way (UI, the splash screen).
pub fn fit_card(w: u32, h: u32, px: Vec<u8>) -> (u32, u32, Vec<u8>) {
    fit(w, h, px, max_side())
}

/// A picture shrunk so neither side is over `max` (each side by itself, by averaging). It's still
/// drawn at its full size, so only its detail is less.
fn fit(w: u32, h: u32, px: Vec<u8>, max: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = (w.min(max), h.min(max));
    if (nw, nh) == (w, h) {
        return (w, h, px);
    }
    let mut out = Vec::with_capacity(nw as usize * nh as usize * 4);
    let span = |i: u32, n: u32, of: u32| {
        let a = (i as u64 * of as u64 / n as u64) as usize;
        (a, (((i as u64 + 1) * of as u64).div_ceil(n as u64) as usize).max(a + 1))
    };
    for y in 0..nh {
        let (y0, y1) = span(y, nh, h);
        for x in 0..nw {
            let (x0, x1) = span(x, nw, w);
            // Colors weighted by alpha, like `half`.
            let (mut c, mut a, mut n) = ([0u64; 3], 0u64, 0u64);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &px[(sy * w as usize + sx) * 4..][..4];
                    for (c, v) in c.iter_mut().zip(p) {
                        *c += *v as u64 * p[3] as u64;
                    }
                    a += p[3] as u64;
                    n += 1;
                }
            }
            out.extend(c.map(|c| ((c + a / 2) / a.max(1)) as u8));
            out.push(((a + n / 2) / n) as u8);
        }
    }
    (nw, nh, out)
}

/// A picture with its mip levels (each half the size of the last, down to 1 pixel), shrunk first
/// when it's bigger than the graphics card takes.
pub fn decoded(w: u32, h: u32, rgba: Vec<u8>, mips: bool) -> Decoded {
    let (tw, th, rgba) = fit(w, h, rgba, max_side());
    let mut levels = vec![rgba];
    if mips {
        let (mut cw, mut ch) = (tw, th);
        while cw > 1 || ch > 1 {
            let (nw, nh, nd) = half(cw, ch, levels.last().unwrap());
            levels.push(nd);
            cw = nw;
            ch = nh;
        }
    }
    Decoded { w, h, levels, bc7: false, padded: [tw, th] }
}

/// A picture as BC7 blocks: padded out to whole 4×4 blocks by repeating its edges (so filtering
/// at the edge looks the same), with its mip levels.
pub fn bc7(w: u32, h: u32, rgba: Vec<u8>, mips: bool) -> Decoded {
    use texture_compressor::{encode, Effort, Format, ImageView, Settings};
    let (pw, ph) = (w.div_ceil(4) * 4, h.div_ceil(4) * 4);
    let mut padded = rgba;
    if (pw, ph) != (w, h) {
        let mut p = vec![0u8; pw as usize * ph as usize * 4];
        for y in 0..ph as usize {
            let sy = y.min(h as usize - 1);
            let src = &padded[sy * w as usize * 4..(sy + 1) * w as usize * 4];
            let dst = &mut p[y * pw as usize * 4..(y + 1) * pw as usize * 4];
            dst[..src.len()].copy_from_slice(src);
            let last = [src[src.len() - 4], src[src.len() - 3], src[src.len() - 2], src[src.len() - 1]];
            for x in w as usize..pw as usize {
                dst[x * 4..x * 4 + 4].copy_from_slice(&last);
            }
        }
        padded = p;
    }
    let raw = decoded(pw, ph, padded, mips);
    let settings = Settings::new(Format::Bc7, Effort::Fast);
    let levels = raw
        .levels
        .iter()
        .enumerate()
        .map(|(l, px)| {
            let (lw, lh) = ((pw >> l).max(1), (ph >> l).max(1));
            ImageView::rgba8(px, lw, lh, lw as usize * 4).ok().and_then(|v| encode(v, &settings).ok()).unwrap_or_else(|| vec![0; lw.div_ceil(4) as usize * lh.div_ceil(4) as usize * 16])
        })
        .collect();
    Decoded { w, h, levels, bc7: true, padded: [pw, ph] }
}

// ---------------------------------------------------------------- the compressed-picture cache

/// Bump when what's written changes (older files are then made again).
const CACHE_MAGIC: &[u8; 8] = b"GEXBC7\x00\x01";

/// A cache file's name: a hash of the picture's full path (the same picture always has one).
fn cache_file(c: &Compress, file: &std::path::Path, mips: bool) -> PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in file.to_string_lossy().as_bytes() {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    c.dir.join(format!("{:016x}{}.bc7", h, if mips { "m" } else { "" }))
}

/// What the cache file says about the picture it was made from: its size and when it changed.
fn stamp(file: &std::path::Path) -> Option<(u64, u64)> {
    let m = gex_core::disk::metadata(file).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64;
    Some((m.len(), t))
}

fn cache_read(c: &Compress, file: &std::path::Path, mips: bool) -> Option<Decoded> {
    let (len, time) = stamp(file)?;
    let b = gex_core::disk::read(cache_file(c, file, mips)).ok()?;
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = b.get(at..at + n)?;
        at += n;
        Some(s)
    };
    let u64_ = |s: &[u8]| u64::from_le_bytes(s.try_into().unwrap());
    let u32_ = |s: &[u8]| u32::from_le_bytes(s.try_into().unwrap());
    if take(8)? != CACHE_MAGIC || u64_(take(8)?) != len || u64_(take(8)?) != time {
        return None;
    }
    let (w, h, pw, ph, n) = (u32_(take(4)?), u32_(take(4)?), u32_(take(4)?), u32_(take(4)?), u32_(take(4)?) as usize);
    if pw.max(ph) > max_side() || pw != w.div_ceil(4) * 4 || ph != h.div_ceil(4) * 4 || n == 0 || n > 16 {
        return None;
    }
    let mut levels = Vec::with_capacity(n);
    for l in 0..n {
        let want = ((pw >> l).max(1).div_ceil(4) * (ph >> l).max(1).div_ceil(4) * 16) as usize;
        if u32_(take(4)?) as usize != want {
            return None;
        }
        levels.push(take(want)?.to_vec());
    }
    Some(Decoded { w, h, levels, bc7: true, padded: [pw, ph] })
}

fn cache_write(c: &Compress, file: &std::path::Path, d: &Decoded, mips: bool) {
    let Some((len, time)) = stamp(file) else { return };
    let mut b = Vec::with_capacity(48 + d.levels.iter().map(|l| l.len() + 4).sum::<usize>());
    b.extend_from_slice(CACHE_MAGIC);
    b.extend_from_slice(&len.to_le_bytes());
    b.extend_from_slice(&time.to_le_bytes());
    for v in [d.w, d.h, d.padded[0], d.padded[1], d.levels.len() as u32] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for l in &d.levels {
        b.extend_from_slice(&(l.len() as u32).to_le_bytes());
        b.extend_from_slice(l);
    }
    let path = cache_file(c, file, mips);
    let _ = gex_core::disk::create_dir_all(&c.dir);
    // Written beside it first, so a half-written file is never read.
    let tmp = path.with_extension(format!("tmp{}", if cfg!(target_arch = "wasm32") { 0 } else { gex_core::disk::pid() }));
    if gex_core::disk::write(&tmp, &b).is_ok() && gex_core::disk::rename(&tmp, &path).is_err() {
        let _ = gex_core::disk::remove_file(&tmp);
    }
}

/// Compresses a picture into the cache (for one that was shown uncompressed).
fn cache_later((file, path, mips, c): (PathBuf, String, bool, Arc<Compress>)) {
    if cache_read(&c, &file, mips).is_some() {
        return;
    }
    let Ok(bytes) = gex_core::disk::read(&file) else { return };
    let Ok(img) = gex_assets::decode_image(&path, &bytes) else { return };
    cache_write(&c, &file, &bc7(img.width, img.height, img.pixels, mips), mips);
}

/// Halves an RGBA image (box filter).
pub fn half(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![0u8; nw as usize * nh as usize * 4];
    for y in 0..nh as usize {
        let (y0, y1) = ((y * 2).min(h - 1), (y * 2 + 1).min(h - 1));
        let (r0, r1) = (&px[y0 * w * 4..(y0 + 1) * w * 4], &px[y1 * w * 4..(y1 + 1) * w * 4]);
        let o = &mut out[y * nw as usize * 4..(y + 1) * nw as usize * 4];
        for x in 0..nw as usize {
            let (x0, x1) = ((x * 2).min(w - 1) * 4, (x * 2 + 1).min(w - 1) * 4);
            let p = [&r0[x0..x0 + 4], &r0[x1..x1 + 4], &r1[x0..x0 + 4], &r1[x1..x1 + 4]];
            let a: u32 = p.iter().map(|q| q[3] as u32).sum();
            o[x * 4 + 3] = (a / 4) as u8;
            for c in 0..3 {
                // Weighted by alpha: see-through pixels' colors (often black) don't darken the
                // edges of a shrunk picture.
                o[x * 4 + c] = match (p.iter().map(|q| q[c] as u32 * q[3] as u32).sum::<u32>() + a / 2).checked_div(a) {
                    Some(v) => v as u8,
                    None => ((p[0][c] as u32 + p[1][c] as u32 + p[2][c] as u32 + p[3][c] as u32) / 4) as u8,
                };
            }
        }
    }
    (nw, nh, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture wider than the graphics card takes (it ended web games: "Dimension X value 9000
    /// exceeds the limit of 8192") is shrunk to fit, and still counts as its full size.
    #[test]
    fn a_picture_too_big_for_the_card_is_shrunk() {
        let d = decoded(9000, 2, [255, 0, 0, 255].repeat(18000), true);
        assert_eq!((d.w, d.h, d.padded, d.uv_k()), (9000, 2, [8192, 2], [1.0, 1.0]));
        assert_eq!((d.levels[0].len(), &d.levels[0][..4]), (8192 * 2 * 4, &[255, 0, 0, 255][..]));
        // Halves average, and see-through pixels don't darken the rest.
        assert_eq!(fit(4, 1, vec![200, 0, 0, 255, 100, 0, 0, 255, 0, 0, 0, 0, 80, 0, 0, 200], 2), (2, 1, vec![150, 0, 0, 255, 80, 0, 0, 100]));
    }

    #[test]
    fn compressed_pictures_pad_to_blocks_and_come_back_from_the_cache() {
        let (w, h) = (37u32, 22u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, (i * 7 % 256) as u8, 90, if i % 5 == 0 { 0 } else { 255 }]).collect();
        let d = bc7(w, h, px.clone(), true);
        assert_eq!((d.w, d.h, d.padded), (37, 22, [40, 24]));
        assert_eq!(d.levels.len(), 6, "40×24 down to 1×1");
        for (l, data) in d.levels.iter().enumerate() {
            let (lw, lh) = ((40u32 >> l).max(1), (24u32 >> l).max(1));
            assert_eq!(data.len(), (lw.div_ceil(4) * lh.div_ceil(4) * 16) as usize, "level {}", l);
        }
        let dir = std::env::temp_dir().join(format!("gex-bc7-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::create_dir_all(&dir);
        let file = dir.join("p.png");
        gex_core::disk::write(&file, b"stand-in").unwrap();
        let c = Compress { dir: dir.join("cache"), min_pixels: 0 };
        assert!(cache_read(&c, &file, true).is_none());
        cache_write(&c, &file, &d, true);
        let back = cache_read(&c, &file, true).expect("cached");
        assert_eq!((back.w, back.h, back.padded, back.bc7), (37, 22, [40, 24], true));
        assert_eq!(back.levels, d.levels);
        assert!(cache_read(&c, &file, false).is_none(), "without mips is another file");
        // The picture changed: the cached copy is old.
        gex_core::disk::write(&file, b"changed!!").unwrap();
        assert!(cache_read(&c, &file, true).is_none());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }

    #[test]
    fn shrinking_weights_colors_by_alpha() {
        // A red pixel beside see-through black ones: the half-size pixel is red, not dark red.
        let px = [255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = half(2, 2, &px);
        assert_eq!(&out[..4], &[255, 0, 0, 63]);
    }
}
