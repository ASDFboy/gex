//! An object's properties: a map from name to value, kept in name order (as the BTreeMap it
//! replaces was: files, `self` and the inspector list them that way), made for being read many
//! times a frame.
//!
//! - Looking a name up compares 8-byte number prefixes of the names (in the same order as the
//!   names themselves), so most steps of the search don't touch text at all.
//! - `ver` changes with every change (a number never used before, from one counter for all
//!   maps), so something that worked out what it needed from an object's properties can tell
//!   cheaply that they're still the same: two maps with the same `ver` hold the same things.

use crate::variant::Variant;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_VER: AtomicU64 = AtomicU64::new(1);

fn fresh() -> u64 {
    NEXT_VER.fetch_add(1, Ordering::Relaxed)
}

/// The first 8 bytes of a name as a number, highest byte first (zero after the end): ordered
/// like the names, except names alike in their first 8 bytes compare equal.
#[inline]
fn bit(p: u64) -> u64 {
    1 << (p.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58)
}

#[inline]
fn prefix(k: &str) -> u64 {
    let b = k.as_bytes();
    let mut a = [0u8; 8];
    let n = b.len().min(8);
    a[..n].copy_from_slice(&b[..n]);
    u64::from_be_bytes(a)
}

/// The very same value, down to the bits (0 and -0 differ): putting it again changes nothing.
fn identical(a: &Variant, b: &Variant) -> bool {
    match (a, b) {
        (Variant::Num(x), Variant::Num(y)) => x.to_bits() == y.to_bits(),
        (Variant::Bool(x), Variant::Bool(y)) => x == y,
        (Variant::Text(x), Variant::Text(y)) | (Variant::Res(x), Variant::Res(y)) => x == y,
        (Variant::Null, Variant::Null) => true,
        (Variant::Color(x), Variant::Color(y)) => x.iter().zip(y).all(|(x, y)| x.to_bits() == y.to_bits()),
        _ => false,
    }
}

/// What `Props::derived` gives: the kept one, or one just made.
pub enum Derived<'a, T> {
    Kept(&'a T),
    Made(T),
}

impl<T> std::ops::Deref for Derived<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        match self {
            Derived::Kept(t) => t,
            Derived::Made(t) => t,
        }
    }
}

#[derive(Clone, Default)]
pub struct Props {
    entries: Vec<(String, Variant)>,
    pre: Vec<u64>,
    /// One bit per prefix ever put in (a removed one's may stay): a name whose bit is clear
    /// isn't here, found out without a search (most "has it got X?" asks are a no).
    seen: u64,
    ver: u64,
    /// Like `ver`, for the names alone: equal means the same names in the same places.
    kver: u64,
    /// Something worked out from these properties (what drawing needs, say), kept until they
    /// change.
    derived: std::sync::OnceLock<std::sync::Arc<dyn std::any::Any + Send + Sync>>,
}

impl PartialEq for Props {
    fn eq(&self, o: &Self) -> bool {
        self.entries == o.entries
    }
}

impl std::fmt::Debug for Props {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.entries.iter().map(|(k, v)| (k, v))).finish()
    }
}

impl Props {
    pub fn new() -> Self {
        Self::default()
    }

    /// Changes when a name is added or taken away: while it's the same, each name stays at
    /// the place `place` gave (for reading the value with `at`).
    #[inline]
    pub fn names_ver(&self) -> u64 {
        self.kver
    }

    /// Where `k` is (see `names_ver`).
    pub fn place(&self, k: &str) -> Option<usize> {
        self.find(k).ok()
    }

    /// The value at a place `place` gave, while `names_ver` is the same.
    #[inline]
    pub fn at(&self, i: usize) -> &Variant {
        &self.entries[i].1
    }

    /// Changes with every change; equal versions mean equal contents.
    #[inline]
    pub fn ver(&self) -> u64 {
        self.ver
    }

    /// Something changes: a new version, and nothing worked out from the old one.
    #[inline]
    fn touch(&mut self) {
        self.ver = fresh();
        self.derived = std::sync::OnceLock::new();
    }

