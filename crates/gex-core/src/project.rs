//! A project: a folder with a `project.jproj` file. `res://` paths point inside it.

use crate::disk::PathExt as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// This computer's mounts for a project (where its Half-Life 2 is, its asset folders), kept out
/// of the project file so another computer working on it doesn't get folders that aren't there.
pub const MOUNTS_FILE: &str = ".gex/mounts.ron";
pub const PROJECT_FILE: &str = "project.jproj";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    pub name: String,
    /// The game's version, as players see it ("1.2"): exports put it in the installer and the
    /// app ("" for GEX's own numbering).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// The blueprint the game starts in (res:// path).
    #[serde(alias = "main_scene")]
    pub main_blueprint: String,
    /// The game window: resolution, full screen, scaling (see settings.rs).
    pub display: crate::settings::Display,
    /// Extra asset sources (see gex-assets): e.g. a Source-engine game install.
    pub mounts: Vec<MountConfig>,
    /// Older project files kept gravity here; it moves into `physics` when they're opened.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub gravity_2d: Option<[f32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub gravity_3d: Option<[f32; 3]>,
    /// How the game looks (see settings.rs).
    pub graphics: crate::settings::Graphics,
    /// How physics works.
    pub physics: crate::settings::PhysicsSettings,
    /// Input actions: a name scripts use ("jump") → the keys and buttons that trigger it
    /// (["space", "w", "pad_a"]). `KEY_DOWN("jump")` and `on_press_jump()` then work with any.
    pub actions: std::collections::BTreeMap<String, Vec<String>>,
    /// Older project files kept the window settings here; they move into `display` when opened.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub window_size: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub fullscreen: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub resizable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "bare_some")]
    pub vsync: Option<bool>,
    /// A .png for the window and the exported program's icon.
    pub icon: String,
    /// What shows while the game opens.
    #[serde(skip_serializing_if = "Splash::is_default")]
    pub splash: Splash,
    /// The Windows installer's (Setup.exe) words and choices.
    #[serde(skip_serializing_if = "InstallerOptions::is_default")]
    pub installer: InstallerOptions,
    /// Achievements and score boards, and the online services they go to (Steam,
    /// Newgrounds, Game Jolt). Their secret keys are kept in ONLINE_KEYS_FILE instead.
    #[serde(skip_serializing_if = "Online::is_default")]
    pub online: Online,
    /// The project's data (Assets → Data): GLOBAL variables every script has from the start,
    /// as GLOBAL.name, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<(String, crate::Variant)>,
    /// The order a frame runs scripts in (Assets → Sequence; see sequence.rs).
    #[serde(skip_serializing_if = "crate::sequence::Sequence::is_default")]
    pub sequence: crate::sequence::Sequence,
    /// A script error shows on the game's screen for a few seconds (games in a window of their
    /// own: Build and exports), so a player can tell why something stopped working.
    #[serde(skip_serializing_if = "is_true")]
    pub error_notices: bool,
    /// Which version of the file this is (see migrate): 0 for files from before 0.5.6, which
    /// wrote down every setting, defaults too.
    #[serde(default)]
    pub format: u32,
}

fn is_true(b: &bool) -> bool {
    *b
}

/// The project file's current version.
pub const PROJECT_FORMAT: u32 = 1;

impl Default for ProjectConfig {
    fn default() -> Self {
        ProjectConfig { name: "New Game".into(), version: String::new(), main_blueprint: "res://blueprints/main.jblueprint".into(), display: Default::default(), mounts: Vec::new(), gravity_2d: None, gravity_3d: None, graphics: Default::default(), physics: Default::default(), actions: Default::default(), window_size: None, fullscreen: None, resizable: None, vsync: None, icon: String::new(), splash: Default::default(), installer: Default::default(), online: Default::default(), data: Vec::new(), sequence: Default::default(), error_notices: true, format: PROJECT_FORMAT }
    }
}

/// A splash screen: a picture on a color, shown for a while as the game opens (a game in a
/// window of its own: Build and exports; not Play in the editor).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Splash {
    /// A picture in the project ("" for just the color, or the game's name if `name` is on).
    pub picture: String,
    /// "#rrggbb".
    pub background: String,
    /// How long it shows (0: no splash screen).
    pub seconds: f32,
    /// How long it fades in and out.
    pub fade: f32,
    /// A key, click or touch skips it.
    pub skippable: bool,
    /// The game's name under the picture.
    pub name: bool,
}

impl Default for Splash {
    fn default() -> Self {
        Splash { picture: String::new(), background: "#000000".into(), seconds: 0.0, fade: 0.4, skippable: true, name: false }
    }
}

