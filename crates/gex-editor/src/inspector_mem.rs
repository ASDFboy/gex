//! What the Properties panel remembers for each object (and each instance): which sections
//! are folded and where it was scrolled. Kept in the project's .gex/inspector.ron, so it
//! lasts across tabs, closing the project and restarting GEX.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ObjMem {
    /// Sections folded (everything else is open).
    pub closed: BTreeSet<String>,
    pub scroll: f32,
}

#[derive(Default)]
pub struct Mem {
    dir: Option<PathBuf>,
    map: BTreeMap<String, ObjMem>,
    dirty: Option<f64>,
    /// The object whose properties showed last frame (to put its scroll back when another
    /// one, or the Events page, showed in between).
    last_shown: Option<String>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join(".gex").join("inspector.ron")
}

impl Mem {
    /// Loaded for this project (once).
    pub fn for_project(&mut self, dir: &Path) -> &mut Self {
        if self.dir.as_deref() != Some(dir) {
            self.save_now();
            let map = gex_core::disk::read_to_string(file(dir)).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
            *self = Mem { dir: Some(dir.to_path_buf()), map, dirty: None, last_shown: None };
        }
        self
    }

    pub fn is_open(&self, key: &str, section: &str) -> bool {
        self.map.get(key).is_none_or(|m| !m.closed.contains(section))
    }

    pub fn set_open(&mut self, key: &str, section: &str, open: bool, now: f64) {
        let m = self.map.entry(key.to_string()).or_default();
        let changed = if open { m.closed.remove(section) } else { m.closed.insert(section.to_string()) };
        if changed {
            self.dirty = Some(now);
        }
    }

    /// The scroll to put back: the object's own when it wasn't the one showing last frame.
    pub fn scroll_to_restore(&mut self, key: &str) -> Option<f32> {
        let fresh = self.last_shown.as_deref() != Some(key);
        self.last_shown = Some(key.to_string());
        fresh.then(|| self.map.get(key).map(|m| m.scroll).unwrap_or(0.0))
    }

    /// Nothing's properties are showing (the Events page, nothing selected).
    pub fn none_shown(&mut self) {
        self.last_shown = None;
    }

    pub fn set_scroll(&mut self, key: &str, y: f32, now: f64) {
        let m = self.map.entry(key.to_string()).or_default();
        if (m.scroll - y).abs() > 0.5 {
            m.scroll = y;
            self.dirty = Some(now);
        }
    }

    /// Written a second after the last change (not on every frame of a scroll).
    pub fn tick(&mut self, now: f64) {
        if self.dirty.is_some_and(|t| now - t > 1.0) {
            self.save_now();
        }
    }

    pub fn save_now(&mut self) {
        let (Some(dir), Some(_)) = (&self.dir, self.dirty) else { return };
        // Objects that were never changed from the defaults aren't written down.
        self.map.retain(|_, m| *m != ObjMem::default());
        let f = file(dir);
        if let Some(d) = f.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if let Ok(t) = ron::ser::to_string_pretty(&self.map, Default::default()) {
            let _ = gex_core::disk::write(f, t);
        }
        self.dirty = None;
    }
}

impl Drop for Mem {
    fn drop(&mut self) {
        self.save_now();
    }
}