    /// `make(self)`, kept with these properties until they change (one kind of thing at a time:
    /// asking for another works it out without keeping it).
    pub fn derived<T: std::any::Any + Send + Sync>(&self, make: impl Fn(&Props) -> T) -> Derived<'_, T> {
        let kept = self.derived.get_or_init(|| std::sync::Arc::new(make(self)));
        match (**kept).downcast_ref::<T>() {
            Some(t) => Derived::Kept(t),
            None => Derived::Made(make(self)),
        }
    }

    #[inline]
    fn find(&self, k: &str) -> Result<usize, usize> {
        let p = prefix(k);
        if self.seen & bit(p) == 0 {
            return Err(self.pre.partition_point(|q| *q < p));
        }
        let (mut lo, mut hi) = (0, self.pre.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let o = match self.pre[mid].cmp(&p) {
                // The same first 8 bytes: names that short are told apart by their length
                // alone (no call to compare text); longer ones by the rest of the text.
                std::cmp::Ordering::Equal => {
                    let e = self.entries[mid].0.as_bytes();
                    let kb = k.as_bytes();
                    if e.len() <= 8 || kb.len() <= 8 {
                        e.len().cmp(&kb.len())
                    } else {
                        e[8..].cmp(&kb[8..])
                    }
                }
                o => o,
            };
            match o {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Ok(mid),
            }
        }
        Err(lo)
    }

    #[inline]
    pub fn get(&self, k: &str) -> Option<&Variant> {
        if self.seen & bit(prefix(k)) == 0 {
            return None;
        }
        self.find(k).ok().map(|i| &self.entries[i].1)
    }

    pub fn get_mut(&mut self, k: &str) -> Option<&mut Variant> {
        let i = self.find(k).ok()?;
        self.touch();
        Some(&mut self.entries[i].1)
    }

    #[inline]
    pub fn contains_key(&self, k: &str) -> bool {
        self.seen & bit(prefix(k)) != 0 && self.find(k).is_ok()
    }

    pub fn insert(&mut self, k: String, v: Variant) -> Option<Variant> {
        match self.find(&k) {
            // The same value again (the engine puts some every frame): nothing changes.
            Ok(i) if identical(&self.entries[i].1, &v) => Some(v),
            Ok(i) => {
                self.touch();
                Some(std::mem::replace(&mut self.entries[i].1, v))
            }
            Err(i) => {
                self.touch();
                self.kver = fresh();
                self.pre.insert(i, prefix(&k));
                self.seen |= bit(prefix(&k));
                self.entries.insert(i, (k, v));
                None
            }
        }
    }

    pub fn remove(&mut self, k: &str) -> Option<Variant> {
        let i = self.find(k).ok()?;
        self.touch();
        self.kver = fresh();
        self.pre.remove(i);
        Some(self.entries.remove(i).1)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> Iter<'_> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = (&String, &mut Variant)> + ExactSizeIterator {
        self.touch();
        self.entries.iter_mut().map(|(k, v)| (&*k, v))
    }

    pub fn keys(&self) -> Keys<'_> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> Values<'_> {
        self.entries.iter().map(|(_, v)| v)
    }

    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Variant> + ExactSizeIterator {
        self.touch();
        self.entries.iter_mut().map(|(_, v)| v)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String, &mut Variant) -> bool) {
        self.touch();
        self.kver = fresh();
        let mut i = 0;
        let pre = &mut self.pre;
        self.entries.retain_mut(|(k, v)| {
            let k2 = keep(k, v);
            if !k2 {
                pre.remove(i);
            } else {
                i += 1;
            }
            k2
        });
    }

    pub fn clear(&mut self) {
        self.touch();
        self.kver = fresh();
        self.entries.clear();
        self.pre.clear();
    }

    /// As `Object::prop`, `num`, `text`, `color`.
    pub fn num(&self, k: &str, default: f64) -> f64 {
        self.get(k).and_then(Variant::as_f64).unwrap_or(default)
    }
    pub fn text(&self, k: &str) -> &str {
        self.get(k).and_then(Variant::as_str).unwrap_or("")
    }
    pub fn color(&self, k: &str) -> [f32; 4] {
        self.get(k).map(Variant::as_color).unwrap_or([1.0; 4])
    }

    pub fn entry(&mut self, k: String) -> Entry<'_> {
        Entry { map: self, key: k }
    }
}

pub type Iter<'a> = std::iter::Map<std::slice::Iter<'a, (String, Variant)>, fn(&'a (String, Variant)) -> (&'a String, &'a Variant)>;
pub type Keys<'a> = std::iter::Map<std::slice::Iter<'a, (String, Variant)>, fn(&'a (String, Variant)) -> &'a String>;
pub type Values<'a> = std::iter::Map<std::slice::Iter<'a, (String, Variant)>, fn(&'a (String, Variant)) -> &'a Variant>;

/// `entry(k).or_insert(v)`, as on a BTreeMap.
pub struct Entry<'a> {
    map: &'a mut Props,
    key: String,
}

impl<'a> Entry<'a> {
    pub fn or_insert(self, v: Variant) -> &'a mut Variant {
        self.or_insert_with(|| v)
    }
    pub fn or_insert_with(self, f: impl FnOnce() -> Variant) -> &'a mut Variant {
        let m = self.map;
        m.touch();
        let i = match m.find(&self.key) {
            Ok(i) => i,
            Err(i) => {
                m.kver = fresh();
                m.pre.insert(i, prefix(&self.key));
                m.seen |= bit(prefix(&self.key));
                m.entries.insert(i, (self.key, f()));
                i
            }
        };
        &mut m.entries[i].1
    }
}

