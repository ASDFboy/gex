//! Working together: scripts kept in step letter by letter, and whole files.

use super::*;

// ------------------------------------------------------------------ scripts, letter by letter

/// Replace the characters from s to e (character indices) with t.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Op {
    pub(crate) s: u32,
    pub(crate) e: u32,
    pub(crate) t: String,
}

pub(crate) fn char_len(s: &str) -> u32 {
    s.chars().count() as u32
}

pub(crate) fn byte_at(s: &str, c: u32) -> usize {
    s.char_indices().nth(c as usize).map(|(b, _)| b).unwrap_or(s.len())
}

pub(crate) fn apply_op(text: &mut String, op: &Op) {
    let n = char_len(text);
    let (s, e) = (op.s.min(n), op.e.min(n).max(op.s.min(n)));
    let (bs, be) = (byte_at(text, s), byte_at(text, e));
    text.replace_range(bs..be, &op.t);
}

/// The one replacement that turns `a` into `b` (what's between their common start and end).
pub(crate) fn text_diff(a: &str, b: &str) -> Option<Op> {
    if a == b {
        return None;
    }
    let (ac, bc): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let pre = ac.iter().zip(&bc).take_while(|(x, y)| x == y).count();
    let max_suf = ac.len().min(bc.len()) - pre;
    let suf = ac.iter().rev().zip(bc.iter().rev()).take(max_suf).take_while(|(x, y)| x == y).count();
    Some(Op { s: pre as u32, e: (ac.len() - suf) as u32, t: bc[pre..bc.len() - suf].iter().collect() })
}

/// `a` moved past `b` (both made on the same text): what `a` becomes after `b` is applied.
/// Edits apart shift past each other; at the same spot `a_first` decides whose insert comes
/// first. Edits that overlap become one: everything either removed goes, and both texts stay,
/// the first one's first (the same result on both sides, whichever lands first).
pub(crate) fn xf(a: &Op, b: &Op, a_first: bool) -> Op {
    let blen = char_len(&b.t);
    let delta = blen as i64 - (b.e as i64 - b.s as i64);
    let shift = |x: u32| (x as i64 + delta).max(0) as u32;
    let (a_ins, b_ins) = (a.s == a.e, b.s == b.e);
    let overlap = match (a_ins, b_ins) {
        (true, true) => false,
        (true, false) => b.s < a.s && a.s < b.e,
        (false, true) => a.s < b.s && b.s < a.e,
        (false, false) => a.s < b.e && b.s < a.e,
    };
    if overlap {
        let (us, ue) = (a.s.min(b.s), a.e.max(b.e));
        let t = if a_first { format!("{}{}", a.t, b.t) } else { format!("{}{}", b.t, a.t) };
        return Op { s: us, e: shift(ue), t };
    }
    let start = |x: u32| -> u32 {
        if x < b.s {
            x
        } else if x == b.s {
            // At the spot b inserts: an insert of a's goes before it only when a is first; the
            // rest of a's range starts after it. At the start of b's range: before it.
            if b_ins && (!a_ins || !a_first) {
                x + blen
            } else {
                x
            }
        } else {
            shift(x)
        }
    };
    let s = start(a.s);
    let e = if a_ins {
        s
    } else if a.e <= b.s {
        a.e
    } else {
        shift(a.e)
    };
    Op { s, e: e.max(s), t: a.t.clone() }
}

/// Where a text cursor goes when an edit lands.
pub(crate) fn shift_caret(c: u32, op: &Op) -> u32 {
    if c <= op.s {
        c
    } else if c >= op.e {
        (c as i64 + char_len(&op.t) as i64 - (op.e as i64 - op.s as i64)).max(0) as u32
    } else {
        op.s + char_len(&op.t)
    }
}

pub(crate) struct Doc {
    pub(crate) rev: u64,
    /// Hosting: the shared text. Joined: the host's text plus the edit on its way.
    pub(crate) text: String,
    /// Hosting: recent edits, to move late ones past.
    pub(crate) log: VecDeque<(u64, Op)>,
    /// Joined: an edit sent and not yet passed back.
    pub(crate) inflight: Option<Op>,
    pub(crate) ready: bool,
}

impl Doc {
    pub(crate) fn new(text: String, ready: bool) -> Doc {
        Doc { rev: 0, text, log: VecDeque::new(), inflight: None, ready }
    }
}

// ------------------------------------------------------------------ files

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FileInfo {
    pub(crate) len: u64,
    pub(crate) modified: u128,
    pub(crate) hash: u64,
}

pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

pub(crate) fn modified(m: &gex_core::disk::Metadata) -> u128 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
}

/// Every shared file in the project: (path with '/', length, modified). Hidden folders (the
/// editor's own .gex) and build output stay on each computer.
pub(crate) fn walk(dir: &Path) -> Vec<(String, u64, u128)> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, rel)) = stack.pop() {
        let Ok(rd) = gex_core::disk::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "target" || name.ends_with(".part") {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let r = if rel.is_empty() { name.clone() } else { format!("{}/{}", rel, name) };
            if m.is_dir() {
                stack.push((e.path(), r));
            } else if m.is_file() && m.len() <= MAX_FILE {
                out.push((r, m.len(), modified(&m)));
            }
        }
    }
    out
}

/// A path someone sent, made safe: inside the project, no "..", no drive letters, nothing hidden.
pub(crate) fn safe_path(dir: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.len() > 1024 || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return None;
    }
    let mut p = dir.to_path_buf();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." || part.starts_with('.') {
            return None;
        }
        p.push(part);
    }
    Some(p)
}

/// A res:// path someone sent that stays inside the project.
pub(crate) fn safe_res(res: &str) -> bool {
    res.strip_prefix("res://").is_some_and(|r| safe_path(Path::new("/"), r).is_some())
}
