//! Working on one project together, live. One person shares it (File → Work together) and
//! gives the others the address and invite code; they get a copy of the project, and then
//!
//! - blueprints stay in step property by property (two people changing different properties
//!   of one object both keep their change; the same property, the last change wins), and
//!   objects stay the same objects through renames and moves,
//! - scripts stay in step letter by letter, even with two people typing in one place,
//! - files saved, added, renamed or deleted on one computer change on everyone's,
//! - everyone sees the others: their tab, mouse, selection and text cursor; they can chat,
//!   follow someone around, and play the game together.
//!
//! Security: after the first hello everything is encrypted and authenticated with
//! ChaCha20-Poly1305 under keys derived (HKDF-SHA256) from the invite code and both sides'
//! random nonces, so only people with the code get in, nobody on the network can read or change
//! the traffic, and messages can't be replayed. Codes are 80 random bits; a computer that gets
//! one wrong five times is shut out for the session. The host can make people view-only or
//! remove them. Paths from others are checked to stay inside the project.
//!
//! Everything goes through the host. Connections sleep on threads of their own and wake the
//! window when something arrives (gex_script::wire::Link), so a quiet session costs nothing.

use gex_core::disk::PathExt as _;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration; use gex_core::time::Instant;

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use eframe::egui::{self, Color32, RichText};
use gex_core::{BlueprintTree, Object, ObjectId, ObjectKind, Variant};
use gex_script::wire::{Frame, Link, Listener, Waker};
use serde::{Deserialize, Serialize};

use crate::docs::Tip as _;
use crate::state::EditorState;
use crate::theme;

mod blueprint_sync;
pub(crate) use blueprint_sync::*;
mod text_sync;
pub(crate) use text_sync::*;
mod receive;
mod relay;
pub(crate) use relay::PREFIX as RELAY_PREFIX;
mod share;
mod window;
pub(crate) use window::*;

/// Direct connections (only without a relay: tests).
pub const DEFAULT_PORT: u16 = 7778;
const PROTOCOL: u32 = 3;
/// Files bigger than this aren't shared.
const MAX_FILE: u64 = 256 << 20;
const MAX_PEOPLE: usize = 16;
/// Wrong invite codes from one computer before it's shut out.
const MAX_FAILS: u32 = 5;
/// Joined: how long to keep trying to get back in after the connection drops.
const RECONNECT_FOR: Duration = Duration::from_secs(60);
/// Connections that haven't proved the code (or, joining, been welcomed) by then are dropped.
const HANDSHAKE_FOR: Duration = Duration::from_secs(20);
/// Hosting: connections still saying hello at once (more are turned away).
const MAX_PENDING: usize = 32;
/// At most this often everything shown loads again while fetched files arrive.
const RELOAD_EVERY: Duration = Duration::from_millis(500);

// ------------------------------------------------------------------ security

/// One direction of an encrypted connection: its key and message counter (the nonce; a message
/// replayed or reordered fails to open).
struct Cipher {
    aead: ChaCha20Poly1305,
    n: u64,
}

impl Cipher {
    fn new(key: &[u8]) -> Cipher {
        Cipher { aead: ChaCha20Poly1305::new_from_slice(key).expect("a 32-byte key"), n: 0 }
    }
    fn nonce(&mut self) -> Nonce {
        let mut b = [0u8; 12];
        b[4..].copy_from_slice(&self.n.to_le_bytes());
        self.n += 1;
        Nonce::from(b)
    }
    fn seal(&mut self, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut plain = Vec::with_capacity(body.len() + 1);
        plain.push(kind);
        plain.extend_from_slice(body);
        let n = self.nonce();
        self.aead.encrypt(&n, plain.as_slice()).unwrap_or_default()
    }
    fn open(&mut self, data: &[u8]) -> Option<(u8, Vec<u8>)> {
        let n = self.nonce();
        let mut p = self.aead.decrypt(&n, data).ok()?;
        if p.is_empty() {
            return None;
        }
        let kind = p.remove(0);
        Some((kind, p))
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    // Without system randomness keys would be guessable: better to stop.
    getrandom::fill(&mut b).expect("no secure random numbers on this system");
    b
}

const CODE_ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A new invite code: 80 random bits as 16 characters, XXXX-XXXX-XXXX-XXXX.
fn new_code() -> String {
    let b: [u8; 10] = random();
    let mut bits: u128 = 0;
    for x in b {
        bits = (bits << 8) | x as u128;
    }
    let chars: Vec<char> = (0..16).map(|i| CODE_ALPHABET[((bits >> (75 - i * 5)) & 31) as usize] as char).collect();
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// A code as typed: case, dashes and spaces don't matter, and O/I/L read as 0/1/1.
fn normal_code(c: &str) -> String {
    c.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            x => x,
        })
        .collect()
}

/// (joiner → host key, host → joiner key) from the code and both sides' nonces.
fn keys(code: &str, joiner: &[u8], host: &[u8]) -> ([u8; 32], [u8; 32]) {
    let mut salt = joiner.to_vec();
    salt.extend_from_slice(host);
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), normal_code(code).as_bytes());
    let mut okm = [0u8; 64];
    hk.expand(b"gex work together v2", &mut okm).expect("64 bytes is a valid length");
    let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
    a.copy_from_slice(&okm[..32]);
    b.copy_from_slice(&okm[32..]);
    (a, b)
}

// ------------------------------------------------------------------ messages

/// Before the keys: in the clear, and only these.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "t")]
// (The names are what goes over the network: older GEX versions expect "Hi".)
#[allow(clippy::enum_variant_names)]
enum Hi {
    Hi { v: u32, nonce: Vec<u8> },
    Challenge { nonce: Vec<u8> },
    Refused { reason: String },
}

