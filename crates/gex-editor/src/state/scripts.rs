//! The editor's work on scripts: opening, saving, breakpoints, and new scripts for events.

use super::*;

impl EditorState {
    // ---------- scripts ----------

    pub fn open_script(&mut self, res: &str, line: Option<usize>) {
        if !self.scripts.contains_key(res) {
            // A picture opens in the Sprite editor, kept as its text while it's open.
            let text = if crate::pixel::is_pixel(res) {
                match crate::pixel::load_text(self, res) {
                    Ok(t) => t,
                    Err(e) => {
                        self.status = format!("couldn't open {}: {}", res, e);
                        return;
                    }
                }
            } else {
                self.project.read_text(res).unwrap_or_default()
            };
            self.scripts.insert(
                res.to_string(),
                Script { res: res.to_string(), saved: text.clone(), text, problems: Vec::new(), checked_text: String::from("\0"), linked: Default::default(), goto_line: None, vim: Default::default(), find: None },
            );
        }
        if let Some(s) = self.scripts.get_mut(res) {
            s.goto_line = line;
        }
        self.open_requests.push(res.to_string());
    }

    /// Opens a script (or a sound, a sprite, a text file) as a tab at the top of GEX.
    pub fn open_in_tab(&mut self, res: &str, line: Option<usize>) {
        self.open_script(res, line);
        self.open_requests.retain(|r| r != res);
        if !self.tab_requests.iter().any(|r| r == res) {
            self.tab_requests.push(res.to_string());
        }
    }

    pub fn save_script(&mut self, res: &str) {
        // A picture in the Sprite editor: written as the picture.
        if crate::pixel::is_pixel(res) {
            match crate::pixel::save_picture(self, res) {
                Ok(()) => {
                    if let Some(s) = self.scripts.get_mut(res) {
                        s.saved = s.text.clone();
                    }
                }
                Err(e) => self.status = format!("couldn't save {}: {}", res, e),
            }
            return;
        }
        let Some(s) = self.scripts.get_mut(res) else { return };
        let Some(p) = self.project.res_to_path(res) else { return };
        // Not changed since it was opened or saved: left as it is.
        if !s.dirty() && p.fs_is_file() {
            self.status = format!("{} has no changes to save", res);
            return;
        }
        crate::backups::keep(&self.project.dir, res, &p, s.text.as_bytes());
        match gex_core::project::write_if_changed(&p, s.text.as_bytes()) {
            Ok(_) => {
                s.saved = s.text.clone();
                self.status = format!("saved {}", res);
                if gex_core::neo::is_script(res) {
                    // A running game picks the change up at once.
                    if let Some(p) = &self.playing {
                        p.handle.reload(res);
                    }
                } else if let Some(r) = &mut self.renderer {
                    // A shader (or other file the renderer read): load it again.
                    r.reload_textures();
                }
            }
            Err(e) => {
                let m = format!("couldn't save {}: {}", res, e);
                self.log(LogKind::Error, m);
            }
        }
    }

    /// Toggles a breakpoint on a script line.
    pub fn toggle_breakpoint(&mut self, res: &str, line: usize) {
        let set = self.breakpoints.entry(res.to_string()).or_default();
        if !set.remove(&line) {
            set.insert(line);
        } else {
            self.bp_conditions.remove(&(res.to_string(), line));
        }
        self.sync_breakpoints();
    }

    /// Gives a breakpoint a condition (making the breakpoint if needed); empty removes it.
    pub fn set_breakpoint_condition(&mut self, res: &str, line: usize, expr: &str) {
        let key = (res.to_string(), line);
        if expr.trim().is_empty() {
            self.bp_conditions.remove(&key);
        } else {
            self.breakpoints.entry(res.to_string()).or_default().insert(line);
            self.bp_conditions.insert(key, expr.trim().to_string());
        }
        if let Some(p) = self.project.res_to_path(res).and_then(|p| p.canonicalize().ok()) {
            self.game_breakpoints.set_condition(p, line, expr);
        }
        self.sync_breakpoints();
    }

    /// Hands the breakpoints to the game (by the files' real paths).
    pub fn sync_breakpoints(&self) {
        for (res, lines) in &self.breakpoints {
            if let Some(p) = self.project.res_to_path(res).and_then(|p| p.canonicalize().ok()) {
                self.game_breakpoints.set(p.clone(), lines.iter().copied().collect());
                for l in lines {
                    self.game_breakpoints.set_condition(p.clone(), *l, self.bp_conditions.get(&(res.clone(), *l)).map(|s| s.as_str()).unwrap_or(""));
                }
            }
        }
        self.game_breakpoints.set_watches(self.watches.clone());
    }

