//! The GEX player as an Android app. The app (made by Export from this library) carries the
//! game's pack in its assets: the first time a version of the game runs, the pack is unpacked
//! into the app's own storage, where the game's files and its saves live.

#[cfg(target_os = "android")]
mod app {
    use std::io::Read;
    use winit::platform::android::activity::AndroidApp;

    /// Reads the game's pack out of the app.
    fn read_pack(app: &AndroidApp) -> Result<Vec<u8>, String> {
        let name = std::ffi::CString::new(gex_player::pack::FILE).unwrap();
        let mut a = app.asset_manager().open(&name).ok_or("the app has no game in it")?;
        let mut b = Vec::new();
        a.read_to_end(&mut b).map_err(|e| e.to_string())?;
        Ok(b)
    }

    /// A short fingerprint of the pack: when it changes (a new version of the game was
    /// installed), the game's files are unpacked again. Saves are kept apart and stay.
    fn fingerprint(b: &[u8]) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for x in b.iter().step_by((b.len() / 65536).max(1)) {
            h = (h ^ *x as u64).wrapping_mul(0x100000001b3);
        }
        format!("{}-{:016x}", b.len(), h)
    }

    fn start(app: AndroidApp) -> Result<(), String> {
        let data = app.internal_data_path().ok_or("the app has no storage")?;
        // Saves and settings go in the app's storage (gex_core::user_data_dir reads this).
        std::env::set_var("XDG_DATA_HOME", &data);
        let game = data.join("game");
        let pack = read_pack(&app)?;
        let stamp = data.join("game.stamp");
        let fp = fingerprint(&pack);
        if std::fs::read_to_string(&stamp).ok().as_deref() != Some(fp.as_str()) {
            let _ = std::fs::remove_dir_all(&game);
            gex_player::pack::unpack_to(&pack, &game)?;
            std::fs::write(&stamp, &fp).map_err(|e| e.to_string())?;
        }
        drop(pack);
        let project = gex_core::project::Project::open(&game)?;
        let opts = eframe::NativeOptions { android_app: Some(app), renderer: eframe::Renderer::Wgpu, wgpu_options: gex_player::wgpu_configuration(), ..Default::default() };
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

    #[no_mangle]
    fn android_main(app: AndroidApp) {
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("gex"));
        if let Err(e) = start(app) {
            log::error!("the game couldn't start: {}", e);
        }
    }
}
