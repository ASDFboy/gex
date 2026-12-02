//! An exported game's Windows installer at work. `Name Setup.exe` is the game's own program
//! with the game zipped on its end (gex_export::windows); run, it installs instead of playing:
//! for the person running it only (no administrator), into %LOCALAPPDATA%\Programs\<Name>, with
//! a Start menu shortcut (and a desktop one if they like) and an entry in Settings → Apps whose
//! Uninstall runs the installed program with --uninstall. Saves aren't touched by uninstalling.
//!
//! Also from the command line (for scripts and GEX's own checks):
//! `"Name Setup.exe" --install-quiet [folder]` and `Name.exe --uninstall-quiet`.

use std::path::{Path, PathBuf};

use eframe::egui;
use gex_export::windows::SetupInfo;

/// The file kept in the install folder, telling --uninstall what to take away.
const INSTALLED: &str = "installed.json";

/// This program, when it's an installer.
pub fn setup_here() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    gex_export::windows::find_setup(&exe).map(|_| exe)
}

/// Where a game installs by default.
pub fn default_dir(info: &SetupInfo) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| gex_core::user_data_dir().join("Programs"));
    base.join("Programs").join(crate::export::program_name(&info.name))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Installed {
    info: SetupInfo,
    shortcuts: Vec<PathBuf>,
}

/// Where a game installed into `dir` really goes: `dir` itself when it's empty, new or an
/// earlier install of a game; otherwise (a folder with other things in it, such as Documents)
/// a folder named after the game inside it, so the game's files never mix with others (and
/// uninstalling can't take anything else with it).
pub fn install_dir(dir: &Path, info: &SetupInfo) -> PathBuf {
    let ours = dir.join(INSTALLED).is_file();
    let empty = std::fs::read_dir(dir).map(|mut r| r.next().is_none()).unwrap_or(true);
    if ours || empty {
        dir.to_path_buf()
    } else {
        dir.join(crate::export::program_name(&info.name))
    }
}

/// Installs from `setup` into `dir` (see install_dir); the installed program's path.
pub fn install(setup: &Path, dir: &Path, desktop: bool, progress: &mut dyn FnMut(f32)) -> Result<PathBuf, String> {
    let (program_len, _, _) = gex_export::windows::find_setup(setup).ok_or("this isn't an installer")?;
    let (info, mut zip) = gex_export::windows::open_setup(setup)?;
    let dir = &install_dir(dir, &info);
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    // An update: the old game goes first (files it no longer has would linger).
    let _ = std::fs::remove_dir_all(dir.join("game"));
    let exe = dir.join(&info.exe);
    {
        use std::io::Read;
        let f = std::fs::File::open(setup).map_err(|e| e.to_string())?;
        let mut out = std::fs::File::create(&exe).map_err(|e| format!("{}: {} (is the game running?)", exe.display(), e))?;
        std::io::copy(&mut f.take(program_len), &mut out).map_err(|e| e.to_string())?;
    }
    gex_export::windows::unpack_game(&mut zip, dir, progress)?;
    let mut shortcuts = Vec::new();
    if let Some(menu) = start_menu() {
        shortcuts.push(menu.join(format!("{}.lnk", crate::export::program_name(&info.name))));
    }
    if desktop {
        if let Some(d) = desktop_dir() {
            shortcuts.push(d.join(format!("{}.lnk", crate::export::program_name(&info.name))));
        }
    }
    for s in &shortcuts {
        shortcut(&exe, dir, s)?;
    }
    let size_kb = dir_size(dir) / 1024;
    let record = Installed { info: info.clone(), shortcuts };
    std::fs::write(dir.join(INSTALLED), serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    register(&info, dir, &exe, size_kb)?;
    Ok(exe)
}

/// Takes the game in `dir` away (its shortcuts and Settings → Apps entry too). The folder goes
/// once this program has closed (it's in it).
pub fn uninstall(dir: &Path) -> Result<(), String> {
    let rec: Installed = serde_json::from_slice(&std::fs::read(dir.join(INSTALLED)).map_err(|e| format!("this game wasn't installed by its installer: {}", e))?).map_err(|e| e.to_string())?;
    for s in &rec.shortcuts {
        let _ = std::fs::remove_file(s);
    }
    unregister(&rec.info);
    // Only what the installer put there (the program, the game and this record), then the
    // folder if nothing else is left in it.
    let ours: Vec<PathBuf> = [rec.info.exe.as_str(), "game", INSTALLED].iter().map(|f| dir.join(f)).collect();
    remove_later(dir, &ours);
    Ok(())
}

fn dir_size(d: &Path) -> u64 {
    std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { dir_size(&e.path()) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }).sum()
}

