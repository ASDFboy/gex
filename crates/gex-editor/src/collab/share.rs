//! Working together: what this computer sends (its changes, assets, where everyone is) and what the people in a session can do.

use super::*;

impl Session {
    /// Mounted files (Half-Life 2, asset folders) the project uses but a computer doesn't have:
    /// offered by the host, asked for when a read misses, sent a few MB at a time, and kept in
    /// the project's hidden .gex/remote folder. Half-Life 2 is never sent whole: only the files
    /// the project names, and the ones those need (models' textures, maps' materials), as
    /// they're read.
    pub(crate) fn assets(&mut self, st: &mut EditorState) {
        if !self.ready || !self.opened {
            return;
        }
        // The host learns which mounts this computer has (to fetch files only it has).
        if !self.host {
            let mine: Vec<String> = st.vfs.mounts.iter().map(|m| m.scheme.clone()).collect();
            if self.told_schemes.as_ref() != Some(&mine) {
                self.send_all(&M::Schemes { schemes: mine.clone() });
                self.told_schemes = Some(mine);
            }
        }
        // What couldn't be read here: ask for it (each once).
        let misses: Vec<String> = gex_assets::vfs::take_misses(&st.project.dir).into_iter().filter(|p| mounted(p).is_some() && !self.asked_assets.contains(p)).collect();
        if !misses.is_empty() {
            self.ask(&misses);
        }
        // Hosting: offer soon after the project changes, and now and then (files in mounted
        // folders changed outside GEX), while someone's here.
        let since = self.refs_at.elapsed();
        if self.host && (since > Duration::from_secs(5) || (self.refs_dirty && since > Duration::from_secs(1))) && self.peers.iter().any(|p| p.stage == Stage::Ready && p.synced_sent) {
            self.offer(st);
        }
        // Sending what was asked for.
        for p in &mut self.peers {
            while p.link.backlog() < (8 << 20) {
                let Some(path) = p.assets.pop_front() else { break };
                match st.vfs.read(&path) {
                    Ok(b) if b.len() as u64 <= MAX_FILE => p.send_asset(&path, &b),
                    _ => p.send(&M::NoAsset { path }),
                }
                self.busy = true;
            }
        }
        // Everything shown loads again, but not for every file of a batch.
        if self.reload && self.reload_at.elapsed() >= RELOAD_EVERY {
            self.reload = false;
            self.reload_at = Instant::now();
            if let Some(r) = &mut st.renderer {
                r.reload_textures();
            }
        }
    }

    /// Asks for mounted files: joined, the host; hosting, whoever has that mount.
    pub(crate) fn ask(&mut self, paths: &[String]) {
        self.asked_assets.extend(paths.iter().cloned());
        self.fetching.extend(paths.iter().cloned());
        if !self.host {
            self.send_all(&M::NeedAssets { paths: paths.to_vec() });
            return;
        }
        let mut by_peer: HashMap<usize, Vec<String>> = HashMap::new();
        for path in paths {
            let Some((scheme, _)) = mounted(path) else { continue };
            if let Some(i) = self.peers.iter().position(|p| p.stage == Stage::Ready && p.schemes.iter().any(|s| s == scheme)) {
                let owner = self.peers[i].id;
                let w = self.waiting.entry(path.clone()).or_insert((owner, Vec::new()));
                if !w.1.contains(&self.me) {
                    w.1.push(self.me);
                }
                by_peer.entry(i).or_default().push(path.clone());
            } else {
                self.fetching.remove(path);
            }
        }
        for (i, paths) in by_peer {
            self.peers[i].send(&M::NeedAssets { paths });
        }
    }

