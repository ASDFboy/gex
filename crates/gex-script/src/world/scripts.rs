//! Running scripts: queued tasks, errors, the self table in and out, handlers and broadcast.

use super::*;

impl Game {
    /// Gives every running task (START) its turn: up to its next WAIT, AWAIT or a slice of
    /// statements. Tasks see their object's `self` like events do.
    /// While the game is paused only while_paused objects' tasks go on; the others' WAITs hold.
    pub(super) fn run_tasks(&mut self, dt: f64) {
        let tags = self.it.live_task_tags();
        let mut objects: Vec<ObjectId> = tags.into_iter().map(tag_object).collect();
        objects.sort();
        objects.dedup();
        let mut held: Vec<u64> = Vec::new();
        if self.st.borrow().paused {
            let st = self.st.borrow();
            objects.retain(|id| {
                let f = st.frozen(*id);
                if f {
                    held.push(object_tag(*id));
                }
                !f
            });
            if objects.is_empty() {
                return; // nobody's time passes
            }
        }
        self.task_clock += dt;
        if objects.is_empty() {
            return;
        }
        let mut envs = Vec::new();
        for id in objects {
            if !self.st.borrow().tree.contains(id) {
                continue;
            }
            let Some(list) = self.scripts.get(&id) else { continue };
            let list: Vec<Env> = list.iter().map(|s| s.env.clone()).collect();
            for env in list {
                let (me, before) = self.self_table(id);
                Interp::env_set(&env, "self", me);
                envs.push((id, env, before));
            }
        }
        self.st.borrow_mut().current = None;
        let clock = self.task_clock;
        let r = if held.is_empty() { self.it.run_tasks(clock) } else { self.it.run_tasks_but(clock, &held, dt) };
        for (id, env, before) in envs {
            self.read_self_back(id, &env, &before);
        }
        if let Err(f) = r {
            self.report(&f, "a task");
        }
        self.drain();
    }

    pub(super) fn report(&mut self, f: &Fault, res: &str) {
        report(&self.st, f, res)
    }

    /// The `self` table a script sees, and what it held (to tell what the script changed).
    pub(super) fn self_table(&self, id: ObjectId) -> (Value, SelfSnap) {
        self_table(&self.st, id)
    }

