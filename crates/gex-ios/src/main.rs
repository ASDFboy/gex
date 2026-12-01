//! The GEX player as an iPhone/iPad app. The app (GEX.app, made by Export) carries the game's
//! pack: the first time a version of the game runs, it's unpacked into the app's own storage,
//! where the game's files and its saves live.

/// Warnings and errors (from GEX, eframe, wgpu) go to stderr: Xcode's console and the
/// simulator's --stderr show them.
#[cfg(target_os = "ios")]
struct Stderr;
#[cfg(target_os = "ios")]
impl log::Log for Stderr {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn || (m.level() <= log::Level::Info && m.target().starts_with("gex"))
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{} {}] {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

#[cfg(target_os = "ios")]
fn start() -> Result<(), String> {
    static LOGGER: Stderr = Stderr;
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    eprintln!("GEX player starting");
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bundle = exe.parent().ok_or("no app folder")?;
    // The app's own storage (it's kept across updates; the app folder isn't writable).
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).ok_or("no home folder")?;
    let data = home.join("Library").join("Application Support");
    std::env::set_var("XDG_DATA_HOME", &data);
    let pack = std::fs::read(bundle.join(gex_player::pack::FILE)).map_err(|e| format!("the app has no game in it: {}", e))?;
    let game = data.join("game");
    let stamp = data.join("game.stamp");
    let fp = format!("{}-{:?}", pack.len(), std::fs::metadata(bundle.join(gex_player::pack::FILE)).and_then(|m| m.modified()).ok());
    if std::fs::read_to_string(&stamp).ok().as_deref() != Some(fp.as_str()) {
        let _ = std::fs::remove_dir_all(&game);
        gex_player::pack::unpack_to(&pack, &game)?;
        std::fs::write(&stamp, &fp).map_err(|e| e.to_string())?;
    }
    drop(pack);
    let project = gex_core::project::Project::open(&game)?;
    let opts = eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, wgpu_options: gex_player::wgpu_configuration(), ..Default::default() };
    eframe::run_native(
        &project.config.name.clone(),
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(eframe::egui::Theme::Dark);
            match gex_player::play::PlayerApp::new(project) {
                Ok(a) => Ok(Box::new(a) as Box<dyn eframe::App>),
                Err(e) => {
                    eprintln!("the game couldn't start: {}", e);
                    Err(e.into())
                }
            }
        }),
    )
    .map_err(|e| e.to_string())
}

fn main() {
    #[cfg(target_os = "ios")]
    if let Err(e) = start() {
        eprintln!("the game couldn't start: {}", e);
    }
}