/// Everything else, encrypted.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "t")]
pub(crate) enum M {
    Hello { name: String },
    /// The mounts this computer has (hl2, asset folders): others may fetch files from it.
    Schemes { schemes: Vec<String> },
    /// Hosting: mounted files the project uses (path, hash), for others to fetch if they lack them.
    Offer { items: Vec<(String, u64)> },
    /// Mounted files wanted.
    NeedAssets { paths: Vec<String> },
    /// A mounted file; its bytes come in the next message.
    Asset { path: String },
    NoAsset { path: String },
    Refused { reason: String },
    /// `token`: the shared project's id (the same each time it's shared), so a joiner can
    /// tell its earlier copy of it from another project with the same name.
    Welcome { id: u32, project: String, people: Vec<Person>, files: Vec<(String, u64, u64)>, token: String },
    Need { paths: Vec<String> },
    /// A file; its bytes come in the next message.
    File { path: String },
    Gone { path: String },
    Synced,
    Joined { person: Person },
    Left { id: u32 },
    Presence { id: u32, p: Presence },
    Objects { res: String, from: u32, patches: Vec<Patch> },
    OpenBp { res: String },
    BpState { res: String, patches: Vec<Patch> },
    Edit { res: String, from: u32, rev: u64, op: Op },
    OpenScript { res: String },
    ScriptState { res: String, rev: u64, text: String },
    Chat { from: u32, text: String },
    Role { id: u32, editor: bool },
    Kicked,
    /// The host started playing together: play this blueprint; the game's traffic comes and
    /// goes in sealed kind-2 messages (a game frame's kind byte and body; empty: the game left).
    Play { bp: String },
    /// The host stopped the game played together.
    StopPlay,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Presence {
    /// The blueprint they have open.
    pub bp: String,
    /// The script they're typing in, and where (a character index).
    pub script: String,
    pub caret: Option<u32>,
    /// Their mouse in the blueprint view (a world position) and whether that view is 3D.
    pub cursor: Option<[f32; 3]>,
    pub mode3d: bool,
    /// What they've selected (object uids).
    pub sel: Vec<u64>,
    /// Their view: 2D centre and zoom; 3D target, yaw, pitch, distance.
    pub cam2: [f32; 3],
    pub cam3: [f32; 6],
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Person {
    pub id: u32,
    pub name: String,
    pub editor: bool,
    pub p: Presence,
}

// ------------------------------------------------------------------ the session

#[derive(PartialEq)]
enum Stage {
    /// Hosting: waiting for their hello.
    Hi,
    /// Keys made; waiting for their first encrypted message.
    Keyed,
    Ready,
}

struct Peer {
    id: u32,
    link: Link,
    ip: Option<IpAddr>,
    stage: Stage,
    out: Option<Cipher>,
    inn: Option<Cipher>,
    /// Joining: our nonce, until the host's arrives.
    nonce: Vec<u8>,
    /// Files still to send them (joining).
    queue: VecDeque<String>,
    synced_sent: bool,
    asked: bool,
    /// A file whose bytes come next (and whether it's a mounted asset rather than a project file).
    incoming: Option<String>,
    incoming_asset: bool,
    editor: bool,
    /// The mounts they have.
    schemes: Vec<String>,
    /// Mounted files to send them.
    assets: VecDeque<String>,
    /// Hosting: mounted files already offered to them (and the version offered).
    offered: HashMap<String, u64>,
    /// When the connection came (to drop ones that never finish saying hello).
    since: Instant,
    /// Playing together: this end of the pipe to the game here (hosting: the host's game's
    /// connection for them; joined: this computer's game's connection to the host's).
    game: Option<gex_script::wire::Conn>,
}

impl Peer {
    fn new(link: Link) -> Peer {
        let ip = link.peer_ip();
        Peer { id: 0, link, ip, stage: Stage::Hi, out: None, inn: None, nonce: Vec::new(), queue: VecDeque::new(), synced_sent: false, asked: false, incoming: None, incoming_asset: false, editor: true, schemes: Vec::new(), assets: VecDeque::new(), offered: HashMap::new(), since: Instant::now(), game: None }
    }
    fn hi(&mut self, m: &Hi) {
        if let Ok(b) = serde_json::to_vec(m) {
            self.link.send_json(&b);
        }
    }
    fn send(&mut self, m: &M) {
        if let (Ok(b), Some(c)) = (serde_json::to_vec(m), self.out.as_mut()) {
            let sealed = c.seal(0, &b);
            self.link.send_bytes(&sealed);
        }
    }
    fn send_asset(&mut self, path: &str, bytes: &[u8]) {
        self.send(&M::Asset { path: path.to_string() });
        if let Some(c) = self.out.as_mut() {
            let sealed = c.seal(1, bytes);
            self.link.send_bytes(&sealed);
        }
    }
    /// A frame from the game here to theirs (`None`: the game here left).
    fn send_game(&mut self, f: Option<&Frame>) {
        let mut b = Vec::new();
        match f {
            Some(Frame::Json(x)) => {
                b.push(0);
                b.extend_from_slice(x);
            }
            Some(Frame::Bytes(x)) => {
                b.push(1);
                b.extend_from_slice(x);
            }
            None => {}
        }
        if let Some(c) = self.out.as_mut() {
            let sealed = c.seal(2, &b);
            self.link.send_bytes(&sealed);
        }
    }
    fn send_file(&mut self, path: &str, bytes: &[u8]) {
        self.send(&M::File { path: path.to_string() });
        if let Some(c) = self.out.as_mut() {
            let sealed = c.seal(1, bytes);
            self.link.send_bytes(&sealed);
        }
    }
}

pub struct ChatLine {
    /// 0 for notes like "Bob joined".
    pub from: u32,
    pub name: String,
    pub text: String,
}

pub struct Session {
    pub me: u32,
    pub host: bool,
    pub name: String,
    /// Everyone else.
    pub people: Vec<Person>,
    pub status: String,
    /// Hosting: the invite code; joining: the code given.
    pub code: String,
    /// This person may change things (the host decides).
    pub editor: bool,
    listener: Option<Listener>,
    pub port: u16,
    waker: Waker,
    peers: Vec<Peer>,
    connecting: Option<Receiver<Result<TcpStream, String>>>,
    /// Joined: where the host is, to get back in if the connection drops.
    address: (String, u16),
    /// Getting back in: (give up at, next try at).
    reconnect: Option<(Instant, Instant)>,
    next_id: u32,
    fails: HashMap<IpAddr, u32>,
    banned: HashSet<IpAddr>,
    /// The project folder (joining: where the copy goes).
    pub dir: PathBuf,
    base_dir: PathBuf,
    pub project: String,
    /// Joining: every file has arrived; the project can open.
    pub ready: bool,
    pub opened: bool,
    /// Joining: bytes to get and got.
    pub total: u64,
    pub got: u64,
    /// The shared project's id (hosting: kept in its .gex folder; joined: the host's).
    token: String,
    /// Joined: welcomed yet on this connection (or when the connection came).
    hello_at: Option<Instant>,
    files: HashMap<String, FileInfo>,
    scan_at: Instant,
    bps: HashMap<String, Bp>,
    scripts: HashMap<String, Doc>,
    /// Hosting: when each script or blueprint was last changed by someone (for
    /// `unsaved_shared`).
    edited_at: HashMap<String, Instant>,
    open_scripts: HashSet<String>,
    open_bps: HashSet<String>,
    objects_at: Instant,
    others_at: Instant,
    pub local: Presence,
    sent: Option<Presence>,
    presence_at: Instant,
    pub cursor_frame: u64,
    pub caret_frame: u64,
    pub frame: u64,
    /// The session ended (the host left, a wrong code, removed): why.
    pub ended: Option<String>,
    /// Uids to object ids in the blueprint open here, for drawing others' selections.
    ids: (String, HashMap<u64, ObjectId>),
    busy: bool,
    /// Through the relay: hosting, every joiner that came that way; joined, the host.
    relay: Option<relay::Relay>,
    /// Hosting: the relay address to give ("relay:<room>"); why the relay isn't working, if not.
    pub relay_address: String,
    pub relay_problem: Option<String>,
    /// Mounted files asked for (each once a session).
    asked_assets: HashSet<String>,
    /// Mounted files asked for and still on their way.
    pub fetching: HashSet<String>,
    /// Hosting: mounted files being fetched from someone (who), and who's waiting for them.
    waiting: HashMap<String, (u32, Vec<u32>)>,
    /// Hosting: the project's mounted files may have changed (new references): offer again.
    refs_dirty: bool,
    refs_at: Instant,
    /// Hosting: each named mounted file's version: (modified, for files in mounted folders; hash).
    ref_hashes: HashMap<String, (u128, u64)>,
    /// Hosting: the mounted files each project file names, by (length, modified), so files
    /// that haven't changed aren't read again.
    file_refs: HashMap<String, (u64, u128, Vec<String>)>,
    /// Files arrived (fetched, or images and models changed by others): what's shown loads
    /// them again (at most every RELOAD_EVERY).
    reload: bool,
    reload_at: Instant,
    /// When something was last typed or clicked here (the open blueprint is compared with the
    /// shared one often only while it's being worked on).
    last_input: Instant,
    /// The mounts told to the host.
    told_schemes: Option<Vec<String>>,
    pub chat: Vec<ChatLine>,
    pub unread: usize,
    /// Following someone: their blueprint, view and script.
    pub following: Option<u32>,
    followed_script: String,
    /// The host started playing together: the blueprint.
    play: Option<String>,
    /// Hosting: playing together (the blueprint), for people who join meanwhile. Joined: the
    /// game here was started by the host's.
    playing_together: Option<String>,
    stop_play: bool,
    /// Hosting, playing together: where new players' connections go to the game here.
    game_in: Option<std::sync::mpsc::Sender<gex_script::wire::Conn>>,
    /// Hosting: the relay room, and when to try it again after it dropped.
    relay_room: String,
    relay_retry: Option<Instant>,
}

pub fn default_name() -> String {
    std::env::var("GEX_NAME").or_else(|_| std::env::var("USERNAME")).or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "Someone".into())
}

/// Where joined projects go by default: where new projects are made.
pub fn default_folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    gex_core::disk::read_to_string(crate::state::config_dir().join("projects_dir.txt")).ok().map(|s| PathBuf::from(s.trim())).filter(|p| p.fs_is_dir()).unwrap_or_else(|| home.join("GEX Projects"))
}

