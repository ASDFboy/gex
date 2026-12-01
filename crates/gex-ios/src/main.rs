//! The GEX player as an iPhone/iPad app. The app (GEX.app, made by Export) carries the game's
//! pack: the first time a version of the game runs, it's unpacked into the app's own storage,
//! where the game's files and its saves live.

#[cfg(target_os = "ios")]
fn start() -> Result<(), String> {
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
    let opts = eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, ..Default::default() };
    eframe::run_native(
        &project.config.name.clone(),
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(eframe::egui::Theme::Dark);
            gex_player::play::PlayerApp::new(project).map(|a| Box::new(a) as Box<dyn eframe::App>).map_err(|e| e.into())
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