    /// Before an event: the script's `self` brought up to date with the object. Only entries
    /// whose property changed since the last event (moved by physics, SET by another
    /// object...) are written; with nothing changed this makes nothing. (A new property, or
    /// a table that isn't this script's any more, makes `self` afresh.)
    pub(super) fn self_in(&self, id: ObjectId, env: &Env, sync: &mut SelfSnap, sync_gen: &mut u64, props_ver: &mut u64) {
        let st = self.st.borrow();
        let Some(n) = st.tree.get(id) else { return };
        let t = &n.transform;
        let base: [(&str, f64); 13] = [
            ("x", t.position.x as f64),
            ("y", t.position.y as f64),
            ("z", t.position.z as f64),
            ("rotation", t.rotation.z as f64),
            ("rotation_x", t.rotation.x as f64),
            ("rotation_y", t.rotation.y as f64),
            ("scale_x", t.scale.x as f64),
            ("scale_y", t.scale.y as f64),
            ("scale_z", t.scale.z as f64),
            ("origin_x", t.origin.x as f64),
            ("origin_y", t.origin.y as f64),
            ("origin_z", t.origin.z as f64),
            ("origin_rotation", t.origin_rotation.z as f64),
        ];
        let count = 2 + base.len() + n.props.len();
        let table = Interp::env_get(env, "self");
        let fits = match &table {
            Some(Value::Table(rc, _)) if rc.named.len() == count + 2 && sync.len() == count => {
                let e = rc.named.iter().as_slice();
                // The same entries in the same order (names are shared, so pointers compare).
                // Objects only gain properties (which changes the count) unless props_gen
                // moved, so the names themselves only need comparing then.
                e[2..].iter().zip(sync.iter()).all(|(a, b)| Rc::ptr_eq(&a.0, &b.0))
                    && (*sync_gen == st.props_gen || &*sync[0].0 == "name"
                    && sync[1..1 + base.len()].iter().zip(&base).all(|(a, b)| &*a.0 == b.0)
                    && &*sync[1 + base.len()].0 == "visible"
                    && sync[2 + base.len()..].iter().zip(n.props.keys()).all(|(a, k)| &*a.0 == k.as_str()))
            }
            _ => false,
        };
        let gen = st.props_gen;
        if !fits {
            drop(table);
            drop(st);
            let (me, snap) = self.self_table(id);
            Interp::env_set(env, "self", me);
            *sync = snap;
            *sync_gen = gen;
            *props_ver = self.st.borrow().tree.get(id).map_or(u64::MAX, |n| n.props.ver());
            return;
        }
        *sync_gen = gen;
        let Some(Value::Table(rc, _)) = &table else { return };
        let e = rc.named.iter().as_slice();
        fn put(e: &[(Rc<str>, jlb::value::Slot)], sync: &mut SelfSnap, i: usize, v: Value, last: Option<Variant>) {
            *e[i + 2].1.borrow_mut() = v.clone();
            sync[i].1 = v;
            sync[i].2 = last;
        }
        // name, the transform, visible, then the properties (the order PRINT(self) shows).
        if !matches!(&sync[0].1, Value::Text(s) if **s == *n.name) {
            put(e, sync, 0, Value::text(&n.name), None);
        }
        let vis = 1 + base.len();
        if !matches!(&sync[vis].1, Value::Bool(b) if *b == n.visible) {
            put(e, sync, vis, Value::Bool(n.visible), None);
        }
        for (j, (_, f)) in base.iter().enumerate() {
            let i = 1 + j;
            if !matches!(&sync[i].1, Value::Num(x) if x.to_f64() == *f) {
                put(e, sync, i, num(*f), None);
            }
        }
        // The properties: unchanged since they were last brought over (the usual case), nothing
        // to look at.
        if n.props.ver() == *props_ver {
            return;
        }
        *props_ver = n.props.ver();
        for (j, v) in n.props.values().enumerate() {
            let i = 2 + base.len() + j;
            let same = match (&sync[i].2, v) {
                (Some(last), v) => last == v,
                (None, Variant::Num(f)) => matches!(&sync[i].1, Value::Num(x) if x.to_f64() == *f),
                (None, Variant::Bool(b)) => matches!(&sync[i].1, Value::Bool(x) if x == b),
                (None, Variant::Text(t) | Variant::Res(t)) => matches!(&sync[i].1, Value::Text(x) if **x == **t),
                (None, Variant::Null) => matches!(&sync[i].1, Value::Null),
                _ => false,
            };
            if !same {
                let val = to_value(v);
                let last = matches!(val, Value::Table(..)).then(|| v.clone());
                put(e, sync, i, val, last);
            }
        }
    }

