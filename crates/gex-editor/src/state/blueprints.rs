//! Open blueprints: tabs, loading, switching, saving, autosave, and the instances that use them.

use super::*;

impl EditorState {
    /// Opens a blueprint in its own tab (or switches to it if it's open).
    pub fn open_blueprint(&mut self, res: &str) {
        if self.blueprint_res.as_deref() == Some(res) {
            return;
        }
        if let Some(i) = self.docs.iter().position(|d| d.blueprint_res.as_deref() == Some(res)) {
            self.switch_blueprint(i);
            return;
        }
        if self.blueprint_res.is_some() || self.tree.objects.len() > 1 {
            let doc = self.take_doc();
            self.docs.push(doc);
        }
        self.load_blueprint(res);
    }

    pub(super) fn take_doc(&mut self) -> BlueprintDoc {
        crate::timeline::end_preview(self);
        self.mark_overrides();
        self.mark_pending = false;
        self.preview_particles.clear();
        self.preview_particles_3d.clear();
        BlueprintDoc {
            tree: std::mem::take(&mut self.tree),
            blueprint_res: self.blueprint_res.take(),
            blueprint_saved: std::mem::take(&mut self.blueprint_saved),
            selected: self.selected.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            mode_3d: self.mode_3d,
            cam2: self.cam2,
            cam3: self.cam3,
        }
    }

    pub(super) fn put_doc(&mut self, d: BlueprintDoc) {
        self.tree = d.tree;
        self.blueprint_res = d.blueprint_res;
        self.blueprint_saved = d.blueprint_saved;
        self.selected = d.selected;
        self.selection = d.selected.into_iter().collect();
        self.undo = d.undo;
        self.redo = d.redo;
        self.mode_3d = d.mode_3d;
        self.cam2 = d.cam2;
        self.cam3 = d.cam3;
        self.last_change = None;
    }

    /// Makes another open blueprint the one being edited.
    pub fn switch_blueprint(&mut self, i: usize) {
        if i >= self.docs.len() || self.playing.is_some() {
            return;
        }
        let d = self.docs.remove(i);
        let cur = self.take_doc();
        self.docs.insert(i, cur);
        self.put_doc(d);
    }

    /// Runs `f` with another open blueprint as the one being edited, then puts things back
    /// (deleting and renaming files fix other blueprints this way). Loads the blueprint if it isn't open. Not while
    /// playing.
    pub fn with_blueprint<R>(&mut self, res: &str, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if self.blueprint_res.as_deref() == Some(res) {
            return Some(f(self));
        }
        if self.playing.is_some() {
            return None;
        }
        let i = match self.docs.iter().position(|d| d.blueprint_res.as_deref() == Some(res)) {
            Some(i) => i,
            None => {
                let text = self.project.read_text(res).ok()?;
                let tree = blueprint::load(&text, &self.reader()).ok()?;
                let saved = blueprint::save(&tree, &self.reader()).unwrap_or_default();
                let mode_3d = tree.walk().iter().any(|id| tree.objects[*id].kind.is_3d());
                let selected = tree.root;
                self.docs.push(BlueprintDoc { tree, blueprint_res: Some(res.to_string()), blueprint_saved: saved, selected, undo: Vec::new(), redo: Vec::new(), mode_3d, cam2: Default::default(), cam3: Default::default() });
                self.docs.len() - 1
            }
        };
        let other = self.docs.remove(i);
        let (sel, cam_fitted) = (self.selection.clone(), self.cam_fitted);
        let cur = self.swap_out();
        self.put_doc(other);
        let r = f(self);
        let back = self.swap_out();
        self.put_doc(cur);
        self.selection = sel;
        self.cam_fitted = cam_fitted;
        self.docs.insert(i, back);
        Some(r)
    }

    /// The blueprint being edited, taken out (without the side effects of switching tabs).
    pub(super) fn swap_out(&mut self) -> BlueprintDoc {
        crate::timeline::end_preview(self);
        BlueprintDoc {
            tree: std::mem::take(&mut self.tree),
            blueprint_res: self.blueprint_res.take(),
            blueprint_saved: std::mem::take(&mut self.blueprint_saved),
            selected: self.selected.take(),
            undo: std::mem::take(&mut self.undo),
            redo: std::mem::take(&mut self.redo),
            mode_3d: self.mode_3d,
            cam2: self.cam2,
            cam3: self.cam3,
        }
    }

    /// Whether an open blueprint has unsaved changes.
    pub fn is_dirty(&self, res: &str) -> bool {
        if self.blueprint_res.as_deref() == Some(res) {
            return self.blueprint_dirty();
        }
        self.docs.iter().find(|d| d.blueprint_res.as_deref() == Some(res)).is_some_and(|d| blueprint::save(&d.tree, &self.reader()).map(|t| t != d.blueprint_saved).unwrap_or(false))
    }

