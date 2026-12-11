//! Messages over TCP, for multiplayer games and for editing a project together. Each message
//! is a frame: its length (4 bytes, little-endian), a kind byte (0 = JSON, 1 = raw bytes) and
//! the body. Sockets are non-blocking and polled once a frame, so nothing waits and no thread
//! sits idle; only connecting (which can take seconds) runs on a short-lived thread.

#[cfg(not(target_arch = "wasm32"))]
use std::io::ErrorKind;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// The biggest frame accepted (a whole asset file goes in one).
pub const MAX_FRAME: usize = 512 << 20;
/// Unsent bytes allowed to pile up for a game's peer before it's dropped as too slow.
pub const MAX_BACKLOG: usize = 64 << 20;
/// The same for the editor's links (whole files go through them).
pub const MAX_LINK_BACKLOG: usize = 1 << 30;

pub enum Frame {
    Json(Vec<u8>),
    Bytes(Vec<u8>),
}

#[cfg(not(target_arch = "wasm32"))]
struct Sock {
    stream: TcpStream,
    /// Bytes read but not yet unwrapped (a browser's WebSocket frames, or the first bytes of a
    /// connection that may be one).
    raw: Vec<u8>,
    inbuf: Vec<u8>,
    in_pos: usize,
    out: Vec<u8>,
    out_pos: usize,
    pub closed: bool,
    mode: Mode,
    /// Messages queued before it's known whether this is a browser.
    held: Vec<(u8, Vec<u8>)>,
}

/// How the bytes travel: as they are (GEX to GEX), or in WebSocket frames (a game in a browser,
/// which can only connect that way, joining a host).
#[cfg(not(target_arch = "wasm32"))]
#[derive(PartialEq)]
enum Mode {
    Plain,
    /// A host's new connection: plain, or a browser's WebSocket, as its first bytes tell.
    Detect,
    WebSocket,
}

#[cfg(not(target_arch = "wasm32"))]
impl Sock {
    fn with_mode(stream: TcpStream, mode: Mode) -> std::io::Result<Sock> {
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        Ok(Sock { stream, raw: Vec::new(), inbuf: Vec::new(), in_pos: 0, out: Vec::new(), out_pos: 0, closed: false, mode, held: Vec::new() })
    }

    pub fn peer(&self) -> String {
        self.stream.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default()
    }

    /// Whether this is a game in a browser.
    pub fn is_browser(&self) -> bool {
        self.mode == Mode::WebSocket
    }

    fn frame(&mut self, kind: u8, body: &[u8]) {
        if self.closed {
            return;
        }
        if self.out.len() - self.out_pos + body.len() > MAX_BACKLOG {
            self.closed = true;
            return;
        }
        match self.mode {
            Mode::Detect => self.held.push((kind, body.to_vec())),
            Mode::Plain => {
                self.out.extend_from_slice(&((body.len() + 1) as u32).to_le_bytes());
                self.out.push(kind);
                self.out.extend_from_slice(body);
            }
            Mode::WebSocket => {
                ws_header(&mut self.out, 2, body.len() + 5);
                self.out.extend_from_slice(&((body.len() + 1) as u32).to_le_bytes());
                self.out.push(kind);
                self.out.extend_from_slice(body);
            }
        }
    }

    /// Bytes still waiting to go out.
    pub fn backlog(&self) -> usize {
        self.out.len() - self.out_pos
    }

    /// Sends what the socket takes now; the rest waits for the next call.
    pub fn flush(&mut self) {
        while !self.closed && self.out_pos < self.out.len() {
            match self.stream.write(&self.out[self.out_pos..]) {
                Ok(0) => self.closed = true,
                Ok(n) => self.out_pos += n,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.closed = true,
            }
        }
        if self.out_pos == self.out.len() {
            self.out.clear();
            self.out_pos = 0;
        } else if self.out_pos > (1 << 20) && self.out_pos * 2 > self.out.len() {
            self.out.drain(..self.out_pos);
            self.out_pos = 0;
        }
    }

    /// Every whole frame that has arrived.
    pub fn recv(&mut self) -> Vec<Frame> {
        let mut buf = [0u8; 64 * 1024];
        // Read what's there, but not forever: a flood can wait for the next frame.
        for _ in 0..256 {
            if self.closed {
                break;
            }
            match self.stream.read(&mut buf) {
                Ok(0) => self.closed = true,
                Ok(n) if self.mode == Mode::Plain => self.inbuf.extend_from_slice(&buf[..n]),
                Ok(n) => self.raw.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.closed = true,
            }
        }
        if self.mode == Mode::Detect {
            self.detect();
        }
        if self.mode == Mode::WebSocket {
            self.unwrap_websocket();
        }
        parse_frames(&mut self.inbuf, &mut self.in_pos, &mut self.closed)
    }