pub fn color(id: u32) -> Color32 {
    let c: [Color32; 6] = [theme::pink(), theme::green(), theme::orange(), theme::purple(), theme::yellow(), theme::cyan()];
    c[(id as usize).wrapping_sub(1) % c.len()]
}

fn sanitize(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).take(64).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "project".into() } else { s }
}

/// The project's id for sharing: made the first time it's shared, the same after.
fn share_id(dir: &Path) -> String {
    let f = dir.join(".gex").join("share_id");
    if let Some(t) = gex_core::disk::read_to_string(&f).ok().map(|t| t.trim().to_string()).filter(|t| t.len() == 16 && t.chars().all(|c| c.is_ascii_hexdigit())) {
        return t;
    }
    let t: String = random::<8>().iter().map(|b| format!("{:02x}", b)).collect();
    let _ = gex_core::disk::create_dir_all(dir.join(".gex"));
    let _ = gex_core::disk::write(&f, &t);
    t
}

/// Joined: what a copy of someone's project last had from them (their project's id and each
/// file's hash), in the copy's .gex folder. Tells an earlier copy from another project with the
/// same name, and which files were changed here while not working together.
#[derive(Serialize, Deserialize, Default)]
struct Copy {
    id: String,
    files: HashMap<String, u64>,
}

fn copy_file(dir: &Path) -> PathBuf {
    dir.join(".gex").join("joined.json")
}

fn read_copy(dir: &Path) -> Option<Copy> {
    serde_json::from_slice(&gex_core::disk::read(copy_file(dir)).ok()?).ok()
}

/// Where a joined project goes: its own folder, or the copy made of it before; never over
/// another project of the same name (or the shared one itself, joining from the same computer).
fn copy_dir(base: &Path, project: &str, id: &str) -> PathBuf {
    let name = sanitize(project);
    let free = |d: &Path| gex_core::disk::read_dir(d).map(|mut r| r.next().is_none()).unwrap_or(true) || read_copy(d).is_some_and(|c| !id.is_empty() && c.id == id);
    for n in 0..100 {
        let d = base.join(match n {
            0 => name.clone(),
            1 => format!("{} (joined)", name),
            n => format!("{} (joined {})", name, n),
        });
        if free(&d) {
            return d;
        }
    }
    base.join(format!("{} (joined {})", name, gex_core::disk::pid()))
}

/// Mounted paths named in a text: "scheme://..." up to a quote, space or bracket (project and
/// built-in assets and web addresses left out).
fn find_refs(text: &str, out: &mut Vec<String>) {
    let b = text.as_bytes();
    let mut from = 0;
    while let Some(i) = text[from..].find("://") {
        let at = from + i;
        from = at + 3;
        let mut st = at;
        while st > 0 && (b[st - 1].is_ascii_alphanumeric() || b[st - 1] == b'_' || b[st - 1] == b'-') {
            st -= 1;
        }
        let scheme = &text[st..at];
        if scheme.is_empty() || scheme.len() > 32 || matches!(scheme, "res" | "gex" | "http" | "https") {
            continue;
        }
        let end = text[from..].find(['"', '\'', ' ', '\t', '\n', '\r', ')', ',', ';', ']', '}', '\\']).map(|e| from + e).unwrap_or(text.len());
        if end > from && end - st < 1024 {
            out.push(text[st..end].to_string());
        }
    }
}

fn variant_refs(v: &Variant, out: &mut Vec<String>) {
    match v {
        Variant::Text(t) | Variant::Res(t) if t.contains("://") => find_refs(t, out),
        Variant::List(l) => l.iter().for_each(|x| variant_refs(x, out)),
        Variant::Table(t) => t.iter().for_each(|x| variant_refs(&x.1, out)),
        _ => {}
    }
}

fn clean_name(name: &str, id: u32) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(32).collect();
    let n = n.trim().to_string();
    if n.is_empty() { format!("Guest {}", id) } else { n }
}

fn clean_text(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(500).collect()
}

