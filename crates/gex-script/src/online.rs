//! Achievements and score boards: kept on the player's computer, and sent to the online
//! services a project is set up for (Project settings → Online): Steam (its own library, when
//! the game runs from Steam), Newgrounds (newgrounds.io), Game Jolt (its Game API), and the
//! device's own: Game Center on iPhone, iPad and Mac, Google Play Games on Android (see Device).
//!
//! Requests go out in the background (curl, which Windows 10+, macOS and Linux have; the
//! browser's XMLHttpRequest on the web) and come back as on_online(service, what, ok, message)
//! events. In the editor's Play nothing is sent (it says what would be).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;

use gex_core::project::{Online as Config, OnlineKeys};

/// A reply from a service: (service, what, ok, message, extra).
#[derive(Clone, Debug)]
pub struct Reply {
    pub service: &'static str,
    pub what: String,
    pub ok: bool,
    pub message: String,
    /// Newgrounds: a session id; login: the user's name.
    pub extra: String,
}

/// A service built into the device the game runs on (Game Center, Google Play Games): the
/// player app gives a way to start one (set_device), and it's started when the game is set up
/// for it.
pub trait Device: Send + Sync {
    /// "game_center" or "google_play".
    fn service(&self) -> &'static str;
    /// The signed-in player's name.
    fn user(&self) -> Option<String>;
    fn unlock(&self, id: &str, done: Box<dyn FnOnce(Result<(), String>) + Send>);
    fn submit(&self, board: &str, value: i64, done: Box<dyn FnOnce(Result<(), String>) + Send>);
}

static DEVICE_MAKER: std::sync::OnceLock<fn() -> Result<Box<dyn Device>, String>> = std::sync::OnceLock::new();
static DEVICE: std::sync::OnceLock<Result<Box<dyn Device>, String>> = std::sync::OnceLock::new();

/// The player app's way to start the device's service (on platforms that have one).
pub fn set_device(make: fn() -> Result<Box<dyn Device>, String>) {
    let _ = DEVICE_MAKER.set(make);
}

/// The device's service, started the first time (signing the player in).
fn device() -> Result<&'static dyn Device, String> {
    let made = DEVICE.get_or_init(|| match DEVICE_MAKER.get() {
        Some(make) => make(),
        None => Err("not on this platform".into()),
    });
    made.as_ref().map(|d| d.as_ref()).map_err(|e| e.clone())
}