fn start_menu() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft").join("Windows").join("Start Menu").join("Programs"))
}

fn desktop_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Desktop"))
}

#[cfg(windows)]
fn shortcut(exe: &Path, dir: &Path, at: &Path) -> Result<(), String> {
    if let Some(p) = at.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let mut l = mslnk::ShellLink::new(exe).map_err(|e| format!("shortcut: {:?}", e))?;
    l.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    l.set_icon_location(Some(exe.to_string_lossy().into_owned()));
    l.create_lnk(at).map_err(|e| format!("shortcut {}: {:?}", at.display(), e))
}

#[cfg(not(windows))]
fn shortcut(_exe: &Path, _dir: &Path, _at: &Path) -> Result<(), String> {
    Ok(())
}

/// The Settings → Apps (and Control Panel) entry, for this user.
#[cfg(windows)]
fn register(info: &SetupInfo, dir: &Path, exe: &Path, size_kb: u64) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    let key = uninstall_key(info);
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe {
        let mut h: HKEY = std::ptr::null_mut();
        if RegCreateKeyExW(HKEY_CURRENT_USER, wide(&key).as_ptr(), 0, std::ptr::null(), 0, KEY_WRITE, std::ptr::null(), &mut h, std::ptr::null_mut()) != 0 {
            return Err("couldn't add the game to Settings → Apps".into());
        }
        let exe_s = exe.to_string_lossy();
        let strings = [
            ("DisplayName", info.name.clone()),
            ("DisplayVersion", info.version.clone()),
            ("DisplayIcon", format!("{},0", exe_s)),
            ("InstallLocation", dir.to_string_lossy().into_owned()),
            ("UninstallString", format!("\"{}\" --uninstall", exe_s)),
            ("QuietUninstallString", format!("\"{}\" --uninstall-quiet", exe_s)),
            ("Publisher", if info.options.publisher.trim().is_empty() { info.name.clone() } else { info.options.publisher.clone() }),
        ];
        for (n, v) in strings {
            let v = wide(&v);
            RegSetValueExW(h, wide(n).as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
        }
        for (n, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size_kb.min(u32::MAX as u64) as u32)] {
            RegSetValueExW(h, wide(n).as_ptr(), 0, REG_DWORD, &v as *const u32 as *const u8, 4);
        }
        RegCloseKey(h);
    }
    Ok(())
}

#[cfg(not(windows))]
fn register(_info: &SetupInfo, _dir: &Path, _exe: &Path, _size_kb: u64) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn unregister(info: &SetupInfo) {
    use windows_sys::Win32::System::Registry::*;
    let key: Vec<u16> = uninstall_key(info).encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr());
    }
}

#[cfg(not(windows))]
fn unregister(_info: &SetupInfo) {}

#[cfg(windows)]
fn uninstall_key(info: &SetupInfo) -> String {
    format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", info.id)
}

/// Deletes the installed files once this program (one of them) has closed, then the folder if
/// it's empty (rmdir without /s leaves a folder that isn't).
#[cfg(windows)]
fn remove_later(dir: &Path, files: &[PathBuf]) {
    use std::os::windows::process::CommandExt;
    let mut cmd = String::from("ping 127.0.0.1 -n 3 > nul");
    for f in files {
        if f.is_dir() {
            cmd.push_str(&format!(" & rmdir /s /q \"{}\"", f.display()));
        } else {
            cmd.push_str(&format!(" & del /f /q \"{}\"", f.display()));
        }
    }
    cmd.push_str(&format!(" & rmdir \"{}\"", dir.display()));
    // No console window; out of this program's folder so it isn't held.
    let _ = std::process::Command::new("cmd").arg("/C").raw_arg(cmd).current_dir(std::env::temp_dir()).creation_flags(0x0800_0000).spawn();
}

#[cfg(not(windows))]
fn remove_later(dir: &Path, files: &[PathBuf]) {
    for f in files {
        let _ = if f.is_dir() { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) };
    }
    let _ = std::fs::remove_dir(dir);
}

/// The installed program's folder, when this program was installed by an installer.
pub fn installed_here() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join(INSTALLED).is_file().then_some(dir)
}