    /// Closes one open blueprint by path (unsaved changes are lost).
    pub fn close_blueprint_res(&mut self, res: &str) {
        if self.blueprint_res.as_deref() == Some(res) {
            self.close_blueprint();
        } else {
            self.docs.retain(|d| d.blueprint_res.as_deref() != Some(res));
        }
    }

    /// Closes the blueprint being edited (unsaved changes are lost), switching to another.
    pub fn close_blueprint(&mut self) {
        if self.playing.is_some() {
            return;
        }
        if self.docs.is_empty() {
            // The last one: nothing is open.
            let _ = self.swap_out();
            self.tree.add(None, gex_core::Object::new("Root", gex_core::ObjectKind::Object2D));
            self.selection.clear();
            self.last_change = None;
            return;
        }
        let d = self.docs.remove(0);
        self.put_doc(d);
    }

    pub(super) fn load_blueprint(&mut self, res: &str) {
        let text = match self.project.read_text(res) {
            Ok(t) => t,
            Err(e) => return self.log(LogKind::Error, format!("couldn't open {}: {}", res, e)),
        };
        let loaded = blueprint::load(&text, &self.reader());
        match loaded {
            Ok(t) => {
                self.tree = t;
                self.blueprint_res = Some(res.to_string());
                self.selected = self.tree.root;
                self.selection = self.selected.into_iter().collect();
                self.cam_fitted = false;
                self.undo.clear();
                self.redo.clear();
                self.blueprint_saved = self.blueprint_text().unwrap_or_default();
                self.mode_3d = self.tree.walk().iter().any(|id| self.tree.objects[*id].kind.is_3d());
                self.status = format!("opened {}", res);
            }
            Err(e) => self.log(LogKind::Error, format!("{}: {}", res, e)),
        }
    }

    pub fn blueprint_text(&self) -> Result<String, String> {
        blueprint::save(&self.tree, &self.reader()).map_err(|e| e.0)
    }

    pub fn blueprint_dirty(&self) -> bool {
        self.blueprint_text().map(|t| t != self.blueprint_saved).unwrap_or(true)
    }

    /// The names of everything open with unsaved changes: blueprints, scripts, pictures...
    pub fn unsaved(&mut self) -> Vec<String> {
        crate::timeline::end_preview(self);
        self.mark_overrides();
        let short = |r: &str| r.rsplit('/').next().unwrap_or(r).trim_end_matches(".jblueprint").to_string();
        let mut out = Vec::new();
        match &self.blueprint_res {
            Some(r) if self.blueprint_dirty() => out.push(short(r)),
            None if self.tree.objects.len() > 1 => out.push("a new blueprint".into()),
            _ => {}
        }
        out.extend(self.docs.iter().filter_map(|d| d.blueprint_res.as_deref()).filter(|r| self.is_dirty(r)).map(short));
        let mut scripts: Vec<String> = self.scripts.values().filter(|s| s.dirty()).map(|s| short(&s.res)).collect();
        scripts.sort();
        out.extend(scripts);
        out
    }

    pub fn save_blueprint(&mut self) {
        crate::timeline::end_preview(self);
        self.mark_overrides();
        let res = match &self.blueprint_res {
            Some(r) => r.clone(),
            None => {
                let r = "res://blueprints/untitled.jblueprint".to_string();
                self.blueprint_res = Some(r.clone());
                r
            }
        };
        let users = self.instance_users(&res, None);
        let result = self.blueprint_text().and_then(|text| {
            let p = self.project.res_to_path(&res).ok_or("not a project path")?;
            // Not changed since it was opened or saved: the file is left exactly as it is (even
            // when it's laid out differently from how GEX would write it, or was changed by
            // something else meanwhile).
            if text == self.blueprint_saved && p.fs_is_file() {
                return Ok((text, false));
            }
            crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
            let wrote = gex_core::project::write_if_changed(&p, text.as_bytes()).map_err(|e| e.to_string())?;
            Ok((text, wrote))
        });
        match result {
            Ok((_, false)) => self.status = format!("{} has no changes to save", res),
            Ok((t, true)) => {
                self.blueprint_saved = t;
                self.status = format!("saved {}", res);
                self.rebuild_users(users);
            }
            Err(e) => self.log(LogKind::Error, format!("couldn't save {}: {}", res, e)),
        }
    }