    /// After an event: what the script changed in `self` goes to the object, and the record
    /// of what `self` holds is brought up to date.
    pub(super) fn self_out(&mut self, id: ObjectId, env: &Env, sync: &mut SelfSnap, props_ver: &mut u64) {
        // Entries from here on are properties: one the script wrote is taken afresh next time.
        const PROPS_FROM: usize = 15;
        // The usual case, in one pass: `self` has the entries the record has, in the same
        // order (the names are the same shared pieces of text), so each entry is checked
        // against what went in, and only those the script changed go to the object.
        if let Some(Value::Table(rc, _)) = Interp::env_get(env, "self") {
            let e = rc.named.iter().as_slice();
            if e.len() == sync.len() + 2 && e[2..].iter().zip(sync.iter()).all(|(a, b)| Rc::ptr_eq(&a.0, &b.0)) {
                let mut st = self.st.borrow_mut();
                let st = &mut *st;
                let Some(n) = st.tree.get_mut(id) else { return };
                for (i, s) in sync.iter_mut().enumerate() {
                    let now = e[i + 2].1.borrow();
                    let v = match &s.2 {
                        None if same_value(&now, &s.1) => continue,
                        Some(keep) => match to_variant(&now, Some(keep)) {
                            Some(v) if v == *keep => continue,
                            v => v,
                        },
                        None => to_variant(&now, n.props.get(&s.0)),
                    };
                    drop(now);
                    // (A value an object can't hold isn't put on it; `self` is still made afresh.)
                    if let Some(v) = v {
                        // (COLLIDING then works out this object's areas again.)
                        st.area_cache.get_mut().moved(id);
                        apply_prop(n, &s.0, v);
                    }
                    // The next event takes it afresh from the object.
                    s.1 = Value::Builtin(STALE);
                    s.2 = None;
                    if i >= PROPS_FROM {
                        *props_ver = u64::MAX;
                    }
                }
                return;
            }
        }
        *props_ver = u64::MAX;
        self.read_self_back(id, env, sync);
        // Entries the script changed now hold what the object has: remember them as such.
        let Some(Value::Table(rc, _)) = Interp::env_get(env, "self") else { return };
        let e = rc.named.iter().as_slice();
        if e.len() != sync.len() + 2 {
            sync.clear(); // new entries: made afresh next time
            return;
        }
        for (i, s) in sync.iter_mut().enumerate() {
            let now = e[i + 2].1.borrow();
            let changed = match &s.2 {
                Some(keep) => !matches!(&*now, Value::Table(..)) || to_variant(&now, Some(keep)).as_ref() != Some(keep),
                None => !same_value(&now, &s.1),
            };
            if changed {
                // Written by the script: the next event takes it afresh from the object (which
                // has it now, in the property's own shape).
                s.1 = Value::Builtin(STALE);
                s.2 = None;
            }
        }
    }

    /// Applies what a script changed in `self` back to the object.
    pub(super) fn read_self_back(&mut self, id: ObjectId, env: &Env, before: &SelfSnap) {
        read_self_back(&self.st, id, env, before)
    }

    /// Runs `handler` in each of the object's scripts that defines it.
    pub fn run(&mut self, id: ObjectId, handler: &str, args: Vec<Value>) {
        let count = self.scripts.get(&id).map_or(0, |s| s.len());
        for i in 0..count {
            self.run_one(id, i, handler, args.clone());
        }
    }

    pub(super) fn run_one(&mut self, id: ObjectId, i: usize, handler: &str, args: Vec<Value>) -> Option<Value> {
        let env = {
            let s = self.scripts.get(&id)?.get(i)?;
            if s.dead || !s.handlers.contains(handler) {
                return None;
            }
            s.env.clone()
        };
        let res = |g: &Self| g.scripts.get(&id).and_then(|v| v.get(i)).map(|s| s.res.clone()).unwrap_or_default();
        if pausable(handler) && self.st.borrow().frozen(id) {
            return None;
        }
        let f = Interp::env_get(&env, handler)?;
        if !f.is_func() {
            return None;
        }
        let (mut sync, mut sync_gen, mut props_ver) = self.scripts.get_mut(&id).and_then(|v| v.get_mut(i)).map(|s| (std::mem::take(&mut s.sync), s.sync_gen, s.props_ver)).unwrap_or((Vec::new(), 0, u64::MAX));
        self.self_in(id, &env, &mut sync, &mut sync_gen, &mut props_ver);
        self.st.borrow_mut().current = Some(id);
        // Tasks this event STARTs belong to this object.
        self.it.event_tag = object_tag(id);
        let t0 = gex_core::time::Instant::now();
        let r = self.it.call_value(&f, args);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.stats.scripts_ms += ms;
        if self.profile.is_some() {
            let r = res(self);
            if let Some(p) = self.profile.as_mut() {
                let e = p.entry((r, handler.to_string())).or_default();
                e.0 += ms;
                e.1 += 1;
            }
        }
        if ms > 0.05 {
            let r = res(self);
            self.stats.slowest.push((r, handler.to_string(), ms));
            self.stats.slowest.sort_by(|a, b| b.2.total_cmp(&a.2));
            self.stats.slowest.truncate(5);
        }
        self.self_out(id, &env, &mut sync, &mut props_ver);
        if let Some(s) = self.scripts.get_mut(&id).and_then(|v| v.get_mut(i)) {
            s.sync = sync;
            s.sync_gen = sync_gen;
            s.props_ver = props_ver;
        }
        match r {
            Ok(v) => Some(v),
            Err(f) => {
                // Only this call stops; the script's next events run as usual.
                let res = res(self);
                report_event(&self.st, &f, &res);
                None
            }
        }
    }