impl Session {
    fn new(name: &str, dir: PathBuf, ctx: &egui::Context) -> Session {
        let now = Instant::now();
        let c = ctx.clone();
        Session {
            me: 0,
            host: false,
            name: clean_name(name, 0),
            people: Vec::new(),
            status: String::new(),
            code: String::new(),
            editor: true,
            listener: None,
            port: DEFAULT_PORT,
            waker: std::sync::Arc::new(move || c.request_repaint()),
            peers: Vec::new(),
            connecting: None,
            address: (String::new(), DEFAULT_PORT),
            reconnect: None,
            next_id: 2,
            fails: HashMap::new(),
            banned: HashSet::new(),
            dir: dir.clone(),
            base_dir: dir,
            project: String::new(),
            ready: false,
            opened: false,
            total: 0,
            got: 0,
            token: String::new(),
            hello_at: None,
            files: HashMap::new(),
            scan_at: now,
            bps: HashMap::new(),
            scripts: HashMap::new(),
            edited_at: HashMap::new(),
            open_scripts: HashSet::new(),
            open_bps: HashSet::new(),
            objects_at: now,
            others_at: now,
            local: Presence::default(),
            sent: None,
            presence_at: now,
            cursor_frame: 0,
            caret_frame: 0,
            frame: 0,
            ended: None,
            ids: (String::new(), HashMap::new()),
            busy: false,
            asked_assets: HashSet::new(),
            fetching: HashSet::new(),
            waiting: HashMap::new(),
            refs_dirty: true,
            refs_at: now,
            ref_hashes: HashMap::new(),
            file_refs: HashMap::new(),
            reload: false,
            reload_at: now,
            last_input: now,
            told_schemes: None,
            chat: Vec::new(),
            unread: 0,
            following: None,
            followed_script: String::new(),
            play: None,
            playing_together: None,
            stop_play: false,
            game_in: None,
            relay_room: String::new(),
            relay_retry: None,
            relay: None,
            relay_address: String::new(),
            relay_problem: None,
        }
    }

    /// Shares the open project.
    pub fn host(ctx: &egui::Context, st: &EditorState, name: &str, port: u16) -> Result<Session, String> {
        let mut s = Session::new(name, st.project.dir.clone(), ctx);
        // Through the relay: from anywhere, no port to open. (Without one, as in tests,
        // directly on `port`.)
        let room = relay::new_room();
        s.relay = relay::Relay::host(&room, s.waker.clone());
        if s.relay.is_some() {
            s.relay_address = format!("{}{}", relay::PREFIX, room);
            s.relay_room = room;
        } else if cfg!(target_arch = "wasm32") {
            return Err("there's no relay to share through".into());
        } else {
            let l = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("can't use port {}: {}", port, e))?;
            s.listener = Some(Listener::new(l, s.waker.clone()).map_err(|e| e.to_string())?);
        }
        s.me = 1;
        s.host = true;
        s.ready = true;
        s.opened = true;
        s.port = port;
        s.code = new_code();
        s.project = st.project.config.name.clone();
        s.token = share_id(&st.project.dir);
        s.scan(true);
        s.status = format!("Sharing {}", s.project);
        Ok(s)
    }

    /// Joins someone's session; the project is copied into `folder`.
    pub fn join(ctx: &egui::Context, name: &str, address: &str, code: &str, folder: &Path) -> Session {
        let mut s = Session::new(name, folder.to_path_buf(), ctx);
        s.code = code.to_string();
        // Through the relay ("relay:<room>", or just the room).
        let a = address.trim();
        let room = a.strip_prefix(relay::PREFIX).map(str::trim).or_else(|| (a.len() == 20 && a.chars().all(|c| c.is_ascii_hexdigit())).then_some(a));
        if let Some(room) = room {
            let room = room.to_ascii_lowercase();
            s.relay = Some(relay::Relay::join(&room, s.waker.clone()));
            s.status = "Connecting through the relay…".into();
            s.address = (format!("{}{}", relay::PREFIX, room), 0);
            return s;
        }
        let (h, p) = gex_script::wire::split_address(address, DEFAULT_PORT);
        s.connecting = Some(gex_script::wire::connect(&h, p));
        s.status = format!("Connecting to {}:{}…", h, p);
        s.address = (h, p);
        s
    }

    /// Joined: the connection to the host is up; say hello.
    fn joined_link(&mut self, link: Link) {
        let mut p = Peer::new(link);
        p.id = 1;
        p.synced_sent = true;
        p.asked = true;
        p.nonce = random::<16>().to_vec();
        p.hi(&Hi::Hi { v: PROTOCOL, nonce: p.nonce.clone() });
        self.hello_at = Some(Instant::now());
        self.peers.push(p);
        if self.reconnect.is_none() {
            self.status = "Connected, checking the invite code…".into();
        }
    }

    /// Playing together: what each game here sent goes to the others' (and a game that ended
    /// is told).
    fn pump_games(&mut self) {
        for p in &mut self.peers {
            let Some(g) = &mut p.game else { continue };
            let frames = g.recv();
            let ended = g.closed || p.link.backlog() > gex_script::wire::MAX_BACKLOG;
            if !frames.is_empty() {
                self.busy = true;
            }
            for f in &frames {
                p.send_game(Some(f));
            }
            if ended {
                p.game = None;
                p.send_game(None);
            }
        }
    }

    /// What's queued for links through the relay goes out (end of each look).
    fn flush_relay(&mut self) {
        if let Some(r) = &mut self.relay {
            r.flush();
        }
    }

    pub fn reconnecting(&self) -> bool {
        self.reconnect.is_some()
    }

    fn send_all(&mut self, m: &M) {
        for p in &mut self.peers {
            if p.stage == Stage::Ready {
                p.send(m);
            }
        }
    }

    fn send_except(&mut self, except: u32, m: &M) {
        for p in &mut self.peers {
            if p.stage == Stage::Ready && p.id != except {
                p.send(m);
            }
        }
    }

    /// Looks for files changed on this computer and sends them (`quiet`: only take note).
    /// Gives the ones sent.
    fn scan(&mut self, quiet: bool) -> Vec<String> {
        self.scan_at = Instant::now();
        let mut seen = HashSet::new();
        let mut changed = Vec::new();
        for (rel, len, m) in walk(&self.dir) {
            seen.insert(rel.clone());
            let known = self.files.get(&rel).copied();
            if known.is_some_and(|k| k.len == len && k.modified == m) {
                continue;
            }
            let Ok(bytes) = gex_core::disk::read(self.dir.join(&rel)) else { continue };
            let hash = fnv(&bytes);
            self.files.insert(rel.clone(), FileInfo { len, modified: m, hash });
            if known.is_some_and(|k| k.hash == hash) {
                continue;
            }
            if !quiet {
                changed.push((rel, bytes));
            }
        }
        let gone: Vec<String> = self.files.keys().filter(|k| !seen.contains(*k)).cloned().collect();
        for g in &gone {
            self.files.remove(g);
        }
        // View-only: changes here aren't shared.
        if quiet || self.me == 0 || !self.editor {
            return Vec::new();
        }
        let mut sent = Vec::with_capacity(changed.len());
        for (rel, bytes) in changed {
            for p in &mut self.peers {
                if p.stage == Stage::Ready {
                    p.send_file(&rel, &bytes);
                }
            }
            sent.push(rel);
        }
        for g in gone {
            self.send_all(&M::Gone { path: g });
        }
        sent
    }

    /// Hosting: scripts and blueprints changed on disk here by something else (another
    /// program, a git pull) while not open here: everyone who has them open gets them as they
    /// are now.
    fn changed_outside(&mut self, st: &EditorState, rels: &[String]) {
        for rel in rels {
            let res = format!("res://{}", rel);
            if gex_core::neo::is_script(rel) && !st.scripts.contains_key(&res) {
                let Some(d) = self.scripts.get_mut(&res) else { continue };
                let Ok(text) = gex_core::disk::read_to_string(self.dir.join(rel)) else { continue };
                if text != d.text {
                    d.text = text.clone();
                    d.rev += 1;
                    d.log.clear();
                    let m = M::ScriptState { res, rev: d.rev, text };
                    self.send_all(&m);
                }
            } else if rel.ends_with(".jblueprint") && open_tree(st, &res).is_none() && self.bps.contains_key(&res) {
                let f = read_bp_flat(st, &res);
                let bp = self.bps.get_mut(&res).unwrap();
                if f != bp.flat {
                    let patches = f.iter().map(|(u, e)| Patch::full(*u, e)).collect();
                    bp.flat = f;
                    self.send_all(&M::BpState { res, patches });
                }
            }
        }
    }

    /// Writes a file someone sent (and remembers it, so it isn't sent back).
    fn write_file(&mut self, rel: &str, bytes: &[u8], st: Option<&mut EditorState>) -> bool {
        let Some(p) = safe_path(&self.dir, rel) else { return false };
        let merged;
        let bytes = if rel == gex_core::project::PROJECT_FILE {
            merged = merge_project_file(&p, bytes);
            merged.as_slice()
        } else {
            bytes
        };
        if p.fs_is_file() && gex_core::disk::read(&p).map(|b| fnv(&b) == fnv(bytes)).unwrap_or(false) {
            return false;
        }
        if let Some(d) = p.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if gex_core::disk::write(&p, bytes).is_err() {
            return false;
        }
        if let Ok(m) = gex_core::disk::metadata(&p) {
            self.files.insert(rel.to_string(), FileInfo { len: m.len(), modified: modified(&m), hash: fnv(bytes) });
        }
        if let Some(st) = st {
            self.reload |= file_arrived(st, rel, bytes);
        }
        true
    }

    /// Joined: a file changed here that's about to be replaced by the host's version: a copy
    /// goes beside the project, in "<project> (your changes)".
    fn back_up(&self, rel: &str, bytes: &[u8]) -> bool {
        let Some(p) = safe_path(Path::new(&format!("{} (your changes)", self.dir.display())), rel) else { return false };
        p.parent().is_some_and(|d| gex_core::disk::create_dir_all(d).is_ok()) && gex_core::disk::write(p, bytes).is_ok()
    }

    /// Joined: notes what this copy has of the project, for next time.
    fn save_copy(&self) {
        if self.host || !self.ready || self.token.is_empty() {
            return;
        }
        let c = Copy { id: self.token.clone(), files: self.files.iter().map(|(k, f)| (k.clone(), f.hash)).collect() };
        if let Ok(b) = serde_json::to_vec(&c) {
            let _ = gex_core::disk::create_dir_all(self.dir.join(".gex"));
            let _ = gex_core::disk::write(copy_file(&self.dir), b);
        }
    }

    fn remove_file(&mut self, rel: &str) {
        if let Some(p) = safe_path(&self.dir, rel) {
            let _ = gex_core::disk::remove_file(&p);
            // Folders left empty go too.
            let mut d = p.parent().map(Path::to_path_buf);
            while let Some(x) = d.filter(|x| x.starts_with(&self.dir) && *x != self.dir) {
                if gex_core::disk::remove_dir(&x).is_err() {
                    break;
                }
                d = x.parent().map(Path::to_path_buf);
            }
        }
        self.files.remove(rel);
    }
}