    /// A browser's connection starts with an HTTP request asking for a WebSocket; another
    /// GEX game's, with a frame.
    fn detect(&mut self) {
        if self.raw.len() < 4 {
            return;
        }
        if &self.raw[..4] != b"GET " {
            self.mode = Mode::Plain;
            self.inbuf.append(&mut self.raw);
        } else {
            let Some(end) = self.raw.windows(4).position(|w| w == b"\r\n\r\n") else {
                if self.raw.len() > 16 << 10 {
                    self.closed = true;
                }
                return;
            };
            let head = String::from_utf8_lossy(&self.raw[..end]).into_owned();
            self.raw.drain(..end + 4);
            let key = head.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim().eq_ignore_ascii_case("sec-websocket-key").then(|| v.trim().to_string())
            });
            let Some(key) = key else {
                // A web browser opening the address as a page: there's nothing to show.
                self.out.extend_from_slice(b"HTTP/1.1 426 Upgrade Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                self.flush();
                self.closed = true;
                return;
            };
            self.out.extend_from_slice(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", websocket_accept(&key)).as_bytes());
            self.mode = Mode::WebSocket;
        }
        for (k, b) in std::mem::take(&mut self.held) {
            self.frame(k, &b);
        }
    }

    /// The bytes inside the browser's WebSocket frames (answering its pings).
    fn unwrap_websocket(&mut self) {
        let mut at = 0;
        loop {
            let r = &self.raw[at..];
            if r.len() < 2 {
                break;
            }
            let op = r[0] & 0x0f;
            let masked = r[1] & 0x80 != 0;
            let (len, mut i) = match r[1] & 0x7f {
                126 if r.len() >= 4 => (u16::from_be_bytes([r[2], r[3]]) as usize, 4),
                127 if r.len() >= 10 => (u64::from_be_bytes(r[2..10].try_into().unwrap()) as usize, 10),
                126 | 127 => break,
                n => (n as usize, 2),
            };
            if len > MAX_FRAME + 16 {
                self.closed = true;
                break;
            }
            let mask = if masked {
                if r.len() < i + 4 {
                    break;
                }
                let m = [r[i], r[i + 1], r[i + 2], r[i + 3]];
                i += 4;
                Some(m)
            } else {
                None
            };
            if r.len() < i + len {
                break;
            }
            let mut payload = r[i..i + len].to_vec();
            if let Some(m) = mask {
                for (j, b) in payload.iter_mut().enumerate() {
                    *b ^= m[j & 3];
                }
            }
            at += i + len;
            match op {
                0..=2 => self.inbuf.extend_from_slice(&payload),
                8 => self.closed = true,
                9 => {
                    ws_header(&mut self.out, 10, payload.len());
                    self.out.extend_from_slice(&payload);
                }
                _ => {}
            }
        }
        self.raw.drain(..at);
    }
}