/// Is the project set up for the device service `name` ("game_center", "google_play")?
fn uses(cfg: &Config, name: &str) -> bool {
    match name {
        "game_center" => cfg.game_center,
        "google_play" => !cfg.google_play_app.is_empty(),
        _ => false,
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Local {
    achievements: BTreeSet<String>,
    best: BTreeMap<String, f64>,
}

pub struct Online {
    cfg: Config,
    keys: OnlineKeys,
    game: String,
    /// Sends to the services (false in the editor's Play).
    live: bool,
    local: Local,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    ng_session: Option<String>,
    ng_user: Option<String>,
    /// When to ask Newgrounds again whether the player has signed in.
    ng_check_at: Option<gex_core::time::Instant>,
    gj_user: Option<(String, String)>,
    /// Steam started (it's one for the whole run: see steam::get).
    steam: bool,
    /// Lines for the console (what was sent, what went wrong).
    pub notes: Vec<String>,
}

fn local_path(game: &str) -> std::path::PathBuf {
    crate::extras::save_dir(game).join("achievements.state.json")
}

impl Online {
    pub fn new(cfg: Config, keys: OnlineKeys, game: &str, live: bool) -> Online {
        let (tx, rx) = mpsc::channel();
        let local = gex_core::fs::read_to_string(local_path(game)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut o = Online {
            gj_user: if live { gamejolt_user() } else { None },
            ng_session: if live { launch_arg("ngio_session_id") } else { None },
            cfg,
            keys,
            game: game.to_string(),
            live,
            local,
            tx,
            rx,
            ng_user: None,
            ng_check_at: None,
            steam: false,
            notes: Vec::new(),
        };
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android"), not(target_os = "ios")))]
        if live && o.cfg.steam_app != 0 {
            match steam::get() {
                Ok(_) => o.steam = true,
                Err(e) => o.notes.push(format!("Steam: {}", e)),
            }
        }
        if o.ng_session.is_some() {
            o.ng_call("App.checkSession", serde_json::json!({}), "login");
        }
        if live && (o.cfg.game_center || !o.cfg.google_play_app.is_empty()) {
            if let Err(e) = device() {
                o.notes.push(format!("{}: {}", if o.cfg.game_center { "Game Center" } else { "Google Play Games" }, e));
            }
        }
        o
    }

    /// Sends to the device's service (Game Center, Google Play Games) when the game uses it and
    /// runs where it is: the reply comes back as an on_online event.
    fn to_device(&self, id: &str, what: String, score: Option<i64>) {
        let Ok(d) = device() else { return };
        if id.is_empty() || !uses(&self.cfg, d.service()) {
            return;
        }
        let tx = self.tx.clone();
        let service = d.service();
        let done: Box<dyn FnOnce(Result<(), String>) + Send> = Box::new(move |r| {
            let _ = tx.send(Reply { service, what, ok: r.is_ok(), message: r.err().unwrap_or_default(), extra: String::new() });
        });
        match score {
            Some(v) => d.submit(id, v, done),
            None => d.unlock(id, done),
        }
    }

    fn keep(&self) {
        let p = local_path(&self.game);
        if let Some(d) = p.parent() {
            let _ = gex_core::fs::create_dir_all(d);
        }
        let _ = gex_core::fs::write(&p, serde_json::to_string_pretty(&self.local).unwrap_or_default().as_bytes());
    }

    pub fn achieved(&self, name: &str) -> bool {
        self.local.achievements.contains(name)
    }

    pub fn achievements(&self) -> Vec<String> {
        self.local.achievements.iter().cloned().collect()
    }

    pub fn best(&self, board: &str) -> Option<f64> {
        self.local.best.get(board).copied()
    }

    /// Unlocks an achievement: kept here, and sent to each service it's set up on (again, even
    /// if it was already unlocked here: a service may have missed it). Gives whether it's new.
    pub fn achieve(&mut self, name: &str) -> Result<bool, String> {
        let a = self.cfg.achievements.iter().find(|a| a.name == name).cloned();
        if a.is_none() && !self.cfg.achievements.is_empty() {
            return Err(format!("there's no achievement called {} (Project settings → Online)", name));
        }
        let new = self.local.achievements.insert(name.to_string());
        if new {
            self.keep();
        }
        let Some(a) = a else { return Ok(new) };
        if !self.live {
            let mut to = Vec::new();
            if a.newgrounds != 0 && !self.cfg.newgrounds_app.is_empty() {
                to.push(format!("Newgrounds medal {}", a.newgrounds));
            }
            if a.gamejolt != 0 && self.cfg.gamejolt_game != 0 {
                to.push(format!("Game Jolt trophy {}", a.gamejolt));
            }
            if !a.steam.is_empty() && self.cfg.steam_app != 0 {
                to.push(format!("Steam {}", a.steam));
            }
            if !a.game_center.is_empty() && self.cfg.game_center {
                to.push(format!("Game Center {}", a.game_center));
            }
            if !a.google_play.is_empty() && !self.cfg.google_play_app.is_empty() {
                to.push(format!("Google Play Games {}", a.google_play));
            }
            if !to.is_empty() {
                self.notes.push(format!("achievement {}: would unlock {} (in Build and exported games)", name, to.join(", ")));
            }
            return Ok(new);
        }
        if a.newgrounds != 0 && !self.cfg.newgrounds_app.is_empty() {
            self.ng_call("Medal.unlock", serde_json::json!({ "id": a.newgrounds }), &format!("achievement {}", name));
        }
        if a.gamejolt != 0 && self.cfg.gamejolt_game != 0 {
            self.gj_call("trophies/add-achieved/", &[("trophy_id", a.gamejolt.to_string())], &format!("achievement {}", name));
        }
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android"), not(target_os = "ios")))]
        if !a.steam.is_empty() && self.steam {
            if let Ok(s) = steam::get() {
                let ok = s.achieve(&a.steam);
                let _ = self.tx.send(Reply { service: "steam", what: format!("achievement {}", name), ok, message: if ok { String::new() } else { "Steam didn't take it (is the API name right?)".into() }, extra: String::new() });
            }
        }
        self.to_device(&a.game_center, format!("achievement {}", name), None);
        self.to_device(&a.google_play, format!("achievement {}", name), None);
        Ok(new)
    }

    /// Posts a score: kept here (the best, higher is better), and sent to each service the
    /// board is set up on. `shown` is how it reads ("1:23.4"; "" for the number).
    pub fn post_score(&mut self, board: &str, value: f64, shown: &str) -> Result<(), String> {
        let b = self.cfg.boards.iter().find(|b| b.name == board).cloned();
        if b.is_none() && !self.cfg.boards.is_empty() {
            return Err(format!("there's no score board called {} (Project settings → Online)", board));
        }
        // (Not a number, or endless, can't be kept: the saved file would no longer read.)
        if !value.is_finite() {
            return Err(format!("the score for {} isn't a number ({})", board, value));
        }
        if self.local.best.get(board).is_none_or(|old| value > *old) {
            self.local.best.insert(board.to_string(), value);
            self.keep();
        }
        let Some(b) = b else { return Ok(()) };
        if !self.live {
            self.notes.push(format!("score {} on {}: would be posted (in Build and exported games)", value, board));
            return Ok(());
        }
        if b.newgrounds != 0 && !self.cfg.newgrounds_app.is_empty() {
            self.ng_call("ScoreBoard.postScore", serde_json::json!({ "id": b.newgrounds, "value": value.round() as i64 }), &format!("score {}", board));
        }
        if self.cfg.gamejolt_game != 0 && (b.gamejolt != 0 || self.cfg.boards.len() == 1) {
            let shown = if shown.is_empty() { fmt_num(value) } else { shown.to_string() };
            let mut q = vec![("score", shown), ("sort", fmt_num(value))];
            if b.gamejolt != 0 {
                q.push(("table_id", b.gamejolt.to_string()));
            }
            if self.gj_user.is_none() {
                q.push(("guest", "Guest".into()));
            }
            self.gj_call("scores/add/", &q, &format!("score {}", board));
        }
        self.to_device(&b.game_center, format!("score {}", board), Some(value.round() as i64));
        self.to_device(&b.google_play, format!("score {}", board), Some(value.round() as i64));
        Ok(())
    }

    /// Signs in to a service: Newgrounds opens its sign-in page in the browser (the reply comes
    /// once the player has signed in); Game Jolt takes a name and game token.
    pub fn login(&mut self, service: &str, name: &str, token: &str) -> Result<(), String> {
        match service {
            "newgrounds" => {
                if self.cfg.newgrounds_app.is_empty() {
                    return Err("this project has no Newgrounds App ID (Project settings → Online)".into());
                }
                if !self.live {
                    self.notes.push("Newgrounds sign-in: works in Build and exported games".into());
                    return Ok(());
                }
                self.ng_call("App.startSession", serde_json::json!({ "force": true }), "start");
                Ok(())
            }
            "gamejolt" => {
                if self.cfg.gamejolt_game == 0 {
                    return Err("this project has no Game Jolt game id (Project settings → Online)".into());
                }
                self.gj_user = Some((name.to_string(), token.to_string()));
                if self.live {
                    self.gj_call("users/auth/", &[], "login");
                }
                Ok(())
            }
            o => Err(format!("{}: services are newgrounds and gamejolt (Steam signs in by itself)", o)),
        }
    }

    pub fn user(&self, service: &str) -> Option<String> {
        match service {
            "newgrounds" => self.ng_user.clone(),
            "gamejolt" => self.gj_user.as_ref().map(|u| u.0.clone()),
            "steam" => self.steam.then(|| "steam".to_string()),
            s @ ("game_center" | "google_play") => device().ok().filter(|d| d.service() == s && uses(&self.cfg, s)).and_then(|d| d.user()),
            _ => None,
        }
    }

    /// Replies that came back, to turn into on_online events (a few are handled here first).
    pub fn poll(&mut self) -> Vec<Reply> {
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android"), not(target_os = "ios")))]
        if self.steam {
            if let Ok(s) = steam::get() {
                s.run_callbacks();
            }
        }
        if self.ng_check_at.is_some_and(|t| gex_core::time::Instant::now() >= t) {
            self.ng_check_at = None;
            self.ng_call("App.checkSession", serde_json::json!({}), "waiting");
        }
        let mut out = Vec::new();
        while let Ok(r) = self.rx.try_recv() {
            if r.service == "newgrounds" {
                match r.what.as_str() {
                    // A sign-in started: open its page, then check every few seconds.
                    "start" => {
                        if r.ok {
                            let (id, url) = r.extra.split_once('\n').unwrap_or((&r.extra, ""));
                            self.ng_session = Some(id.to_string());
                            if !url.is_empty() {
                                open_url(url);
                            }
                            self.ng_call("App.checkSession", serde_json::json!({}), "waiting");
                        } else {
                            out.push(Reply { what: "login".into(), ..r });
                        }
                        continue;
                    }
                    "waiting" if r.ok && r.extra.is_empty() => {
                        // Not signed in yet: ask again in a moment.
                        self.ng_check_at = Some(gex_core::time::Instant::now() + std::time::Duration::from_secs(3));
                        continue;
                    }
                    "waiting" | "login" => {
                        if r.ok && !r.extra.is_empty() {
                            self.ng_user = Some(r.extra.clone());
                        }
                        out.push(Reply { what: "login".into(), ..r });
                        continue;
                    }
                    _ => {}
                }
            }
            if r.service == "gamejolt" && r.what == "login" && !r.ok {
                self.gj_user = None;
            }
            out.push(r);
        }
        out
    }

    // ---------------------------------------------------------------- Newgrounds

    fn ng_call(&mut self, component: &str, params: serde_json::Value, what: &str) {
        let mut call = serde_json::json!({ "component": component, "parameters": params });
        if !self.keys.newgrounds_key.is_empty() {
            match ng_encrypt(&self.keys.newgrounds_key, &call.to_string()) {
                Ok(secure) => call = serde_json::json!({ "secure": secure }),
                Err(e) => {
                    let _ = self.tx.send(Reply { service: "newgrounds", what: what.into(), ok: false, message: e, extra: String::new() });
                    return;
                }
            }
        }
        let mut input = serde_json::json!({ "app_id": self.cfg.newgrounds_app, "call": call });
        if let Some(s) = &self.ng_session {
            input["session_id"] = serde_json::Value::String(s.clone());
        }
        let body = format!("input={}", url_encode(&input.to_string()));
        let tx = self.tx.clone();
        let what = what.to_string();
        http::post("https://newgrounds.io/gateway_v3.php", body, move |res| {
            let r = match res {
                Err(e) => Reply { service: "newgrounds", what, ok: false, message: e, extra: String::new() },
                Ok(text) => ng_reply(&what, &text),
            };
            let _ = tx.send(r);
        });
    }

    // ---------------------------------------------------------------- Game Jolt

    fn gj_call(&mut self, endpoint: &str, params: &[(&str, String)], what: &str) {
        let mut url = format!("https://api.gamejolt.com/api/game/v1_2/{}?game_id={}", endpoint, self.cfg.gamejolt_game);
        if let Some((u, t)) = &self.gj_user {
            url.push_str(&format!("&username={}&user_token={}", url_encode(u), url_encode(t)));
        } else if !params.iter().any(|(k, _)| *k == "guest") {
            let _ = self.tx.send(Reply { service: "gamejolt", what: what.into(), ok: false, message: "not signed in to Game Jolt".into(), extra: String::new() });
            return;
        }
        for (k, v) in params {
            url.push_str(&format!("&{}={}", k, url_encode(v)));
        }
        let url = gj_sign(&url, &self.keys.gamejolt_key);
        let tx = self.tx.clone();
        let what = what.to_string();
        http::get(&url, move |res| {
            let r = match res {
                Err(e) => Reply { service: "gamejolt", what, ok: false, message: e, extra: String::new() },
                Ok(text) => {
                    let j: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                    let ok = j["response"]["success"].as_str() == Some("true") || j["response"]["success"].as_bool() == Some(true);
                    Reply { service: "gamejolt", what, ok, message: j["response"]["message"].as_str().unwrap_or("").to_string(), extra: String::new() }
                }
            };
            let _ = tx.send(r);
        });
    }
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{}", v) }
}

/// What came back from newgrounds.io, read.
fn ng_reply(what: &str, text: &str) -> Reply {
    let j: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let ok = j["success"].as_bool() == Some(true) && j["result"]["data"]["success"].as_bool() != Some(false);
    let err = |v: &serde_json::Value| v["error"]["message"].as_str().map(str::to_string);
    let message = err(&j).or_else(|| err(&j["result"]["data"])).unwrap_or_default();
    let data = &j["result"]["data"];
    let extra = match what {
        "start" => format!("{}\n{}", data["session"]["id"].as_str().unwrap_or(""), data["session"]["passport_url"].as_str().unwrap_or("")),
        "waiting" | "login" => data["session"]["user"]["name"].as_str().unwrap_or("").to_string(),
        _ => String::new(),
    };
    // A session the player never finished signing in to has no user yet (not a failure).
    let ok = ok || (what == "waiting" && data["session"]["expired"].as_bool() != Some(true) && data["success"].as_bool() != Some(false));
    Reply { service: "newgrounds", what: what.to_string(), ok, message, extra }
}

/// Newgrounds' "secure" calls: AES-128-CBC with a random IV in front, base64.
pub fn ng_encrypt(key_b64: &str, json: &str) -> Result<String, String> {
    use aes::cipher::{block_padding::Pkcs7, BlockModeEncrypt, KeyIvInit};
    let key = b64_decode(key_b64).ok_or("the Newgrounds encryption key isn't base64")?;
    if key.len() != 16 {
        return Err("the Newgrounds encryption key should be AES-128 (16 bytes, base64)".into());
    }
    let iv: [u8; 16] = std::array::from_fn(|i| (random_u64() >> ((i % 8) * 8)) as u8 ^ (i as u8).wrapping_mul(37));
    let enc = cbc::Encryptor::<aes::Aes128>::new(key.as_slice().try_into().map_err(|_| "bad key")?, &iv.into()).encrypt_padded_vec::<Pkcs7>(json.as_bytes());
    let mut all = iv.to_vec();
    all.extend_from_slice(&enc);
    Ok(b64_encode(&all))
}

/// Game Jolt's signature: md5 of the whole URL and the private key, added to the URL.
pub fn gj_sign(url: &str, key: &str) -> String {
    format!("{}&signature={}", url, md5_hex(format!("{}{}", url, key).as_bytes()))
}

/// The Game Jolt player, when the game runs on Game Jolt: from the page's address (web) or
/// the Game Jolt client's .gj-credentials file next to the game.
fn gamejolt_user() -> Option<(String, String)> {
    if let (Some(u), Some(t)) = (launch_arg("gjapi_username"), launch_arg("gjapi_token")) {
        return Some((u, t));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let exe = std::env::current_exe().ok()?;
        let text = gex_core::disk::read_to_string(exe.parent()?.join(".gj-credentials")).ok()?;
        let mut lines = text.lines().skip(1);
        let (u, t) = (lines.next()?.trim().to_string(), lines.next()?.trim().to_string());
        if !u.is_empty() {
            return Some((u, t));
        }
    }
    None
}

/// A value the game was started with: the web page's ?name=value, or a --name=value argument.
fn launch_arg(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        for pair in search.trim_start_matches('?').split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == name {
                    return Some(url_decode(v));
                }
            }
        }
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let pre = format!("--{}=", name);
        std::env::args().find_map(|a| a.strip_prefix(&pre).map(str::to_string))
    }
}

