//! Working together through the internet without opening a port: both sides connect out to a
//! relay (relay/ in the repo: a small Cloudflare Worker), which passes bytes between them.
//! Browsers can only work together this way (a page can't take connections or open plain
//! ones). The relay sees only what the session already encrypts (everything after the hello is
//! sealed with keys from the invite code), so it can't read or change the work.
//!
//! The host keeps one WebSocket to the relay, carrying every joiner: each message is
//! [kind, joiner (u32 LE), bytes], kind 1 = someone came (bytes: their address), 2 = bytes,
//! 3 = gone. A joiner's WebSocket carries just the bytes. The bytes are the same framed stream
//! a direct connection carries, so the rest of the session can't tell the difference.

use gex_script::wire::{Frame, Framer, Link, LinkParts, Waker};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;

/// The relay GEX uses (the owner's, on Cloudflare). GEX_RELAY (or, in a browser,
/// localStorage "gex-relay") points it elsewhere, for tests; tests use none unless told.
pub const RELAY: &str = "wss://relay.ogb2.net";
/// What a relay address looks like in an invite: "relay:<room>".
pub const PREFIX: &str = "relay:";
/// The most put in one WebSocket message (Cloudflare takes up to 1 MiB).
const CHUNK: usize = 512 << 10;

// Tests share directly unless one turns the relay on for its thread (and GEX_RELAY is set).
#[cfg(test)]
thread_local! {
    pub static TEST_RELAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn relay_url() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    let o = std::env::var("GEX_RELAY").ok();
    #[cfg(target_arch = "wasm32")]
    let o = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("gex-relay").ok().flatten());
    let o = o.filter(|u| !u.trim().is_empty());
    #[cfg(test)]
    if o.is_none() || !TEST_RELAY.with(|t| t.get()) {
        return None;
    }
    Some(o.unwrap_or_else(|| RELAY.into()).trim_end_matches('/').to_string())
}