/// A WebSocket frame's header, from a server (so not masked).
#[cfg(not(target_arch = "wasm32"))]
fn ws_header(out: &mut Vec<u8>, op: u8, len: usize) {
    out.push(0x80 | op);
    if len < 126 {
        out.push(len as u8);
    } else if len <= u16::MAX as usize {
        out.push(126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(127);
        out.extend_from_slice(&(len as u64).to_be_bytes());
    }
}

/// The answer to a browser's WebSocket key.
#[cfg(not(target_arch = "wasm32"))]
fn websocket_accept(key: &str) -> String {
    use base64::Engine;
    use sha1::Digest;
    let mut h = sha1::Sha1::new();
    h.update(key.as_bytes());
    h.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(h.finalize())
}

/// The whole frames at the start of `inbuf` (from `in_pos`).
fn parse_frames(inbuf: &mut Vec<u8>, in_pos: &mut usize, closed: &mut bool) -> Vec<Frame> {
    let mut out = Vec::new();
    loop {
        let rest = &inbuf[*in_pos..];
        if rest.len() < 4 {
            break;
        }
        let len = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        if len == 0 || len > MAX_FRAME {
            *closed = true;
            break;
        }
        if rest.len() < 4 + len {
            break;
        }
        let kind = rest[4];
        let body = rest[5..4 + len].to_vec();
        *in_pos += 4 + len;
        out.push(if kind == 1 { Frame::Bytes(body) } else { Frame::Json(body) });
    }
    if *in_pos == inbuf.len() {
        inbuf.clear();
        *in_pos = 0;
    } else if *in_pos > (1 << 20) {
        inbuf.drain(..*in_pos);
        *in_pos = 0;
    }
    out
}

/// In a browser, a game's connection to its host is a WebSocket (the only kind a page can
/// open); the host sees it coming and answers in kind.
#[cfg(target_arch = "wasm32")]
struct Sock {
    inner: std::rc::Rc<WsInner>,
    inbuf: Vec<u8>,
    in_pos: usize,
    pub closed: bool,
}

#[cfg(target_arch = "wasm32")]
struct WsInner {
    ws: web_sys::WebSocket,
    data: std::cell::RefCell<Vec<u8>>,
    closed: std::cell::Cell<bool>,
    _handlers: std::cell::RefCell<Vec<wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>>>,
}

// The web game runs on one thread.
#[cfg(target_arch = "wasm32")]
unsafe impl Send for Sock {}

#[cfg(target_arch = "wasm32")]
impl Sock {
    pub fn peer(&self) -> String {
        self.inner.ws.url()
    }

    pub fn is_browser(&self) -> bool {
        false
    }

    fn frame(&mut self, kind: u8, body: &[u8]) {
        if self.closed || self.inner.closed.get() {
            self.closed = true;
            return;
        }
        let mut f = Vec::with_capacity(body.len() + 5);
        f.extend_from_slice(&((body.len() + 1) as u32).to_le_bytes());
        f.push(kind);
        f.extend_from_slice(body);
        if self.inner.ws.send_with_u8_array(&f).is_err() {
            self.closed = true;
        }
    }

    pub fn backlog(&self) -> usize {
        self.inner.ws.buffered_amount() as usize
    }

    /// The browser sends as it goes.
    pub fn flush(&mut self) {}

    pub fn recv(&mut self) -> Vec<Frame> {
        self.inbuf.append(&mut self.inner.data.borrow_mut());
        if self.inner.closed.get() {
            self.closed = true;
        }
        parse_frames(&mut self.inbuf, &mut self.in_pos, &mut self.closed)
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for Sock {
    fn drop(&mut self) {
        let _ = self.inner.ws.close();
    }
}

/// A game's connection: a socket (TCP, or a WebSocket in a browser), or a pipe to the editor,
/// which carries it to the others through Work together (playing together: no port to open).
pub struct Conn {
    way: Way,
    pub closed: bool,
    born: gex_core::time::Instant,
}

enum Way {
    Sock(Sock),
    Pipe(Pipe),
}

/// One end of a pipe: frames to the other end, and how many bytes sent it hasn't taken yet.
struct Pipe {
    tx: Sender<Frame>,
    rx: Receiver<Frame>,
    sent: Arc<AtomicUsize>,
    took: Arc<AtomicUsize>,
    peer: String,
}

impl Conn {
    fn of(way: Way) -> Conn {
        Conn {
            way,
            closed: false,
            born: gex_core::time::Instant::now(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn new(stream: TcpStream) -> std::io::Result<Conn> {
        Ok(Conn::of(Way::Sock(Sock::with_mode(stream, Mode::Plain)?)))
    }

    /// A connection a host accepted: another GEX game, or a game in a browser (WebSocket).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn accepted(stream: TcpStream) -> std::io::Result<Conn> {
        Ok(Conn::of(Way::Sock(Sock::with_mode(stream, Mode::Detect)?)))
    }

    /// (A browser takes no connections.)
    #[cfg(target_arch = "wasm32")]
    pub fn accepted(_: TcpStream) -> std::io::Result<Conn> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    /// Two connected ends: what's sent on one arrives at the other. `peers`: what each end
    /// calls the other.
    pub fn pipe(peers: (&str, &str)) -> (Conn, Conn) {
        let (ta, rb) = channel();
        let (tb, ra) = channel();
        let (a_sent, b_sent) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let a = Pipe {
            tx: ta,
            rx: ra,
            sent: a_sent.clone(),
            took: b_sent.clone(),
            peer: peers.0.to_string(),
        };
        let b = Pipe {
            tx: tb,
            rx: rb,
            sent: b_sent,
            took: a_sent,
            peer: peers.1.to_string(),
        };
        (Conn::of(Way::Pipe(a)), Conn::of(Way::Pipe(b)))
    }

    /// How long ago it was made.
    pub fn age(&self) -> std::time::Duration {
        self.born.elapsed()
    }

    pub fn peer(&self) -> String {
        match &self.way {
            Way::Sock(s) => s.peer(),
            Way::Pipe(p) => p.peer.clone(),
        }
    }

    /// Whether this is a game in a browser (joined straight to this host's port).
    pub fn is_browser(&self) -> bool {
        matches!(&self.way, Way::Sock(s) if s.is_browser())
    }

    fn frame(&mut self, kind: u8, body: &[u8]) {
        if self.closed {
            return;
        }
        match &mut self.way {
            Way::Sock(s) => {
                s.frame(kind, body);
                self.closed |= s.closed;
            }
            Way::Pipe(p) => {
                if p.sent.load(Ordering::Relaxed) + body.len() > MAX_BACKLOG {
                    self.closed = true;
                    return;
                }
                p.sent.fetch_add(body.len(), Ordering::Relaxed);
                let f = if kind == 1 {
                    Frame::Bytes(body.to_vec())
                } else {
                    Frame::Json(body.to_vec())
                };
                if p.tx.send(f).is_err() {
                    self.closed = true;
                }
            }
        }
    }

    /// Queues a message (sent by `flush`).
    pub fn send<T: serde::Serialize>(&mut self, msg: &T) {
        if let Ok(b) = serde_json::to_vec(msg) {
            self.frame(0, &b);
        }
    }

    /// Queues an already encoded JSON message (one received, to pass on).
    pub fn send_json(&mut self, body: &[u8]) {
        self.frame(0, body);
    }

    pub fn send_bytes(&mut self, body: &[u8]) {
        self.frame(1, body);
    }

    /// Passes on a frame as it came.
    pub fn send_frame(&mut self, f: &Frame) {
        match f {
            Frame::Json(b) => self.frame(0, b),
            Frame::Bytes(b) => self.frame(1, b),
        }
    }

    /// Bytes still waiting to go out.
    pub fn backlog(&self) -> usize {
        match &self.way {
            Way::Sock(s) => s.backlog(),
            Way::Pipe(p) => p.sent.load(Ordering::Relaxed),
        }
    }

    /// Sends what the socket takes now; the rest waits for the next call.
    pub fn flush(&mut self) {
        if let Way::Sock(s) = &mut self.way {
            if !self.closed {
                s.flush();
                self.closed |= s.closed;
            }
        }
    }

    /// Every whole frame that has arrived.
    pub fn recv(&mut self) -> Vec<Frame> {
        if self.closed {
            return Vec::new();
        }
        match &mut self.way {
            Way::Sock(s) => {
                let f = s.recv();
                self.closed |= s.closed;
                f
            }
            Way::Pipe(p) => {
                let mut out = Vec::new();
                loop {
                    match p.rx.try_recv() {
                        Ok(f) => {
                            let n = match &f {
                                Frame::Json(b) | Frame::Bytes(b) => b.len(),
                            };
                            p.took.fetch_sub(
                                n.min(p.took.load(Ordering::Relaxed)),
                                Ordering::Relaxed,
                            );
                            out.push(f);
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            self.closed = true;
                            break;
                        }
                    }
                }
                out
            }
        }
    }
}

/// Connects a game to its host in the background; poll the receiver each frame. A game in a
/// browser connects with a WebSocket: `address` is a host's address (then ws://address:port),
/// or a whole ws:// or wss:// address (a host reached through a tunnel with its own address,
/// which a page on https, like itch.io's, needs).
pub fn connect_game(address: &str, port: u16) -> Receiver<Result<Conn, String>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (tx, rx) = channel();
        let inner = connect(address, port);
        let _ = std::thread::Builder::new().name("connect".into()).spawn(move || {
            let r = inner.recv().unwrap_or_else(|_| Err("couldn't connect".into())).and_then(|s| Conn::new(s).map_err(|e| e.to_string()));
            let _ = tx.send(r);
        });
        rx
    }
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{closure::Closure, JsCast};
        let (tx, rx) = channel();
        let a = address.trim();
        let url = if a.starts_with("ws://") || a.starts_with("wss://") { a.to_string() } else if a.contains(':') && !a.starts_with('[') { format!("ws://[{}]:{}", a, port) } else { format!("ws://{}:{}", if a.is_empty() { "localhost" } else { a }, port) };
        let ws = match web_sys::WebSocket::new(&url) {
            Ok(ws) => ws,
            Err(e) => {
                let _ = tx.send(Err(format!("can't connect to {}: {:?}", url, e)));
                return rx;
            }
        };
        ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
        let inner = std::rc::Rc::new(WsInner { ws, data: Default::default(), closed: Default::default(), _handlers: Default::default() });
        let tx = std::rc::Rc::new(std::cell::RefCell::new(Some(tx)));
        let (i1, t1) = (std::rc::Rc::downgrade(&inner), tx.clone());
        let open = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            if let (Some(inner), Some(tx)) = (i1.upgrade(), t1.borrow_mut().take()) {
                let _ = tx.send(Ok(Conn::of(Way::Sock(Sock { inner, inbuf: Vec::new(), in_pos: 0, closed: false }))));
            }
        });
        let i2 = std::rc::Rc::downgrade(&inner);
        let message = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            let Some(inner) = i2.upgrade() else { return };
            if let Some(m) = e.dyn_ref::<web_sys::MessageEvent>() {
                if let Ok(buf) = m.data().dyn_into::<js_sys::ArrayBuffer>() {
                    inner.data.borrow_mut().extend_from_slice(&js_sys::Uint8Array::new(&buf).to_vec());
                }
            }
        });
        let (i3, t3, u3) = (std::rc::Rc::downgrade(&inner), tx.clone(), url.clone());
        let close = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            if let Some(inner) = i3.upgrade() {
                inner.closed.set(true);
            }
            if let Some(tx) = t3.borrow_mut().take() {
                let _ = tx.send(Err(format!("can't reach {} (a page on https can only reach wss:// addresses)", u3)));
            }
        });
        inner.ws.set_onopen(Some(open.as_ref().unchecked_ref()));
        inner.ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        inner.ws.set_onclose(Some(close.as_ref().unchecked_ref()));
        inner._handlers.borrow_mut().extend([open, message, close]);
        // Kept alive by its handlers until it opens (then by the Conn) or fails.
        std::mem::forget(inner.clone());
        rx
    }
}