    /// A script's text changed from `old` to `new`: breakpoints below the change stay on their
    /// lines of code (lines added or removed above move them).
    pub fn move_breakpoints(&mut self, res: &str, old: &str, new: &str) {
        let Some(lines) = self.breakpoints.get(res).filter(|b| !b.is_empty()) else { return };
        let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        if a.len() == b.len() {
            return;
        }
        let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let after = a[same..].iter().rev().zip(b[same..].iter().rev()).take_while(|(x, y)| x == y).count();
        // Lines (from 1) of the old text: up to `same` stay, the last `after` move along, those in
        // the changed part stay by their place in it, as long as it has one.
        let (end, by) = (a.len() - after, b.len() as isize - a.len() as isize);
        // (Breaking a line at its start pushes it down: nothing of the old text was changed.)
        let place = |l: usize| -> usize {
            if l > end {
                (l as isize + by).max(1) as usize
            } else {
                l.min((b.len() - after).max(1))
            }
        };
        let moved: std::collections::BTreeSet<usize> = lines.iter().map(|l| place(*l)).collect();
        if moved == *lines {
            return;
        }
        let conds: Vec<(usize, String)> = self.bp_conditions.iter().filter(|((r, _), _)| r == res).map(|((_, l), c)| (*l, c.clone())).collect();
        self.bp_conditions.retain(|(r, _), _| r != res);
        for (l, c) in conds {
            self.bp_conditions.insert((res.to_string(), place(l)), c);
        }
        self.breakpoints.insert(res.to_string(), moved);
        self.sync_breakpoints();
    }

    /// The text of a script: the open buffer if it's open, else the file.
    pub fn script_text(&self, res: &str) -> String {
        match self.scripts.get(res) {
            Some(s) => s.text.clone(),
            None => self.project.read_text(res).unwrap_or_default(),
        }
    }

    /// A script as the JLB it runs as (a neoScript turned into JLB; a typed one as it is).
    pub fn script_jlb(&self, res: &str) -> String {
        gex_script::casing::source(res, self.script_text(res))
    }

    /// Makes a new script file for an object and attaches it.
    pub fn new_script_for(&mut self, id: ObjectId, neo: bool) -> Option<String> {
        self.new_script_named(id, "", neo)
    }

    /// Turns a neoScript into the typed JLB script it runs as (next to it, with its name), and
    /// everything using it uses that instead. A copy of the neoScript goes to .trash.
    pub fn convert_neo(&mut self, res: &str) -> Result<String, String> {
        if self.playing.is_some() {
            return Err("stop the game first".into());
        }
        self.save_script(res);
        let path = self.project.res_to_path(res).ok_or("not a project file")?;
        let text = gex_core::disk::read_to_string(&path).map_err(|e| e.to_string())?;
        let stamp = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let kept = self.project.dir.join(".trash").join(stamp.to_string()).join(res.trim_start_matches("res://"));
        let _ = gex_core::disk::create_dir_all(kept.parent().unwrap());
        gex_core::disk::write(&kept, &text).map_err(|e| e.to_string())?;
        let jlb = gex_core::neo::source(res, text.clone());
        let jlb = jlb.replacen(">> Made from a neoScript: change the sheet, not this.", &format!(">> Made from the neoScript {}.", gex_core::neo::script_name(res)), 1);
        let dir = res.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_else(|| "res:/".into());
        let dir = if dir.ends_with(":/") { format!("{}/", dir) } else { dir };
        let name = crate::files::free_name(&self.project, &dir, &format!("{}.jlb", gex_core::neo::script_name(res))).ok_or("no free name")?;
        let new_name = name.rsplit('/').next().unwrap_or(&name).to_string();
        gex_core::disk::write(&path, jlb).map_err(|e| e.to_string())?;
        self.scripts.remove(res);
        let new = match self.rename_asset(res, &new_name) {
            Ok(n) => n,
            Err(e) => {
                let _ = gex_core::disk::write(&path, &text);
                return Err(e);
            }
        };
        // (Undo takes the renaming and the new text back together.)
        self.file_undo.pop();
        self.file_undo.push(FileOp::Converted { old: res.to_string(), new: new.clone(), text });
        self.open_script(&new, None);
        Ok(new)
    }

    /// Adds an event to an object the way picking it from "Add event" does: in a script of
    /// its own named after the object and the event ("bullet_step"), made and attached if it
    /// isn't there yet, and opened at the event.
    pub fn add_event_script(&mut self, id: ObjectId, signature: &str) {
        let event: String = signature.chars().take_while(|c| *c != '(').collect();
        let event = event.trim_start_matches("on_").to_string();
        let wanted = format!("{}_{}.jlb", Self::script_base(&self.tree.objects[id].name), event);
        // The event may be there already, in any of the object's scripts: go to it.
        let def = format!("{}(", signature.chars().take_while(|c| *c != '(').collect::<String>());
        let scripts = self.tree.objects[id].scripts.clone();
        let has = |s: &&String| {
            let text = self.scripts.get(*s).map(|o| o.text.clone()).or_else(|| self.project.read_text(s).ok()).unwrap_or_default();
            text.lines().any(|l| gex_script::casing::def_rest(l).is_some_and(|r| r.starts_with(&def)))
        };
        let have = scripts.iter().find(has).or_else(|| scripts.iter().find(|s| s.rsplit('/').next() == Some(wanted.as_str()))).cloned();
        if let Some(res) = have.or_else(|| self.new_script_named(id, &event, false)) {
            self.add_event(&res, signature);
        }
    }