    /// Autosave: saves the changed blueprints and scripts (not pictures, and not a blueprint
    /// that was never saved, which has no file yet). The versions written over are kept (see
    /// backups.rs). Gives whether anything was saved.
    pub fn autosave(&mut self) -> bool {
        // (A clip playing in the Timeline isn't interrupted: saved next time.)
        if self.playing.is_some() || self.timeline.previewing() {
            return false;
        }
        self.mark_overrides();
        let mut any = false;
        if self.blueprint_res.is_some() && self.blueprint_dirty() {
            let status = self.status.clone();
            self.save_blueprint();
            self.status = status;
            any = true;
        }
        let dirty: Vec<String> = self.scripts.values().filter(|s| s.dirty() && crate::backups::backed_up(&s.res)).map(|s| s.res.clone()).collect();
        for r in dirty {
            let status = self.status.clone();
            self.save_script(&r);
            self.status = status;
            any = true;
        }
        let unsaved: Vec<(usize, String, String)> = {
            let read = self.reader();
            self.docs
                .iter()
                .enumerate()
                .filter_map(|(i, d)| Some((i, d.blueprint_res.clone()?, blueprint::save(&d.tree, &read).ok()?)))
                .filter(|(i, _, t)| *t != self.docs[*i].blueprint_saved)
                .collect()
        };
        for (i, res, text) in unsaved {
            if let Some(p) = self.project.res_to_path(&res) {
                let users = self.instance_users(&res, Some(i));
                crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
                if gex_core::project::write_if_changed(&p, text.as_bytes()).is_ok() {
                    self.docs[i].blueprint_saved = text;
                    self.rebuild_users(users);
                    any = true;
                }
            }
        }
        if any {
            self.status = "autosaved".into();
        }
        any
    }

    /// Saves every changed script and every changed open blueprint (the other tabs' too).
    /// Only files whose contents change are written; the rest of the project isn't touched.
    pub fn save_all(&mut self) {
        self.mark_overrides();
        self.save_blueprint();
        let dirty: Vec<String> = self.scripts.values().filter(|s| s.dirty()).map(|s| s.res.clone()).collect();
        for r in dirty {
            self.save_script(&r);
        }
        let unsaved: Vec<(usize, String, String)> = {
            let read = self.reader();
            self.docs
                .iter()
                .enumerate()
                .filter_map(|(i, d)| Some((i, d.blueprint_res.clone()?, blueprint::save(&d.tree, &read).ok()?)))
                .filter(|(i, _, t)| *t != self.docs[*i].blueprint_saved)
                .collect()
        };
        for (i, res, text) in unsaved {
            if let Some(p) = self.project.res_to_path(&res) {
                let users = self.instance_users(&res, Some(i));
                crate::backups::keep(&self.project.dir, &res, &p, text.as_bytes());
                if gex_core::project::write_if_changed(&p, text.as_bytes()).is_ok() {
                    self.docs[i].blueprint_saved = text;
                    self.rebuild_users(users);
                }
            }
        }
    }

    /// The open blueprints (None: the one being edited; Some(i): another tab) with copies of
    /// `res` in them, except tab `except` (the one being saved; None: the one being edited is):
    /// each described against the file as it is now, so after it's written they can be rebuilt
    /// from the new file with their own changes kept. (Without that, a tab kept showing the old
    /// copy, different from the file the game reads, and saving it wrote the old copy's values
    /// down as changes of its own.)
    pub(super) fn instance_users(&self, res: &str, except: Option<usize>) -> Vec<(Option<usize>, String)> {
        let read = self.reader();
        let uses = |t: &BlueprintTree| t.objects.iter().any(|(_, n)| n.instance_of.as_deref() == Some(res));
        let mut out = Vec::new();
        if except.is_some() && self.playing.is_none() && uses(&self.tree) {
            if let Ok(t) = blueprint::save(&self.tree, &read) {
                out.push((None, t));
            }
        }
        for (i, d) in self.docs.iter().enumerate() {
            if Some(i) != except && d.blueprint_res.as_deref() != Some(res) && uses(&d.tree) {
                if let Ok(t) = blueprint::save(&d.tree, &read) {
                    out.push((Some(i), t));
                }
            }
        }
        out
    }

    /// Rebuilds the open blueprints instance_users described, from the file as it is now.
    pub(super) fn rebuild_users(&mut self, users: Vec<(Option<usize>, String)>) {
        for (which, text) in users {
            let Ok(mut tree) = blueprint::load(&text, &|p: &str| self.project.read_text(p)) else { continue };
            // Objects keep who they are (Work together tells objects apart by uid; a rebuilt
            // tree would give renamed or new ones other uids, as if they'd been deleted and
            // made again).
            {
                let old = match which {
                    None => &self.tree,
                    Some(i) => &self.docs[i].tree,
                };
                let by_path: HashMap<String, u64> = old.walk().into_iter().map(|id| (old.path_of(id), old.objects[id].uid)).collect();
                for id in tree.walk() {
                    if let Some(u) = by_path.get(&tree.path_of(id)) {
                        tree.objects[id].uid = *u;
                    }
                }
            }
            match which {
                None => {
                    // The selection by path, so it survives the rebuild.
                    let sel = self.selected.map(|id| self.tree.path_of(id));
                    self.undo.push(std::mem::replace(&mut self.tree, tree));
                    self.redo.clear();
                    self.selected = sel.and_then(|p| self.tree.find_path(None, &p)).or(self.tree.root);
                    self.selection = self.selected.into_iter().collect();
                }
                Some(i) => {
                    let d = &mut self.docs[i];
                    d.undo.push(std::mem::replace(&mut d.tree, tree));
                    d.redo.clear();
                    d.selected = d.tree.root;
                }
            }
        }
    }

}