/// How the device opens a web page, where a program can't start a browser by itself (Android).
static OPEN_PAGE: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

pub fn set_open_page(open: fn(&str)) {
    let _ = OPEN_PAGE.set(open);
}

fn open_url(url: &str) {
    if let Some(open) = OPEN_PAGE.get() {
        return open(url);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.open_with_url_and_target(url, "_blank");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android"), not(target_os = "ios")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn random_u64() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0x2545_F491_4F6C_DD1D);
    #[cfg(not(target_arch = "wasm32"))]
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    #[cfg(target_arch = "wasm32")]
    let t = (js_sys::Math::random() * u64::MAX as f64) as u64;
    let mut x = N.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed) ^ t;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^ (x >> 33)
}

pub fn url_encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(b: &[u8]) -> String {
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut n, mut bits) = (0u32, 0);
    for ch in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        n = n << 6 | B64.iter().position(|a| *a == ch)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// MD5 (Game Jolt's signatures).
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|v| v.to_le_bytes()).map(|b| format!("{:02x}", b)).collect()
}

/// Web requests in the background, answered on another thread (or the browser's).
mod http {
    #[cfg(not(target_arch = "wasm32"))]
    fn curl(args: Vec<String>, body: Option<String>, done: impl FnOnce(Result<String, String>) + Send + 'static) {
        std::thread::spawn(move || {
            use std::io::Write;
            let mut c = std::process::Command::new("curl");
            c.args(["-s", "-S", "-m", "20", "-L"]).args(&args);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
            }
            c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            let r = c.spawn().map_err(|e| format!("couldn't reach the internet (curl: {})", e)).and_then(|mut ch| {
                if let (Some(b), Some(mut i)) = (body, ch.stdin.take()) {
                    let _ = i.write_all(b.as_bytes());
                }
                let out = ch.wait_with_output().map_err(|e| e.to_string())?;
                if out.status.success() {
                    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
                } else {
                    Err(format!("couldn't reach the service: {}", String::from_utf8_lossy(&out.stderr).trim()))
                }
            });
            done(r);
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn get(url: &str, done: impl FnOnce(Result<String, String>) + Send + 'static) {
        curl(vec![url.to_string()], None, done);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn post(url: &str, form_body: String, done: impl FnOnce(Result<String, String>) + Send + 'static) {
        curl(vec!["--data-binary".into(), "@-".into(), "-H".into(), "Content-Type: application/x-www-form-urlencoded".into(), url.to_string()], Some(form_body), done);
    }

    #[cfg(target_arch = "wasm32")]
    fn xhr(method: &str, url: &str, body: Option<String>, done: impl FnOnce(Result<String, String>) + 'static) {
        use wasm_bindgen::JsCast;
        let Ok(x) = web_sys::XmlHttpRequest::new() else {
            done(Err("no web requests here".into()));
            return;
        };
        if x.open(method, url).is_err() {
            done(Err("couldn't start the request".into()));
            return;
        }
        if body.is_some() {
            let _ = x.set_request_header("Content-Type", "application/x-www-form-urlencoded");
        }
        let done = std::cell::RefCell::new(Some(done));
        let x2 = x.clone();
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if x2.ready_state() != 4 {
                return;
            }
            if let Some(d) = done.borrow_mut().take() {
                let ok = (200..300).contains(&x2.status().unwrap_or(0));
                let text = x2.response_text().ok().flatten().unwrap_or_default();
                d(if ok { Ok(text) } else { Err(format!("the service said {}", x2.status().unwrap_or(0))) });
            }
        });
        x.set_onreadystatechange(Some(cb.as_ref().unchecked_ref()));
        cb.forget();
        let _ = match body {
            Some(b) => x.send_with_opt_str(Some(&b)),
            None => x.send(),
        };
    }

    #[cfg(target_arch = "wasm32")]
    pub fn get(url: &str, done: impl FnOnce(Result<String, String>) + 'static) {
        xhr("GET", url, None, done);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn post(url: &str, form_body: String, done: impl FnOnce(Result<String, String>) + 'static) {
        xhr("POST", url, Some(form_body), done);
    }
}

/// Steam, through the steam_api library put next to the game (from the Steamworks SDK). Loaded
/// when the game starts, so a game without it (or not started from Steam) runs as ever.
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android"), not(target_os = "ios")))]
mod steam {
    use gex_core::disk::PathExt as _;
    use std::ffi::{c_char, c_void, CString};

    pub struct Steam {
        lib: libloading::Library,
        stats: *mut c_void,
    }

    // (Steam's interfaces are made to be called from any thread.)
    unsafe impl Send for Steam {}
    unsafe impl Sync for Steam {}

    /// Steam, started the first time it's asked for (once for the whole run).
    pub fn get() -> Result<&'static Steam, String> {
        static STEAM: std::sync::OnceLock<Result<Steam, String>> = std::sync::OnceLock::new();
        STEAM.get_or_init(Steam::start).as_ref().map_err(|e| e.clone())
    }

    fn lib_name() -> &'static str {
        if cfg!(windows) {
            if cfg!(target_pointer_width = "64") { "steam_api64.dll" } else { "steam_api.dll" }
        } else if cfg!(target_os = "macos") {
            "libsteam_api.dylib"
        } else {
            "libsteam_api.so"
        }
    }