// ---------------------------------------------------------------- the window

enum Stage {
    Ready,
    Working(std::sync::Arc<std::sync::Mutex<(f32, Option<Result<PathBuf, String>>)>>),
    Done(PathBuf),
    Failed(String),
}

pub struct InstallerApp {
    setup: PathBuf,
    info: SetupInfo,
    dir: String,
    desktop: bool,
    /// The player agreed to the license (when there is one).
    agreed: bool,
    stage: Stage,
    icon_png: Option<Vec<u8>>,
    icon: Option<egui::TextureHandle>,
}

impl InstallerApp {
    pub fn new(setup: PathBuf) -> Result<InstallerApp, String> {
        let (info, mut z) = gex_export::windows::open_setup(&setup)?;
        let icon_png = gex_export::windows::setup_icon(&mut z);
        let dir = default_dir(&info).to_string_lossy().into_owned();
        let desktop = info.options.desktop_shortcut;
        Ok(InstallerApp { setup, info, dir, desktop, agreed: false, stage: Stage::Ready, icon_png, icon: None })
    }

    /// The installer's window: its title and the game's icon.
    pub fn window(&self) -> egui::ViewportBuilder {
        // Taller for a welcome and a license.
        let o = &self.info.options;
        let h = 300.0 + if o.welcome.trim().is_empty() { 0.0 } else { 20.0 + 16.0 * (o.welcome.trim().len() as f32 / 70.0).ceil().min(6.0) } + if o.license.trim().is_empty() { 0.0 } else { 150.0 };
        let mut vp = egui::ViewportBuilder::default().with_title(format!("{} Setup", self.info.name)).with_inner_size([480.0, h]).with_resizable(false);
        if let Some(i) = self.icon_png.as_deref().and_then(crate::png_icon) {
            vp = vp.with_icon(i);
        }
        vp
    }
}

impl eframe::App for InstallerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::startup::mark_running();
        let ctx = &ui.ctx().clone();
        if self.icon.is_none() {
            if let Some(i) = self.icon_png.as_deref().and_then(crate::png_icon).or_else(|| crate::png_icon(crate::GAME_ICON)) {
                let img = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
                self.icon = Some(ctx.load_texture("icon", img, Default::default()));
            }
        }
        let mut next = None;
        if let Stage::Working(w) = &self.stage {
            let g = w.lock().unwrap();
            match &g.1 {
                Some(Ok(exe)) => next = Some(Stage::Done(exe.clone())),
                Some(Err(e)) => next = Some(Stage::Failed(e.clone())),
                None => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            }
        }
        if let Some(n) = next {
            self.stage = n;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if let Some(t) = &self.icon {
                    ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(48.0, 48.0)));
                }
                ui.vertical(|ui| {
                    ui.heading(&self.info.name);
                    let by = self.info.options.publisher.trim();
                    ui.label(if by.is_empty() { format!("Version {}", self.info.version) } else { format!("Version {} · {}", self.info.version, by) });
                });
            });
            ui.add_space(12.0);
            match &self.stage {
                Stage::Ready | Stage::Failed(_) => {
                    let o = self.info.options.clone();
                    if !o.welcome.trim().is_empty() {
                        ui.label(o.welcome.trim());
                        ui.add_space(6.0);
                    }
                    if !o.license.trim().is_empty() {
                        egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(o.license.trim()).small()).wrap());
                        });
                        ui.checkbox(&mut self.agreed, "I agree to these terms");
                        ui.add_space(4.0);
                    }
                    if o.choose_folder {
                        ui.label("Install in:");
                        ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(f32::INFINITY));
                    }
                    ui.checkbox(&mut self.desktop, "Add a shortcut to the desktop");
                    ui.label(egui::RichText::new("A Start menu shortcut is added. Uninstall it from Settings → Apps.").small().weak());
                    if let Stage::Failed(e) = &self.stage {
                        ui.colored_label(egui::Color32::from_rgb(230, 90, 90), e);
                    }
                    ui.add_space(8.0);
                    let ok = o.license.trim().is_empty() || self.agreed;
                    if ui.add_enabled(ok, egui::Button::new("Install")).clicked() {
                        let w = std::sync::Arc::new(std::sync::Mutex::new((0.0f32, None)));
                        let (w2, setup, dir, desktop, ctx2) = (w.clone(), self.setup.clone(), PathBuf::from(&self.dir), self.desktop, ctx.clone());
                        std::thread::spawn(move || {
                            let w3 = w2.clone();
                            let r = install(&setup, &dir, desktop, &mut |p| {
                                w3.lock().unwrap().0 = p;
                                ctx2.request_repaint();
                            });
                            w2.lock().unwrap().1 = Some(r);
                            ctx2.request_repaint();
                        });
                        self.stage = Stage::Working(w);
                    }
                }
                Stage::Working(w) => {
                    let p = w.lock().unwrap().0;
                    ui.label("Installing…");
                    ui.add(egui::ProgressBar::new(p).show_percentage());
                }
                Stage::Done(exe) => {
                    ui.label(format!("{} is installed.", self.info.name));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if self.info.options.offer_play && ui.button("Play").clicked() {
                            let _ = std::process::Command::new(exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if ui.button("Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
            }
        });
    }
}