    /// Every mounted file the project names (in blueprints, scripts, animations, settings, and
    /// the open blueprints' and scripts' unsaved changes): what others need to see and hear it.
    /// Project files are only read again when they change.
    pub(crate) fn asset_refs(&mut self, st: &EditorState, schemes: &[String]) -> HashSet<String> {
        let mut all = Vec::new();
        let mut seen = HashSet::new();
        for (rel, len, m) in walk(&st.project.dir) {
            if ![".jblueprint", ".jlb", ".neo", ".anim", ".jproj", ".ron", ".json", ".txt", ".vmt"].iter().any(|e| rel.ends_with(e)) {
                continue;
            }
            seen.insert(rel.clone());
            match self.file_refs.get(&rel) {
                Some((l, mm, r)) if *l == len && *mm == m => all.extend(r.iter().cloned()),
                _ => {
                    let mut r = Vec::new();
                    if let Ok(t) = gex_core::disk::read_to_string(st.project.dir.join(&rel)) {
                        find_refs(&t, &mut r);
                    }
                    r.sort();
                    r.dedup();
                    all.extend(r.iter().cloned());
                    self.file_refs.insert(rel, (len, m, r));
                }
            }
        }
        self.file_refs.retain(|k, _| seen.contains(k));
        for t in std::iter::once(&st.tree).chain(st.docs.iter().map(|d| &d.tree)) {
            for (_, o) in t.objects.iter() {
                for v in o.props.values() {
                    variant_refs(v, &mut all);
                }
            }
        }
        for sc in st.scripts.values() {
            find_refs(&sc.text, &mut all);
        }
        all.into_iter().filter(|r| mounted(r).is_some_and(|(sch, _)| schemes.iter().any(|x| x == sch))).collect()
    }

    /// Hosting: offers everyone the mounted files the project names (they ask for what they
    /// lack), and again when one changes (a picture redrawn in a mounted folder).
    pub(crate) fn offer(&mut self, st: &EditorState) {
        self.refs_dirty = false;
        self.refs_at = Instant::now();
        let mut schemes: Vec<String> = st.vfs.mounts.iter().map(|m| m.scheme.clone()).collect();
        for p in &self.peers {
            schemes.extend(p.schemes.iter().cloned());
        }
        for e in gex_core::disk::read_dir(st.project.dir.join(gex_assets::vfs::REMOTE_DIR)).into_iter().flatten().flatten() {
            schemes.push(e.file_name().to_string_lossy().into_owned());
        }
        schemes.sort();
        schemes.dedup();
        let refs = self.asset_refs(st, &schemes);
        let mut lacking = Vec::new();
        let mut items = Vec::new();
        for r in refs {
            // Files in mounted folders can change; a game's files don't.
            let m = st.vfs.folder_file(&r).and_then(|f| gex_core::disk::metadata(f).ok()).map(|m| modified(&m)).unwrap_or(0);
            let h = match self.ref_hashes.get(&r) {
                Some((mm, h)) if *mm == m => *h,
                _ => match st.vfs.read(&r) {
                    Ok(b) => {
                        let h = fnv(&b);
                        self.ref_hashes.insert(r.clone(), (m, h));
                        h
                    }
                    Err(_) => {
                        if !self.asked_assets.contains(&r) {
                            lacking.push(r);
                        }
                        continue;
                    }
                },
            };
            items.push((r, h));
        }
        // Named but not here either: from whoever has it.
        if !lacking.is_empty() {
            self.ask(&lacking);
        }
        for p in &mut self.peers {
            if p.stage != Stage::Ready || !p.synced_sent {
                continue;
            }
            let new: Vec<(String, u64)> = items.iter().filter(|(r, h)| p.offered.get(r) != Some(h)).cloned().collect();
            if !new.is_empty() {
                p.offered.extend(new.iter().cloned());
                p.send(&M::Offer { items: new });
            }
        }
    }

    /// A mounted file arrived: kept with the project, and whoever waited for it gets it.
    pub(crate) fn asset_arrived(&mut self, st: &mut EditorState, path: &str, bytes: &[u8]) {
        if bytes.len() as u64 > MAX_FILE || !(self.asked_assets.contains(path) || self.waiting.contains_key(path)) {
            return;
        }
        self.fetching.remove(path);
        let Some(f) = remote_file(st, path) else { return };
        if let Some(d) = f.parent() {
            let _ = gex_core::disk::create_dir_all(d);
        }
        if gex_core::disk::write(&f, bytes).is_err() {
            return;
        }
        self.reload = true;
        st.previews.forget(path);
        if self.host {
            self.refs_dirty = true;
            for w in self.waiting.remove(path).map(|w| w.1).unwrap_or_default() {
                if let Some(p) = self.peers.iter_mut().find(|p| p.id == w) {
                    p.assets.push_back(path.to_string());
                }
            }
        }
    }

