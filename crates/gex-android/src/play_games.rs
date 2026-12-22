//! Google Play Games on Android: the app's Java part (gex-android/java: GexPlay, with Google's
//! Play Games library), which Export puts in a game set up for it, called through JNI. Play Games
//! signs the player in by itself as the game starts; ACHIEVE and POST_SCORE go to the
//! achievements and leaderboards made in the Play Console.

use std::ffi::{c_void, CStr, CString};
use std::ptr::null_mut;

use gex_script::online::Device;
use jni_sys::*;

/// GexPlay's class (a global reference, kept for the life of the app).
struct PlayGames {
    class: usize,
}

type Done = Box<dyn FnOnce(Result<(), String>) + Send>;

/// The game's activity (a JNI reference from android-activity, set as the app starts).
/// ndk-context's "context" is the Application, which can't show the sign-in screens.
static ACTIVITY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_activity(activity: *mut c_void) {
    ACTIVITY.store(activity as usize, std::sync::atomic::Ordering::Relaxed);
}

fn activity() -> jobject {
    match ACTIVITY.load(std::sync::atomic::Ordering::Relaxed) {
        0 => ndk_context::android_context().context() as jobject,
        a => a as jobject,
    }
}

/// This thread's JNI environment (attached to Java the first time).
unsafe fn env() -> Result<*mut JNIEnv, String> {
    let vm = ndk_context::android_context().vm() as *mut JavaVM;
    if vm.is_null() {
        return Err("no Java".into());
    }
    let mut env: *mut c_void = null_mut();
    if ((**vm).GetEnv.ok_or("no Java")?)(vm, &mut env, JNI_VERSION_1_6) != JNI_OK {
        if ((**vm).AttachCurrentThread.ok_or("no Java")?)(vm, &mut env, null_mut()) != JNI_OK {
            return Err("couldn't reach Java".into());
        }
    }
    Ok(env as *mut JNIEnv)
}

/// A Java exception, cleared and told (Err), or Ok.
unsafe fn caught(env: *mut JNIEnv, what: &str) -> Result<(), String> {
    let e = &**env;
    if (e.ExceptionCheck.ok_or("no Java")?)(env) != 0 {
        (e.ExceptionDescribe.ok_or("no Java")?)(env);
        (e.ExceptionClear.ok_or("no Java")?)(env);
        return Err(format!("Java failed at {}", what));
    }
    Ok(())
}

unsafe fn jstr(env: *mut JNIEnv, s: &str) -> Result<jstring, String> {
    let c = CString::new(s.replace('\0', "")).map_err(|e| e.to_string())?;
    let j = ((**env).NewStringUTF.ok_or("no Java")?)(env, c.as_ptr());
    caught(env, "a string")?;
    Ok(j)
}

/// A Java string as Rust text ("" for null).
unsafe fn text(env: *mut JNIEnv, j: jobject) -> String {
    if j.is_null() {
        return String::new();
    }
    let e = &**env;
    let (Some(get), Some(release)) = (e.GetStringUTFChars, e.ReleaseStringUTFChars) else { return String::new() };
    let p = get(env, j as jstring, null_mut());
    if p.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(p).to_string_lossy().into_owned();
    release(env, j as jstring, p);
    if let Some(del) = e.DeleteLocalRef {
        del(env, j);
    }
    s
}

/// GexPlay, loaded by the app's own class loader (a native thread's FindClass only sees
/// Android's classes).
unsafe fn load_class(env: *mut JNIEnv) -> Result<jclass, String> {
    let e = &**env;
    let activity = activity();
    if activity.is_null() {
        return Err("no activity".into());
    }
    let get_class = e.GetObjectClass.ok_or("no Java")?;
    let method = e.GetMethodID.ok_or("no Java")?;
    let call = e.CallObjectMethodA.ok_or("no Java")?;
    let act_class = get_class(env, activity);
    let get_loader = method(env, act_class, c"getClassLoader".as_ptr(), c"()Ljava/lang/ClassLoader;".as_ptr());
    caught(env, "getClassLoader")?;
    let loader = call(env, activity, get_loader, std::ptr::null());
    caught(env, "getClassLoader")?;
    let loader_class = get_class(env, loader);
    let load = method(env, loader_class, c"loadClass".as_ptr(), c"(Ljava/lang/String;)Ljava/lang/Class;".as_ptr());
    caught(env, "loadClass")?;
    let name = jstr(env, "gex.GexPlay")?;
    let args = [jvalue { l: name }];
    let class = call(env, loader, load, args.as_ptr());
    if caught(env, "loading GexPlay").is_err() || class.is_null() {
        return Err("this app has no Play Games part (export it again with Google Play Games set up)".into());
    }
    let global = (e.NewGlobalRef.ok_or("no Java")?)(env, class);
    Ok(global as jclass)
}

