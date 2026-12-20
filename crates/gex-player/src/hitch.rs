//! The stutter log: frames that took much longer than usual, written down with what happened in
//! them (the game's scripts and physics, pictures uploaded, shaders built, text made), so a slow
//! spot can be found without guessing. It goes in <user data>/GEX/logs/<game> stutters.log and
//! is only written when a frame stutters, so it costs nothing the rest of the time.

use gex_core::time::Instant;
use std::io::Write;
use std::path::PathBuf;

use gex_render::RenderStats;
use gex_script::world::FrameStats;

/// Bigger than this and the log starts over (the old one is kept beside it).
const MAX_BYTES: u64 = 2 << 20;
/// At most this many lines a run (a game that stutters all the time says so quickly).
const MAX_LINES: u32 = 2000;

pub struct HitchLog {
    path: PathBuf,
    game: String,
    gpu: String,
    start: Instant,
    last: Option<Instant>,
    /// A slow-moving average of ordinary frames (stutters don't count).
    usual: f32,
    frames: u64,
    lines: u32,
    started_file: bool,
    /// The wait before this frame was on purpose (idle_fps): its length isn't a stutter.
    rested: bool,
}

impl HitchLog {
    pub fn new(game: &str) -> HitchLog {
        let saves = gex_script::extras::save_dir(game);
        let name = saves
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "game".into());
        let dir = saves
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("logs"))
            .unwrap_or_else(|| PathBuf::from("logs"));
        HitchLog {
            path: dir.join(format!("{} stutters.log", name)),
            game: game.to_string(),
            gpu: String::new(),
            start: Instant::now(),
            last: None,
            usual: 16.7,
            frames: 0,
            lines: 0,
            started_file: false,
            rested: false,
        }
    }

    /// Which graphics card and driver this is (written once at the top of a run).
    pub fn set_gpu(&mut self, info: &egui_wgpu::wgpu::AdapterInfo) {
        if self.gpu.is_empty() {
            self.gpu = format!("{} ({:?}, {})", info.name, info.backend, info.driver_info);
        }
    }

    pub fn wants_gpu(&self) -> bool {
        self.gpu.is_empty()
    }

    /// A line for the console when the game stops, if any frame stuttered.
    pub fn summary(&self) -> Option<String> {
        (self.lines > 0).then(|| {
            format!(
                "{} slow frame{} written to {}",
                self.lines,
                if self.lines == 1 { "" } else { "s" },
                self.path.display()
            )
        })
    }

    /// The next frame comes late on purpose (the picture is still, see idle_fps).
    pub fn rest(&mut self) {
        self.rested = true;
    }

    /// Called once per drawn frame. `game`: the game's step that arrived this frame, if one did.
    pub fn frame(
        &mut self,
        game: Option<&FrameStats>,
        render: Option<&RenderStats>,
        blueprint: &str,
        focused: bool,
    ) {
        // (A browser has nowhere to keep a log file.)
        if cfg!(target_arch = "wasm32") {
            return;
        }
        let now = Instant::now();
        let Some(prev) = self.last.replace(now) else {
            return;
        };
        let ms = (now - prev).as_secs_f32() * 1000.0;
        let rested = std::mem::take(&mut self.rested);
        self.frames += 1;
        // The first frames (the window opening) set what's usual.
        if self.frames < 30 {
            if rested {
                return;
            }
            self.usual = if self.frames == 1 {
                ms
            } else {
                self.usual + (ms - self.usual) * 0.2
            };
            return;
        }
        let limit = (self.usual * 2.0).max(28.0);
        let game_ms = game.map(|g| g.total_ms).unwrap_or(0.0);
        // A slow game step doesn't hold the window up (it shows the last picture again), but
        // it's a stutter all the same.
        let slow = focused && ((!rested && ms > limit) || game_ms > limit);
        if !slow {
            if !rested {
                self.usual += (ms.min(100.0) - self.usual) * 0.05;
            }
            return;
        }
        if self.lines >= MAX_LINES {
            return;
        }
        self.lines += 1;
        let mut line = format!(
            "{:>8.2}s  frame took {:.1} ms (usual {:.1})",
            self.start.elapsed().as_secs_f32(),
            ms,
            self.usual
        );
        match game {
            Some(g) => {
                line += &format!(
                    " | game {:.1} ms: scripts {:.1}, physics {:.1}, {} objects",
                    g.total_ms, g.scripts_ms, g.physics_ms, g.objects
                );
                if let Some((file, handler, t)) = g.slowest.first() {
                    line += &format!(", slowest {} {} {:.1} ms", file, handler, t);
                }
            }
            None => line += " | no game step arrived (the game is behind)",
        }
        if let Some(r) = render {
            line += &format!(" | drawing {:.1} ms", r.ms);
            if r.uploaded > 0 {
                line += &format!(", uploaded {:.1} MB", r.uploaded as f64 / 1048576.0);
            }
            if r.pictures > 0 {
                line += &format!(", {} pictures ready", r.pictures);
            }
            if r.shaders > 0 {
                line += &format!(", built {} shaders", r.shaders);
            }
            if r.texts > 0 {
                line += &format!(", made {} texts", r.texts);
            }
            let rest = ms - r.ms;
            if rest > limit / 2.0 {
                line += &format!(
                    " | {:.1} ms elsewhere (graphics card, window, other programs)",
                    rest
                );
            }
        }
        if !blueprint.is_empty() {
            line += &format!(" | in {}", blueprint);
        }
        self.write(&line);
    }

    fn write(&mut self, line: &str) {
        let _ = gex_core::disk::create_dir_all(self.path.parent().unwrap_or(&self.path));
        if !self.started_file {
            self.started_file = true;
            if gex_core::disk::metadata(&self.path).is_ok_and(|m| m.len() > MAX_BYTES) {
                let _ = gex_core::disk::rename(&self.path, self.path.with_extension("old.log"));
            }
        }
        let Ok(mut f) = gex_core::disk::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        else {
            return;
        };
        if self.lines == 1 {
            let _ = writeln!(
                f,
                "\n==== {} UTC  {} on GEX {}  {}",
                utc_now(),
                self.game,
                env!("CARGO_PKG_VERSION"),
                self.gpu
            );
        }
        let _ = writeln!(f, "{}", line);
    }
}