/// A file arrived for an open project: open scripts and blueprints now match the disk. True
/// when what's shown should load again (an image, model, sound...).
fn file_arrived(st: &mut EditorState, rel: &str, bytes: &[u8]) -> bool {
    let res = format!("res://{}", rel);
    let text = String::from_utf8_lossy(bytes).into_owned();
    if let Some(s) = st.scripts.get_mut(&res) {
        s.saved = text.clone();
    }
    if st.blueprint_res.as_deref() == Some(res.as_str()) {
        st.blueprint_saved = text.clone();
    }
    for d in &mut st.docs {
        if d.blueprint_res.as_deref() == Some(res.as_str()) {
            d.blueprint_saved = text.clone();
        }
    }
    if rel == gex_core::project::PROJECT_FILE {
        if let Ok(p) = gex_core::project::Project::open(&st.project.dir) {
            let remount = p.config.mounts != st.project.config.mounts;
            st.project.config = p.config;
            if remount {
                st.remount();
                return true;
            }
        }
        false
    } else if !gex_core::neo::is_script(rel) && !rel.ends_with(".jblueprint") {
        st.previews.forget(&res);
        true
    } else {
        false
    }
}

/// A project file from another computer, keeping this computer's own mounts (where its Half-Life
/// 2 is, its asset folders): mounts the other has that this one doesn't are left out (their
/// files are fetched instead), unless the same folder happens to exist here too.
fn merge_project_file(_here: &Path, incoming: &[u8]) -> Vec<u8> {
    use gex_core::project::ProjectConfig;
    let Ok(mut cfg) = ron::from_str::<ProjectConfig>(&String::from_utf8_lossy(incoming)) else { return incoming.to_vec() };
    // Each computer's mounts are its own (in .gex/mounts.ron, not this file). One from an older
    // GEX that still names them: never taken on (a folder named there would let others read
    // any folder here).
    if cfg.mounts.is_empty() {
        return incoming.to_vec();
    }
    cfg.mounts.clear();
    ron::ser::to_string_pretty(&cfg, ron::ser::PrettyConfig::new().struct_names(false)).map(String::into_bytes).unwrap_or_else(|_| incoming.to_vec())
}

/// Where a fetched copy of a mounted file goes.
fn remote_file(st: &EditorState, path: &str) -> Option<PathBuf> {
    let (scheme, rel) = mounted(path)?;
    st.vfs.remote_path(scheme, rel)
}

/// "hl2://models/x.mdl" → ("hl2", "models/x.mdl") for a mounted (not project, not built-in) path.
fn mounted(path: &str) -> Option<(&str, &str)> {
    let (scheme, rel) = path.split_once("://")?;
    (scheme != "res" && scheme != "gex" && !rel.is_empty() && path.len() < 1024).then_some((scheme, rel))
}