/// Connects in the background (it can take a few seconds); poll the receiver each frame.
pub fn connect(address: &str, port: u16) -> Receiver<Result<TcpStream, String>> {
    let (tx, rx) = channel();
    let address = address.trim().to_string();
    // (Where there are no threads, a browser, the receiver just never hears back.)
    let _ = std::thread::Builder::new().name("connect".into()).spawn(move || {
        let r = (|| {
            let mut addrs: Vec<_> = (address.as_str(), port).to_socket_addrs().map_err(|e| format!("can't find {}: {}", address, e))?.collect();
            // IPv4 first: a host listens there (on Windows "localhost" is IPv6 first, and a
            // refused IPv6 try takes seconds).
            addrs.sort_by_key(|a| !a.is_ipv4());
            let mut last = format!("can't find {}", address);
            for a in addrs {
                match TcpStream::connect_timeout(&a, Duration::from_secs(6)) {
                    Ok(s) => return Ok(s),
                    Err(e) => last = format!("can't reach {}:{} ({})", address, port, e),
                }
            }
            Err(last)
        })();
        let _ = tx.send(r);
    });
    rx
}

/// Splits "host:port" (or just "host", using `default_port`).
pub fn split_address(s: &str, default_port: u16) -> (String, u16) {
    let s = s.trim();
    if let Some((h, p)) = s.rsplit_once(':') {
        if !h.contains(':') || h.starts_with('[') {
            if let Ok(p) = p.parse() {
                return (h.trim_matches(|c| c == '[' || c == ']').to_string(), p);
            }
        }
    }
    (if s.is_empty() { "localhost".to_string() } else { s.to_string() }, default_port)
}