    /// Objects changed here in one blueprint since the last look: sent on (or, view-only,
    /// put back).
    pub(crate) fn blueprint_changes(&mut self, st: &mut EditorState, res: &str) {
        if !self.bps.get(res).is_some_and(|b| b.ready) {
            return;
        }
        let Some(tree) = open_tree_mut(st, res) else { return };
        fix_uids(tree);
        let now = flat(tree);
        let bp = self.bps.get_mut(res).unwrap();
        let patches = diff(&bp.flat, &now);
        if patches.is_empty() {
            return;
        }
        if !self.editor {
            let back = diff(&now, &bp.flat);
            if let Some(t) = open_tree_mut(st, res) {
                patch_tree(t, &back);
            }
            return;
        }
        bp.flat = now;
        self.refs_dirty = true;
        if !self.host {
            for p in &patches {
                for f in p.fields() {
                    *bp.pending.entry((p.uid, f)).or_default() += 1;
                }
            }
        }
        let m = M::Objects { res: res.to_string(), from: self.me, patches };
        self.send_all(&m);
    }

    /// Typing here in one script since the last look: sent on (or, view-only, put back).
    pub(crate) fn script_changes(&mut self, st: &mut EditorState, res: &str) {
        let Some(s) = st.scripts.get_mut(res) else { return };
        let Some(d) = self.scripts.get_mut(res) else { return };
        if !d.ready || s.text == d.text {
            return;
        }
        if !self.editor {
            s.text = d.text.clone();
            return;
        }
        if self.host {
            if let Some(op) = text_diff(&d.text, &s.text) {
                d.text = s.text.clone();
                d.rev += 1;
                d.log.push_back((d.rev, op.clone()));
                if d.log.len() > 2000 {
                    d.log.pop_front();
                }
                let m = M::Edit { res: res.to_string(), from: self.me, rev: d.rev, op };
                self.send_all(&m);
            }
        } else if d.inflight.is_none() {
            if let Some(op) = text_diff(&d.text, &s.text) {
                d.text = s.text.clone();
                d.inflight = Some(op.clone());
                let m = M::Edit { res: res.to_string(), from: self.me, rev: d.rev, op };
                self.send_all(&m);
            }
        }
    }

    pub(crate) fn local_changes(&mut self, st: &mut EditorState) {
        // Scripts and blueprints opened or closed here.
        // (Pictures open in the Sprite editor go over as files when they're saved.)
        let shared = |k: &String| !crate::pixel::is_pixel(k);
        if st.scripts.keys().filter(|k| shared(k)).count() != self.open_scripts.len() || st.scripts.keys().filter(|k| shared(k)).any(|k| !self.open_scripts.contains(k)) {
            let scripts: HashSet<String> = st.scripts.keys().filter(|k| shared(k)).cloned().collect();
            for res in scripts.difference(&self.open_scripts.clone()) {
                if self.host {
                    match self.scripts.get(res) {
                        // Changed by others while closed here: open it as it is now.
                        Some(d) => {
                            let text = d.text.clone();
                            if let Some(s) = st.scripts.get_mut(res) {
                                s.text = text;
                            }
                        }
                        None => {
                            let text = st.scripts[res].text.clone();
                            self.scripts.insert(res.clone(), Doc::new(text, true));
                        }
                    }
                } else {
                    // Back in after a drop: keep the base, so what was typed meanwhile is kept.
                    match self.scripts.get_mut(res) {
                        Some(d) => d.ready = false,
                        None => {
                            let text = st.scripts[res].text.clone();
                            self.scripts.insert(res.clone(), Doc::new(text, false));
                        }
                    }
                    self.send_all(&M::OpenScript { res: res.clone() });
                }
            }
            if !self.host {
                self.scripts.retain(|r, _| scripts.contains(r));
            }
            self.open_scripts = scripts;
        }
        let bps = open_bps(st);
        if bps != self.open_bps {
            for res in bps.difference(&self.open_bps.clone()) {
                if self.host {
                    match self.bps.get(res) {
                        Some(bp) => {
                            let host = bp.flat.clone();
                            adopt_uids(st, res, &host);
                            let here = open_tree(st, res).map(flat).unwrap_or_default();
                            apply_to_open(st, res, &diff(&here, &host));
                        }
                        None => {
                            if let Some(t) = open_tree_mut(st, res) {
                                fix_uids(t);
                            }
                            let f = open_tree(st, res).map(flat).unwrap_or_default();
                            self.bps.insert(res.clone(), Bp { flat: f, pending: HashMap::new(), ready: true });
                        }
                    }
                } else {
                    if !self.bps.contains_key(res) {
                        if let Some(t) = open_tree_mut(st, res) {
                            fix_uids(t);
                        }
                        let f = open_tree(st, res).map(flat).unwrap_or_default();
                        self.bps.insert(res.clone(), Bp { flat: f, pending: HashMap::new(), ready: false });
                    }
                    self.send_all(&M::OpenBp { res: res.clone() });
                }
            }
            if !self.host {
                self.bps.retain(|r, _| bps.contains(r));
            }
            self.open_bps = bps;
        }
        // Typing: every frame (one comparison per open script when nothing changed).
        let tracked: Vec<String> = self.scripts.keys().filter(|r| st.scripts.contains_key(*r)).cloned().collect();
        for r in tracked {
            self.script_changes(st, &r);
        }
        // Objects: the blueprint being edited 10 times a second while it's worked on, otherwise
        // (others' changes arriving, nothing done here) once a second; the others once a second.
        let big = st.tree.objects.len() > 3000;
        let since = self.objects_at.elapsed();
        let working = self.last_input.elapsed() < Duration::from_millis(600);
        if since > Duration::from_secs(1) || (working && since > Duration::from_millis(if big { 250 } else { 100 })) {
            self.objects_at = Instant::now();
            if let Some(res) = st.blueprint_res.clone() {
                self.blueprint_changes(st, &res);
                // Only needed to draw what others have selected here.
                if self.people.iter().any(|p| p.p.bp == res && !p.p.sel.is_empty()) {
                    self.ids = (res, st.tree.objects.iter().map(|(id, o)| (o.uid, id)).collect());
                } else if !self.ids.1.is_empty() {
                    self.ids = (String::new(), HashMap::new());
                }
            }
        }
        if self.others_at.elapsed() > Duration::from_secs(1) {
            self.others_at = Instant::now();
            let others: Vec<String> = st.docs.iter().filter_map(|d| d.blueprint_res.clone()).collect();
            for r in others {
                self.blueprint_changes(st, &r);
            }
        }
    }