/// Undo steps that take in others' changes (so undo takes back only your own). Going through
/// every step of a long history for every change would cost too much on big blueprints.
const HISTORY_SYNCED: usize = 64;

/// Every tree that shows a blueprint: open ones and their recent undo steps.
fn trees_of<'a>(st: &'a mut EditorState, res: &str) -> Vec<&'a mut BlueprintTree> {
    let mut out: Vec<&mut BlueprintTree> = Vec::new();
    if st.blueprint_res.as_deref() == Some(res) {
        out.push(&mut st.tree);
        out.extend(st.undo.iter_mut().rev().take(HISTORY_SYNCED));
        out.extend(st.redo.iter_mut().rev().take(HISTORY_SYNCED));
    }
    for d in &mut st.docs {
        if d.blueprint_res.as_deref() == Some(res) {
            out.push(&mut d.tree);
            out.extend(d.undo.iter_mut().rev().take(HISTORY_SYNCED));
            out.extend(d.redo.iter_mut().rev().take(HISTORY_SYNCED));
        }
    }
    out
}

fn open_tree<'a>(st: &'a EditorState, res: &str) -> Option<&'a BlueprintTree> {
    if st.blueprint_res.as_deref() == Some(res) {
        return Some(&st.tree);
    }
    st.docs.iter().find(|d| d.blueprint_res.as_deref() == Some(res)).map(|d| &d.tree)
}

fn open_tree_mut<'a>(st: &'a mut EditorState, res: &str) -> Option<&'a mut BlueprintTree> {
    if st.blueprint_res.as_deref() == Some(res) {
        return Some(&mut st.tree);
    }
    st.docs.iter_mut().find(|d| d.blueprint_res.as_deref() == Some(res)).map(|d| &mut d.tree)
}

fn open_bps(st: &EditorState) -> HashSet<String> {
    st.blueprint_res.iter().cloned().chain(st.docs.iter().filter_map(|d| d.blueprint_res.clone())).collect()
}

fn apply_to_open(st: &mut EditorState, res: &str, patches: &[Patch]) {
    if patches.is_empty() {
        return;
    }
    for t in trees_of(st, res) {
        patch_tree(t, patches);
    }
    // Objects others removed can't stay selected.
    let tree = &st.tree;
    st.selection.retain(|i| tree.contains(*i));
    if st.selected.is_some_and(|i| !tree.contains(i)) {
        st.selected = None;
    }
}

/// Gives objects the uids the host knows them by, where the paths match: objects made during
/// the session got new uids there, but were loaded from disk here. Gives back old → new.
fn adopt_uids(st: &mut EditorState, res: &str, host: &Flat) -> HashMap<u64, u64> {
    let mut remap = HashMap::new();
    let Some(t) = open_tree(st, res) else { return remap };
    let hp = paths(host);
    for id in t.walk() {
        let u = t.objects[id].uid;
        if host.contains_key(&u) {
            continue;
        }
        if let Some(h) = hp.get(&t.path_of(id)).copied() {
            remap.insert(u, h);
        }
    }
    if !remap.is_empty() {
        for t in trees_of(st, res) {
            for (_, o) in t.objects.iter_mut() {
                if let Some(n) = remap.get(&o.uid) {
                    o.uid = *n;
                }
            }
        }
    }
    remap
}

fn script_id(res: &str) -> egui::Id {
    egui::Id::new(("script", res))
}

/// An edit from someone else lands in an open script: the text changes, and the cursor here
/// stays on the same letter.
fn edit_open_script(ctx: &egui::Context, st: &mut EditorState, res: &str, op: &Op) {
    let Some(s) = st.scripts.get_mut(res) else { return };
    apply_op(&mut s.text, op);
    let id = script_id(res);
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        if let Some(r) = state.cursor.char_range() {
            let a = shift_caret(r.primary.index.0 as u32, op) as usize;
            let b = shift_caret(r.secondary.index.0 as u32, op) as usize;
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(b), egui::text::CCursor::new(a))));
            state.store(ctx, id);
        }
    }
}

fn read_script(st: &EditorState, res: &str) -> String {
    match st.scripts.get(res) {
        Some(s) => s.text.clone(),
        None => st.project.read_text(res).unwrap_or_default(),
    }
}

fn read_bp_flat(st: &EditorState, res: &str) -> Flat {
    if let Some(t) = open_tree(st, res) {
        return flat(t);
    }
    let read = st.reader();
    st.project.read_text(res).ok().and_then(|t| gex_core::blueprint::load(&t, &read).ok()).map(|t| flat(&t)).unwrap_or_default()
}

impl Session {
    /// Hosting: someone here changed a script or blueprint that isn't open on this computer and
    /// hasn't saved it (in the last few minutes). Bringing in changes made elsewhere (Sync with
    /// GitHub) would replace what they're typing, so that waits.
    pub fn unsaved_shared(&self, st: &EditorState) -> bool {
        if !self.host || self.people.is_empty() {
            return false;
        }
        let recent = |res: &str| self.edited_at.get(res).is_some_and(|t| t.elapsed() < Duration::from_secs(300));
        self.scripts.iter().any(|(res, d)| recent(res) && !st.scripts.contains_key(res) && st.project.read_text(res).map_or(true, |t| t != d.text))
            || self.bps.iter().any(|(res, b)| recent(res) && open_tree(st, res).is_none() && read_bp_flat(st, res) != b.flat)
    }
}

/// Once a frame: the network, files, blueprints, scripts, where everyone is, following.
/// Hosting, playing together: a new pipe to the game here for `p`'s game.
fn game_pipe(game_in: &std::sync::mpsc::Sender<gex_script::wire::Conn>, p: &mut Peer) {
    let (theirs, mine) = gex_script::wire::Conn::pipe((&format!("player {}", p.id), "the host's game"));
    if game_in.send(theirs).is_ok() {
        p.game = Some(mine);
    }
}

pub fn tick(ctx: &egui::Context, st: &mut EditorState) {
    let Some(mut s) = st.collab.take() else { return };
    s.frame = ctx.cumulative_frame_nr();
    if ctx.input(|i| !i.events.is_empty() || i.pointer.any_down()) {
        s.last_input = Instant::now();
    }
    s.pump(ctx, Some(st));
    if s.ended.is_none() && s.reconnect.is_none() {
        s.local_changes(st);
        s.assets(st);
        s.presence(st);
        s.follow(st);
        s.start_play(st);
    }
    s.pump_games();
    s.flush_relay();
    s.wake(ctx);
    st.collab = Some(s);
}

/// Before the project opens (joining): just the network and files.
pub fn tick_joining(ctx: &egui::Context, s: &mut Session) {
    s.frame = ctx.cumulative_frame_nr();
    s.pump(ctx, None);
    s.flush_relay();
    s.wake(ctx);
}