/// This computer's best address for others to join: a ZeroTier (or Tailscale, Hamachi)
/// address when there is one, since that's what friends elsewhere use, otherwise the local
/// network one.
pub fn local_ip() -> Option<String> {
    addresses().into_iter().next().map(|(ip, _)| ip)
}

/// Every address others could join this computer at, with what network it's on, best first:
/// ZeroTier, Tailscale, Hamachi, the local network, then anything else.
pub fn addresses() -> Vec<(String, &'static str)> {
    let mut out: Vec<(u8, String, &'static str)> = Vec::new();
    #[cfg(target_arch = "wasm32")]
    let found: Vec<(String, std::net::IpAddr)> = Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    let found: Vec<(String, std::net::IpAddr)> = if_addrs::get_if_addrs().unwrap_or_default().into_iter().map(|i| (i.name.clone(), i.ip())).collect();
    for (iname, ip) in found {
        let std::net::IpAddr::V4(ip) = ip else { continue };
        if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
            continue;
        }
        let name = iname.to_lowercase();
        let o = ip.octets();
        let (rank, label) = if name.contains("zerotier") || name.starts_with("zt") {
            (0, "ZeroTier")
        } else if name.contains("tailscale") || (o[0] == 100 && (64..128).contains(&o[1])) {
            (1, "Tailscale")
        } else if name.contains("hamachi") || o[0] == 25 {
            (2, "Hamachi")
        } else if name.contains("vethernet") || name.contains("docker") || name.contains("virtualbox") || name.contains("vmware") || name.starts_with("br-") || name.starts_with("veth") {
            // Virtual machines' and containers' own networks: no friend is on those.
            continue;
        } else if ip.is_private() {
            (3, "LAN")
        } else {
            (4, "Internet")
        };
        out.push((rank, ip.to_string(), label));
    }
    out.sort();
    out.dedup_by(|a, b| a.1 == b.1);
    out.into_iter().map(|(_, ip, l)| (ip, l)).collect()
}