    pub(crate) fn presence(&mut self, st: &EditorState) {
        let recent = |f: u64| self.frame.saturating_sub(f) <= 2;
        if !recent(self.cursor_frame) {
            self.local.cursor = None;
        }
        if !recent(self.caret_frame) {
            self.local.caret = None;
            self.local.script.clear();
        }
        if self.presence_at.elapsed() <= Duration::from_millis(66) {
            return;
        }
        self.local.bp = st.blueprint_res.clone().unwrap_or_default();
        self.local.mode3d = st.mode_3d;
        self.local.cam2 = [st.cam2.center.x, st.cam2.center.y, st.cam2.zoom];
        let c = &st.cam3;
        self.local.cam3 = [c.target.x, c.target.y, c.target.z, c.yaw, c.pitch, c.distance];
        let tree = &st.tree;
        let mut sel: Vec<u64> = st.selection.iter().chain(st.selected.iter()).filter(|i| tree.contains(**i)).map(|i| tree.objects[*i].uid).collect();
        sel.sort_unstable();
        sel.dedup();
        self.local.sel = sel;
        if self.sent.as_ref() != Some(&self.local) {
            self.presence_at = Instant::now();
            self.sent = Some(self.local.clone());
            let m = M::Presence { id: self.me, p: self.local.clone() };
            self.send_all(&m);
        }
    }

    /// Following someone: their blueprint, their view, the script they type in.
    pub(crate) fn follow(&mut self, st: &mut EditorState) {
        let Some(id) = self.following else { return };
        let Some(p) = self.people.iter().find(|x| x.id == id).map(|x| x.p.clone()) else {
            self.following = None;
            return;
        };
        if !p.bp.is_empty() && st.blueprint_res.as_deref() != Some(p.bp.as_str()) && st.playing.is_none() && safe_res(&p.bp) {
            st.open_blueprint(&p.bp);
        }
        st.mode_3d = p.mode3d;
        st.cam2.center = gex_core::glam::Vec2::new(p.cam2[0], p.cam2[1]);
        st.cam2.zoom = p.cam2[2].max(0.001);
        st.cam3.target = gex_core::glam::Vec3::new(p.cam3[0], p.cam3[1], p.cam3[2]);
        (st.cam3.yaw, st.cam3.pitch, st.cam3.distance) = (p.cam3[3], p.cam3[4], p.cam3[5].max(0.01));
        st.cam_fitted = true;
        if !p.script.is_empty() && p.script != self.followed_script && safe_res(&p.script) {
            let text = st.script_text(&p.script);
            let line = p.caret.map(|c| text.chars().take(c as usize).filter(|ch| *ch == '\n').count() + 1);
            st.open_script(&p.script, line);
        }
        self.followed_script = p.script;
    }