impl Session {
    /// The next look: right away while things arrive or files go out; every 2 seconds when
    /// quiet (for files changed outside GEX). Arrivals wake the window themselves.
    fn wake(&mut self, ctx: &egui::Context) {
        if std::mem::take(&mut self.busy) || self.peers.iter().any(|p| !p.queue.is_empty()) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.connecting.is_some() || self.reconnect.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.reload {
            ctx.request_repaint_after(RELOAD_EVERY);
        } else {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }

    /// Joined, and the connection dropped: keep trying for a minute.
    fn lost_host(&mut self, why: &str) {
        if !self.opened || self.address.0.is_empty() {
            self.ended = Some(why.to_string());
            return;
        }
        let now = Instant::now();
        self.peers.clear();
        self.people.clear();
        self.following = None;
        // Already trying: the minute counts from the first drop.
        let until = self.reconnect.map(|r| r.0).unwrap_or(now + RECONNECT_FOR);
        self.reconnect = Some((until, now + Duration::from_secs(1)));
        self.status = format!("{}: getting back in…", why);
        for bp in self.bps.values_mut() {
            bp.ready = false;
            bp.pending.clear();
        }
        for d in self.scripts.values_mut() {
            d.ready = false;
        }
    }

    fn pump(&mut self, ctx: &egui::Context, mut st: Option<&mut EditorState>) {
        if self.ended.is_some() {
            return;
        }
        if let Some((deadline, next)) = self.reconnect {
            let now = Instant::now();
            if now > deadline && self.connecting.is_none() {
                self.ended = Some("lost the connection to the host".into());
                return;
            }
            if self.connecting.is_none() && self.relay.is_none() && now >= next && self.peers.is_empty() {
                match self.address.0.strip_prefix(relay::PREFIX) {
                    Some(room) => self.relay = Some(relay::Relay::join(room, self.waker.clone())),
                    None => self.connecting = Some(gex_script::wire::connect(&self.address.0, self.address.1)),
                }
                self.reconnect = Some((deadline, now + Duration::from_secs(3)));
            }
        }
        // Joining: the connection.
        if let Some(rx) = &self.connecting {
            match rx.try_recv() {
                Ok(Ok(stream)) => {
                    self.connecting = None;
                    match Link::new(stream, self.waker.clone()) {
                        Ok(link) => self.joined_link(link),
                        Err(e) => self.lost_host(&e.to_string()),
                    }
                }
                Ok(Err(e)) => {
                    self.connecting = None;
                    if self.reconnect.is_none() {
                        self.ended = Some(e);
                        return;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => {
                    self.connecting = None;
                    if self.reconnect.is_none() {
                        self.ended = Some("couldn't connect".into());
                        return;
                    }
                }
            }
        }
        // The relay: joiners that came through it (hosting), or the host (joined).
        let mut came: Vec<Link> = Vec::new();
        if let Some(r) = &mut self.relay {
            let links = r.pump();
            let (down, refused) = (r.down.clone(), r.refused);
            if self.host {
                came = links;
                if r.up {
                    self.relay_problem = None;
                }
                if let Some(why) = down {
                    // No one can join until it's back: try again in a few seconds (people
                    // here get back in by themselves).
                    self.relay_problem = Some(why);
                    self.relay = None;
                    self.relay_retry = Some(Instant::now() + Duration::from_secs(5));
                }
            } else {
                for link in links {
                    self.joined_link(link);
                }
                if let Some(why) = down {
                    self.relay = None;
                    // Never got in, or the relay says there's no such session: why. Otherwise the
                    // link's end is noticed below.
                    if (self.peers.is_empty() || (refused && !self.opened)) && self.reconnect.is_none() {
                        self.ended = Some(why);
                        return;
                    }
                }
            }
        }
        if self.host && self.relay.is_none() && self.relay_retry.is_some_and(|t| Instant::now() >= t) {
            self.relay_retry = None;
            self.relay = relay::Relay::host(&self.relay_room, self.waker.clone());
        }
        let socks: Vec<Link> = match &self.listener {
            Some(l) => l.rx.try_iter().filter_map(|sock| Link::new(sock, self.waker.clone()).ok()).collect(),
            None => Vec::new(),
        };
        came.extend(socks);
        {
            for link in came {
                // Too many connections that haven't proved the code: turned away.
                if self.peers.iter().filter(|p| p.stage != Stage::Ready).count() >= MAX_PENDING {
                    continue;
                }
                let mut p = Peer::new(link);
                if p.ip.is_some_and(|ip| self.banned.contains(&ip)) {
                    p.hi(&Hi::Refused { reason: "you can't join this session".into() });
                    p.link.close_after_sending();
                    continue;
                }
                self.peers.push(p);
            }
        }
        // Connections that never finish saying hello.
        if self.host {
            for p in &mut self.peers {
                if p.stage != Stage::Ready && p.since.elapsed() > HANDSHAKE_FOR && !p.link.is_closed() {
                    p.link.close();
                }
            }
        } else if self.hello_at.is_some_and(|t| t.elapsed() > HANDSHAKE_FOR) {
            self.hello_at = None;
            if !self.opened {
                self.ended = Some(if self.address.1 == 0 { "no answer from the host (is it still sharing?)".to_string() } else { format!("no answer from {}:{} (is that the right address and port, and is it sharing?)", self.address.0, self.address.1) });
                return;
            }
            for p in &mut self.peers {
                p.link.close();
            }
        }
        // Hosting: send joiners their files, a few at a time.
        if self.host {
            let dir = self.dir.clone();
            let mut synced = false;
            for p in &mut self.peers {
                while p.link.backlog() < (8 << 20) {
                    let Some(rel) = p.queue.pop_front() else { break };
                    if let Ok(bytes) = gex_core::disk::read(dir.join(&rel)) {
                        p.send_file(&rel, &bytes);
                    }
                }
                if p.asked && p.queue.is_empty() && !p.synced_sent && p.stage == Stage::Ready {
                    p.send(&M::Synced);
                    p.synced_sent = true;
                    synced = true;
                    // Playing together already: their game joins too.
                    if let (Some(bp), Some(tx)) = (&self.playing_together, &self.game_in) {
                        game_pipe(tx, p);
                        p.send(&M::Play { bp: bp.clone() });
                    }
                }
            }
            if synced {
                self.refs_dirty = true;
            }
        }

        // What arrived, in the order each peer sent it; a file's bytes follow its header.
        enum Item {
            Msg(M),
            File(String, Vec<u8>),
            Asset(String, Vec<u8>),
        }
        let mut items: Vec<(usize, Item)> = Vec::new();
        let mut bad: Vec<usize> = Vec::new();
        for (i, p) in self.peers.iter_mut().enumerate() {
            for f in p.link.recv() {
                if bad.contains(&i) {
                    break;
                }
                match f {
                    // In the clear: only the handshake (and a refusal).
                    Frame::Json(b) => {
                        let Ok(h) = serde_json::from_slice::<Hi>(&b) else {
                            bad.push(i);
                            continue;
                        };
                        match h {
                            Hi::Hi { v, nonce } if self.host && p.stage == Stage::Hi && nonce.len() == 16 => {
                                if v != PROTOCOL {
                                    p.hi(&Hi::Refused { reason: "the host has a different version of GEX (both need the newest)".into() });
                                    p.link.close_after_sending();
                                    continue;
                                }
                                let mine = random::<16>().to_vec();
                                let (j2h, h2j) = keys(&self.code, &nonce, &mine);
                                p.hi(&Hi::Challenge { nonce: mine });
                                p.inn = Some(Cipher::new(&j2h));
                                p.out = Some(Cipher::new(&h2j));
                                p.stage = Stage::Keyed;
                            }
                            Hi::Challenge { nonce } if !self.host && p.inn.is_none() && nonce.len() == 16 => {
                                let (j2h, h2j) = keys(&self.code, &p.nonce, &nonce);
                                p.out = Some(Cipher::new(&j2h));
                                p.inn = Some(Cipher::new(&h2j));
                                p.stage = Stage::Ready;
                                let hello = M::Hello { name: self.name.clone() };
                                p.send(&hello);
                            }
                            Hi::Refused { reason } if !self.host => {
                                self.reconnect = None;
                                self.ended = Some(reason);
                                return;
                            }
                            _ => bad.push(i),
                        }
                    }
                    Frame::Bytes(b) => {
                        let opened = p.inn.as_mut().and_then(|c| c.open(&b));
                        match opened {
                            Some((0, json)) => match serde_json::from_slice::<M>(&json) {
                                Ok(M::File { path }) => {
                                    p.incoming = Some(path);
                                    p.incoming_asset = false;
                                }
                                Ok(M::Asset { path }) => {
                                    p.incoming = Some(path);
                                    p.incoming_asset = true;
                                }
                                Ok(m) => items.push((i, Item::Msg(m))),
                                Err(_) => {}
                            },
                            // Playing together: a game frame for the game here.
                            Some((2, b)) => match (b.split_first(), p.game.as_mut()) {
                                (None, _) => p.game = None,
                                (Some((k, body)), Some(g)) => g.send_frame(&if *k == 1 { Frame::Bytes(body.to_vec()) } else { Frame::Json(body.to_vec()) }),
                                _ => {}
                            },
                            Some((1, bytes)) => {
                                if let Some(path) = p.incoming.take() {
                                    if p.incoming_asset {
                                        items.push((i, Item::Asset(path, bytes)));
                                    } else {
                                        items.push((i, Item::File(path, bytes)));
                                    }
                                }
                            }
                            _ => {
                                // Doesn't open: the wrong code, or tampering.
                                if self.host && p.stage == Stage::Keyed {
                                    if let Some(ip) = p.ip {
                                        let n = self.fails.entry(ip).or_default();
                                        *n += 1;
                                        if *n >= MAX_FAILS {
                                            self.banned.insert(ip);
                                        }
                                    }
                                    p.hi(&Hi::Refused { reason: "that invite code isn't right".into() });
                                    p.link.close_after_sending();
                                }
                                bad.push(i);
                            }
                        }
                    }
                }
            }
        }
        for i in bad {
            let p = &mut self.peers[i];
            if p.stage != Stage::Keyed {
                p.link.close();
            }
        }
        if !items.is_empty() {
            self.busy = true;
        }
        for (i, item) in items {
            // Hosting: nothing more from someone refused or removed. (Joined: the host's last
            // words, like being removed, still count after it closes.)
            if self.host && self.peers[i].link.is_closed() {
                continue;
            }
            let m = match item {
                Item::Msg(m) => m,
                Item::Asset(path, bytes) => {
                    if let Some(st) = st.as_deref_mut() {
                        self.asset_arrived(st, &path, &bytes);
                    }
                    continue;
                }
                Item::File(path, bytes) => {
                    let from = self.peers[i].id;
                    if self.host && (self.peers[i].stage != Stage::Ready || !self.peers[i].editor) {
                        continue;
                    }
                    self.got += bytes.len() as u64;
                    let wrote = self.write_file(&path, &bytes, st.as_deref_mut());
                    if wrote {
                        self.refs_dirty = true;
                    }
                    if self.host && wrote {
                        for p in &mut self.peers {
                            if p.stage == Stage::Ready && p.id != from {
                                p.send_file(&path, &bytes);
                            }
                        }
                    }
                    continue;
                }
            };
            if self.host {
                self.host_message(ctx, i, m, st.as_deref_mut());
            } else {
                self.joined_message(ctx, m, st.as_deref_mut());
            }
            if self.ended.is_some() {
                return;
            }
        }
        // People who left.
        let mut k = 0;
        while k < self.peers.len() {
            if !self.peers[k].link.is_closed() {
                k += 1;
                continue;
            }
            let p = self.peers.remove(k);
            if self.host {
                if p.stage == Stage::Ready {
                    if let Some(x) = self.people.iter().find(|x| x.id == p.id) {
                        let line = format!("{} left", x.name);
                        self.chat.push(ChatLine { from: 0, name: String::new(), text: line });
                    }
                    self.people.retain(|x| x.id != p.id);
                    self.send_all(&M::Left { id: p.id });
                    // Files they were fetching for others won't come.
                    let lost: Vec<String> = self.waiting.iter().filter(|(_, w)| w.0 == p.id).map(|(k, _)| k.clone()).collect();
                    for path in lost {
                        for w in self.waiting.remove(&path).map(|w| w.1).unwrap_or_default() {
                            if let Some(x) = self.peers.iter_mut().find(|x| x.id == w) {
                                x.send(&M::NoAsset { path: path.clone() });
                            }
                        }
                        self.asked_assets.remove(&path);
                        self.fetching.remove(&path);
                    }
                    for w in self.waiting.values_mut() {
                        w.1.retain(|x| *x != p.id);
                    }
                    if self.following == Some(p.id) {
                        self.following = None;
                    }
                }
            } else if self.ended.is_none() {
                self.lost_host(if self.ready { "the connection to the host broke" } else { "the host closed the connection" });
                return;
            }
        }
        // Files changed here.
        // (Not while getting back in: what changed here meanwhile is worked out on the way in.)
        if self.ready && self.opened && self.reconnect.is_none() && self.scan_at.elapsed() > Duration::from_millis(1500) {
            let sent = self.scan(false);
            if let (true, false, Some(st)) = (self.host, sent.is_empty(), st.as_deref()) {
                self.changed_outside(st, &sent);
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.host {
            // Everyone's told, rather than trying to get back in.
            self.send_all(&M::Refused { reason: "the host stopped sharing".into() });
        } else {
            self.save_copy();
        }
    }
}

#[cfg(test)]
mod tests;
