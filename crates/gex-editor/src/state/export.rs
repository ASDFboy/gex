//! Exporting the game, and Build (the game in a window of its own).

use super::*;

impl EditorState {
    /// Makes a standalone copy of the game in `dest`: the GEX program (renamed after the
    /// game) and the project's own files in dest/game. Files from mounted game installs are
    /// never copied; blueprints or scripts that use them are listed as warnings.
    /// Exports for this computer, named after the project.
    #[allow(dead_code)]
    pub fn export_game(&mut self, dest: &Path) -> Result<Vec<String>, String> {
        let p = crate::export::Platform::current();
        // (gex-game next to GEX, or GEX itself.)
        let player = crate::export::local_player(p).or_else(|| std::env::current_exe().ok()).ok_or("can't find the GEX player")?;
        self.export_game_for(dest, p, &player, &self.project.config.name.clone())
    }

    /// Build: saves everything, copies the game as it is now to a temporary folder and runs
    /// that in a window of its own, with the project's own window and graphics settings. The
    /// copy is deleted when the game closes; nothing is kept (unlike Export).
    pub fn build_and_run(&mut self) {
        // In a browser the game opens in a tab of its own instead.
        #[cfg(target_arch = "wasm32")]
        return self.build_in_tab();
        #[cfg(not(target_arch = "wasm32"))]
        self.build_in_window();
    }