    impl Steam {
        pub fn start() -> Result<Steam, String> {
            let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())).unwrap_or_default();
            let path = dir.join(lib_name());
            if !path.fs_exists() {
                return Err(format!("{} isn't next to the game (add it in Project settings → Online)", lib_name()));
            }
            // Safety: the Steamworks library, called as its flat C API says.
            unsafe {
                let lib = libloading::Library::new(&path).map_err(|e| e.to_string())?;
                let started = if let Ok(f) = lib.get::<unsafe extern "C" fn(*mut [c_char; 1024]) -> i32>(b"SteamAPI_InitFlat") {
                    let mut msg = [0 as c_char; 1024];
                    f(&mut msg) == 0
                } else if let Ok(f) = lib.get::<unsafe extern "C" fn() -> bool>(b"SteamAPI_Init") {
                    f()
                } else {
                    return Err("that steam_api library is too old or not Steam's".into());
                };
                if !started {
                    return Err("Steam isn't running, or the game wasn't started from Steam".into());
                }
                let mut stats = std::ptr::null_mut();
                for name in [&b"SteamAPI_SteamUserStats_v013"[..], b"SteamAPI_SteamUserStats_v012", b"SteamAPI_SteamUserStats_v011"] {
                    if let Ok(f) = lib.get::<unsafe extern "C" fn() -> *mut c_void>(name) {
                        stats = f();
                        break;
                    }
                }
                if stats.is_null() {
                    return Err("Steam's achievements aren't available".into());
                }
                if let Ok(f) = lib.get::<unsafe extern "C" fn(*mut c_void) -> bool>(b"SteamAPI_ISteamUserStats_RequestCurrentStats") {
                    f(stats);
                }
                Ok(Steam { lib, stats })
            }
        }

        pub fn achieve(&self, api_name: &str) -> bool {
            let Ok(name) = CString::new(api_name) else { return false };
            // Safety: as above.
            unsafe {
                let (Ok(set), Ok(store)) = (
                    self.lib.get::<unsafe extern "C" fn(*mut c_void, *const c_char) -> bool>(b"SteamAPI_ISteamUserStats_SetAchievement"),
                    self.lib.get::<unsafe extern "C" fn(*mut c_void) -> bool>(b"SteamAPI_ISteamUserStats_StoreStats"),
                ) else {
                    return false;
                };
                set(self.stats, name.as_ptr()) && store(self.stats)
            }
        }

        pub fn run_callbacks(&self) {
            // Safety: as above.
            unsafe {
                if let Ok(f) = self.lib.get::<unsafe extern "C" fn()>(b"SteamAPI_RunCallbacks") {
                    f();
                }
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_and_encryption() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"The quick brown fox jumps over the lazy dog"), "9e107d9d372bb6826bd81d3542a419d6");
        let signed = gj_sign("https://api.gamejolt.com/api/game/v1_2/trophies/add-achieved/?game_id=1", "key");
        assert!(signed.ends_with(&format!("&signature={}", md5_hex(b"https://api.gamejolt.com/api/game/v1_2/trophies/add-achieved/?game_id=1key"))));
        // Newgrounds: decrypts back with the same key.
        use aes::cipher::{block_padding::Pkcs7, BlockModeDecrypt, KeyIvInit};
        let key = b64_encode(&[7u8; 16]);
        let secure = b64_decode(&ng_encrypt(&key, "{\"a\":1}").unwrap()).unwrap();
        let (iv, body) = secure.split_at(16);
        let plain = cbc::Decryptor::<aes::Aes128>::new(&[7u8; 16].into(), iv.try_into().unwrap()).decrypt_padded_vec::<Pkcs7>(body).unwrap();
        assert_eq!(plain, b"{\"a\":1}");
        assert!(ng_encrypt("not base64!", "x").is_err());
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert_eq!(url_decode("a%20b%26c"), "a b&c");
    }

    #[test]
    fn achievements_are_kept_here() {
        let game = format!("gex-online-test-{}", gex_core::disk::pid());
        let mut cfg = Config::default();
        cfg.achievements.push(gex_gex_achievement("first"));
        cfg.newgrounds_app = "1:x".into();
        let mut o = Online::new(cfg.clone(), Default::default(), &game, false);
        assert!(o.achieve("first").unwrap());
        assert!(!o.achieve("first").unwrap());
        assert!(o.achieve("nope").is_err());
        assert!(o.notes.iter().any(|n| n.contains("Newgrounds medal 5")));
        o.post_score("any", 10.0, "").unwrap();
        o.post_score("any", 5.0, "").unwrap();
        assert_eq!(o.best("any"), Some(10.0));
        let again = Online::new(cfg, Default::default(), &game, false);
        assert!(again.achieved("first"));
        let _ = gex_core::disk::remove_dir_all(crate::extras::save_dir(&game));
    }

    fn gex_gex_achievement(name: &str) -> gex_core::project::Achievement {
        gex_core::project::Achievement { name: name.into(), newgrounds: 5, ..Default::default() }
    }
}
