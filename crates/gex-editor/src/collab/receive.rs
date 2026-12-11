//! Working together: what the host and the others do with each message that arrives.

use super::*;

impl Session {
    pub(crate) fn host_message(&mut self, ctx: &egui::Context, i: usize, m: M, st: Option<&mut EditorState>) {
        let pid = self.peers[i].id;
        let editor = self.peers[i].editor;
        if self.peers[i].stage == Stage::Keyed {
            // The first message that opens proves the code; it must be the hello.
            let M::Hello { name } = m else {
                self.peers[i].link.close();
                return;
            };
            if self.people.len() + 1 >= MAX_PEOPLE {
                let p = &mut self.peers[i];
                p.send(&M::Refused { reason: "the session is full".into() });
                p.link.close_after_sending();
                return;
            }
            let id = self.next_id;
            self.next_id += 1;
            let person = Person { id, name: clean_name(&name, id), editor: true, p: Presence::default() };
            let mut people = vec![Person { id: self.me, name: self.name.clone(), editor: true, p: self.local.clone() }];
            people.extend(self.people.iter().cloned());
            let files = self.files.iter().map(|(k, f)| (k.clone(), f.len, f.hash)).collect();
            let welcome = M::Welcome { id, project: self.project.clone(), people, files, token: self.token.clone() };
            let p = &mut self.peers[i];
            p.id = id;
            p.stage = Stage::Ready;
            p.send(&welcome);
            self.send_except(id, &M::Joined { person: person.clone() });
            self.chat.push(ChatLine { from: 0, name: String::new(), text: format!("{} joined", person.name) });
            self.people.push(person);
            return;
        }
        match m {
            M::Schemes { schemes } => {
                self.peers[i].schemes = schemes.into_iter().filter(|x| x.len() <= 32 && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).take(32).collect();
                self.refs_dirty = true;
            }
            M::NeedAssets { paths } => {
                let Some(st) = st else { return };
                for path in paths.into_iter().take(5000) {
                    let Some(scheme) = mounted(&path).filter(|(sc, rel)| st.vfs.remote_path(sc, rel).is_some()).map(|(sc, _)| sc.to_string()) else {
                        self.peers[i].send(&M::NoAsset { path: path.clone() });
                        continue;
                    };
                    let here = st.vfs.has_locally(&path) || remote_file(st, &path).is_some_and(|p| p.fs_is_file());
                    if !here {
                        // Someone else has it mounted: fetch it through here.
                        if let Some(owner) = self.peers.iter().position(|p| p.id != pid && p.stage == Stage::Ready && p.schemes.contains(&scheme)) {
                            let oid = self.peers[owner].id;
                            let w = self.waiting.entry(path.clone()).or_insert((oid, Vec::new()));
                            let first = w.1.is_empty();
                            if !w.1.contains(&pid) {
                                w.1.push(pid);
                            }
                            if first {
                                self.peers[owner].send(&M::NeedAssets { paths: vec![path] });
                            }
                            continue;
                        }
                    }
                    self.peers[i].assets.push_back(path);
                }
            }
            M::NoAsset { path } => {
                self.fetching.remove(&path);
                for w in self.waiting.remove(&path).map(|w| w.1).unwrap_or_default() {
                    if let Some(p) = self.peers.iter_mut().find(|p| p.id == w) {
                        p.send(&M::NoAsset { path: path.clone() });
                    }
                }
            }
            M::Need { paths } => {
                let p = &mut self.peers[i];
                p.queue.extend(paths.into_iter().filter(|x| self.files.contains_key(x)));
                p.asked = true;
                p.synced_sent = false;
            }
            M::Gone { path } if editor => {
                if safe_path(&self.dir, &path).is_some() && self.files.contains_key(&path) {
                    self.remove_file(&path);
                    self.send_except(pid, &M::Gone { path });
                }
            }
            M::Presence { p, .. } => {
                if let Some(x) = self.people.iter_mut().find(|x| x.id == pid) {
                    x.p = p.clone();
                }
                self.send_except(pid, &M::Presence { id: pid, p });
            }
            M::Chat { text, .. } => {
                let text = clean_text(&text);
                if text.trim().is_empty() {
                    return;
                }
                let name = self.people.iter().find(|x| x.id == pid).map(|x| x.name.clone()).unwrap_or_default();
                self.chat_line(pid, name, text.clone());
                self.send_except(pid, &M::Chat { from: pid, text });
            }
            M::Objects { res, patches, .. } => {
                let Some(st) = st else { return };
                if !safe_res(&res) {
                    return;
                }
                if !self.bps.contains_key(&res) {
                    let f = read_bp_flat(st, &res);
                    self.bps.insert(res.clone(), Bp { flat: f, pending: HashMap::new(), ready: true });
                }
                // Changes made here since the last look go first.
                self.blueprint_changes(st, &res);
                if !editor {
                    // View-only: they get the shared state back.
                    let patches = self.bps[&res].flat.iter().map(|(u, e)| Patch::full(*u, e)).collect();
                    self.peers[i].send(&M::BpState { res, patches });
                    return;
                }
                let bp = self.bps.get_mut(&res).unwrap();
                let touched = touched_parents(&patches, &bp.flat);
                let mut took: Vec<Patch> = patches.into_iter().filter(|p| patch_flat(&mut bp.flat, p)).collect();
                apply_to_open(st, &res, &took);
                // Children's order as it came out here is what everyone gets (two people adding
                // to one parent at once would otherwise end up in different orders).
                if let Some(t) = open_tree(st, &res) {
                    for (u, kids) in kids_now(t, &touched) {
                        if let Some(e) = bp.flat.get_mut(&u) {
                            e.kids = kids.clone();
                        }
                        match took.iter_mut().find(|p| p.uid == u && !p.gone) {
                            Some(p) => p.kids = Some(kids),
                            None => took.push(Patch { uid: u, kids: Some(kids), ..Default::default() }),
                        }
                    }
                }
                self.refs_dirty = true;
                self.edited_at.insert(res.clone(), Instant::now());
                // Everyone, the sender too: that's how it knows its change got here.
                self.send_all(&M::Objects { res, from: pid, patches: took });
            }
            M::OpenBp { res } => {
                let Some(st) = st else { return };
                if !safe_res(&res) {
                    return;
                }
                if !self.bps.contains_key(&res) {
                    let f = read_bp_flat(st, &res);
                    self.bps.insert(res.clone(), Bp { flat: f, pending: HashMap::new(), ready: true });
                } else {
                    self.blueprint_changes(st, &res);
                }
                let patches = self.bps[&res].flat.iter().map(|(u, e)| Patch::full(*u, e)).collect();
                self.peers[i].send(&M::BpState { res, patches });
            }
            M::OpenScript { res } => {
                let Some(st) = st else { return };
                if !safe_res(&res) {
                    return;
                }
                self.script_changes(st, &res);
                if !self.scripts.contains_key(&res) {
                    self.scripts.insert(res.clone(), Doc::new(read_script(st, &res), true));
                }
                let d = &self.scripts[&res];
                let m = M::ScriptState { res: res.clone(), rev: d.rev, text: d.text.clone() };
                self.peers[i].send(&m);
            }
            M::Edit { res, rev: base, op, .. } => {
                let Some(st) = st else { return };
                if !safe_res(&res) || op.t.len() > (8 << 20) {
                    return;
                }
                self.script_changes(st, &res);
                if !self.scripts.contains_key(&res) {
                    self.scripts.insert(res.clone(), Doc::new(read_script(st, &res), true));
                }
                let d = self.scripts.get_mut(&res).unwrap();
                if !editor || base > d.rev || base + (d.log.len() as u64) < d.rev {
                    // View-only, or too far behind to move past everything since: the text again.
                    let m = M::ScriptState { res: res.clone(), rev: d.rev, text: d.text.clone() };
                    self.peers[i].send(&m);
                    return;
                }
                let mut op = op;
                for (r, l) in &d.log {
                    if *r > base {
                        op = xf(&op, l, false);
                    }
                }
                apply_op(&mut d.text, &op);
                d.rev += 1;
                d.log.push_back((d.rev, op.clone()));
                if d.log.len() > 2000 {
                    d.log.pop_front();
                }
                let rev = d.rev;
                edit_open_script(ctx, st, &res, &op);
                if op.t.contains("://") {
                    self.refs_dirty = true;
                }
                self.edited_at.insert(res.clone(), Instant::now());
                self.send_all(&M::Edit { res, from: pid, rev, op });
            }
            _ => {}
        }
    }