/// The date and time now, as 2026-11-30 17:04:05.
fn utc_now() -> String {
    let secs = gex_core::time::SystemTime::now()
        .duration_since(gex_core::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Days since 1970 as a calendar date (Howard Hinnant's method).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gex_core::disk::PathExt as _;

    #[test]
    fn writes_only_stutters() {
        let dir = std::env::temp_dir().join(format!("gex-hitch-{}", gex_core::disk::pid()));
        let mut h = HitchLog::new("t");
        h.path = dir.join("t stutters.log");
        let g = FrameStats {
            total_ms: 2.0,
            ..Default::default()
        };
        let r = RenderStats {
            ms: 3.0,
            ..Default::default()
        };
        for _ in 0..40 {
            h.last = Some(Instant::now() - std::time::Duration::from_millis(16));
            h.frame(Some(&g), Some(&r), "", true);
        }
        assert!(!h.path.fs_exists(), "steady frames write nothing");
        h.last = Some(Instant::now() - std::time::Duration::from_millis(90));
        let r = RenderStats {
            ms: 70.0,
            uploaded: 8 << 20,
            shaders: 1,
            ..Default::default()
        };
        h.frame(Some(&g), Some(&r), "res://menu.jblueprint", true);
        let text = gex_core::disk::read_to_string(&h.path).unwrap();
        assert!(
            text.contains("==== ")
                && text.contains("uploaded 8.0 MB")
                && text.contains("built 1 shaders")
                && text.contains("menu.jblueprint"),
            "{}",
            text
        );
        // Not focused (the window was being dragged, or another program was in front): not counted.
        h.last = Some(Instant::now() - std::time::Duration::from_millis(500));
        h.frame(Some(&g), Some(&r), "", false);
        assert_eq!(
            gex_core::disk::read_to_string(&h.path)
                .unwrap()
                .lines()
                .count(),
            text.lines().count()
        );
        let _ = gex_core::disk::remove_dir_all(&dir);
        assert_eq!(utc_now().len(), 19);
    }

    #[test]
    fn a_rest_on_purpose_is_no_stutter() {
        let dir = std::env::temp_dir().join(format!("gex-hitch-rest-{}", gex_core::disk::pid()));
        let mut h = HitchLog::new("t");
        h.path = dir.join("t stutters.log");
        let g = FrameStats {
            total_ms: 2.0,
            ..Default::default()
        };
        for _ in 0..40 {
            h.last = Some(Instant::now() - std::time::Duration::from_millis(6));
            h.frame(Some(&g), None, "", true);
        }
        // A still picture drawn 30 times a second (idle_fps): long gaps, but on purpose.
        for _ in 0..20 {
            h.rest();
            h.last = Some(Instant::now() - std::time::Duration::from_millis(34));
            h.frame(Some(&g), None, "", true);
        }
        assert!(!h.path.fs_exists(), "idle frames are not stutters");
        assert!(h.usual < 10.0, "and don't change what's usual: {}", h.usual);
        // A slow game step while resting still is one.
        h.rest();
        h.last = Some(Instant::now() - std::time::Duration::from_millis(34));
        h.frame(
            Some(&FrameStats {
                total_ms: 80.0,
                ..Default::default()
            }),
            None,
            "",
            true,
        );
        assert!(h.path.fs_exists());
        let _ = gex_core::disk::remove_dir_all(&dir);
    }
}