    /// A file name for an object's script: its name in lowercase with underscores.
    pub(crate) fn script_base(name: &str) -> String {
        let base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
        if base.is_empty() { "script".to_string() } else { base }
    }

    /// The name a new script for an object starts as ("player", "player_2"...), for asking.
    pub fn new_script_suggestion(&self, id: ObjectId, neo: bool) -> String {
        let ext = if neo { "neo" } else { "jlb" };
        let base = Self::script_base(&self.tree.objects[id].name);
        let dir = self.script_dir();
        let mut name = base.clone();
        let mut i = 2;
        while self.project.res_to_path(&format!("{}/{}.{}", dir, name, ext)).is_some_and(|p| p.fs_exists()) {
            name = format!("{}_{}", base, i);
            i += 1;
        }
        name
    }

    /// Where new scripts for this blueprint's objects go: beside it.
    pub(crate) fn script_dir(&self) -> String {
        self.blueprint_res.as_deref().and_then(|r| r.rsplit_once('/')).map(|(d, _)| d.trim_end_matches('/').to_string()).filter(|d| d.len() > "res:/".len()).unwrap_or_else(|| "res:/".into())
    }

    /// A script with the name given (asked for in Events → New script), attached and opened.
    pub fn new_script_called(&mut self, id: ObjectId, name: &str, neo: bool) -> Result<String, String> {
        let ext = if neo { "neo" } else { "jlb" };
        let name = name.trim().trim_end_matches(&format!(".{}", ext)).trim();
        let clean: String = name.chars().map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        if clean.is_empty() {
            return Err("give it a name".into());
        }
        let res = format!("{}/{}.{}", self.script_dir(), clean, ext);
        let p = self.project.res_to_path(&res).ok_or("not a project folder")?;
        if p.fs_exists() {
            return Err(format!("there's already a {}.{} here", clean, ext));
        }
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { format!(">> {}'s script. `self` is the object.\n", self.tree.objects[id].name) };
        let _ = gex_core::disk::create_dir_all(p.parent().ok_or("no folder")?);
        gex_core::disk::write(&p, text).map_err(|e| format!("couldn't make {}: {}", res, e))?;
        self.will_change("script");
        self.tree.objects[id].scripts.push(res.clone());
        self.open_script(&res, None);
        self.file_undo.push(FileOp::Created(vec![res.clone()]));
        Ok(res)
    }

    /// Makes a script for an object, attaches and opens it. `event`: the event it's for
    /// (part of its name), or "" for a general script.
    pub(crate) fn new_script_named(&mut self, id: ObjectId, event: &str, neo: bool) -> Option<String> {
        let ext = if neo { "neo" } else { "jlb" };
        let base = Self::script_base(&self.tree.objects[id].name);
        let base = if event.is_empty() { base } else { format!("{}_{}", base, event) };
        // Next to the blueprint it's for (no folders are made for you).
        let dir = self.blueprint_res.as_deref().and_then(|r| r.rsplit_once('/')).map(|(d, _)| d.trim_end_matches('/').to_string()).filter(|d| d.len() > "res:/".len()).unwrap_or_else(|| "res:/".into());
        let mut res = format!("{}/{}.{}", dir, base, ext);
        let mut i = 2;
        while self.project.res_to_path(&res).is_some_and(|p| p.fs_exists()) {
            res = format!("{}/{}_{}.{}", dir, base, i, ext);
            i += 1;
        }
        let text = if neo { gex_core::neo::to_text(&gex_core::neo::new_sheet()) } else { format!(">> {}'s script. `self` is the object.\n", self.tree.objects[id].name) };
        let p = self.project.res_to_path(&res)?;
        let _ = gex_core::disk::create_dir_all(p.parent()?);
        if let Err(e) = gex_core::disk::write(&p, text) {
            self.log(LogKind::Error, format!("couldn't make {}: {}", res, e));
            return None;
        }
        self.will_change("script");
        self.tree.objects[id].scripts.push(res.clone());
        self.open_script(&res, None);
        Some(res)
    }

    /// Adds an event function to a script (if it isn't there) and opens it there.
    pub fn add_event(&mut self, res: &str, signature: &str) {
        self.open_script(res, None);
        let name: String = signature.chars().take_while(|c| *c != '(').collect();
        let Some(s) = self.scripts.get_mut(res) else { return };
        let line = s.text.lines().position(|l| {
            let l = l.trim_start();
            gex_script::casing::def_rest(l).is_some_and(|r| r.starts_with(&format!("{}(", name)))
        });
        let line = match line {
            Some(l) => l + 1,
            None => {
                if !s.text.ends_with('\n') && !s.text.is_empty() {
                    s.text.push('\n');
                }
                let at = s.text.lines().count() + 2;
                s.text.push_str(&format!("\ndef {} {{\n\t\n}}\n", signature));
                at
            }
        };
        s.goto_line = Some(line + 1);
    }

    // ---------- playing ----------
}