    /// Runs `handler` on every object that has it, parents first.
    /// Replies from online services, as on_online(service, what, ok, message) on every object.
    pub(super) fn online_poll(&mut self) {
        let (replies, notes) = {
            let mut st = self.st.borrow_mut();
            // Game Center and Google Play Games sign the player in as the game starts.
            let device = st.project.config.online.game_center || !st.project.config.online.google_play_app.is_empty();
            if st.online.is_none() && device && STANDALONE.load(std::sync::atomic::Ordering::Relaxed) {
                crate::commands::online(&mut st);
            }
            let Some(o) = st.online.as_mut() else { return };
            let r = o.poll();
            (r, std::mem::take(&mut o.notes))
        };
        {
            let mut st = self.st.borrow_mut();
            for n in notes {
                st.log(LogKind::Info, n);
            }
            for r in &replies {
                if !r.ok {
                    st.log(LogKind::Info, format!("{} {}: {}", r.service, r.what, if r.message.is_empty() { "didn't work" } else { &r.message }));
                }
            }
        }
        for r in replies {
            self.broadcast("on_online", vec![Value::Text(r.service.into()), Value::Text(r.what.as_str().into()), Value::Bool(r.ok), Value::Text(r.message.as_str().into())]);
        }
    }

    pub fn broadcast(&mut self, handler: &str, args: Vec<Value>) {
        let ids = self.with_handler(handler);
        if ids.is_empty() {
            return;
        }
        // COLLIDING's areas are kept while this event runs on its objects (see AreaCache).
        *self.st.borrow().area_cache.borrow_mut() = AreaCache { on: true, ..Default::default() };
        for id in ids.iter() {
            self.run(*id, handler, args.clone());
        }
        *self.st.borrow().area_cache.borrow_mut() = AreaCache::default();
    }

    /// The objects with a script that has this event, in tree order (parents first; objects
    /// with the scripts Assets → Sequence lists first). Kept
    /// from frame to frame until the tree or the scripts change, so an event that most
    /// objects don't have costs nothing.
    pub(super) fn with_handler(&mut self, handler: &str) -> Rc<Vec<ObjectId>> {
        let key = (self.st.borrow().tree.rev, self.scripts_rev);
        if key != self.index_key {
            self.handler_index.clear();
            self.index_key = key;
        }
        if let Some(v) = self.handler_index.get(handler) {
            return v.clone();
        }
        let ids: Vec<ObjectId> = self
            .st
            .borrow()
            .tree
            .walk()
            .into_iter()
            .filter(|id| self.scripts.get(id).is_some_and(|s| s.iter().any(|s| !s.dead && s.handlers.contains(handler))))
            .collect();
        // Objects with the scripts Assets → Sequence lists go first, in its order.
        let ids = {
            let st = self.st.borrow();
            let seq = &st.project.config.sequence;
            let mut ids = ids;
            if !seq.first.is_empty() {
                let rank = |id: &ObjectId| seq.rank(self.scripts.get(id).into_iter().flatten().filter(|s| !s.dead && s.handlers.contains(handler)).map(|s| s.res.as_str()));
                ids.sort_by_cached_key(rank);
            }
            ids
        };
        let v = Rc::new(ids);
        self.handler_index.insert(handler.to_string(), v.clone());
        v
    }

}
