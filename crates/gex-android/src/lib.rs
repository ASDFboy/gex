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

    /// The activity's entry point (the manifest's android.app.func_name): android-activity's,
    /// then GEX's own handling of the activity being destroyed. android-activity waits there
    /// for the game's loop to end, which winit never does (it only logs "TODO: forward
    /// onDestroy"), so Android would wait forever and say the app isn't responding; and winit
    /// can't start again in the same process. So the game ends with its activity (its saves
    /// are written in one step each, so none is left half written). When Android is only
    /// restarting the activity (it does that for some changes no app can opt out of, such as
    /// the app having just been installed or updated), the game asks for itself again first,
    /// so it comes straight back in a new process.
    #[no_mangle]
    pub unsafe extern "C" fn gex_on_create(activity: *mut ndk_sys::ANativeActivity, saved: *mut std::ffi::c_void, saved_size: usize) {
        extern "C" {
            fn ANativeActivity_onCreate(activity: *mut ndk_sys::ANativeActivity, saved: *mut std::ffi::c_void, saved_size: usize);
        }
        ANativeActivity_onCreate(activity, saved, saved_size);
        if !activity.is_null() && !(*activity).callbacks.is_null() {
            (*(*activity).callbacks).onDestroy = Some(on_destroy);
        }
    }

    unsafe extern "C" fn on_destroy(activity: *mut ndk_sys::ANativeActivity) {
        if !activity.is_null() && restart(&*activity) {
            log::info!("the activity is being restarted: the game starts again");
        } else {
            log::info!("the activity was closed: the game ends");
        }
        std::process::exit(0);
    }

    /// When the activity is being restarted (not closed), starts it again: Android brings it
    /// up in a new process once this one has ended. True when it did.
    unsafe fn restart(a: &ndk_sys::ANativeActivity) -> bool {
        use jni_sys::*;
        let env = a.env as *mut JNIEnv;
        let this = a.clazz as jobject;
        if env.is_null() || this.is_null() {
            return false;
        }
        let e = &**env;
        let (Some(get_class), Some(method), Some(call_bool), Some(call_obj), Some(call_void), Some(check), Some(clear)) =
            (e.GetObjectClass, e.GetMethodID, e.CallBooleanMethodA, e.CallObjectMethodA, e.CallVoidMethodA, e.ExceptionCheck, e.ExceptionClear)
        else {
            return false;
        };
        let cls = get_class(env, this);
        let find = |name: &str, sig: &str| {
            let (n, s) = (std::ffi::CString::new(name).unwrap(), std::ffi::CString::new(sig).unwrap());
            let m = method(env, cls, n.as_ptr(), s.as_ptr());
            if check(env) != 0 {
                clear(env);
                return std::ptr::null_mut();
            }
            m
        };
        let changing = find("isChangingConfigurations", "()Z");
        if changing.is_null() || call_bool(env, this, changing, std::ptr::null()) == 0 || check(env) != 0 {
            clear(env);
            return false;
        }
        let get_intent = find("getIntent", "()Landroid/content/Intent;");
        let start = find("startActivity", "(Landroid/content/Intent;)V");
        if get_intent.is_null() || start.is_null() {
            return false;
        }
        let intent = call_obj(env, this, get_intent, std::ptr::null());
        if intent.is_null() || check(env) != 0 {
            clear(env);
            return false;
        }
        // A task of its own (FLAG_ACTIVITY_NEW_TASK), as the launcher starts it.
        {
            let intent_cls = get_class(env, intent);
            let (n, s) = (std::ffi::CString::new("addFlags").unwrap(), std::ffi::CString::new("(I)Landroid/content/Intent;").unwrap());
            let add = method(env, intent_cls, n.as_ptr(), s.as_ptr());
            if !add.is_null() {
                let flags = [jvalue { i: 0x1000_0000 }];
                call_obj(env, intent, add, flags.as_ptr());
            }
            if check(env) != 0 {
                clear(env);
            }
        }
        let args = [jvalue { l: intent }];
        call_void(env, this, start, args.as_ptr());
        if check(env) != 0 {
            clear(env);
            return false;
        }
        true
    }

    #[no_mangle]
    fn android_main(app: AndroidApp) {
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("gex"));
        if let Err(e) = start(app) {
            log::error!("the game couldn't start: {}", e);
        }
    }
}
