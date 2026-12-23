//! Timers, conditions, collisions, mouse events on objects, and work left for the end of the frame.

use super::*;

impl Game {
    pub(super) fn timers(&mut self, dt: f64) {
        let mut fire = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let frozen: HashSet<ObjectId> = if st.paused { st.timers.iter().map(|t| t.object).filter(|i| st.frozen(*i)).collect() } else { HashSet::new() };
            let tree = &st.tree;
            st.timers.retain_mut(|t| {
                if !tree.contains(t.object) {
                    return false;
                }
                if frozen.contains(&t.object) {
                    return true;
                }
                t.left -= dt;
                if t.left > 0.0 {
                    return true;
                }
                fire.push((t.object, t.name.clone()));
                match t.every {
                    Some(e) => {
                        t.left += e.max(0.001);
                        true
                    }
                    None => false,
                }
            });
        }
        for (n, name) in fire {
            self.run(n, "on_timer", vec![Value::text(&name)]);
            self.run(n, &format!("on_timer_{}", name), vec![]);
        }
        // Timer objects: on_timeout(name) on the Timer and its parent, on_timeout_<name>() everywhere.
        let mut done = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let paused = st.paused;
            for (id, n) in st.tree.objects.iter_mut() {
                if n.kind != ObjectKind::Timer || !n.prop("running").is_none_or(|v| v.as_bool()) {
                    continue;
                }
                if paused && !n.groups.iter().any(|g| g == PAUSE_GROUP) {
                    continue;
                }
                let wait = n.num("wait_time", 1.0).max(0.001);
                // Nothing left (new, or started again after it ran out): the whole wait.
                let mut left = n.prop("time_left").and_then(|v| v.as_f64()).filter(|l| *l > 0.0).unwrap_or(wait);
                left -= dt;
                if left <= 0.0 {
                    done.push((id, n.parent, n.name.clone()));
                    if n.prop("repeat").is_none_or(|v| v.as_bool()) {
                        left = (left + wait).max(0.001);
                    } else {
                        left = 0.0;
                        n.props.insert("running".into(), Variant::Bool(false));
                    }
                }
                n.props.insert("time_left".into(), Variant::Num(left.max(0.0)));
            }
        }
        for (id, parent, name) in done {
            self.run(id, "on_timeout", vec![Value::text(&name)]);
            if let Some(p) = parent {
                self.run(p, "on_timeout", vec![Value::text(&name)]);
            }
            let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
            self.broadcast(&format!("on_timeout_{}", slug), vec![]);
        }
    }

    /// `DEF when_x()` turning true runs `on_x()`.
    pub(super) fn conditions(&mut self) {
        let mut names: Vec<String> = Vec::new();
        for list in self.scripts.values() {
            for s in list.iter().filter(|s| !s.dead) {
                for h in &s.handlers {
                    if h.starts_with("when_") && !names.contains(h) {
                        names.push(h.clone());
                    }
                }
            }
        }
        if names.is_empty() {
            return;
        }
        // By name, then in the event order (Assets → Sequence: listed scripts first, then the tree's order).
        names.sort();
        let mut checks = Vec::new();
        for h in names {
            for id in self.with_handler(&h).iter() {
                if self.st.borrow().frozen(*id) {
                    continue;
                }
                let Some(list) = self.scripts.get(id) else { continue };
                for (i, s) in list.iter().enumerate() {
                    if !s.dead && s.handlers.contains(&h) {
                        checks.push((*id, i, h.clone()));
                    }
                }
            }
        }
        for (id, i, h) in checks {
            let now = self.run_one(id, i, &h, vec![]).is_some_and(|v| jlb::ops::truth(&v).unwrap_or(false));
            let Some(s) = self.scripts.get_mut(&id).and_then(|v| v.get_mut(i)) else { continue };
            let was = s.when_was.insert(h.clone(), now).unwrap_or(false);
            if now && !was {
                let on = format!("on_{}", &h[5..]);
                self.run_one(id, i, &on, vec![]);
            }
        }
    }

    /// on_collide_start / on_collide / on_collide_end. A handler with one input, (other), gets
    /// one call per object touched, however many of its parts touch it. One with a second
    /// input, (other, part), gets one call per part that touches, part being that part's name
    /// (a child collider, body or solid sprite speaking for it, or its own name).
    pub(super) fn collisions(&mut self) {
        let now = touching_pairs(&self.st.borrow(), None, |id| self.scripts.contains_key(&id));
        let before = std::mem::take(&mut self.st.borrow_mut().touching);
        let pairs = |s: &areas::Touches| -> HashSet<(ObjectId, ObjectId), jlb::value::FastHash> { s.iter().map(|t| (t.0, t.2)).collect() };
        let (now_p, before_p) = (pairs(&now), pairs(&before));
        let diff = |a: &HashSet<(ObjectId, ObjectId), jlb::value::FastHash>, b: &HashSet<(ObjectId, ObjectId), jlb::value::FastHash>| {
            let mut v: Vec<_> = a.difference(b).copied().collect();
            v.sort();
            v
        };
        let (started, ended) = (diff(&now_p, &before_p), diff(&before_p, &now_p));
        let mut during: Vec<_> = now_p.into_iter().collect();
        during.sort();
        const EVENTS: [&str; 3] = ["on_collide_start", "on_collide", "on_collide_end"];
        let parts = EVENTS.iter().any(|h| self.with_handler(h).iter().any(|id| self.part_scripts(*id, h).any(|w| w)));
        let (mut p_started, mut p_ended, mut p_during) = (Vec::new(), Vec::new(), Vec::new());
        let old_names = std::mem::take(&mut self.part_names);
        if parts {
            p_started = now.difference(&before).copied().collect();
            p_ended = before.difference(&now).copied().collect();
            p_during = now.iter().copied().collect();
            p_started.sort();
            p_ended.sort();
            p_during.sort();
            let st = self.st.borrow();
            self.part_names = now.iter().filter_map(|t| st.tree.get(t.1).map(|n| (t.1, n.name.clone()))).collect();
        }
        self.st.borrow_mut().touching = now;
        let name = |g: &Self, p: ObjectId| g.st.borrow().tree.get(p).map(|n| n.name.clone()).or_else(|| old_names.get(&p).cloned());
        for (h, list, p_list) in [(EVENTS[0], started, p_started), (EVENTS[1], during, p_during), (EVENTS[2], ended, p_ended)] {
            for (a, b) in list {
                let wants: Vec<bool> = self.part_scripts(a, h).collect();
                for (i, w) in wants.into_iter().enumerate() {
                    if !w {
                        self.run_one(a, i, h, vec![id_value(b)]);
                    }
                }
            }
            for (a, p, b) in p_list {
                let wants: Vec<bool> = self.part_scripts(a, h).collect();
                if !wants.contains(&true) {
                    continue;
                }
                let part = name(self, p).map_or(Value::Null, |n| Value::text(&n));
                for (i, w) in wants.into_iter().enumerate() {
                    if w {
                        self.run_one(a, i, h, vec![id_value(b), part.clone()]);
                    }
                }
            }
        }
    }

    /// For each of an object's scripts: does its `handler` take a second input (the part)?
    fn part_scripts(&self, id: ObjectId, handler: &str) -> impl Iterator<Item = bool> + '_ {
        self.takes_inputs(id, handler, 2)
    }

    /// For each of an object's scripts: does its `handler` declare at least `inputs` inputs?
    fn takes_inputs(&self, id: ObjectId, handler: &str, inputs: usize) -> impl Iterator<Item = bool> + '_ {
        let handler = handler.to_string();
        self.scripts.get(&id).into_iter().flatten().map(move |s| {
            !s.dead
                && s.handlers.contains(&handler)
                && matches!(Interp::env_get(&s.env, &handler), Some(Value::Func(f)) if f.decl.params.iter().filter(|p| !p.rest).count() >= inputs)
        })
    }

    /// SPAWN(..., [hp: 5, speed: 300]): each value goes to the variable of that name in
    /// the new object's scripts (after their outside code ran, before on_create), or, when
    /// no script has one, to the object's property of that name.
    pub(super) fn give_vars(&mut self, id: ObjectId, vars: Vec<(String, Value)>) {
        for (k, v) in vars {
            let mut found = false;
            if let Some(list) = self.scripts.get(&id) {
                for s in list {
                    if !s.dead && Interp::env_get(&s.env, &k).is_some_and(|old| !old.is_func()) {
                        Interp::env_set(&s.env, &k, v.clone());
                        found = true;
                    }
                }
            }
            if !found {
                let mut st = self.st.borrow_mut();
                if st.tree.contains(id) {
                    if let Err(f) = crate::commands::set_prop(&mut st, id, &k, &v) {
                        let msg = match f { jlb::Fault::Error(e) | jlb::Fault::TaskError(e) => e.msg.clone(), _ => String::new() };
                        st.log(LogKind::Error, format!("SPAWN's {}: {}", k, msg));
                    }
                }
            }
        }
    }

    /// The mouse on 2D objects: on_mouse_enter() and on_mouse_leave() as it goes over and off
    /// one, and while it's over one, on_clicked(button) when a button goes down,
    /// on_click_held(button) each frame it's held and on_click_released(button) when it's let
    /// go. Every object under the mouse gets them (not just the top one), like GameMaker.
    ///
    /// Optional, per handler: one that declares a last input more, `part` (on_mouse_enter(part),
    /// on_clicked(button, part)...), also hears about its children that have no scripts of their
    /// own (each by its own shape and clickable switch), once per child, part being the child's
    /// name (or its own name for its own shape). Handlers without it work as they always did.
    pub(super) fn object_mouse(&mut self) {
        const EVENTS: [(&str, usize); 5] = [("on_mouse_enter", 1), ("on_mouse_leave", 1), ("on_clicked", 2), ("on_click_held", 2), ("on_click_released", 2)];
        const KINDS: [ObjectKind; 6] = [ObjectKind::Sprite2D, ObjectKind::Collider2D, ObjectKind::Body2D, ObjectKind::Label2D, ObjectKind::Canvas2D, ObjectKind::TileMap2D];
        let mut ids: HashSet<ObjectId> = HashSet::new();
        for (e, _) in EVENTS {
            ids.extend(self.with_handler(e).iter().copied());
        }
        if ids.is_empty() && self.hovered.is_empty() && self.hovered_parts.is_empty() {
            return;
        }
        // Which scripts take the part, by event: (object, script index) -> [wants part per event].
        let mut wants: HashMap<ObjectId, Vec<[bool; 5]>> = HashMap::new();
        for id in &ids {
            let n = self.scripts.get(id).map_or(0, |v| v.len());
            let mut per = vec![[false; 5]; n];
            for (k, (e, inputs)) in EVENTS.iter().enumerate() {
                for (i, w) in self.takes_inputs(*id, e, *inputs).enumerate() {
                    per[i][k] = w;
                }
            }
            if per.iter().any(|p| p.contains(&true)) {
                wants.insert(*id, per);
            }
        }
        let was_hovered = self.hovered.clone();
        let (order, now, parts_now, pressed, down, released) = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let p = glam::Vec2::new(st.input.mouse[0], st.input.mouse[1]);
            let on = |st: &mut WorldState, id: ObjectId| -> bool {
                // Its clickable switch says whether mouse events reach it (nothing else does).
                let Some(n) = st.tree.get(id) else { return false };
                if !n.prop("clickable").is_none_or(|v| v.as_bool()) {
                    return false;
                }
                let precise = n.prop("mouse_precise").is_some_and(|v| v.as_bool());
                crate::hit::point_on(st, id, p, precise)
            };
            let mut now = HashSet::new();
            for id in &ids {
                if on(st, *id) {
                    now.insert(*id);
                }
            }
            // Parts under the mouse: (owner, part, part's name), in tree order.
            let mut parts_now: Vec<(ObjectId, ObjectId, String)> = Vec::new();
            if !wants.is_empty() {
                let mut owners: Vec<ObjectId> = wants.keys().copied().collect();
                owners.sort();
                for o in owners {
                    let Some(n) = st.tree.get(o) else { continue };
                    let mut cand = Vec::new();
                    if KINDS.contains(&n.kind) {
                        cand.push(o);
                    }
                    cand.extend(n.children.iter().copied().filter(|c| st.tree.get(*c).is_some_and(|cn| KINDS.contains(&cn.kind) && cn.scripts.is_empty())));
                    for c in cand {
                        if (c == o && now.contains(&o)) || (c != o && on(st, c)) {
                            parts_now.push((o, c, st.tree.objects[c].name.clone()));
                        }
                    }
                }
            }
            let sorted = |h: &HashSet<String>| {
                let mut v: Vec<String> = h.iter().cloned().collect();
                v.sort();
                v
            };
            // The objects that can have the mouse on them, in tree order.
            let order: Vec<ObjectId> = st.tree.of_kinds(&KINDS).iter().copied().filter(|i| ids.contains(i) || was_hovered.contains(i)).collect();
            (order, now, parts_now, sorted(&st.input.mouse_pressed), sorted(&st.input.mouse_down), sorted(&st.input.mouse_released))
        };
        // Runs `event` (index into EVENTS) on the object's scripts that do (part) or don't (!part) take the part.
        let fire = |g: &mut Self, id: ObjectId, k: usize, part: bool, args: Vec<Value>| match wants.get(&id) {
            None if !part => g.run(id, EVENTS[k].0, args),
            None => {}
            Some(per) => {
                for (i, w) in per.iter().enumerate() {
                    if w[k] == part {
                        g.run_one(id, i, EVENTS[k].0, args.clone());
                    }
                }
            }
        };
        let was = std::mem::take(&mut self.hovered);
        for id in order {
            let (on, before) = (now.contains(&id), was.contains(&id));
            if on && !before {
                fire(self, id, 0, false, vec![]);
            }
            if before && !on {
                fire(self, id, 1, false, vec![]);
            }
            if on {
                for b in &pressed {
                    fire(self, id, 2, false, vec![Value::text(b)]);
                }
                for b in &down {
                    fire(self, id, 3, false, vec![Value::text(b)]);
                }
                for b in &released {
                    fire(self, id, 4, false, vec![Value::text(b)]);
                }
            }
        }
        self.hovered = now;
        // Parts: enter / leave by (owner, part), then the buttons on each part under the mouse.
        let was_parts = std::mem::take(&mut self.hovered_parts);
        let mut left: Vec<(ObjectId, ObjectId, String)> = was_parts.iter().filter(|(k, _)| !parts_now.iter().any(|(o, c, _)| (*o, *c) == **k)).map(|(k, n)| (k.0, k.1, n.clone())).collect();
        left.sort();
        for (o, _, name) in left {
            fire(self, o, 1, true, vec![Value::text(&name)]);
        }
        for (o, c, name) in &parts_now {
            if !was_parts.contains_key(&(*o, *c)) {
                fire(self, *o, 0, true, vec![Value::text(name)]);
            }
            for b in &pressed {
                fire(self, *o, 2, true, vec![Value::text(b), Value::text(name)]);
            }
            for b in &down {
                fire(self, *o, 3, true, vec![Value::text(b), Value::text(name)]);
            }
            for b in &released {
                fire(self, *o, 4, true, vec![Value::text(b), Value::text(name)]);
            }
        }
        self.hovered_parts = parts_now.into_iter().map(|(o, c, n)| ((o, c), n)).collect();
    }

    /// Handles queued events, spawns and destroys (scripts' requests), in order.
    pub(super) fn drain(&mut self) {
        for _ in 0..10_000 {
            let Some(p) = self.st.borrow_mut().queue.pop_front() else { return };
            match p {
                Pending::Event { target: Some(t), handler, args } => self.run(t, &handler, args),
                Pending::Event { target: None, handler, args } => self.broadcast(&handler, args),
                Pending::Adopt(id) => {
                    let mut ids = Vec::new();
                    self.st.borrow().tree.walk_from(id, &mut ids);
                    let mine: Vec<(ObjectId, Vec<ScriptInst>)> = {
                        let mut st = self.st.borrow_mut();
                        let (mine, rest) = std::mem::take(&mut st.adopt).into_iter().partition(|(o, _)| ids.contains(o));
                        st.adopt = rest;
                        mine
                    };
                    for (o, list) in mine {
                        // Only objects with scripts get an entry: an entry, even an empty one,
                        // makes a collider speak for itself instead of for its parent.
                        if !list.is_empty() && self.st.borrow().tree.contains(o) {
                            self.scripts.entry(o).or_default().extend(list);
                        }
                    }
                    self.scripts_rev += 1;
                    self.autoplay(&ids);
                }
                Pending::Created(id, vars) => {
                    let mut ids = Vec::new();
                    self.st.borrow().tree.walk_from(id, &mut ids);
                    self.attach_all(&ids);
                    self.give_vars(id, vars);
                    self.autoplay(&ids);
                    for i in ids {
                        self.run(i, "on_create", vec![]);
                    }
                }
                Pending::Destroy(id) => {
                    if !self.st.borrow().tree.contains(id) {
                        continue;
                    }
                    let mut ids = Vec::new();
                    self.st.borrow().tree.walk_from(id, &mut ids);
                    for i in ids.iter().rev() {
                        self.run(*i, "on_destroy", vec![]);
                    }
                    let mut st = self.st.borrow_mut();
                    if !st.tree.contains(id) {
                        continue;
                    }
                    let gone = st.tree.remove(id);
                    crate::net::forget(&mut st, &gone);
                    for g in gone {
                        self.it.cancel_tagged(object_tag(g));
                        for s in self.scripts.remove(&g).into_iter().flatten() {
                            Interp::env_free(s.env);
                        }
                        st.anim_asked.remove(&g);
                        if let Some(s) = st.audio.by_object.remove(&g) {
                            st.audio.stop(s);
                        }
                    }
                }
            }
        }
        self.st.borrow_mut().log(LogKind::Error, "too many events in one frame (do two scripts keep SENDing to each other?)");
        self.st.borrow_mut().queue.clear();
    }
}