    /// The host started playing together: play too, and join the host's game.
    pub(crate) fn start_play(&mut self, st: &mut EditorState) {
        if self.host {
            // The host's game ended: everyone's ends too.
            if self.playing_together.is_some() && st.playing.is_none() {
                self.playing_together = None;
                self.game_in = None;
                self.send_all(&M::StopPlay);
            }
            return;
        }
        if std::mem::take(&mut self.stop_play) && self.playing_together.take().is_some() {
            for p in &mut self.peers {
                p.game = None;
            }
            if st.playing.is_some() {
                st.stop();
                self.chat.push(ChatLine { from: 0, name: String::new(), text: "The host stopped the game.".into() });
            }
        }
        let Some(bp) = self.play.take() else { return };
        // A game of its own running here gives way to the one played together.
        if st.playing.is_some() {
            st.stop();
        }
        if st.blueprint_res.as_deref() != Some(bp.as_str()) {
            st.open_blueprint(&bp);
        }
        st.play();
        let Some(host) = self.peers.iter_mut().find(|p| p.stage == Stage::Ready) else { return };
        if let Some(p) = &st.playing {
            let (game, mine) = gex_script::wire::Conn::pipe(("the host's game", "this game"));
            p.handle.go_online(gex_script::thread::NetStart::JoinPipe(game));
            host.game = Some(mine);
            self.playing_together = Some(bp);
            self.chat.push(ChatLine { from: 0, name: String::new(), text: "Playing together: your game joined the host's.".into() });
        }
    }

    /// Hosting: play the blueprint open here, and everyone else's GEX joins the game.
    pub fn play_together(&mut self, st: &mut EditorState) {
        if !self.host {
            return;
        }
        if st.playing.is_none() {
            st.play();
        }
        let Some(p) = &st.playing else { return };
        if self.game_in.is_some() {
            return;
        }
        // The others' games come in through Work together (and the relay): no port to open.
        let (tx, rx) = std::sync::mpsc::channel();
        p.handle.go_online(gex_script::thread::NetStart::HostPipes(rx));
        let bp = st.blueprint_res.clone().unwrap_or_default();
        self.playing_together = Some(bp.clone());
        for peer in &mut self.peers {
            if peer.stage == Stage::Ready && peer.synced_sent {
                super::game_pipe(&tx, peer);
                peer.send(&M::Play { bp: bp.clone() });
            }
        }
        self.game_in = Some(tx);
        self.chat.push(ChatLine { from: 0, name: String::new(), text: "Playing together: everyone's game joins this one.".into() });
    }

    pub fn say(&mut self, text: &str) {
        let text = clean_text(text);
        if text.trim().is_empty() {
            return;
        }
        let (me, name) = (self.me, self.name.clone());
        self.chat.push(ChatLine { from: me, name, text: text.clone() });
        self.send_all(&M::Chat { from: me, text });
    }

    /// Hosting: let someone change things, or not.
    pub fn set_editor(&mut self, id: u32, editor: bool) {
        if !self.host {
            return;
        }
        if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
            p.editor = editor;
        }
        if let Some(x) = self.people.iter_mut().find(|x| x.id == id) {
            x.editor = editor;
        }
        self.send_all(&M::Role { id, editor });
    }

    /// Hosting: remove someone (and keep their computer out for this session).
    pub fn kick(&mut self, id: u32) {
        if !self.host {
            return;
        }
        if let Some(p) = self.peers.iter_mut().find(|p| p.id == id) {
            p.send(&M::Kicked);
            p.link.close_after_sending();
            if let Some(ip) = p.ip {
                self.banned.insert(ip);
            }
        }
    }

    /// What someone is doing, in words.
    pub fn doing(p: &Presence) -> String {
        if !p.script.is_empty() {
            return format!("typing in {}", p.script.trim_start_matches("res://"));
        }
        if p.bp.is_empty() {
            "looking around".into()
        } else {
            format!("in {}", p.bp.trim_start_matches("res://"))
        }
    }
}
