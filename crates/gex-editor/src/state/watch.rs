//! Files changed outside GEX, and pictures shown as textures.

use super::*;

impl EditorState {
    /// Open scripts and blueprints changed on disk by another program (another editor, a file
    /// copied in, a sync): about once a second they're compared with the disk. One with no
    /// unsaved changes is read again; one with unsaved changes keeps them (saving writes them),
    /// and the other program's version is kept in .trash so nothing is lost. So GEX never
    /// writes an old copy over a newer file.
    /// The files check_outside_changes reads: open scripts and blueprints, and the pictures shown.
    pub fn watched_files(&self) -> Vec<PathBuf> {
        let mut res: Vec<String> = self.scripts.keys().cloned().collect();
        res.extend(self.blueprint_res.iter().cloned());
        res.extend(self.docs.iter().filter_map(|d| d.blueprint_res.clone()));
        res.extend(self.ui_images.keys().filter(|p| p.starts_with("res://")).cloned());
        for (_, n) in self.tree.objects.iter() {
            for v in n.props.values() {
                if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                    if p.starts_with("res://") && gex_assets::image_load::is_image(p) {
                        res.push(p.clone());
                    }
                }
            }
        }
        res.sort();
        res.dedup();
        res.iter().filter_map(|r| self.project.res_to_path(r)).collect()
    }

    /// Reads again what another program changed (see outside.rs). False when it was checked
    /// less than a second ago.
    pub fn check_outside_changes(&mut self) -> bool {
        if self.outside_checked.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0) {
            return false;
        }
        self.outside_checked = Some(Instant::now());
        self.check_pictures();
        let mut notes = Vec::new();
        for (res, sc) in self.scripts.iter_mut() {
            let Ok(disk) = self.project.read_text(res) else { continue };
            if disk == sc.saved {
                continue;
            }
            if !sc.dirty() {
                sc.text = disk.clone();
                notes.push(format!("{} changed outside GEX: read again", res));
            } else {
                let stamp = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let to = self.project.dir.join(".trash").join(stamp.to_string()).join(res.trim_start_matches("res://"));
                let _ = gex_core::disk::create_dir_all(to.parent().unwrap());
                let _ = gex_core::disk::write(&to, &disk);
                notes.push(format!("{} changed outside GEX while you had unsaved changes: yours are kept, the other version is in {}", res, to.display()));
            }
            sc.saved = disk;
        }
        // Blueprints: by what the file holds (GEX's own saves update it, below). Not while
        // playing (the game has its own copy).
        if self.playing.is_some() {
            for n in notes {
                self.status = n.clone();
                self.log(LogKind::Info, n);
            }
            return true;
        }
        let mut changed = Vec::new();
        let open: Vec<String> = self.blueprint_res.iter().cloned().chain(self.docs.iter().filter_map(|d| d.blueprint_res.clone())).collect();
        for res in open {
            let Ok(text) = self.project.read_text(&res) else { continue };
            let h = {
                use std::hash::{Hash, Hasher};
                let mut s = std::collections::hash_map::DefaultHasher::new();
                text.hash(&mut s);
                s.finish()
            };
            match self.outside_seen.insert(res.clone(), h) {
                Some(old) if old != h => {
                    // Not one of GEX's own saves (those leave the file as it saved it).
                    let ours = blueprint::save(&self.tree, &self.reader()).ok().is_some_and(|t| t == text && Some(&res) == self.blueprint_res.as_ref());
                    if !ours {
                        changed.push(res.trim_start_matches("res://").to_string());
                    }
                }
                _ => {}
            }
        }
        if !changed.is_empty() {
            self.reload_changed(&changed);
            notes.push(format!("{} changed outside GEX", changed.join(", ")));
        }
        for n in notes {
            self.status = n.clone();
            self.log(LogKind::Info, n);
        }
        true
    }

    /// A picture as an editor texture (tile palettes, sprite sheets, UI images, previews), loaded
    /// once and again when the file changes.
    pub fn ui_texture(&mut self, ctx: &eframe::egui::Context, path: &str) -> eframe::egui::TextureHandle {
        if let Some(t) = self.ui_images.get(path) {
            return t.clone();
        }
        let img = gex_assets::load_image(&self.vfs, path).unwrap_or(gex_assets::Rgba { width: 1, height: 1, pixels: vec![255, 0, 255, 255] });
        let (w, h, pixels) = gex_render::loader::fit_card(img.width, img.height, img.pixels);
        let ci = eframe::egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
        let t = ctx.load_texture(path.to_string(), ci, eframe::egui::TextureOptions::NEAREST);
        self.picture_stamps.insert(path.to_string(), self.picture_stamp(path));
        self.ui_images.insert(path.to_string(), t.clone());
        t
    }

    pub(super) fn picture_stamp(&self, res: &str) -> Option<(u64, u128)> {
        let m = gex_core::disk::metadata(self.project.res_to_path(res)?).ok()?;
        Some((m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos()))
    }

    /// The project's pictures the editor is showing (its own textures, and the ones the open
    /// blueprint uses) that another program changed: shown again from the file (see reload_changed).
    pub(super) fn check_pictures(&mut self) {
        let mut shown: HashSet<String> = self.ui_images.keys().filter(|p| p.starts_with("res://")).cloned().collect();
        for (_, n) in self.tree.objects.iter() {
            for v in n.props.values() {
                if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                    if p.starts_with("res://") && gex_assets::image_load::is_image(p) {
                        shown.insert(p.clone());
                    }
                }
            }
        }
        let mut changed = Vec::new();
        for p in shown {
            let now = self.picture_stamp(&p);
            match self.picture_stamps.insert(p.clone(), now) {
                Some(old) if old != now => changed.push(p.trim_start_matches("res://").to_string()),
                _ => {}
            }
        }
        if !changed.is_empty() {
            self.reload_changed(&changed);
        }
    }

    /// Files changed on disk by something else (syncing from another computer): what's open
    /// and has no unsaved changes of its own is read again. `rels`: project-relative paths.
    pub fn reload_changed(&mut self, rels: &[String]) {
        let mut textures = false;
        for rel in rels {
            let res = format!("res://{}", rel);
            if rel == gex_core::project::PROJECT_FILE {
                // The settings, keeping this computer's own mounts (its Half-Life 2, its folders).
                if let Ok(p) = Project::open(&self.project.dir) {
                    let mounts = std::mem::take(&mut self.project.config.mounts);
                    self.project.config = p.config;
                    self.project.config.mounts = mounts;
                }
            } else if let Some(sc) = self.scripts.get_mut(&res) {
                if !sc.dirty() {
                    if let Ok(t) = self.project.read_text(&res) {
                        sc.text = t.clone();
                        sc.saved = t;
                    }
                }
            } else if !rel.ends_with(".jblueprint") && !gex_core::neo::is_script(rel) {
                self.forget_picture_meta(&res);
                self.ui_images.remove(&res);
                if let Some(p) = res.strip_suffix(".sprite") {
                    self.ui_images.remove(p);
                }
                self.previews.forget(&res);
                textures = true;
                // A running game measures pictures (sizes, click masks) again too.
                if let Some(p) = &self.playing {
                    p.handle.reload(&res);
                }
            }
        }
        if textures {
            if let Some(r) = &mut self.renderer {
                r.reload_textures();
            }
        }
        if self.playing.is_some() {
            return;
        }
        // Other open blueprints that changed are read again when they're next shown.
        let changed = |r: &Option<String>| r.as_deref().is_some_and(|r| rels.iter().any(|x| r == format!("res://{}", x)));
        let project = &self.project;
        self.docs.retain(|d| !changed(&d.blueprint_res) || blueprint::save(&d.tree, &|p: &str| project.read_text(p)).ok().is_some_and(|t| t != d.blueprint_saved));
        if changed(&self.blueprint_res) && !self.blueprint_dirty() {
            let res = self.blueprint_res.clone().unwrap();
            let (cam2, cam3, mode) = (self.cam2, self.cam3, self.mode_3d);
            self.load_blueprint(&res);
            (self.cam2, self.cam3, self.mode_3d, self.cam_fitted) = (cam2, cam3, mode, true);
        }
    }

}