impl Splash {
    pub fn is_default(&self) -> bool {
        *self == Splash::default()
    }
}

/// An achievement: its name in scripts (ACHIEVE("name")) and what it is on each service
/// (0 or "" where it isn't).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Achievement {
    pub name: String,
    pub title: String,
    pub description: String,
    /// The Newgrounds medal's id.
    pub newgrounds: u32,
    /// The Game Jolt trophy's id.
    pub gamejolt: u32,
    /// The Steam achievement's API name.
    pub steam: String,
    /// The Game Center achievement's id (App Store Connect).
    pub game_center: String,
    /// The Google Play Games achievement's id (Play Console, like CgkI...).
    pub google_play: String,
}

/// A score board (POST_SCORE("name", score)) and what it is on each service.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ScoreBoard {
    pub name: String,
    /// The Newgrounds scoreboard's id.
    pub newgrounds: u32,
    /// The Game Jolt score table's id (0: the game's main table).
    pub gamejolt: u32,
    /// The Game Center leaderboard's id.
    pub game_center: String,
    /// The Google Play Games leaderboard's id.
    pub google_play: String,
}

/// Achievements, score boards and the online services they go to.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Online {
    pub achievements: Vec<Achievement>,
    pub boards: Vec<ScoreBoard>,
    /// Newgrounds: the App ID ("12345:AbCdEfGh").
    pub newgrounds_app: String,
    /// Game Jolt: the game's id.
    pub gamejolt_game: u32,
    /// Steam: the app's id.
    pub steam_app: u32,
    /// Steam: the folder of the Steamworks SDK's steam_api library (copied into exports).
    pub steam_lib_dir: String,
    /// Game Center (iPhone, iPad and Mac): the player signs in when the game starts.
    pub game_center: bool,
    /// Google Play Games (Android): the game's project id from the Play Console ("" when off).
    pub google_play_app: String,
}

impl Online {
    pub fn is_default(&self) -> bool {
        *self == Online::default()
    }
}

/// The online services' secret keys: a file of their own next to the project file, so they
/// can stay out of a shared repository (exported games still carry them, as they must).
pub const ONLINE_KEYS_FILE: &str = "online_keys.ron";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OnlineKeys {
    /// Newgrounds: the encryption key (base64, for AES-128; "" when encryption is off).
    pub newgrounds_key: String,
    /// Game Jolt: the game's private key.
    pub gamejolt_key: String,
}

/// The Windows installer's words and choices.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InstallerOptions {
    /// Who makes the game (shown in the installer and Settings → Apps).
    pub publisher: String,
    /// A few words shown at the top of the installer.
    pub welcome: String,
    /// Terms the player must agree to before installing ("" for none).
    pub license: String,
    /// "Add a shortcut to the desktop" starts ticked.
    pub desktop_shortcut: bool,
    /// The player can pick where it goes.
    pub choose_folder: bool,
    /// A Play button when it's done.
    pub offer_play: bool,
}

impl Default for InstallerOptions {
    fn default() -> Self {
        InstallerOptions { publisher: String::new(), welcome: String::new(), license: String::new(), desktop_shortcut: false, choose_folder: true, offer_play: true }
    }
}

impl InstallerOptions {
    pub fn is_default(&self) -> bool {
        *self == InstallerOptions::default()
    }
}

/// Older settings were written as plain values (`window_size: (960, 540)`), not `Some(...)`.
fn bare_some<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

