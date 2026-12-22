//! The editor's work on project files: renaming, moving, deleting and making them, and undoing that.

use super::*;

impl EditorState {
    // ---------- project files ----------

    /// Renames a project file or folder, fixing references to it on disk and in everything open.
    pub fn rename_asset(&mut self, old: &str, new_name: &str) -> Result<String, String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        let (new, fixed) = crate::files::rename(&self.project, old, new_name)?;
        // A picture's sprite settings go with it.
        let (os, ns) = (gex_core::render::PictureSettings::file_for(old), gex_core::render::PictureSettings::file_for(&new));
        if let (Some(a), Some(b)) = (self.project.res_to_path(&os), self.project.res_to_path(&ns)) {
            if a.fs_is_file() && !b.fs_exists() {
                let _ = gex_core::disk::rename(&a, &b);
                self.forget_picture_meta(&os);
                self.forget_picture_meta(&ns);
            }
        }
        let swap = |s: &str| -> Option<String> {
            if s == old {
                Some(new.clone())
            } else {
                s.strip_prefix(old).filter(|r| r.starts_with('/')).map(|r| format!("{}{}", new, r))
            }
        };
        let fix_tree = |t: &mut BlueprintTree| {
            for (_, n) in t.objects.iter_mut() {
                for sc in n.scripts.iter_mut() {
                    if let Some(x) = swap(sc) {
                        *sc = x;
                    }
                }
                if let Some(x) = n.instance_of.as_deref().and_then(swap) {
                    n.instance_of = Some(x);
                }
                for v in n.props.values_mut() {
                    match v {
                        gex_core::Variant::Res(r) | gex_core::Variant::Text(r) => {
                            if let Some(x) = swap(r) {
                                *r = x;
                            }
                        }
                        _ => {}
                    }
                }
            }
        };
        let fix_text = |t: &mut String| {
            if let Some(x) = crate::files::replace_ref(t, old, &new) {
                *t = x;
            }
        };
        fix_tree(&mut self.tree);
        self.undo.iter_mut().chain(self.redo.iter_mut()).for_each(fix_tree);
        fix_text(&mut self.blueprint_saved);
        if let Some(x) = self.blueprint_res.as_deref().and_then(swap) {
            self.blueprint_res = Some(x);
        }
        for d in &mut self.docs {
            fix_tree(&mut d.tree);
            d.undo.iter_mut().chain(d.redo.iter_mut()).for_each(fix_tree);
            fix_text(&mut d.blueprint_saved);
            if let Some(x) = d.blueprint_res.as_deref().and_then(swap) {
                d.blueprint_res = Some(x);
            }
        }
        let keys: Vec<String> = self.scripts.keys().cloned().collect();
        for k in keys {
            let mut sc = self.scripts.remove(&k).unwrap();
            fix_text(&mut sc.text);
            fix_text(&mut sc.saved);
            let key = match swap(&k) {
                Some(x) => {
                    sc.res = x.clone();
                    x
                }
                None => k,
            };
            self.scripts.insert(key, sc);
        }
        let bps: Vec<String> = self.breakpoints.keys().filter(|k| swap(k).is_some()).cloned().collect();
        for k in bps {
            let v = self.breakpoints.remove(&k).unwrap();
            self.breakpoints.insert(swap(&k).unwrap(), v);
        }
        if let Some(x) = self.asset_selected.as_deref().and_then(swap) {
            self.asset_selected = Some(x);
        }
        let colored: Vec<String> = self.asset_colors.keys().filter(|k| swap(k).is_some()).cloned().collect();
        for k in &colored {
            let v = self.asset_colors.remove(k).unwrap();
            self.asset_colors.insert(swap(k).unwrap(), v);
        }
        if !colored.is_empty() {
            self.save_asset_colors();
        }
        if let Some(x) = swap(&self.asset_dir) {
            self.asset_dir = x;
        }
        // The project's settings in memory (main blueprint, icon, splash...), or the next save
        // of them would write the old name back.
        if let Some(cfg) = ron::to_string(&self.project.config).ok().and_then(|t| crate::files::replace_ref(&t, old, &new)).and_then(|t| ron::from_str(&t).ok()) {
            self.project.config = cfg;
        }
        self.base_cache.borrow_mut().clear();
        // A blueprint's main object is named after it, and keeps up with a new name.
        if let (Some(a), Some(b)) = (old.strip_suffix(".jblueprint"), new.strip_suffix(".jblueprint")) {
            let (a, b) = (a.rsplit('/').next().unwrap_or(a).to_string(), b.rsplit('/').next().unwrap_or(b).to_string());
            if self.blueprint_res.as_deref() == Some(new.as_str()) {
                if let Some(r) = self.tree.root.filter(|r| self.tree.objects[*r].name == a) {
                    self.tree.objects[r].name = b;
                    self.save_blueprint();
                }
            } else if let Some(path) = self.project.res_to_path(&new) {
                if let Ok(text) = gex_core::disk::read_to_string(&path) {
                    let first = format!("name: \"{}\"", a);
                    if text.find("name: \"") == text.find(&first) && text.contains(&first) {
                        let _ = gex_core::disk::write(&path, text.replacen(&first, &format!("name: \"{}\"", b), 1));
                    }
                }
            }
        }
        if let Some(r) = self.renderer.as_mut() { r.reload_textures() }
        self.file_undo.push(FileOp::Renamed { old: old.to_string(), new: new.clone() });
        self.previews.forget(old);
        let msg = if fixed.is_empty() { format!("renamed to {}", new) } else { format!("renamed to {} (fixed {}: {})", new, crate::theme::count(fixed.len(), "file"), fixed.join(", ")) };
        self.log(LogKind::Info, msg);
        Ok(new)
    }

    /// Moves a project file or folder to the hidden .trash folder.
    pub fn delete_asset(&mut self, res: &str) -> Result<(), String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        // Open blueprints being deleted (or inside a folder being deleted) close first.
        let inside = format!("{}/", res);
        let open: Vec<String> = self.blueprint_res.iter().chain(self.docs.iter().filter_map(|d| d.blueprint_res.as_ref())).filter(|r| r.as_str() == res || r.starts_with(&inside)).cloned().collect();
        for r in open {
            self.close_blueprint_res(&r);
        }
        let to = crate::files::trash(&self.project, res)?;
        // Its sprite settings go too.
        let side = gex_core::render::PictureSettings::file_for(res);
        if self.project.res_to_path(&side).is_some_and(|p| p.fs_is_file()) {
            let _ = crate::files::trash(&self.project, &side);
            self.forget_picture_meta(&side);
        }
        self.scripts.retain(|k, _| k != res && !k.starts_with(&format!("{}/", res)));
        let (fixed, open) = self.forget_asset(res);
        if self.asset_selected.as_deref() == Some(res) {
            self.asset_selected = None;
        }
        self.log(LogKind::Info, format!("moved {} to {} (Undo file change puts it back)", res, to.display()));
        self.file_undo.push(FileOp::Trashed { res: res.to_string(), at: to, fixed, open });
        self.previews.forget(res);
        crate::icons::forget(res);
        Ok(())
    }

    /// After a file or folder is deleted: takes its instances, attached scripts and uses out of
    /// every blueprint. Open blueprints change in the editor (undoable there); the others on disk.
    /// Gives the changed files as they were, for undo.
    pub(crate) fn forget_asset(&mut self, res: &str) -> (Vec<(PathBuf, String)>, Vec<(String, usize)>) {
        let inside = format!("{}/", res);
        let gone = |s: &str| s == res || s.starts_with(&inside);
        let open: Vec<String> = self.blueprint_res.iter().chain(self.docs.iter().filter_map(|d| d.blueprint_res.as_ref())).cloned().collect();
        let mut n = 0;
        let mut changed_open = Vec::new();
        for r in &open {
            let depth = self.with_blueprint(r, |st| {
                let uses = |t: &BlueprintTree| {
                    t.objects.iter().any(|(id, x)| {
                        x.scripts.iter().any(|s| gone(s))
                            || (x.instance_of.as_deref().is_some_and(gone) && !x.from_instance && Some(id) != t.root)
                            || x.props.values().any(|v| matches!(v, gex_core::Variant::Res(p) | gex_core::Variant::Text(p) if p.contains("://") && gone(p)))
                    })
                };
                if !uses(&st.tree) {
                    return None;
                }
                st.will_change("asset deleted");
                st.last_change = None;
                let roots: Vec<ObjectId> = st.tree.objects.iter().filter(|(id, x)| x.instance_of.as_deref().is_some_and(gone) && !x.from_instance && Some(*id) != st.tree.root).map(|(id, _)| id).collect();
                for id in roots {
                    st.tree.remove(id);
                }
                for (_, x) in st.tree.objects.iter_mut() {
                    x.scripts.retain(|s| !gone(s));
                    for v in x.props.values_mut() {
                        if let gex_core::Variant::Res(p) | gex_core::Variant::Text(p) = v {
                            if p.contains("://") && gone(p) {
                                p.clear();
                            }
                        }
                    }
                }
                st.selection.retain(|i| st.tree.contains(*i));
                st.selected = st.selected.filter(|i| st.tree.contains(*i)).or(st.tree.root);
                Some(st.undo.len())
            });
            if let Some(Some(d)) = depth {
                n += 1;
                changed_open.push((r.clone(), d));
            }
        }
        let mut fixed = Vec::new();
        for path in crate::files::blueprint_files(&self.project) {
            if self.project.path_to_res(&path).is_some_and(|r| open.contains(&r)) {
                continue;
            }
            let Ok(text) = gex_core::disk::read_to_string(&path) else { continue };
            let Ok(mut file) = blueprint::parse(&text) else { continue };
            if blueprint::remove_refs(&mut file, &gone) && gex_core::disk::write(&path, blueprint::to_text(&file)).is_ok() {
                fixed.push((path, text));
            }
        }
        if n + fixed.len() > 0 {
            self.log(LogKind::Info, format!("took it out of {} that used it", crate::theme::count(n + fixed.len(), "blueprint")));
        }
        (fixed, changed_open)
    }

    /// Moves a file or folder into another project folder (blueprints and scripts using it follow).
    pub fn move_asset(&mut self, res: &str, dir: &str) -> Result<String, String> {
        let name = res.rsplit('/').next().unwrap_or(res);
        let to = if dir.ends_with("://") { format!("{}{}", dir, name) } else { format!("{}/{}", dir.trim_end_matches('/'), name) };
        if to == res {
            return Ok(to);
        }
        self.rename_asset(res, &to)
    }

    pub(crate) fn asset_colors_file(&self) -> PathBuf {
        self.project.dir.join(".gex").join("colors.json")
    }

    pub fn load_asset_colors(&mut self) {
        self.asset_colors = gex_core::disk::read_to_string(self.asset_colors_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    }

    pub(crate) fn save_asset_colors(&self) {
        let f = self.asset_colors_file();
        let _ = gex_core::disk::create_dir_all(f.parent().unwrap());
        if let Ok(t) = serde_json::to_string_pretty(&self.asset_colors) {
            let _ = gex_core::project::write_if_changed(&f, t.as_bytes());
        }
    }

    /// Gives a file or folder a highlight color in the Assets panel (None takes it away).
    pub fn set_asset_color(&mut self, res: &str, color: Option<String>) {
        match color {
            Some(c) => self.asset_colors.insert(res.to_string(), c),
            None => self.asset_colors.remove(res),
        };
        self.save_asset_colors();
    }

    /// The highlight of a file: its own, or the nearest folder's around it.
    pub fn asset_color(&self, res: &str) -> Option<&str> {
        if self.asset_colors.is_empty() {
            return None;
        }
        let mut at = res;
        loop {
            if let Some(c) = self.asset_colors.get(at) {
                return Some(c);
            }
            at = &at[..at.rfind('/').filter(|i| !at[..*i].ends_with(['/', ':']))?];
        }
    }

    /// Makes a folder in a project folder.
    pub fn new_folder(&mut self, dir: &str) -> Option<String> {
        let res = crate::files::free_name(&self.project, dir, "new_folder")?;
        let name = res.rsplit('/').next()?.to_string();
        match crate::files::new_folder(&self.project, dir, &name) {
            Ok(r) => {
                self.file_undo.push(FileOp::Created(vec![r.clone()]));
                Some(r)
            }
            Err(e) => {
                self.log(LogKind::Error, e);
                None
            }
        }
    }

    /// Copies files from disk into the project (dropped on the window, or picked).
    pub fn import_files(&mut self, files: &[PathBuf]) {
        let dir = if self.asset_dir.starts_with("res://") { self.asset_dir.clone() } else { "res://".to_string() };
        if let Some(p) = self.project.res_to_path(&dir) {
            let _ = gex_core::disk::create_dir_all(p);
        }
        match crate::files::import(&self.project, &dir, files) {
            Ok(made) => {
                if let Some(last) = made.last() {
                    self.asset_dir = dir;
                    self.asset_selected = Some(last.clone());
                }
                self.log(LogKind::Info, format!("imported {}", made.join(", ")));
                self.file_undo.push(FileOp::Created(made));
            }
            Err(e) => self.log(LogKind::Error, format!("import: {}", e)),
        }
    }

    /// A new empty blueprint file in a folder, opened in a tab.
    pub fn new_blueprint_file(&mut self, dir: &str, kind: gex_core::ObjectKind) -> Option<String> {
        let _ = gex_core::disk::create_dir_all(self.project.res_to_path(dir)?);
        // The first blueprint is where the game starts.
        let main = self.project.config.main_blueprint.clone();
        let first = !self.project.res_to_path(&main).is_some_and(|p| p.fs_is_file());
        let res = crate::files::free_name(&self.project, dir, if first { "main.jblueprint" } else { "new_blueprint.jblueprint" })?;
        let path = self.project.res_to_path(&res)?;
        // The blueprint's main object is called what the blueprint is.
        let root = res.rsplit('/').next().unwrap_or("main").trim_end_matches(".jblueprint").to_string();
        let root = root.as_str();
        if first {
            self.project.config.main_blueprint = res.clone();
            let _ = self.project.save();
        }
        if let Err(e) = gex_core::disk::write(&path, gex_core::blueprint::new_blueprint_text(root, kind)) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_blueprint(&res);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new script file in a folder (a neoScript, or typed JLB), opened in a tab.
    pub fn new_script_file(&mut self, dir: &str, neo: bool) -> Option<String> {
        let _ = gex_core::disk::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, if neo { "new_script.neo" } else { "new_script.jlb" })?;
        let path = self.project.res_to_path(&res)?;
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { ">> Attach this to an object in the Events panel.\n\ndef on_create() {\n\t\n}\n".to_string() };
        if let Err(e) = gex_core::disk::write(&path, text) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new sprite (a 32×32 see-through .png) in `dir`, opened in the Sprite editor.
    pub fn new_pixel_file(&mut self, dir: &str) -> Option<String> {
        let _ = gex_core::disk::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, "new_sprite.png")?;
        let path = self.project.res_to_path(&res)?;
        if let Err(e) = gex_core::disk::write(&path, crate::pixel::new_png(32, 32)) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// A new sound effect (.sfx) in `dir`, opened in the Sound maker.
    pub fn new_sound_file(&mut self, dir: &str) -> Option<String> {
        let _ = gex_core::disk::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, "new_sound.sfx")?;
        let path = self.project.res_to_path(&res)?;
        if let Err(e) = gex_core::disk::write(&path, crate::sfx_ui::new_sound_text()) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    pub fn new_shader_file(&mut self, dir: &str) -> Option<String> {
        let _ = gex_core::disk::create_dir_all(self.project.res_to_path(dir)?);
        let res = crate::files::free_name(&self.project, dir, "new_shader.jshader")?;
        let path = self.project.res_to_path(&res)?;
        if let Err(e) = gex_core::disk::write(&path, crate::shader_ui::new_shader_text()) {
            self.log(LogKind::Error, e.to_string());
            return None;
        }
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Some(res)
    }

    /// Copies a built-in asset (gex://...) into the project, under res://assets/placeholders,
    /// so it can be edited. Selects the copy.
    pub fn copy_builtin(&mut self, path: &str) {
        let Some(rel) = path.strip_prefix("gex://") else { return };
        let (dir, name) = rel.rsplit_once('/').map(|(d, n)| (format!("res://assets/placeholders/{}", d), n)).unwrap_or(("res://assets/placeholders".into(), rel));
        // Never overwrite an earlier (maybe edited) copy.
        let Some(res) = crate::files::free_name(&self.project, &dir, name) else { return };
        let r = (|| -> Result<(), String> {
            let bytes = self.vfs.read(path)?;
            let to = self.project.res_to_path(&res).ok_or("not a project path")?;
            gex_core::disk::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            gex_core::disk::write(&to, bytes).map_err(|e| e.to_string())
        })();
        match r {
            Ok(()) => {
                self.file_undo.push(FileOp::Created(vec![res.clone()]));
                self.log(LogKind::Info, format!("copied {} to {}", path, res));
                self.asset_dir = res.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
                self.asset_selected = Some(res);
            }
            Err(e) => self.log(LogKind::Error, format!("couldn't copy {}: {}", path, e)),
        }
    }

    /// Undoes the newest file change from the Assets panel.
    pub fn undo_file_op(&mut self) {
        if self.playing.is_some() {
            self.status = "stop the game to undo a file change".into();
            return;
        }
        let Some(op) = self.file_undo.pop() else { return };
        let depth = self.file_undo.len();
        let r = match &op {
            FileOp::Renamed { old, new } => {
                self.rename_asset(new, old).map(|_| ())
            }
            FileOp::Converted { old, new, text } => self.rename_asset(new, old).and_then(|_| {
                self.scripts.remove(old);
                let to = self.project.res_to_path(old).ok_or("not a project path")?;
                // (The JLB, with what was changed in it since, stays in Earlier versions.)
                crate::backups::keep(&self.project.dir, old, &to, text.as_bytes());
                gex_core::disk::write(&to, text).map_err(|e| e.to_string())
            }),
            FileOp::Trashed { res, at, fixed, open } => match self.project.res_to_path(res) {
                Some(to) if to.fs_exists() => Err(format!("{} exists again, so it wasn't put back", res)),
                Some(to) => {
                    let _ = gex_core::disk::create_dir_all(to.parent().unwrap());
                    gex_core::disk::rename(at, &to).map_err(|e| e.to_string()).map(|_| {
                        // The blueprints that used it get it back: files on disk, and open blueprints
                        // that haven't been changed since.
                        for (path, text) in fixed {
                            let _ = gex_core::disk::write(path, text);
                        }
                        for (blueprint, depth) in open {
                            self.with_blueprint(blueprint, |st| {
                                if st.undo.len() == *depth {
                                    st.undo();
                                    st.redo.pop();
                                }
                            });
                        }
                        self.asset_selected = Some(res.clone());
                        self.log(LogKind::Info, format!("put {} back", res));
                    })
                }
                None => Err("not a project path".into()),
            },
            FileOp::Created(list) => {
                let mut r = Ok(());
                for res in list.iter().rev() {
                    // Close a tab showing it first.
                    self.scripts.remove(res);
                    if let Err(e) = self.delete_asset(res) {
                        r = Err(e);
                    }
                }
                r
            }
        };
        // Undoing doesn't itself become something to undo.
        self.file_undo.truncate(depth);
        if let Err(e) = r {
            self.log(LogKind::Error, format!("couldn't undo the file change: {}", e));
        }
    }
}