/// Asks, then uninstalls the game this program belongs to.
pub struct UninstallApp {
    dir: PathBuf,
    name: String,
    result: Option<Result<(), String>>,
}

impl UninstallApp {
    pub fn new(dir: PathBuf) -> UninstallApp {
        let name = std::fs::read(dir.join(INSTALLED)).ok().and_then(|b| serde_json::from_slice::<Installed>(&b).ok()).map(|r| r.info.name).unwrap_or_else(|| "the game".into());
        UninstallApp { dir, name, result: None }
    }
}

impl eframe::App for UninstallApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::startup::mark_running();
        let ctx = &ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(8.0);
            match &self.result {
                None => {
                    ui.heading(format!("Uninstall {}?", self.name));
                    ui.label("Its saves are kept.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Uninstall").clicked() {
                            self.result = Some(uninstall(&self.dir));
                        }
                        if ui.button("Cancel").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                }
                Some(Ok(())) => {
                    ui.label(format!("{} was uninstalled.", self.name));
                    if ui.button("Close").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(230, 90, 90), e);
                    if ui.button("Close").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn installs_and_uninstalls() {
        let dir = std::env::temp_dir().join(format!("gex-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("game")).unwrap();
        std::fs::write(dir.join("game/project.jproj"), "p").unwrap();
        let info = gex_export::windows::SetupInfo { name: "Dash".into(), id: "gex.game.dash".into(), version: "1.0.1".into(), exe: "Dash.exe".into(), options: Default::default() };
        let setup = dir.join("Dash Setup.exe");
        gex_export::windows::setup(b"MZthe program", &dir.join("game"), &info, b"png", &setup).unwrap();
        let to = dir.join("Programs/Dash");
        let exe = super::install(&setup, &to, false, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZthe program");
        assert!(to.join("game/project.jproj").is_file() && to.join(super::INSTALLED).is_file());
        // Installing again (an update) works over it.
        super::install(&setup, &to, false, &mut |_| {}).unwrap();
        super::uninstall(&to).unwrap();
        // (On Windows the folder goes a moment later, once nothing in it is running.)
        for _ in 0..100 {
            if !to.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!to.exists());
        // Into a folder that has other things in it (Documents, say): the game gets a folder of
        // its own there, and uninstalling takes only that.
        let docs = dir.join("Documents");
        std::fs::create_dir_all(docs.join("game")).unwrap();
        std::fs::write(docs.join("letter.txt"), "mine").unwrap();
        std::fs::write(docs.join("game/save.txt"), "mine too").unwrap();
        let exe = super::install(&setup, &docs, false, &mut |_| {}).unwrap();
        assert_eq!(exe, docs.join("Dash/Dash.exe"));
        assert_eq!(std::fs::read_to_string(docs.join("game/save.txt")).unwrap(), "mine too");
        super::uninstall(&docs.join("Dash")).unwrap();
        for _ in 0..100 {
            if !docs.join("Dash").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(!docs.join("Dash").exists());
        assert!(docs.join("letter.txt").is_file() && docs.join("game/save.txt").is_file());
        // A file of the player's own put in the game's folder stays (and so does the folder).
        let to = dir.join("Programs/Dash2");
        super::install(&setup, &to, false, &mut |_| {}).unwrap();
        std::fs::write(to.join("notes.txt"), "keep").unwrap();
        super::uninstall(&to).unwrap();
        for _ in 0..100 {
            if !to.join("Dash.exe").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(to.join("notes.txt").is_file() && !to.join("game").exists() && !to.join("Dash.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