/// A new room name (random: it's also what keeps strangers from finding the session).
pub fn new_room() -> String {
    let b = super::random::<10>();
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// What comes from the relay connection.
enum In {
    Up,
    Open(u32, Option<std::net::IpAddr>),
    Data(u32, Vec<u8>),
    Close(u32),
    Down(String),
}

/// One end of a link through the relay, as the pump sees it.
struct Stream {
    framer: Framer,
    frames: Sender<Frame>,
    dead: Arc<AtomicBool>,
    out: Receiver<Vec<u8>>,
    queued: Arc<AtomicUsize>,
    hung_up: Arc<AtomicBool>,
}

/// A connection to the relay: hosting (any number of joiners) or joined (one link).
pub struct Relay {
    host: bool,
    rx: Receiver<In>,
    tx: Box<dyn Fn(Vec<u8>) -> bool + Send>,
    close: Box<dyn Fn() + Send>,
    streams: HashMap<u32, Stream>,
    pub up: bool,
    pub down: Option<String>,
    /// The relay itself turned this connection away (no such session, address taken).
    pub refused: bool,
    wake: Waker,
}

impl Relay {
    /// Hosting in `room`.
    pub fn host(room: &str, wake: Waker) -> Option<Relay> {
        Some(Relay::open(&format!("{}/room/{}?role=host", relay_url()?, room), true, wake))
    }

    /// Joining `room`: `pump` gives the link once connected.
    pub fn join(room: &str, wake: Waker) -> Relay {
        let url = relay_url().unwrap_or_else(|| RELAY.into());
        Relay::open(&format!("{}/room/{}?role=join", url, room), false, wake)
    }

    fn open(url: &str, host: bool, wake: Waker) -> Relay {
        let (itx, rx) = channel::<In>();
        let (tx, close) = connect(url.to_string(), host, itx, wake.clone());
        Relay { host, rx, tx, close, streams: HashMap::new(), up: false, down: None, refused: false, wake }
    }

    fn new_stream(&mut self, id: u32, peer: Option<std::net::IpAddr>) -> Link {
        let (otx, orx) = channel::<Vec<u8>>();
        let (ftx, frx) = channel::<Frame>();
        let queued = Arc::new(AtomicUsize::new(0));
        let dead = Arc::new(AtomicBool::new(false));
        let hung_up = Arc::new(AtomicBool::new(false));
        let h = hung_up.clone();
        let wake = self.wake.clone();
        self.streams.insert(id, Stream { framer: Framer::default(), frames: ftx, dead: dead.clone(), out: orx, queued: queued.clone(), hung_up });
        Link::from_parts(LinkParts {
            out: otx,
            frames: frx,
            queued,
            dead,
            peer,
            hang_up: Box::new(move || {
                h.store(true, Ordering::Relaxed);
                wake();
            }),
        })
    }

    /// What came in: new links (hosting: each joiner; joined: the one to the host, once).
    pub fn pump(&mut self) -> Vec<Link> {
        let mut new = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                In::Up => {
                    self.up = true;
                    if !self.host {
                        new.push(self.new_stream(0, None));
                    }
                }
                In::Open(id, ip) if self.host => new.push(self.new_stream(id, ip)),
                In::Open(..) => {}
                In::Data(id, b) => {
                    let broken = match self.streams.get_mut(&id) {
                        Some(s) => match s.framer.push(&b) {
                            Some(frames) => {
                                for f in frames {
                                    let _ = s.frames.send(f);
                                }
                                false
                            }
                            None => true,
                        },
                        None => false,
                    };
                    if broken {
                        self.end(id, true);
                    }
                }
                In::Close(id) => self.end(id, false),
                In::Down(why) => {
                    self.refused = why == why_closed(4404) || why == why_closed(4409);
                    self.down = Some(why);
                    for (_, s) in self.streams.drain() {
                        s.dead.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        self.flush();
        new
    }

    /// Sends what the links have queued (and hangs up the ones closed).
    pub fn flush(&mut self) {
        let mut gone = Vec::new();
        for (id, s) in &mut self.streams {
            loop {
                match s.out.try_recv() {
                    Ok(b) => {
                        for c in b.chunks(CHUNK) {
                            let msg = if self.host {
                                let mut m = Vec::with_capacity(c.len() + 5);
                                m.push(2);
                                m.extend_from_slice(&id.to_le_bytes());
                                m.extend_from_slice(c);
                                m
                            } else {
                                c.to_vec()
                            };
                            if !(self.tx)(msg) {
                                break;
                            }
                        }
                        s.queued.fetch_sub(b.len(), Ordering::Relaxed);
                    }
                    Err(TryRecvError::Empty) => break,
                    // Closed once what was queued has gone.
                    Err(TryRecvError::Disconnected) => {
                        gone.push(*id);
                        break;
                    }
                }
            }
            if s.hung_up.load(Ordering::Relaxed) {
                gone.push(*id);
            }
        }
        for id in gone {
            self.end(id, true);
        }
    }

    /// A link ends (`tell`: let the other end know).
    fn end(&mut self, id: u32, tell: bool) {
        let Some(s) = self.streams.remove(&id) else { return };
        s.dead.store(true, Ordering::Relaxed);
        (self.wake)();
        if tell {
            if self.host {
                let mut m = vec![3];
                m.extend_from_slice(&id.to_le_bytes());
                (self.tx)(m);
            } else {
                (self.close)();
            }
        }
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        (self.close)();
    }
}

/// Splits what the host's relay connection brings into what happened.
fn host_message(b: &[u8]) -> Option<In> {
    if b.len() < 5 {
        return None;
    }
    let id = u32::from_le_bytes([b[1], b[2], b[3], b[4]]);
    let rest = &b[5..];
    match b[0] {
        1 => Some(In::Open(id, std::str::from_utf8(rest).ok().and_then(|s| s.parse().ok()))),
        2 => Some(In::Data(id, rest.to_vec())),
        3 => Some(In::Close(id)),
        _ => None,
    }
}

fn incoming(host: bool, b: Vec<u8>) -> Option<In> {
    if host {
        host_message(&b)
    } else {
        Some(In::Data(0, b))
    }
}

/// Why a relay connection closed, from its close code.
fn why_closed(code: u16) -> String {
    match code {
        4404 => "nobody is sharing with that relay address (has the host stopped?)".into(),
        4409 => "that relay address is already in use".into(),
        _ => "the relay connection closed".into(),
    }
}

type Sink = (Box<dyn Fn(Vec<u8>) -> bool + Send>, Box<dyn Fn() + Send>);

/// On a computer: a thread of its own talks to the relay. It reads with a short timeout so it
/// can send what's queued in between (a TLS socket can't be read and written by two threads),
/// and pings now and then so the connection isn't dropped as idle; it ends with the session.
#[cfg(not(target_arch = "wasm32"))]
fn connect(url: String, host: bool, itx: Sender<In>, wake: Waker) -> Sink {
    use std::time::Duration;
    use tungstenite::{Message, stream::MaybeTlsStream};
    let (otx, orx) = channel::<Option<Vec<u8>>>();
    let w = wake.clone();
    let _ = std::thread::Builder::new().name("relay".into()).spawn(move || {
        let say = |m: In| {
            let _ = itx.send(m);
            w();
        };
        let mut ws = match tungstenite::connect(url.as_str()) {
            Ok((ws, _)) => ws,
            Err(e) => {
                let why = match &e {
                    tungstenite::Error::Http(r) if r.status().as_u16() == 404 || r.status().as_u16() == 409 => why_closed(4000 + r.status().as_u16()),
                    _ => format!("couldn't reach the relay: {}", e),
                };
                say(In::Down(why));
                return;
            }
        };
        let tcp = match ws.get_ref() {
            MaybeTlsStream::Plain(s) => s.try_clone().ok(),
            #[cfg(windows)]
            MaybeTlsStream::NativeTls(s) => s.get_ref().try_clone().ok(),
            #[allow(unreachable_patterns)]
            _ => None,
        };
        if let Some(t) = &tcp {
            let _ = t.set_read_timeout(Some(Duration::from_millis(50)));
            let _ = t.set_nodelay(true);
        }
        say(In::Up);
        let mut last = gex_core::time::Instant::now();
        loop {
            // Out: whatever is queued.
            let mut quit = false;
            loop {
                match orx.try_recv() {
                    Ok(Some(b)) => {
                        if ws.send(Message::binary(b)).is_err() {
                            quit = true;
                            break;
                        }
                        last = gex_core::time::Instant::now();
                    }
                    Ok(None) | Err(TryRecvError::Disconnected) => {
                        let _ = ws.close(None);
                        let _ = ws.flush();
                        quit = true;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
            if quit {
                say(In::Down("the relay connection closed".into()));
                return;
            }
            if last.elapsed() > Duration::from_secs(30) {
                let _ = ws.send(Message::Ping(Vec::new().into()));
                last = gex_core::time::Instant::now();
            }
            let _ = ws.flush();
            // In.
            match ws.read() {
                Ok(Message::Binary(b)) => {
                    if let Some(m) = incoming(host, b.to_vec()) {
                        say(m);
                    }
                }
                Ok(Message::Close(f)) => {
                    say(In::Down(why_closed(f.map(|f| u16::from(f.code)).unwrap_or(1000))));
                    return;
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(e) => {
                    say(In::Down(format!("the relay connection dropped ({})", e)));
                    return;
                }
            }
        }
    });
    let o2 = otx.clone();
    (Box::new(move |b| otx.send(Some(b)).is_ok()), Box::new(move || drop(o2.send(None))))
}

/// In a browser: the page's own WebSocket (wss://, the only kind a page on https may open).
#[cfg(target_arch = "wasm32")]
fn connect(url: String, host: bool, itx: Sender<In>, wake: Waker) -> Sink {
    use wasm_bindgen::{closure::Closure, JsCast};
    let ws = match web_sys::WebSocket::new(&url) {
        Ok(ws) => ws,
        Err(e) => {
            let _ = itx.send(In::Down(format!("couldn't reach the relay: {:?}", e)));
            return (Box::new(|_| false), Box::new(|| {}));
        }
    };
    ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
    let (t1, w1) = (itx.clone(), wake.clone());
    let on_open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        let _ = t1.send(In::Up);
        w1();
    });
    let (t2, w2) = (itx.clone(), wake.clone());
    let on_msg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |e: web_sys::MessageEvent| {
        if let Ok(buf) = e.data().dyn_into::<js_sys::ArrayBuffer>() {
            if let Some(m) = incoming(host, js_sys::Uint8Array::new(&buf).to_vec()) {
                let _ = t2.send(m);
                w2();
            }
        }
    });
    let (t3, w3) = (itx, wake);
    let on_close = Closure::<dyn FnMut(web_sys::CloseEvent)>::new(move |e: web_sys::CloseEvent| {
        let _ = t3.send(In::Down(why_closed(e.code())));
        w3();
    });
    ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    ws.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    // (They live as long as the page; a session is rare enough for that to cost nothing.)
    on_open.forget();
    on_msg.forget();
    on_close.forget();
    let ws = Arc::new(Js(ws));
    let w2 = ws.clone();
    (Box::new(move |b| ws.0.send_with_u8_array(&b).is_ok()), Box::new(move || drop(w2.0.close())))
}

/// The page's WebSocket, handed around inside the editor (which, in a browser, runs on one thread).
#[cfg(target_arch = "wasm32")]
struct Js(web_sys::WebSocket);
#[cfg(target_arch = "wasm32")]
unsafe impl Send for Js {}
#[cfg(target_arch = "wasm32")]
unsafe impl Sync for Js {}
