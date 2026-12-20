//! Game Center on iPhone, iPad and Mac: the player signs in as the game starts (iOS shows its
//! sign-in once, over the game), then ACHIEVE and POST_SCORE go to the achievements and
//! leaderboards made in App Store Connect.
//!
//! The app needs the Game Center capability, so it's signed with a paid Apple Developer account
//! whose app id has Game Center turned on.

use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, AnyThread};
use objc2_foundation::{NSArray, NSError, NSString};
use objc2_game_kit::{GKAchievement, GKLeaderboard, GKLocalPlayer};

use gex_script::online::Device;

struct GameCenter;

type Done = Box<dyn FnOnce(Result<(), String>) + Send>;

/// A completion block that gives the result once.
fn finish(done: Done) -> RcBlock<dyn Fn(*mut NSError)> {
    let done = Mutex::new(Some(done));
    RcBlock::new(move |err: *mut NSError| {
        let r = match unsafe { err.as_ref() } {
            Some(e) => Err(e.localizedDescription().to_string()),
            None => Ok(()),
        };
        if let Some(d) = done.lock().ok().and_then(|mut d| d.take()) {
            d(r);
        }
    })
}

/// Shows Game Center's sign-in over the game.
unsafe fn present(vc: *mut AnyObject) {
    #[cfg(target_os = "ios")]
    {
        let Some(app_class) = objc2::runtime::AnyClass::get(c"UIApplication") else {
            return;
        };
        let app: *mut AnyObject = msg_send![app_class, sharedApplication];
        if app.is_null() {
            return;
        }
        let window: *mut AnyObject = msg_send![app, keyWindow];
        if window.is_null() {
            return;
        }
        let root: *mut AnyObject = msg_send![window, rootViewController];
        if root.is_null() {
            return;
        }
        let none: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![root, presentViewController: vc, animated: true, completion: none];
    }
    #[cfg(target_os = "macos")]
    {
        let Some(dialogs) = objc2::runtime::AnyClass::get(c"GKDialogController") else {
            return;
        };
        let d: *mut AnyObject = msg_send![dialogs, sharedDialogController];
        let Some(app_class) = objc2::runtime::AnyClass::get(c"NSApplication") else {
            return;
        };
        let app: *mut AnyObject = msg_send![app_class, sharedApplication];
        if d.is_null() || app.is_null() {
            return;
        }
        let window: *mut AnyObject = msg_send![app, keyWindow];
        let _: () = msg_send![d, setParentWindow: window];
        let _: bool = msg_send![d, presentViewController: vc];
    }
}

/// Starts signing in (set as the online module's device: see play.rs).
pub fn start() -> Result<Box<dyn Device>, String> {
    unsafe {
        let player = GKLocalPlayer::localPlayer();
        let handler = RcBlock::new(|vc: *mut AnyObject, err: *mut NSError| {
            if !vc.is_null() {
                present(vc);
            } else if let Some(e) = err.as_ref() {
                log::warn!("Game Center: {}", e.localizedDescription());
            }
        });
        let _: () = msg_send![&*player, setAuthenticateHandler: &*handler];
    }
    Ok(Box::new(GameCenter))
}

impl Device for GameCenter {
    fn service(&self) -> &'static str {
        "game_center"
    }

    fn user(&self) -> Option<String> {
        unsafe {
            let p = GKLocalPlayer::localPlayer();
            p.isAuthenticated().then(|| p.displayName().to_string())
        }
    }

    fn unlock(&self, id: &str, done: Done) {
        unsafe {
            if !GKLocalPlayer::localPlayer().isAuthenticated() {
                return done(Err("the player isn't signed in to Game Center".into()));
            }
            let a: Retained<GKAchievement> =
                GKAchievement::initWithIdentifier(GKAchievement::alloc(), &NSString::from_str(id));
            a.setPercentComplete(100.0);
            a.setShowsCompletionBanner(true);
            let list = NSArray::from_retained_slice(&[a]);
            let block = finish(done);
            GKAchievement::reportAchievements_withCompletionHandler(&list, Some(&block));
        }
    }

    fn submit(&self, board: &str, value: i64, done: Done) {
        unsafe {
            let player = GKLocalPlayer::localPlayer();
            if !player.isAuthenticated() {
                return done(Err("the player isn't signed in to Game Center".into()));
            }
            let ids = NSArray::from_retained_slice(&[NSString::from_str(board)]);
            let block = finish(done);
            GKLeaderboard::submitScore_context_player_leaderboardIDs_completionHandler(
                value as isize,
                0,
                &player,
                &ids,
                &block,
            );
        }
    }
}
