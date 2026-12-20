//! The phone's own bars (status bar, and the navigation bar with its back/home buttons) are
//! hidden while the game runs (immersive: a swipe from the edge shows them for a moment), and
//! the game is kept clear of the screen's cutout (a camera hole or notch), which since
//! Android 15 every app draws under. All of it runs on Android's main thread, from the
//! activity's callbacks, as Android wants for anything about the window.

use std::ptr::null_mut;

use jni_sys::*;
use ndk_sys::{ANativeActivity, ARect};

static mut WAS_FOCUS: Option<unsafe extern "C" fn(*mut ANativeActivity, std::os::raw::c_int)> =
    None;
static mut WAS_RECT: Option<unsafe extern "C" fn(*mut ANativeActivity, *const ARect)> = None;
static mut WAS_RESUME: Option<unsafe extern "C" fn(*mut ANativeActivity)> = None;

/// Called once the activity is made: hides the bars, and does it again whenever the game comes
/// back in front (Android shows them again after another app, a call or the lock screen).
pub unsafe fn start(activity: *mut ANativeActivity) {
    let cb = (*activity).callbacks;
    if cb.is_null() {
        return;
    }
    WAS_FOCUS = (*cb).onWindowFocusChanged;
    WAS_RECT = (*cb).onContentRectChanged;
    WAS_RESUME = (*cb).onResume;
    (*cb).onWindowFocusChanged = Some(on_focus);
    (*cb).onContentRectChanged = Some(on_rect);
    (*cb).onResume = Some(on_resume);
    update(activity, true);
}

unsafe extern "C" fn on_focus(activity: *mut ANativeActivity, focus: std::os::raw::c_int) {
    if let Some(f) = WAS_FOCUS {
        f(activity, focus);
    }
    if focus != 0 {
        update(activity, true);
    }
}

unsafe extern "C" fn on_rect(activity: *mut ANativeActivity, rect: *const ARect) {
    if let Some(f) = WAS_RECT {
        f(activity, rect);
    }
    update(activity, false);
}

unsafe extern "C" fn on_resume(activity: *mut ANativeActivity) {
    if let Some(f) = WAS_RESUME {
        f(activity);
    }
    update(activity, true);
}

unsafe fn update(activity: *mut ANativeActivity, hide: bool) {
    let env = (*activity).env;
    let act = (*activity).clazz;
    if env.is_null() || act.is_null() {
        return;
    }
    let _ = (|| -> Option<()> {
        let sdk = sdk_int(env)?;
        let window = call_obj(env, act, "getWindow", "()Landroid/view/Window;")?;
        let decor = call_obj(env, window, "getDecorView", "()Landroid/view/View;")?;
        if hide {
            if sdk >= 30 {
                // WindowInsetsController: hide(WindowInsets.Type.systemBars()), shown again by a
                // swipe for a moment (BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE = 2).
                let ctrl = call_obj(
                    env,
                    window,
                    "getInsetsController",
                    "()Landroid/view/WindowInsetsController;",
                )?;
                call_void(env, ctrl, "setSystemBarsBehavior", "(I)V", 2)?;
                let types = static_int(env, "android/view/WindowInsets$Type", "systemBars")?;
                call_void(env, ctrl, "hide", "(I)V", types)?;
            } else {
                // IMMERSIVE_STICKY | LAYOUT_FULLSCREEN | LAYOUT_HIDE_NAVIGATION | LAYOUT_STABLE
                // | FULLSCREEN | HIDE_NAVIGATION.
                call_void(env, decor, "setSystemUiVisibility", "(I)V", 0x1706)?;
            }
        }
        // The cutout's safe insets (API 28+), the same on both sides so the game stays clear of
        // it when the phone is turned the other way round (that changes no size, so Android
        // says nothing about it).
        let mut safe = [0u32; 4];
        if sdk >= 28 {
            if let Some(insets) = call_obj(
                env,
                decor,
                "getRootWindowInsets",
                "()Landroid/view/WindowInsets;",
            ) {
                if let Some(cut) = call_obj(
                    env,
                    insets,
                    "getDisplayCutout",
                    "()Landroid/view/DisplayCutout;",
                ) {
                    let side = |n: &str| call_int(env, cut, n, "()I").unwrap_or(0).max(0) as u32;
                    let (l, t, r, b) = (
                        side("getSafeInsetLeft"),
                        side("getSafeInsetTop"),
                        side("getSafeInsetRight"),
                        side("getSafeInsetBottom"),
                    );
                    safe = [l.max(r), t.max(b), l.max(r), t.max(b)];
                }
            }
        }
        gex_player::safe_area::set(safe);
        Some(())
    })();
    clear(env);
}