/// Called when something arrives (to wake a window that only redraws when there's news).
pub type Waker = std::sync::Arc<dyn Fn() + Send + Sync>;

/// A connection read and written by two threads of its own that sleep until there's something
/// to do, so an idle connection costs nothing: for the editor, which doesn't run every frame.
/// Same use as `Conn`.
pub struct Link {
    tx: std::sync::mpsc::Sender<Vec<u8>>,
    rx: Receiver<Frame>,
    queued: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// The reader is done: nothing more can arrive.
    dead: std::sync::Arc<AtomicBool>,
    /// Closed from this side.
    closed: bool,
    /// A direct connection's socket (None: through a relay).
    stream: Option<TcpStream>,
    /// Through a relay: who's at the other end (as the relay saw them), and how to hang up.
    peer: Option<std::net::IpAddr>,
    hang_up: Option<Box<dyn Fn() + Send>>,
}

/// What a link over something else (a relay) is made of: frames go out on `out` (already
/// framed bytes, `queued` counting them until they've gone), and come in on `frames`; `dead`
/// is set when nothing more can come.
pub struct LinkParts {
    pub out: std::sync::mpsc::Sender<Vec<u8>>,
    pub frames: Receiver<Frame>,
    pub queued: std::sync::Arc<AtomicUsize>,
    pub dead: std::sync::Arc<AtomicBool>,
    pub peer: Option<std::net::IpAddr>,
    pub hang_up: Box<dyn Fn() + Send>,
}

/// Turns a byte stream back into frames (as they arrive, in pieces of any size).
#[derive(Default)]
pub struct Framer {
    buf: Vec<u8>,
}

impl Framer {
    /// Takes bytes in; gives the frames now complete. None: the stream is broken (a bad length).
    pub fn push(&mut self, bytes: &[u8]) -> Option<Vec<Frame>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0;
        while self.buf.len() - at >= 4 {
            let len = u32::from_le_bytes([self.buf[at], self.buf[at + 1], self.buf[at + 2], self.buf[at + 3]]) as usize;
            if len == 0 || len > MAX_FRAME {
                return None;
            }
            if self.buf.len() - at - 4 < len {
                break;
            }
            let kind = self.buf[at + 4];
            let body = self.buf[at + 5..at + 4 + len].to_vec();
            out.push(if kind == 1 { Frame::Bytes(body) } else { Frame::Json(body) });
            at += 4 + len;
        }
        self.buf.drain(..at);
        Some(out)
    }
}

use std::sync::atomic::AtomicBool;