    /// Build in a browser: the game packed as an export packs it, played in a new tab by the
    /// web player that's beside the editor.
    #[cfg(target_arch = "wasm32")]
    fn build_in_tab(&mut self) {
        let stage = Path::new("/tmp/build");
        let _ = gex_core::disk::remove_dir_all(stage);
        let r = (|| -> Result<Vec<u8>, String> {
            let game_dir = stage.join("game");
            let (_, warnings) = self.stage_game(&game_dir, stage)?;
            for w in warnings {
                self.log(LogKind::Print, format!("Build: {}", w));
            }
            let project_text = gex_core::disk::read_to_string(game_dir.join(gex_core::project::PROJECT_FILE)).map_err(|e| e.to_string())?;
            gex_player::pack::pack(&game_dir, &project_text)
        })();
        let _ = gex_core::disk::remove_dir_all(stage);
        match r {
            Ok(pack) => {
                crate::web::play_in_tab(&pack, &self.project.config.name);
                self.status = "Built. The game is running in a tab of its own.".into();
            }
            Err(e) => self.log(LogKind::Error, format!("Build: {}", e)),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_in_window(&mut self) {
        self.build = None; // closes a build that's still running
        self.save_all();
        // Like Play, it starts from the project's main blueprint (as players get it).
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = gex_core::disk::temp_dir().join(format!("gex-build-{}-{}", gex_core::disk::pid(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = gex_core::disk::remove_dir_all(&dir);
        let run = || -> Result<Build, String> {
            let mut stack = vec![self.project.dir.clone()];
            while let Some(d) = stack.pop() {
                let out = dir.join(d.strip_prefix(&self.project.dir).unwrap());
                gex_core::disk::create_dir_all(&out).map_err(|e| e.to_string())?;
                let top = d == self.project.dir;
                for e in gex_core::disk::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
                    let name = e.file_name();
                    let n = name.to_string_lossy();
                    // Not the game's: hidden folders, and exports and builds (kept off GitHub too).
                    if n.starts_with('.') || (top && (n == "export" || n == "target")) {
                        continue;
                    }
                    if e.path().fs_is_dir() {
                        stack.push(e.path());
                    } else {
                        gex_core::disk::copy(e.path(), out.join(&name)).map_err(|x| format!("{}: {}", e.path().display(), x))?;
                    }
                }
            }
            {
                // This computer's mounts too (they're kept apart from the project file).
                let cfg = self.project.config.clone();
                let text = ron::ser::to_string_pretty(&cfg, ron::ser::PrettyConfig::new().struct_names(false)).map_err(|e| e.to_string())?;
                gex_core::disk::write(dir.join(gex_core::project::PROJECT_FILE), text).map_err(|e| e.to_string())?;
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let mut child = std::process::Command::new(exe)
                .arg("--play")
                .arg(&dir)
                .env("GEX_STOP_ON_EOF", "1")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("couldn't start the game: {}", e))?;
            // What the game prints comes back to the console.
            let (tx, lines) = std::sync::mpsc::channel();
            if let Some(err) = child.stderr.take() {
                crate::bg::spawn(move || {
                    use std::io::BufRead;
                    for l in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                });
            }
            Ok(Build { child, dir: dir.clone(), lines })
        };
        match run() {
            Ok(b) => {
                self.build = Some(b);
                self.status = "Built. The game is running in its own window.".into();
            }
            Err(e) => {
                let _ = gex_core::disk::remove_dir_all(&dir);
                self.log(LogKind::Error, format!("Build: {}", e));
            }
        }
    }

    /// Looks after the built game: passes on what it prints, and cleans up once it's closed.
    /// True while it's running.
    pub fn poll_build(&mut self) -> bool {
        let Some(b) = self.build.as_mut() else { return false };
        let lines: Vec<String> = b.lines.try_iter().collect();
        let status = b.child.try_wait().unwrap_or(None);
        let done = status.is_some() || b.child.try_wait().is_err();
        for l in lines {
            // A crash or an error from the player is the game's; its other notes (graphics
            // driver and such) aren't.
            if let Some(e) = l.strip_prefix("[ERROR] gex: ") {
                self.log(LogKind::Error, format!("Built game: {}", e));
                continue;
            }
            if l.starts_with('[') || l.starts_with("ALSA") || l.starts_with("libEGL") || l.trim().is_empty() {
                continue;
            }
            if let Some(more) = l.strip_prefix("ERROR| ") {
                if let Some(last) = self.logs.last_mut().filter(|x| x.kind == LogKind::Error) {
                    last.text.push('\n');
                    last.text.push_str(more);
                    continue;
                }
            }
            match l.strip_prefix("ERROR: ") {
                Some(e) => self.log(LogKind::Error, e.to_string()),
                None => self.log(LogKind::Print, l),
            }
        }
        if done {
            self.build = None;
            self.status = "The built game was closed.".into();
            if status.is_some_and(|s| !s.success()) {
                self.log(LogKind::Error, "The built game stopped with an error.");
            }
        }
        !done
    }

    /// Copies the game into `game_dir` as an exported game has it: every file but hidden ones
    /// (and `skip`, the export's own folder), the project file without mounts (an exported game
    /// reads only its own files), and copies of the installed fonts it asks for by name, so it
    /// looks the same everywhere. Returns the number of files and any warnings.
    pub fn stage_game(&mut self, game_dir: &Path, skip: &Path) -> Result<(usize, Vec<String>), String> {
        self.save_all();
        gex_export::stage::stage_game(&self.project, game_dir, skip)
    }

    /// The game's icon (the GEX game icon when the project has none or it won't load).
    pub(crate) fn export_icon(&self, warnings: &mut Vec<String>) -> image::RgbaImage {
        let fallback = || image::load_from_memory(crate::GAME_ICON).map(|i| i.to_rgba8()).unwrap_or_else(|_| image::RgbaImage::new(1, 1));
        if self.project.config.icon.is_empty() {
            return fallback();
        }
        match gex_assets::load_image(&self.vfs, &self.project.config.icon) {
            Ok(img) => image::RgbaImage::from_raw(img.width, img.height, img.pixels).unwrap_or_else(fallback),
            Err(e) => {
                warnings.push(format!("couldn't read the icon {}: {}", self.project.config.icon, e));
                fallback()
            }
        }
    }

    /// Exports for Windows, Linux or macOS as a folder in `dest`: the player program (named
    /// after the game, with its icon on Windows; inside `Name.app` on macOS) next to the game.
    pub fn export_game_for(&mut self, dest: &Path, platform: crate::export::Platform, player: &Path, name: &str) -> Result<Vec<String>, String> {
        self.desktop_folder(dest, dest, platform, player, name)
    }

    /// `export_game_for` into `dest`, leaving `skip` (the folder exports go in) out of the game.
    pub(crate) fn desktop_folder(&mut self, dest: &Path, skip: &Path, platform: crate::export::Platform, player: &Path, name: &str) -> Result<Vec<String>, String> {
        use crate::export::Platform;
        let name = crate::export::program_name(name);
        let (target, game_dir) = crate::export::layout(dest, platform, &name);
        gex_core::disk::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut program = gex_core::disk::read(player).map_err(|e| format!("reading the player {}: {}", player.display(), e))?;
        let mut warnings = Vec::new();
        if platform == Platform::Windows {
            let icon = self.export_icon(&mut warnings);
            match crate::export::set_exe_icon(&program, icon.as_raw(), icon.width(), icon.height()) {
                Ok(p) => program = p,
                Err(e) => warnings.push(format!("the program keeps the GEX icon: {}", e)),
            }
        }
        gex_core::disk::write(&target, &program).map_err(|e| format!("writing the program: {}", e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = gex_core::disk::set_permissions(&target, gex_core::disk::Permissions::from_mode(0o755));
        }
        if platform == Platform::MacOs {
            // Finder wants an .icns; the window and Dock icon is set when the game runs.
            let contents = target.parent().and_then(|p| p.parent()).unwrap();
            gex_core::disk::write(contents.join("Info.plist"), crate::export::info_plist(&name)).map_err(|e| e.to_string())?;
        }
        let (files, w) = self.stage_game(&game_dir, skip)?;
        warnings.extend(w);
        // Steam's library goes next to the program (from the folder set in Project settings →
        // Online: the Steamworks SDK's redistributable_bin, or a folder with just the file).
        let online = &self.project.config.online;
        if online.steam_app != 0 && !online.steam_lib_dir.trim().is_empty() {
            let want = match platform {
                Platform::Windows => "steam_api64.dll",
                Platform::MacOs => "libsteam_api.dylib",
                _ => "libsteam_api.so",
            };
            match find_file(Path::new(online.steam_lib_dir.trim()), want, 4) {
                Some(f) => {
                    if let Some(dir) = target.parent() {
                        gex_core::disk::copy(&f, dir.join(want)).map_err(|e| format!("couldn't copy {}: {}", want, e))?;
                    }
                }
                None => warnings.push(format!("Steam: {} isn't in {} (Project settings → Online), so achievements won't reach Steam", want, online.steam_lib_dir)),
            }
        }
        self.status = format!("exported {} to {}", crate::theme::count(files, "file"), dest.display());
        Ok(warnings)
    }

    /// Exports the game: for `platform`, as `kind` (an installer, a portable .zip...), named
    /// `name`, into `dest`, with the player for that platform (a program for Windows, macOS and
    /// Linux; a folder for the others). Returns what was made and any warnings.
    pub fn export(&mut self, dest: &Path, platform: crate::export::Platform, kind: crate::export::Kind, player: &Path, name: &str) -> Result<(PathBuf, Vec<String>), String> {
        use crate::export::{Kind, Platform};
        if !crate::export::kinds(platform).contains(&kind) {
            return Err(format!("{} games can't be exported as {}", platform.label(), kind.label(platform)));
        }
        gex_core::disk::create_dir_all(dest).map_err(|e| format!("{}: {}", dest.display(), e))?;
        let file_name = crate::export::program_name(name);
        let title = name.trim().to_string();
        let title = if title.is_empty() { self.project.config.name.clone() } else { title };
        // Everything is put together in a hidden folder first, then packed into what's made.
        let stage = dest.join(format!(".gex-export-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&stage);
        let r = (|| -> Result<(PathBuf, Vec<String>), String> {
            // The project's own version, or GEX's numbering (one more with every export).
            let own = self.project.config.version.trim().trim_start_matches(['v', 'V']).to_string();
            let version = if own.is_empty() { format!("1.0.{}", gex_export::build_number()) } else { own };
            let id = gex_export::Game { name: title.clone(), pack: Vec::new(), icon: None, landscape: true, play_games: None, version: String::new() }.app_id();
            if platform.is_desktop() {
                let mut warnings = self.desktop_folder(&stage, dest, platform, player, &file_name)?;
                let out = match (platform, kind) {
                    (Platform::Windows, Kind::Installer) => {
                        let out = dest.join(format!("{} Setup.exe", file_name));
                        let program = gex_core::disk::read(stage.join(format!("{}.exe", file_name))).map_err(|e| e.to_string())?;
                        let info = gex_export::windows::SetupInfo { name: title.clone(), id, version, exe: format!("{}.exe", file_name), options: self.project.config.installer.clone() };
                        let icon = self.export_icon(&mut warnings);
                        let icon = gex_export::Game { name: String::new(), pack: Vec::new(), icon: Some(icon), landscape: true, play_games: None, version: String::new() }.icon_png(128, &[]);
                        gex_export::windows::setup(&program, &stage.join("game"), &info, &icon, &out)?;
                        out
                    }
                    (Platform::MacOs, Kind::Installer) => {
                        let out = dest.join(format!("{}.pkg", file_name));
                        gex_export::macos::pkg(&stage.join(format!("{}.app", file_name)), &format!("Contents/MacOS/{}", file_name), &title, &id, &version, &out)?;
                        warnings.push("the installer isn't signed by Apple: the first time, Mac users right-click it and choose Open".into());
                        out
                    }
                    (Platform::Linux, Kind::Installer) => {
                        let out = dest.join(format!("{}_{}_amd64.deb", gex_export::package_name(&title), version));
                        let mut icon = Vec::new();
                        let img = self.export_icon(&mut warnings);
                        let img = image::imageops::resize(&img, 256, 256, image::imageops::FilterType::Lanczos3);
                        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut icon), image::ImageFormat::Png).map_err(|e| e.to_string())?;
                        gex_export::linux::deb(&stage, &file_name, &title, &version, &icon, &out)?;
                        out
                    }
                    (Platform::MacOs, _) => {
                        let out = dest.join(format!("{} (macOS).zip", file_name));
                        let exe = format!("Contents/MacOS/{}", file_name);
                        gex_export::archive::zip_folder(&stage.join(format!("{}.app", file_name)), &format!("{}.app/", file_name), &out, &|r| r == exe)?;
                        out
                    }
                    (_, _) => {
                        let out = dest.join(format!("{} ({}).zip", file_name, platform.label()));
                        let exe = if platform == Platform::Windows { format!("{}.exe", file_name) } else { file_name.clone() };
                        gex_export::archive::zip_folder(&stage, &format!("{}/", file_name), &out, &|r| r == exe)?;
                        out
                    }
                };
                return Ok((out, warnings));
            }
            // The web, Android and iOS: the game packed into the player made for it.
            let game_dir = stage.join("game");
            let (_, mut warnings) = self.stage_game(&game_dir, dest)?;
            let project_text = gex_core::disk::read_to_string(game_dir.join(gex_core::project::PROJECT_FILE)).map_err(|e| e.to_string())?;
            let pack = gex_player::pack::pack(&game_dir, &project_text)?;
            let icon = Some(self.export_icon(&mut warnings));
            let d = &self.project.config.display;
            // Google Play Games: the Android player's Java part, when the game is set up for it.
            let play_id = self.project.config.online.google_play_app.clone();
            let play_games = if platform == Platform::Android { gex_export::PlayGames::from_player(player, &play_id) } else { None };
            if platform == Platform::Android && !play_id.trim().is_empty() && play_games.is_none() {
                warnings.push("this GEX's Android player has no Google Play Games part: achievements and scores stay on the phone".into());
            }
            let game = gex_export::Game { name: title.clone(), pack, icon, landscape: d.width >= d.height, play_games, version: self.project.config.version.clone() };
            let out = match (platform, kind) {
                (Platform::Web, _) => {
                    let app = kind == Kind::Installer;
                    let site = stage.join("site");
                    gex_export::web::export(&site, player, &game, app)?;
                    let out = dest.join(format!("{} ({}).zip", file_name, if app { "web app" } else { "web" }));
                    gex_export::archive::zip_folder(&site, "", &out, &|_| false)?;
                    out
                }
                (Platform::Android, Kind::Store) => {
                    let out = dest.join(format!("{}.aab", file_name));
                    let key = gex_export::aab::upload_key(&config_dir().join("android-upload-key.pem"))?;
                    gex_export::aab::bundle(&out, &android_libs(player)?, &game, &key)?;
                    out
                }
                (Platform::Android, _) => {
                    let out = dest.join(format!("{}.apk", file_name));
                    let key = gex_export::android::signing_key(&android_key_file())?;
                    gex_export::android::export(&out, &android_libs(player)?, &game, &key)?;
                    out
                }
                (Platform::Ios, _) => {
                    let out = dest.join(format!("{}.ipa", file_name));
                    gex_export::ios::export(&out, &player.join("GEX.app"), &game)?;
                    out
                }
                _ => unreachable!(),
            };
            Ok((out, warnings))
        })();
        let _ = gex_core::disk::remove_dir_all(&stage);
        let (out, warnings) = r?;
        self.status = format!("exported {}", out.display());
        Ok((out, warnings))
    }
}

/// The Android player's libraries: (ABI, file), the player's own and those it needs (the C++
/// library video decoding uses).
pub(crate) fn android_libs(player: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    gex_export::android::player_libs(player)
}