/// Calls a static GexPlay method that returns a String ("" when it went off, else what's wrong).
unsafe fn call(class: jclass, name: &CStr, sig: &CStr, args: &[jvalue]) -> Result<String, String> {
    let env = env()?;
    let e = &**env;
    let m = (e.GetStaticMethodID.ok_or("no Java")?)(env, class, name.as_ptr(), sig.as_ptr());
    caught(env, "finding a GexPlay method")?;
    let r = (e.CallStaticObjectMethodA.ok_or("no Java")?)(env, class, m, args.as_ptr());
    caught(env, &name.to_string_lossy())?;
    Ok(text(env, r))
}

/// Opens a web page in the phone's browser (a score board's sign-in page).
pub fn open_page(url: &str) {
    let go = || unsafe {
        let env = env()?;
        let e = &**env;
        let class = (e.FindClass.ok_or("no Java")?)(env, c"android/content/Intent".as_ptr());
        caught(env, "Intent")?;
        let parse = (e.GetStaticMethodID.ok_or("no Java")?)(env, class, c"parseUri".as_ptr(), c"(Ljava/lang/String;I)Landroid/content/Intent;".as_ptr());
        caught(env, "parseUri")?;
        let args = [jvalue { l: jstr(env, url)? }, jvalue { i: 0 }];
        let intent = (e.CallStaticObjectMethodA.ok_or("no Java")?)(env, class, parse, args.as_ptr());
        caught(env, "parseUri")?;
        let act = activity();
        let act_class = (e.GetObjectClass.ok_or("no Java")?)(env, act);
        let start = (e.GetMethodID.ok_or("no Java")?)(env, act_class, c"startActivity".as_ptr(), c"(Landroid/content/Intent;)V".as_ptr());
        caught(env, "startActivity")?;
        (e.CallVoidMethodA.ok_or("no Java")?)(env, act, start, [jvalue { l: intent }].as_ptr());
        caught(env, "startActivity")
    };
    let r: Result<(), String> = go();
    if let Err(e) = r {
        log::error!("couldn't open {}: {}", url, e);
    }
}

/// Starts Play Games (set as the online module's device: see lib.rs).
pub fn start() -> Result<Box<dyn Device>, String> {
    unsafe {
        let env = env()?;
        let class = load_class(env)?;
        let activity = activity();
        let r = call(class, c"start", c"(Landroid/app/Activity;)Ljava/lang/String;", &[jvalue { l: activity }])?;
        if !r.is_empty() {
            return Err(r);
        }
        Ok(Box::new(PlayGames { class: class as usize }))
    }
}

impl PlayGames {
    fn send(&self, name: &CStr, sig: &CStr, args: impl FnOnce(*mut JNIEnv) -> Result<Vec<jvalue>, String>, done: Done) {
        let r = unsafe { env().and_then(|env| args(env)).and_then(|a| call(self.class as jclass, name, sig, &a)) };
        done(match r {
            Ok(s) if s.is_empty() => Ok(()),
            Ok(s) | Err(s) => Err(s),
        });
    }
}

impl Device for PlayGames {
    fn service(&self) -> &'static str {
        "google_play"
    }

    fn user(&self) -> Option<String> {
        let n = unsafe { call(self.class as jclass, c"player", c"()Ljava/lang/String;", &[]) }.ok()?;
        (!n.is_empty()).then_some(n)
    }

    fn unlock(&self, id: &str, done: Done) {
        self.send(c"unlock", c"(Ljava/lang/String;)Ljava/lang/String;", |env| Ok(vec![jvalue { l: unsafe { jstr(env, id)? } }]), done);
    }

    fn submit(&self, board: &str, value: i64, done: Done) {
        self.send(c"submit", c"(Ljava/lang/String;J)Ljava/lang/String;", |env| Ok(vec![jvalue { l: unsafe { jstr(env, board)? } }, jvalue { j: value }]), done);
    }
}