unsafe fn clear(env: *mut JNIEnv) -> bool {
    let e = &**env;
    if e.ExceptionCheck.is_some_and(|f| f(env) != 0) {
        if let Some(f) = e.ExceptionDescribe {
            f(env);
        }
        if let Some(f) = e.ExceptionClear {
            f(env);
        }
        return true;
    }
    false
}

unsafe fn method(env: *mut JNIEnv, obj: jobject, name: &str, sig: &str) -> Option<jmethodID> {
    let e = &**env;
    let class = (e.GetObjectClass?)(env, obj);
    let n = std::ffi::CString::new(name).ok()?;
    let s = std::ffi::CString::new(sig).ok()?;
    let m = (e.GetMethodID?)(env, class, n.as_ptr(), s.as_ptr());
    (e.DeleteLocalRef?)(env, class);
    (!clear(env) && !m.is_null()).then_some(m)
}

unsafe fn call_obj(env: *mut JNIEnv, obj: jobject, name: &str, sig: &str) -> Option<jobject> {
    let m = method(env, obj, name, sig)?;
    let r = ((**env).CallObjectMethodA?)(env, obj, m, null_mut());
    (!clear(env) && !r.is_null()).then_some(r)
}

unsafe fn call_int(env: *mut JNIEnv, obj: jobject, name: &str, sig: &str) -> Option<jint> {
    let m = method(env, obj, name, sig)?;
    let r = ((**env).CallIntMethodA?)(env, obj, m, null_mut());
    (!clear(env)).then_some(r)
}

unsafe fn call_void(
    env: *mut JNIEnv,
    obj: jobject,
    name: &str,
    sig: &str,
    arg: jint,
) -> Option<()> {
    let m = method(env, obj, name, sig)?;
    let a = [jvalue { i: arg }];
    ((**env).CallVoidMethodA?)(env, obj, m, a.as_ptr());
    (!clear(env)).then_some(())
}

unsafe fn static_int(env: *mut JNIEnv, class: &str, name: &str) -> Option<jint> {
    let e = &**env;
    let c = std::ffi::CString::new(class).ok()?;
    let cls = (e.FindClass?)(env, c.as_ptr());
    if clear(env) || cls.is_null() {
        return None;
    }
    let n = std::ffi::CString::new(name).ok()?;
    let s = std::ffi::CString::new("()I").ok()?;
    let m = (e.GetStaticMethodID?)(env, cls, n.as_ptr(), s.as_ptr());
    if clear(env) || m.is_null() {
        return None;
    }
    let r = (e.CallStaticIntMethodA?)(env, cls, m, null_mut());
    (!clear(env)).then_some(r)
}

/// Build.VERSION.SDK_INT.
unsafe fn sdk_int(env: *mut JNIEnv) -> Option<jint> {
    let e = &**env;
    let c = std::ffi::CString::new("android/os/Build$VERSION").ok()?;
    let cls = (e.FindClass?)(env, c.as_ptr());
    if clear(env) || cls.is_null() {
        return None;
    }
    let n = std::ffi::CString::new("SDK_INT").ok()?;
    let s = std::ffi::CString::new("I").ok()?;
    let f = (e.GetStaticFieldID?)(env, cls, n.as_ptr(), s.as_ptr());
    if clear(env) || f.is_null() {
        return None;
    }
    Some((e.GetStaticIntField?)(env, cls, f))
}