    pub(crate) fn chat_line(&mut self, from: u32, name: String, text: String) {
        self.chat.push(ChatLine { from, name, text });
        if self.chat.len() > 200 {
            self.chat.remove(0);
        }
        self.unread += 1;
    }

    pub(crate) fn joined_message(&mut self, ctx: &egui::Context, m: M, st: Option<&mut EditorState>) {
        match m {
            M::Refused { reason } => {
                self.reconnect = None;
                self.ended = Some(reason);
            }
            M::Kicked => {
                self.reconnect = None;
                self.ended = Some("the host removed you from the session".into());
            }
            M::Welcome { id, project, people, files, token } => {
                self.me = id;
                self.editor = true;
                self.people = people;
                self.hello_at = None;
                if !self.opened {
                    self.project = project.clone();
                    self.dir = copy_dir(&self.base_dir, &project, &token);
                    let _ = gex_core::disk::create_dir_all(&self.dir);
                }
                self.token = token;
                // What this copy had in step with the host: before the connection dropped, or
                // the last time.
                let known: HashMap<String, u64> = if !self.files.is_empty() {
                    self.files.iter().map(|(k, f)| (k.clone(), f.hash)).collect()
                } else {
                    read_copy(&self.dir).filter(|c| c.id == self.token).map(|c| c.files).unwrap_or_default()
                };
                self.files.clear();
                let theirs: HashSet<String> = files.iter().map(|f| f.0.clone()).collect();
                let mut need = Vec::new();
                let mut backed = 0;
                self.total = 0;
                self.got = 0;
                for (rel, len, hash) in files {
                    let Some(p) = safe_path(&self.dir, &rel) else { continue };
                    let here = gex_core::disk::read(&p).ok();
                    let h = here.as_deref().map(fnv);
                    if h == Some(hash) {
                        if let Ok(m) = gex_core::disk::metadata(&p) {
                            self.files.insert(rel.clone(), FileInfo { len, modified: modified(&m), hash });
                        }
                        continue;
                    }
                    // Changed here while not in step: if the host's is as it was, this one is
                    // shared once in step; if both changed, this one's kept beside the project
                    // and the host's replaces it.
                    if let (Some(b), Some(h)) = (&here, h) {
                        let was = known.get(&rel).copied();
                        if was != Some(h) {
                            if was == Some(hash) {
                                continue;
                            }
                            if self.back_up(&rel, b) {
                                backed += 1;
                            }
                        }
                    }
                    self.total += len;
                    need.push(rel);
                }
                // Gone at the host meanwhile: gone here too (unless changed here: then it's
                // shared again once in step).
                if !known.is_empty() {
                    for (rel, _, _) in walk(&self.dir) {
                        if !theirs.contains(&rel) && known.get(&rel).is_some_and(|k| gex_core::disk::read(self.dir.join(&rel)).is_ok_and(|b| fnv(&b) == *k)) {
                            self.remove_file(&rel);
                        }
                    }
                }
                if backed > 0 {
                    let line = format!("{} file{} you changed while not connected {} replaced by the host's; yours are in \"{} (your changes)\".", backed, if backed == 1 { "" } else { "s" }, if backed == 1 { "was" } else { "were" }, self.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                    self.chat.push(ChatLine { from: 0, name: String::new(), text: line });
                }
                if self.reconnect.is_none() {
                    self.status = format!("Getting {} ({} files)…", project, need.len());
                }
                if let Some(h) = self.peers.first_mut() {
                    h.send(&M::Need { paths: need });
                }
            }
            M::Synced => {
                let back = self.reconnect.take().is_some();
                self.ready = true;
                self.status = format!("Working on {} together", self.project);
                // Files here the host doesn't have (made here while not connected) are shared.
                self.scan(false);
                self.save_copy();
                if back {
                    self.asked_assets.clear();
                    self.fetching.clear();
                    self.told_schemes = None;
                    // Back in: ask for everything open again (changes made meanwhile are kept
                    // and sent on top).
                    self.open_bps.clear();
                    self.open_scripts.clear();
                    self.sent = None;
                    self.chat.push(ChatLine { from: 0, name: String::new(), text: "Back in.".into() });
                }
            }
            M::Gone { path } => {
                if self.ready {
                    self.remove_file(&path);
                }
            }
            M::Joined { person } => {
                self.chat.push(ChatLine { from: 0, name: String::new(), text: format!("{} joined", person.name) });
                self.people.retain(|x| x.id != person.id);
                self.people.push(person);
            }
            M::Left { id } => {
                if let Some(p) = self.people.iter().find(|x| x.id == id) {
                    let line = format!("{} left", p.name);
                    self.chat.push(ChatLine { from: 0, name: String::new(), text: line });
                }
                self.people.retain(|x| x.id != id);
                if self.following == Some(id) {
                    self.following = None;
                }
            }
            M::Presence { id, p } => {
                if let Some(x) = self.people.iter_mut().find(|x| x.id == id) {
                    x.p = p;
                }
            }
            M::Chat { from, text } => {
                let name = self.people.iter().find(|x| x.id == from).map(|x| x.name.clone()).unwrap_or_default();
                self.chat_line(from, name, clean_text(&text));
            }
            M::Role { id, editor } => {
                if id == self.me {
                    self.editor = editor;
                    let t = if editor { "You can make changes again." } else { "You're view-only now: your changes aren't shared." };
                    self.chat.push(ChatLine { from: 0, name: String::new(), text: t.into() });
                } else if let Some(x) = self.people.iter_mut().find(|x| x.id == id) {
                    x.editor = editor;
                }
            }
            M::Play { bp, port } => {
                if safe_res(&bp) {
                    self.play = Some((bp, port));
                }
            }
            M::StopPlay => self.stop_play = true,
            M::NoAsset { path } => {
                self.fetching.remove(&path);
            }
            M::Offer { items } => {
                let Some(st) = st else { return };
                let need: Vec<String> = items
                    .into_iter()
                    .filter(|(p, h)| mounted(p).is_some() && !st.vfs.has_locally(p) && remote_file(st, p).is_some_and(|f| gex_core::disk::read(f).map(|b| fnv(&b) != *h).unwrap_or(true)))
                    .map(|(p, _)| p)
                    .collect();
                if !need.is_empty() {
                    self.ask(&need);
                }
            }
            M::NeedAssets { paths } => {
                // The host wants files from this computer's own mounts.
                let Some(st) = st else { return };
                if let Some(h) = self.peers.first_mut() {
                    for path in paths.into_iter().take(5000) {
                        if mounted(&path).is_some_and(|(sc, rel)| st.vfs.remote_path(sc, rel).is_some()) && st.vfs.has_locally(&path) {
                            h.assets.push_back(path);
                        } else {
                            h.send(&M::NoAsset { path });
                        }
                    }
                }
            }
            M::Objects { res, from, patches } => {
                let Some(st) = st else { return };
                let me = self.me;
                let Some(bp) = self.bps.get_mut(&res) else { return };
                if !bp.ready {
                    return;
                }
                if from == me {
                    for p in &patches {
                        for f in p.fields() {
                            let k = (p.uid, f);
                            if let Some(n) = bp.pending.get_mut(&k) {
                                *n -= 1;
                                if *n == 0 {
                                    bp.pending.remove(&k);
                                }
                            }
                        }
                    }
                    // The order children came out in at the host is the one that counts.
                    let order: Vec<Patch> = patches
                        .iter()
                        .filter(|p| p.kids.is_some() && !bp.pending.contains_key(&(p.uid, "kids".to_string())))
                        .map(|p| Patch { uid: p.uid, kids: p.kids.clone(), ..Default::default() })
                        .collect();
                    for p in &order {
                        patch_flat(&mut bp.flat, p);
                    }
                    apply_to_open(st, &res, &order);
                    return;
                }
                // Changes made here first, so they aren't mistaken for these.
                self.blueprint_changes(st, &res);
                let bp = self.bps.get_mut(&res).unwrap();
                let take: Vec<Patch> = {
                    let pending = &bp.pending;
                    patches
                        .into_iter()
                        .map(|p| {
                            let u = p.uid;
                            if p.gone { p } else { p.without(&|f| pending.contains_key(&(u, f.to_string()))) }
                        })
                        .filter(|p| !p.is_empty())
                        .collect()
                };
                let take: Vec<Patch> = take.into_iter().filter(|p| patch_flat(&mut bp.flat, p)).collect();
                if take.iter().any(|p| p.gone) {
                    let gone: HashSet<u64> = take.iter().filter(|p| p.gone).map(|p| p.uid).collect();
                    bp.pending.retain(|(u, _), _| !gone.contains(u));
                }
                apply_to_open(st, &res, &take);
            }
            M::BpState { res, patches } => {
                let Some(st) = st else { return };
                if !self.bps.contains_key(&res) {
                    return;
                }
                let mut host: Flat = HashMap::with_capacity(patches.len());
                for p in patches.iter().filter(|p| p.is_new()) {
                    let mut e = Entry::blank(p.kind.unwrap());
                    p.to_entry(&mut e);
                    host.insert(p.uid, e);
                }
                if let Some(t) = open_tree_mut(st, &res) {
                    fix_uids(t);
                }
                let remap = adopt_uids(st, &res, &host);
                // Changes made here before the state came (or while away): kept, on top of it.
                let mut base = std::mem::take(&mut self.bps.get_mut(&res).unwrap().flat);
                if !remap.is_empty() {
                    base = base
                        .into_iter()
                        .map(|(u, mut e)| {
                            if let Some(n) = remap.get(&e.parent) {
                                e.parent = *n;
                            }
                            (remap.get(&u).copied().unwrap_or(u), e)
                        })
                        .collect();
                }
                let here = open_tree(st, &res).map(flat).unwrap_or_default();
                let mine: Vec<Patch> = if self.editor { diff(&base, &here) } else { Vec::new() };
                apply_to_open(st, &res, &diff(&here, &host));
                let mine: Vec<Patch> = mine.into_iter().filter(|p| p.gone || p.is_new() || host.contains_key(&p.uid)).collect();
                apply_to_open(st, &res, &mine);
                let bp = self.bps.get_mut(&res).unwrap();
                bp.flat = host;
                bp.ready = true;
                bp.pending.clear();
            }
            M::ScriptState { res, rev, text } => {
                let Some(st) = st else { return };
                let editor = self.editor;
                let Some(d) = self.scripts.get_mut(&res) else { return };
                let here = st.scripts.get(&res).map(|s| s.text.clone());
                // Typed here before the state came (or while away): kept, moved past the host's changes.
                let mut want = text.clone();
                if let (true, Some(h)) = (editor && !d.ready, here.as_deref()) {
                    if let Some(mine) = text_diff(&d.text, h) {
                        let mine = match text_diff(&d.text, &text) {
                            Some(theirs) => xf(&mine, &theirs, false),
                            None => mine,
                        };
                        apply_op(&mut want, &mine);
                    }
                }
                d.rev = rev;
                d.text = text;
                d.inflight = None;
                d.ready = true;
                if let Some(h) = here {
                    if let Some(op) = text_diff(&h, &want) {
                        edit_open_script(ctx, st, &res, &op);
                    }
                }
            }
            M::Edit { res, from, rev, op } => {
                let Some(st) = st else { return };
                let me = self.me;
                let Some(d) = self.scripts.get_mut(&res) else { return };
                if !d.ready {
                    return;
                }
                if from == me {
                    d.inflight = None;
                    d.rev = rev;
                    return;
                }
                let mut s1 = op;
                if let Some(p) = d.inflight.take() {
                    let s_after = xf(&s1, &p, true);
                    d.inflight = Some(xf(&p, &s1, false));
                    s1 = s_after;
                }
                // Typed here and not sent yet: the edit moves past that too.
                let editor = st.scripts.get(&res).map(|s| s.text.clone());
                let s2 = match editor.as_deref().and_then(|e| text_diff(&d.text, e)) {
                    Some(b) => xf(&s1, &b, true),
                    None => s1.clone(),
                };
                apply_op(&mut d.text, &s1);
                d.rev = rev;
                edit_open_script(ctx, st, &res, &s2);
            }
            _ => {}
        }
    }
}