impl Link {
    pub fn new(stream: TcpStream, wake: Waker) -> std::io::Result<Link> {
        stream.set_nonblocking(false)?;
        let _ = stream.set_nodelay(true);
        let (tx, wrx) = channel::<Vec<u8>>();
        let (ftx, rx) = channel::<Frame>();
        let queued = std::sync::Arc::new(AtomicUsize::new(0));
        let dead = std::sync::Arc::new(AtomicBool::new(false));
        // Writer: sends what's queued, in order.
        {
            let mut s = stream.try_clone()?;
            let (queued, dead) = (queued.clone(), dead.clone());
            std::thread::Builder::new().name("link-out".into()).spawn(move || {
                let mut broken = false;
                while let Ok(b) = wrx.recv() {
                    let n = b.len();
                    queued.fetch_sub(n, Ordering::Relaxed);
                    // A failed write ends sending; the reader notices the connection is gone
                    // after taking in whatever had arrived (a last message isn't lost).
                    if !broken && s.write_all(&b).is_err() {
                        broken = true;
                    }
                }
                if !broken {
                    let _ = s.shutdown(std::net::Shutdown::Write);
                }
                // Give the other end a moment to take it all in and close; then close fully, so
                // the reader stops waiting even if the other end never does.
                for _ in 0..40 {
                    if dead.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = s.shutdown(std::net::Shutdown::Both);
            })?;
        }
        // Reader: whole frames, then a wake-up.
        {
            let mut s = stream.try_clone()?;
            let dead = dead.clone();
            std::thread::Builder::new().name("link-in".into()).spawn(move || {
                let mut head = [0u8; 4];
                loop {
                    if s.read_exact(&mut head).is_err() {
                        break;
                    }
                    let len = u32::from_le_bytes(head) as usize;
                    if len == 0 || len > MAX_FRAME {
                        break;
                    }
                    let mut kind = [0u8; 1];
                    if s.read_exact(&mut kind).is_err() {
                        break;
                    }
                    // Memory grows with what actually arrives (a length alone reserves little).
                    let mut body = Vec::with_capacity((len - 1).min(1 << 20));
                    if (&mut s).take(len as u64 - 1).read_to_end(&mut body).map_or(true, |n| n != len - 1) {
                        break;
                    }
                    let kind = kind[0];
                    let f = if kind == 1 { Frame::Bytes(body) } else { Frame::Json(body) };
                    if ftx.send(f).is_err() {
                        break;
                    }
                    wake();
                }
                dead.store(true, Ordering::Relaxed);
                wake();
            })?;
        }
        Ok(Link { tx, rx, queued, dead, closed: false, stream: Some(stream), peer: None, hang_up: None })
    }

    /// A link over something else (a relay).
    pub fn from_parts(p: LinkParts) -> Link {
        Link { tx: p.out, rx: p.frames, queued: p.queued, dead: p.dead, closed: false, stream: None, peer: p.peer, hang_up: Some(p.hang_up) }
    }

    fn frame(&mut self, kind: u8, body: &[u8]) {
        if self.is_closed() {
            return;
        }
        if self.backlog() + body.len() > MAX_LINK_BACKLOG {
            self.close();
            return;
        }
        let mut b = Vec::with_capacity(body.len() + 5);
        b.extend_from_slice(&((body.len() + 1) as u32).to_le_bytes());
        b.push(kind);
        b.extend_from_slice(body);
        self.queued.fetch_add(b.len(), Ordering::Relaxed);
        if self.tx.send(b).is_err() {
            self.close();
        }
    }

    pub fn send<T: serde::Serialize>(&mut self, msg: &T) {
        if let Ok(b) = serde_json::to_vec(msg) {
            self.frame(0, &b);
        }
    }

    pub fn send_json(&mut self, body: &[u8]) {
        self.frame(0, body);
    }

    pub fn send_bytes(&mut self, body: &[u8]) {
        self.frame(1, body);
    }

    /// Bytes still waiting to go out.
    pub fn backlog(&self) -> usize {
        self.queued.load(Ordering::Relaxed)
    }

    /// Nothing to do: the writer thread sends as soon as something is queued.
    pub fn flush(&mut self) {}

    /// The other end's address.
    pub fn peer_ip(&self) -> Option<std::net::IpAddr> {
        match &self.stream {
            Some(s) => s.peer_addr().ok().map(|a| a.ip()),
            None => self.peer,
        }
    }

    /// Every frame that has arrived.
    pub fn recv(&mut self) -> Vec<Frame> {
        self.rx.try_iter().collect()
    }

    pub fn is_closed(&self) -> bool {
        self.closed || self.dead.load(Ordering::Relaxed)
    }

    /// Ends the connection once what's queued has gone.
    pub fn close_after_sending(&mut self) {
        let (tx, _) = channel();
        // Dropping the sender lets the writer finish the queue, then shut the socket.
        drop(std::mem::replace(&mut self.tx, tx));
        self.closed = true;
    }

    pub fn close(&mut self) {
        self.closed = true;
        if let Some(s) = &self.stream {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        if let Some(h) = &self.hang_up {
            h();
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // The writer sends what's left, then closes; the reader ends when the socket does.
        let (tx, _) = channel();
        drop(std::mem::replace(&mut self.tx, tx));
    }
}

/// Accepts connections on a thread of its own (waking the window for each). Dropping it stops
/// listening and frees the port.
pub struct Listener {
    pub rx: Receiver<TcpStream>,
    port: u16,
    stop: std::sync::Arc<AtomicBool>,
}

impl Listener {
    pub fn new(l: std::net::TcpListener, wake: Waker) -> std::io::Result<Listener> {
        let (tx, rx) = channel();
        l.set_nonblocking(false)?;
        let port = l.local_addr()?.port();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        std::thread::Builder::new().name("listen".into()).spawn(move || {
            for s in l.incoming() {
                if stop2.load(Ordering::Relaxed) {
                    break;
                }
                match s {
                    Ok(s) => {
                        if tx.send(s).is_err() {
                            break;
                        }
                        wake();
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })?;
        Ok(Listener { rx, port, stop })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // Wake the waiting accept with a connection of our own, so the thread ends.
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_are_real_and_labelled() {
        for (ip, label) in super::addresses() {
            let ip: std::net::Ipv4Addr = ip.parse().unwrap();
            assert!(!ip.is_loopback() && !ip.is_link_local(), "{}", ip);
            assert!(["ZeroTier", "Tailscale", "Hamachi", "LAN", "Internet"].contains(&label));
        }
        assert_eq!(super::split_address("10.147.17.5:7778", 1), ("10.147.17.5".to_string(), 7778));
        assert_eq!(super::split_address("10.147.17.5", 7778), ("10.147.17.5".to_string(), 7778));
    }

    /// A host takes a browser's WebSocket (as a browser sends it: a handshake, then masked
    /// frames) and another GEX game's plain connection alike.
    #[test]
    fn hosts_take_websockets_and_plain_connections() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let mut browser = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (s, _) = l.accept().unwrap();
        let mut host = super::Conn::accepted(s).unwrap();
        // The example key and answer from RFC 6455.
        browser.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n").unwrap();
        // A frame of ours inside a masked WebSocket frame, sent in two parts.
        let body = br#"{"t":"Hello"}"#;
        let mut ours = ((body.len() + 1) as u32).to_le_bytes().to_vec();
        ours.push(0);
        ours.extend_from_slice(body);
        let mask = [1u8, 2, 3, 4];
        let mut ws = vec![0x82, 0x80 | ours.len() as u8];
        ws.extend_from_slice(&mask);
        ws.extend(ours.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
        browser.write_all(&ws[..5]).unwrap();
        let mut got = Vec::new();
        for _ in 0..50 {
            got.extend(host.recv());
            host.flush();
            std::thread::sleep(std::time::Duration::from_millis(10));
            if host.is_browser() {
                break;
            }
        }
        browser.write_all(&ws[5..]).unwrap();
        for _ in 0..50 {
            got.extend(host.recv());
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(host.is_browser());
        assert!(matches!(&got[..], [super::Frame::Json(b)] if b == body), "{} frames", got.len());
        // The host's answer: the handshake, then a frame of ours in an unmasked binary frame.
        host.send_bytes(b"hi");
        host.flush();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut buf = vec![0u8; 4096];
        let n = browser.read(&mut buf).unwrap();
        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
        assert!(text.starts_with("HTTP/1.1 101") && text.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{}", text);
        let mut rest = buf[text.find("\r\n\r\n").unwrap() + 4..n].to_vec();
        while rest.len() < 9 {
            let n = browser.read(&mut buf).unwrap();
            rest.extend_from_slice(&buf[..n]);
        }
        assert_eq!(&rest[..2], &[0x82, 7]);
        assert_eq!(&rest[2..9], &[3, 0, 0, 0, 1, b'h', b'i']);
        // Another GEX game: plain frames.
        let mut game = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (s, _) = l.accept().unwrap();
        let mut host2 = super::Conn::accepted(s).unwrap();
        game.write_all(&ours).unwrap();
        let mut got = Vec::new();
        for _ in 0..50 {
            got.extend(host2.recv());
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!host2.is_browser() && got.len() == 1);
    }
}