impl std::ops::Index<&str> for Props {
    type Output = Variant;
    fn index(&self, k: &str) -> &Variant {
        self.get(k).expect("no such property")
    }
}

impl std::ops::Index<&String> for Props {
    type Output = Variant;
    fn index(&self, k: &String) -> &Variant {
        self.get(k).expect("no such property")
    }
}

impl FromIterator<(String, Variant)> for Props {
    fn from_iter<I: IntoIterator<Item = (String, Variant)>>(it: I) -> Self {
        let mut p = Props::new();
        p.extend(it);
        p
    }
}

impl Extend<(String, Variant)> for Props {
    fn extend<I: IntoIterator<Item = (String, Variant)>>(&mut self, it: I) {
        for (k, v) in it {
            self.insert(k, v);
        }
    }
}

impl<'a> IntoIterator for &'a Props {
    type Item = (&'a String, &'a Variant);
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for Props {
    type Item = (String, Variant);
    type IntoIter = std::vec::IntoIter<(String, Variant)>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl From<std::collections::BTreeMap<String, Variant>> for Props {
    fn from(m: std::collections::BTreeMap<String, Variant>) -> Self {
        // Already in order.
        let pre: Vec<u64> = m.keys().map(|k| prefix(k)).collect();
        let seen = pre.iter().fold(0, |s, p| s | bit(*p));
        Props { entries: m.into_iter().collect(), pre, seen, ver: fresh(), kver: fresh(), derived: Default::default() }
    }
}

impl From<Props> for std::collections::BTreeMap<String, Variant> {
    fn from(p: Props) -> Self {
        p.entries.into_iter().collect()
    }
}

impl serde::Serialize for Props {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.entries.iter().map(|(k, v)| (k, v)))
    }
}

impl<'de> serde::Deserialize<'de> for Props {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        std::collections::BTreeMap::<String, Variant>::deserialize(d).map(Props::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Props behaves as the BTreeMap it replaced: same answers, same order, same files.
    #[test]
    fn props_match_a_btreemap() {
        let names = ["", "a", "a\0", "a\0x", "ab", "abcdefgh", "abcdefghi", "abcdefgh\0", "abcdefgg", "width", "height", "x", "texture", "z", "ÿ", "abcdefghij", "color_end", "color"];
        let mut p = Props::new();
        let mut b = BTreeMap::new();
        let mut seed = 7u64;
        for step in 0..4000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let k = names[(seed >> 33) as usize % names.len()].to_string();
            let v = Variant::Num(step as f64);
            match (seed >> 20) % 4 {
                0 | 1 => assert_eq!(p.insert(k.clone(), v.clone()), b.insert(k, v)),
                2 => assert_eq!(p.remove(&k), b.remove(&k)),
                _ => assert_eq!(p.entry(k.clone()).or_insert(v.clone()).clone(), b.entry(k).or_insert(v).clone()),
            }
            for n in names {
                assert_eq!(p.get(n), b.get(n), "{:?}", n);
            }
            assert!(p.iter().eq(b.iter()));
        }
        let before = p.ver();
        p.retain(|k, _| k.len() % 2 == 0);
        b.retain(|k, _| k.len() % 2 == 0);
        assert!(p.iter().eq(b.iter()));
        assert_ne!(p.ver(), before);
        for n in names {
            assert_eq!(p.get(n), b.get(n));
        }
        assert_eq!(ron::to_string(&p).unwrap(), ron::to_string(&b).unwrap());
        let back: Props = ron::from_str(&ron::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, p);
        let c = p.clone();
        assert_eq!(c.ver(), p.ver());
    }

    #[test]
    fn places_hold_while_the_names_stay() {
        let mut p = Props::new();
        p.insert("width".into(), Variant::Num(1.0));
        p.insert("vx".into(), Variant::Num(0.0));
        let (kv, w) = (p.names_ver(), p.place("width").unwrap());
        p.insert("vx".into(), Variant::Num(5.0));
        *p.get_mut("width").unwrap() = Variant::Num(2.0);
        assert_eq!(p.names_ver(), kv, "values changed, not names");
        assert_eq!(p.at(w), &Variant::Num(2.0));
        p.insert("a".into(), Variant::Null);
        assert_ne!(p.names_ver(), kv, "a name added");
        let kv = p.names_ver();
        p.remove("a");
        assert_ne!(p.names_ver(), kv, "a name taken away");
        assert_eq!(p.clone().names_ver(), p.names_ver());
    }
}