impl ProjectConfig {
    /// Brings settings from older project files to where they live now.
    pub fn migrate(&mut self) {
        if let Some(g) = self.gravity_2d.take() {
            self.physics.gravity_2d = g;
        }
        if let Some(g) = self.gravity_3d.take() {
            self.physics.gravity_3d = g;
        }
        if let Some([w, h]) = self.window_size.take() {
            self.display.width = w;
            self.display.height = h;
        }
        if let Some(v) = self.fullscreen.take() {
            self.display.fullscreen = v;
        }
        if let Some(v) = self.resizable.take() {
            self.display.resizable = v;
        }
        if let Some(v) = self.vsync.take() {
            self.display.vsync = v;
        }
        // Files from before 0.5.6 wrote every setting down, defaults too, so the old blurry
        // defaults stuck to every project: those become the new ones (nobody chose them).
        if self.format < 1 {
            let g = &mut self.graphics;
            if g.antialiasing == "fxaa" {
                g.antialiasing = "off".into();
            }
            if g.sprite_filter == "pixel" {
                g.sprite_filter = "sharp".into();
            }
            if self.display.scale_filter == "smooth" {
                self.display.scale_filter = "pixel".into();
            }
        }
        self.format = PROJECT_FORMAT;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MountConfig {
    /// The path prefix it answers to, like "hl2" for hl2://materials/...
    pub scheme: String,
    pub kind: MountKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MountKind {
    /// A plain folder.
    Folder(PathBuf),
    /// A Source-engine game install: the folder holding hl2.exe, plus the game folders
    /// to search in order (e.g. ["ep2", "episodic", "hl2"]). Files are read in place
    /// (loose files and .vpk archives); nothing is copied into the project.
    SourceGame { install: PathBuf, games: Vec<String> },
}

#[derive(Clone, Debug)]
pub struct Project {
    pub dir: PathBuf,
    pub config: ProjectConfig,
}

impl Project {
    pub fn open(dir: &Path) -> Result<Project, String> {
        rename_old_files(dir);
        Ok(Project { dir: dir.to_path_buf(), config: Project::peek(dir)? })
    }
    /// Reads a project's settings without opening it (nothing in the folder is touched), with
    /// this computer's own mounts (see MOUNTS_FILE).
    pub fn peek(dir: &Path) -> Result<ProjectConfig, String> {
        let mut config = Project::read_file(dir)?;
        match crate::fs::read_to_string(dir.join(MOUNTS_FILE)).ok().and_then(|t| ron::from_str::<Vec<MountConfig>>(&t).ok()) {
            Some(m) => config.mounts = m,
            // From before mounts were kept per computer: the ones the file names that are on
            // this computer (another computer's folders aren't).
            None => config.mounts.retain(|m| match &m.kind {
                MountKind::Folder(p) => p.fs_is_dir(),
                MountKind::SourceGame { install, .. } => install.fs_is_dir(),
            }),
        }
        Ok(config)
    }
    /// The project file's settings as written (mounts named in it from older versions too).
    fn read_file(dir: &Path) -> Result<ProjectConfig, String> {
        let f = dir.join(PROJECT_FILE);
        let text = crate::fs::read_to_string(&f).map_err(|e| format!("couldn't open {}: {}", f.display(), e))?;
        let mut config: ProjectConfig = ron::from_str(&text).map_err(|e| format!("{}: {}", f.display(), e))?;
        // Made by a newer GEX: opening (and saving) it here could lose what that version added.
        if config.format > PROJECT_FORMAT {
            return Err(format!("{} was made by a newer version of GEX (project format {}, this GEX reads up to {}): update GEX to open it", f.display(), config.format, PROJECT_FORMAT));
        }
        config.migrate();
        Ok(config)
    }
    /// Writes the settings, when they're different from what the file says (a file that says
    /// the same, in other words, is left as it is). The mounts go in this computer's own
    /// MOUNTS_FILE, not the project file, which is shared (GitHub, working together).
    pub fn save(&self) -> Result<(), String> {
        let pretty = |c: &ProjectConfig| ron::ser::to_string_pretty(c, ron::ser::PrettyConfig::new().struct_names(false)).map_err(|e| e.to_string());
        let mf = self.dir.join(MOUNTS_FILE);
        if !self.config.mounts.is_empty() || mf.fs_is_file() {
            let m = ron::ser::to_string_pretty(&self.config.mounts, ron::ser::PrettyConfig::new().struct_names(false)).map_err(|e| e.to_string())?;
            write_if_changed(&mf, m.as_bytes()).map_err(|e| e.to_string())?;
        }
        let mut shared = self.config.clone();
        shared.mounts.clear();
        let text = pretty(&shared)?;
        let same = Project::read_file(&self.dir).ok().and_then(|c| pretty(&c).ok()).is_some_and(|t| t == text);
        if same {
            return Ok(());
        }
        write_if_changed(&self.dir.join(PROJECT_FILE), text.as_bytes()).map(|_| ()).map_err(|e| e.to_string())
    }
    /// A res:// path as a file on disk (None for other schemes or paths leaving the project).
    pub fn res_to_path(&self, res: &str) -> Option<PathBuf> {
        let rel = res.strip_prefix("res://")?;
        if rel.split(['/', '\\']).any(|p| p == "..") {
            return None;
        }
        Some(self.dir.join(rel))
    }
    /// A file inside the project as a res:// path.
    pub fn path_to_res(&self, p: &Path) -> Option<String> {
        let rel = p.strip_prefix(&self.dir).ok()?;
        Some(format!("res://{}", rel.to_string_lossy().replace('\\', "/")))
    }
    /// Reads a res:// file as text (what blueprint instancing uses).
    pub fn read_text(&self, res: &str) -> Result<String, String> {
        let p = self.res_to_path(res).ok_or_else(|| format!("{} isn't a project path", res))?;
        crate::fs::read_to_string(&p).map_err(|e| e.to_string())
    }
}

/// Saves a project file only when what's in it would change (false: it already says that, and
/// is left exactly as it is). So saving touches only what really changed: a synced project
/// (GitHub, working together) sends just those files, and never rewrites one that another
/// computer changed meanwhile with the same old contents. The new contents go in a hidden
/// ".<name>.part" file beside it first, then replace it in one step, so nothing (a sync, the
/// game) ever reads a half-written file.
pub fn write_if_changed(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if crate::disk::metadata(path).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64) && crate::disk::read(path).is_ok_and(|b| b == bytes) {
        return Ok(false);
    }
    if let Some(d) = path.parent() {
        crate::disk::create_dir_all(d)?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{}.part", name));
    if crate::disk::write(&tmp, bytes).is_ok() && crate::disk::rename(&tmp, path).is_ok() {
        return Ok(true);
    }
    // Couldn't replace it in one step (another program has it open): written in place.
    let _ = crate::disk::remove_file(&tmp);
    crate::disk::write(path, bytes).map(|_| true)
}

/// Projects from before scenes were called blueprints: `.jscene` files become `.jblueprint`,
/// and scripts, blueprints and the project file that name them are fixed to match.
fn rename_old_files(dir: &Path) {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = crate::disk::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name != ".gex" {
                continue;
            }
            if p.fs_is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    if !files.iter().any(|f| f.extension().is_some_and(|e| e == "jscene")) {
        return;
    }
    for f in &files {
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext, "jscene" | "jlb" | "neo" | "jproj" | "ron" | "janim" | "txt" | "json") {
            if let Ok(text) = crate::disk::read_to_string(f) {
                if text.contains(".jscene") {
                    let _ = crate::disk::write(f, text.replace(".jscene", ".jblueprint"));
                }
            }
        }
        if ext == "jscene" {
            let _ = crate::disk::rename(f, f.with_extension("jblueprint"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_window_settings_move_into_display() {
        let old = r#"(name: "Old", main_blueprint: "res://main.jblueprint", window_size: (1920, 1080), fullscreen: true, resizable: false, vsync: false, gravity_2d: (0, 500))"#;
        let mut c: ProjectConfig = ron::from_str(old).unwrap();
        c.migrate();
        assert_eq!(c.display.size(), [1920, 1080]);
        assert!(c.display.fullscreen && !c.display.resizable && !c.display.vsync);
        assert_eq!(c.physics.gravity_2d, [0.0, 500.0]);
        let saved = ron::ser::to_string(&c).unwrap();
        assert!(!saved.contains("window_size") && saved.contains("display"), "{}", saved);
        let again: ProjectConfig = ron::from_str(&saved).unwrap();
        assert_eq!(again.display, c.display);
    }

    #[test]
    fn only_chosen_settings_are_written_and_old_defaults_update() {
        // A file from before 0.5.6: every setting written, the old blurry defaults among them.
        let old = r#"(name: "Old", main_blueprint: "res://m.jblueprint", display: (width: 640, height: 360, scale_filter: "smooth", vsync: false), graphics: (antialiasing: "fxaa", sprite_filter: "pixel", bloom: false))"#;
        let mut c: ProjectConfig = ron::from_str(old).unwrap();
        c.migrate();
        assert_eq!((c.graphics.antialiasing.as_str(), c.graphics.sprite_filter.as_str(), c.display.scale_filter.as_str()), ("off", "sharp", "pixel"));
        assert!(!c.graphics.bloom && !c.display.vsync, "real choices stay");
        let saved = ron::ser::to_string(&c).unwrap();
        for gone in ["antialiasing", "sprite_filter", "scale_filter", "anisotropy", "gravity_2d", "fullscreen"] {
            assert!(!saved.contains(gone), "{} is a default: {}", gone, saved);
        }
        for kept in ["width:640", "height:360", "bloom:false", "vsync:false", "format:1"] {
            assert!(saved.replace(' ', "").contains(kept), "{}: {}", kept, saved);
        }
        // Read back (no more migrating): the same.
        let mut again: ProjectConfig = ron::from_str(&saved).unwrap();
        again.migrate();
        assert_eq!((again.display, again.graphics), (c.display.clone(), c.graphics.clone()));
        // A newer file asking for the old look keeps it.
        let mut chosen: ProjectConfig = ron::from_str(r#"(format: 1, graphics: (antialiasing: "fxaa"))"#).unwrap();
        chosen.migrate();
        assert_eq!(chosen.graphics.antialiasing, "fxaa");
    }
}
