//! Making a game: from a blueprint, starting it (map props, autoplay, scripts), reloading a script, carrying things over between plays.

use super::*;

impl Game {
    /// A game over `tree` (usually a copy of the blueprint being edited, so object ids match).
    pub fn new(project: Project, tree: BlueprintTree, cancel: Option<Arc<AtomicBool>>) -> Game {
        commands::register();
        let st = Rc::new(RefCell::new(WorldState {
            tree,
            input: Input { actions: project.config.actions.clone(), ..Default::default() },
            time: 0.0,
            real_time: 0.0,
            dt: 0.0,
            project: project.clone(),
            logs: Vec::new(),
            quit: false,
            change_blueprint: None,
            current: None,
            touching: Default::default(),
            area_cache: RefCell::new(AreaCache::default()),
            queue: VecDeque::new(),
            timers: Vec::new(),
            physics: crate::physics::Physics::new(project.config.physics.clone()),
            audio: Default::default(),
            online: None,
            vfs: gex_assets::Vfs::new(&project.dir, &project.config),
            axes: HashMap::new(),
            wheel: 0.0,
            wheel_x: 0.0,
            mouse_delta: [0.0; 2],
            touches: Vec::new(),
            view: [0.0; 2],
            ui_focus: None,
            nav_stick: glam::Vec2::ZERO,
            mouse_locked: false,
            window_title: None,
            window: Default::default(),
            draws: Vec::new(),
            draws_screen: Vec::new(),
            canvas_draws: HashMap::new(),
            canvas_clear: HashMap::new(),
            surfaces: HashMap::new(),
            surface_count: 0,
            surfaces_freed: RefCell::new(Vec::new()),
            gui: false,
            screen_fix: std::cell::Cell::new(glam::Mat4::IDENTITY),
            cursor: None,
            cursor_hidden: false,
            post_values: [0.0; 4],
            anims: HashMap::new(),
            anim_asked: HashMap::new(),
            anim_blends: HashMap::new(),
            mesh_colliders: HashMap::new(),
            tile_boxes: HashMap::new(),
            particles: HashMap::new(),
            particles_3d: HashMap::new(),
            videos: HashMap::new(),
            video_look: 0,
            tweens: Vec::new(),
            clips_playing: HashMap::new(),
            anim_files: HashMap::new(),
            paused: false,
            time_scale: 1.0,
            shared: HashMap::new(),
            fade: None,
            cam2_center: None,
            shake: (0.0, 0.0),
            shake_seed: 12345,
            blueprint: String::new(),
            net: None,
            images: Default::default(),
            script_info: HashMap::new(),
            adopt: Vec::new(),
            preload: Vec::new(),
            props_gen: 0,
            shown_errors: Default::default(),
        }));
        // The project's data (Assets → Data): GLOBAL variables from the start.
        let data = project.config.data.clone();
        let mut it = Interp::embedded(project.dir.clone());
        for (k, v) in &data {
            if jlb::value::is_ident(k) {
                it.shared.insert(std::rc::Rc::from(k.as_str()), jlb::value::new_slot(crate::convert::to_value(v)));
            }
        }
        it.set_output(Box::new(LogWriter(st.clone(), Vec::new())));
        it.host = Some(Box::new(EngineHost { st: st.clone() }));
        it.cancel = cancel;
        // Steam wants to be started with the game (its overlay, the player's account).
        {
            let mut w = st.borrow_mut();
            if STANDALONE.load(std::sync::atomic::Ordering::Relaxed) && w.project.config.online.steam_app != 0 {
                crate::commands::online(&mut w);
            }
        }
        Game { stats: FrameStats::default(), profile: None, it, st, scripts: HashMap::default(), physics_acc: 0.0, task_clock: 0.0,
            started: false, carried: HashSet::new(), hovered: HashSet::new(), part_names: HashMap::new(), hovered_parts: HashMap::new(), handler_index: HashMap::new(), index_key: (u64::MAX, 0), scripts_rev: 0 }
    }

    /// Moving to the next blueprint (CHANGE_BLUEPRINT): what lasts for the whole run comes
    /// along from the game that's ending: REMEMBER values and GLOBAL variables. GLOBAL
    /// functions are left behind; the new blueprint's scripts make their own.
    pub fn carry_over(&mut self, old: &mut Game) {
        let shared = std::mem::take(&mut old.st.borrow_mut().shared);
        self.st.borrow_mut().shared = shared;
        self.it.take_parsed_from(&mut old.it);
        // Pictures' sizes, scripts' events: the same files, already looked at.
        self.st.borrow_mut().images = std::mem::take(&mut old.st.borrow_mut().images);
        let info = std::mem::take(&mut old.st.borrow_mut().script_info);
        self.st.borrow_mut().script_info = info;
        for (k, s) in old.it.shared.drain() {
            if !matches!(&*s.borrow(), jlb::Value::Func(_) | jlb::Value::Builtin(_) | jlb::Value::Task(_)) {
                self.it.shared.insert(k, s);
            }
        }
        // The keys and buttons held as the blueprint changed are still held, not pressed again.
        // (Not where the mouse is: on_mouse_moved tells the new blueprint.)
        {
            let ost = old.st.borrow();
            let mut st = self.st.borrow_mut();
            st.input = Input { down: ost.input.down.clone(), mouse_down: ost.input.mouse_down.clone(), actions: ost.input.actions.clone(), ..Default::default() };
            st.nav_stick = ost.nav_stick;
        }
        let moved = self.carry_persistent(old);
        for s in old.scripts.drain().flat_map(|(_, l)| l) {
            Interp::env_free(s.env);
        }
        // The music and the volume carry on, and what came along keeps its sounds.
        let mut audio = std::mem::take(&mut old.st.borrow_mut().audio);
        audio.next_blueprint(&moved);
        self.st.borrow_mut().audio = audio;
    }

    /// Objects marked `persistent` (like GameMaker's) come along into the new blueprint, under
    /// its root, with their children: their scripts keep their variables and their timers keep
    /// running; on_create doesn't run again.
    /// Gives which object each one is now.
    pub(super) fn carry_persistent(&mut self, old: &mut Game) -> HashMap<ObjectId, ObjectId> {
        let tops: Vec<ObjectId> = {
            let ost = old.st.borrow();
            let t = &ost.tree;
            let marked = |i: ObjectId| t.objects[i].prop("persistent").is_some_and(|v| v.as_bool());
            t.walk()
                .into_iter()
                .filter(|&i| marked(i) && {
                    let mut p = t.objects[i].parent;
                    let mut under_marked = false;
                    while let Some(x) = p {
                        under_marked |= marked(x);
                        p = t.objects[x].parent;
                    }
                    !under_marked
                })
                .collect()
        };
        let mut map: HashMap<ObjectId, ObjectId> = HashMap::new();
        if tops.is_empty() {
            return map;
        }
        {
            let ost = old.st.borrow();
            let mut st = self.st.borrow_mut();
            let root = st.tree.root;
            for top in tops {
                let new_top = st.tree.copy_subtree(&ost.tree, top, root);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                ost.tree.walk_from(top, &mut a);
                st.tree.walk_from(new_top, &mut b);
                map.extend(a.into_iter().zip(b));
            }
            st.timers.extend(ost.timers.iter().filter_map(|t| map.get(&t.object).map(|&o| Timer { object: o, name: t.name.clone(), left: t.left, every: t.every })));
        }
        for (o, n) in &map {
            if let Some(mut list) = old.scripts.remove(o) {
                for s in &mut list {
                    s.sync = Default::default();
                    s.sync_gen = u64::MAX;
                }
                self.scripts.insert(*n, list);
            }
            self.carried.insert(*n);
        }
        self.scripts_rev += 1;
        map
    }

    /// Loads a blueprint file as a fresh game.
    pub fn from_blueprint(project: Project, blueprint_res: &str, cancel: Option<Arc<AtomicBool>>) -> Result<Game, String> {
        let text = project.read_text(blueprint_res)?;
        let p2 = project.clone();
        let tree = blueprint::load(&text, &|p: &str| p2.read_text(p)).map_err(|e| e.0)?;
        let g = Game::new(project, tree, cancel);
        g.st.borrow_mut().blueprint = blueprint_res.to_string();
        Ok(g)
    }

    /// The game's GLOBAL variables now (not functions), by name, each as it would be written
    /// (shortened past `max` characters), for the editor's Data page while playing.
    pub fn globals(&self, max: usize) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .it
            .shared
            .iter()
            .filter(|(_, s)| !matches!(&*s.borrow(), jlb::Value::Func(_) | jlb::Value::Builtin(_) | jlb::Value::Task(_)))
            .map(|(k, s)| {
                // (Only as much as shows is written: a big table would cost the game time.)
                let mut v = String::new();
                short_repr(&mut v, &s.borrow(), max.saturating_mul(4).saturating_add(4), 0);
                let v = if v.chars().count() > max { format!("{}…", v.chars().take(max.saturating_sub(1)).collect::<String>()) } else { v };
                (k.to_string(), v)
            })
            .collect();
        out.sort();
        out
    }

    pub fn tree(&self) -> std::cell::Ref<'_, BlueprintTree> {
        std::cell::Ref::map(self.st.borrow(), |s| &s.tree)
    }

    /// A change made in the editor's Properties while the game runs: the object changes in the
    /// game (scripts see it at their next event), for this run only. Only properties the object
    /// already has change.
    pub fn live_edit(&mut self, id: gex_core::ObjectId, edit: crate::thread::LiveEdit) {
        use crate::thread::LiveEdit;
        let mut st = self.st.borrow_mut();
        if !st.tree.contains(id) {
            return;
        }
        let n = &mut st.tree.objects[id];
        match edit {
            LiveEdit::Transform(t) => n.transform = t,
            LiveEdit::Visible(v) => n.visible = v,
            LiveEdit::Prop(k, v) => {
                if let Some(slot) = n.props.get_mut(&k) {
                    *slot = v;
                }
            }
        }
        st.tree.rev += 1;
    }

    pub fn take_logs(&mut self) -> Vec<LogLine> {
        std::mem::take(&mut self.st.borrow_mut().logs)
    }

    /// Attaches every script and runs on_create, parents first.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        self.spawn_map_props();
        {
            // Animators with an autoplay clip start it.
            let mut st = self.st.borrow_mut();
            let auto: Vec<(ObjectId, String)> = st.tree.walk().into_iter().filter(|i| st.tree.objects[*i].kind == ObjectKind::Animator && !st.tree.objects[*i].text("autoplay").is_empty()).map(|i| (i, st.tree.objects[i].text("autoplay").to_string())).collect();
            for (id, clip) in auto {
                st.clips_playing.insert(id, (clip, CLIP_START));
            }
        }
        let ids = self.st.borrow().tree.walk();
        {
            // Every picture placed in the blueprint, shown yet or not, is got ready.
            let mut st = self.st.borrow_mut();
            let mut seen = HashSet::new();
            let mut pre = Vec::new();
            for id in &ids {
                let n = &st.tree.objects[*id];
                let t = match n.kind {
                    ObjectKind::Sprite2D | ObjectKind::Particles2D => n.text("texture"),
                    ObjectKind::TileMap2D => n.text("tileset"),
                    _ => "",
                };
                if !t.is_empty() && seen.insert(t.to_string()) {
                    pre.push(t.to_string());
                }
            }
            st.preload.extend(pre);
        }
        let fresh: Vec<ObjectId> = ids.iter().copied().filter(|i| !self.carried.contains(i)).collect();
        self.attach_all(&fresh);
        self.autoplay(&fresh);
        for id in &fresh {
            self.run(*id, "on_create", vec![]);
        }
        self.drain();
    }

    /// Maps (a Mesh3D showing a .bsp) bring their physics props to life: each becomes a
    /// Body3D (its outline as the shape) holding the model, under the map's object.
    pub(super) fn spawn_map_props(&mut self) {
        let mut st = self.st.borrow_mut();
        let st = &mut *st;
        let maps: Vec<ObjectId> = st
            .tree
            .walk()
            .into_iter()
            .filter(|i| {
                let n = &st.tree.objects[*i];
                n.kind == ObjectKind::Mesh3D && n.text("mesh").to_ascii_lowercase().ends_with(".bsp") && n.prop("map_props").is_none_or(|v| v.as_bool())
            })
            .collect();
        for map in maps {
            let mesh = st.tree.objects[map].text("mesh").to_string();
            let scheme = mesh.split_once("://").map(|s| s.0).unwrap_or("res").to_string();
            let Ok(model) = gex_assets::model::cached(&st.vfs, &mesh) else { continue };
            for e in &model.entities {
                let get = |k: &str| e.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()).unwrap_or("");
                let class = get("classname").to_ascii_lowercase();
                if !(class.starts_with("prop_physics") || class == "prop_ragdoll") {
                    continue;
                }
                let file = get("model").replace('\\', "/");
                if file.is_empty() {
                    continue;
                }
                let m = gex_assets::model::entity_transform(e);
                let (_, r, t) = m.to_scale_rotation_translation();
                let (y, x, z) = r.to_euler(glam::EulerRot::YXZ);
                let name = match get("targetname") {
                    "" => file.rsplit('/').next().unwrap_or("prop").trim_end_matches(".mdl").to_string(),
                    n => n.to_string(),
                };
                let mut body = gex_core::Object::new(name, ObjectKind::Body3D);
                body.transform.position = t;
                body.transform.rotation = glam::Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees());
                body.props.insert("shape".into(), Variant::Text("hull".into()));
                body.groups.push("map_props".into());
                let b = st.tree.add(Some(map), body);
                let mut look = gex_core::Object::new("Model", ObjectKind::Mesh3D);
                look.props.insert("mesh".into(), Variant::Text(format!("{}://{}", scheme, file.to_ascii_lowercase())));
                st.tree.add(Some(b), look);
            }
            // Doors and other moving brushes become objects of their own (USE_DOOR opens them),
            // and the map itself is drawn without them.
            let base = gex_assets::model::map_base(&mesh).to_string();
            for e in &model.entities {
                let get = |k: &str| e.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()).unwrap_or("");
                let class = get("classname").to_ascii_lowercase();
                let brush = gex_assets::model::MOVERS.contains(&class.as_str());
                if !brush && class != "prop_door_rotating" {
                    continue;
                }
                let name = match get("targetname") {
                    "" => class.clone(),
                    n => n.to_string(),
                };
                let mut door = gex_core::Object::new(name, ObjectKind::Mesh3D);
                let place = gex_assets::model::entity_transform(e);
                let (_, r, t) = place.to_scale_rotation_translation();
                let (y, x, z) = r.to_euler(glam::EulerRot::YXZ);
                door.transform.position = t;
                if !brush {
                    door.transform.rotation = glam::Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees());
                }
                let model_path = if brush {
                    format!("{}{}", base, get("model").replace('*', "#*"))
                } else {
                    format!("{}://{}", scheme, get("model").replace('\\', "/").to_ascii_lowercase())
                };
                door.props.insert("mesh".into(), Variant::Text(model_path.clone()));
                door.props.insert("collision".into(), Variant::Bool(true));
                door.props.insert("door".into(), Variant::Text(class.clone()));
                door.props.insert("door_open".into(), Variant::Bool(false));
                let num = |k: &str, d: f64| get(k).trim().parse::<f64>().unwrap_or(d);
                if class == "func_door" || class == "func_movelinear" || class == "func_button" {
                    // Slides along movedir by its own size, less the lip.
                    let a: Vec<f32> = get("movedir").split_whitespace().filter_map(|v| v.parse().ok()).collect();
                    let (pitch, yaw) = (a.first().copied().unwrap_or(0.0).to_radians(), a.get(1).copied().unwrap_or(0.0).to_radians());
                    let d = glam::Vec3::new(yaw.cos() * pitch.cos(), -pitch.sin(), -(yaw.sin() * pitch.cos()));
                    let size = gex_assets::model::cached(&st.vfs, &model_path).map(|m| m.max - m.min).unwrap_or(glam::Vec3::ONE);
                    let travel = if class == "func_door" || class == "func_button" {
                        (d.abs().dot(size) - num("lip", 0.0) as f32 * 0.0254).max(0.0)
                    } else {
                        num("movedistance", 100.0) as f32 * 0.0254
                    };
                    let m = d * travel;
                    door.props.insert("door_move_x".into(), Variant::Num(m.x as f64));
                    door.props.insert("door_move_y".into(), Variant::Num(m.y as f64));
                    door.props.insert("door_move_z".into(), Variant::Num(m.z as f64));
                    door.props.insert("door_time".into(), Variant::Num((travel as f64 / (num("speed", 100.0).max(1.0) * 0.0254)).clamp(0.1, 20.0)));
                } else {
                    let turn = num("distance", 90.0);
                    door.props.insert("door_turn".into(), Variant::Num(turn));
                    door.props.insert("door_time".into(), Variant::Num((turn.abs() / num("speed", 100.0).max(1.0)).clamp(0.1, 20.0)));
                }
                door.groups.push("map_doors".into());
                st.tree.add(Some(map), door);
            }
            st.tree.objects[map].props.insert("mesh".into(), Variant::Text(format!("{}?static", base)));
        }
    }

    /// Starts Sound objects that play by themselves.
    pub(super) fn autoplay(&mut self, ids: &[ObjectId]) {
        let mut st = self.st.borrow_mut();
        for id in ids {
            let auto = st.tree.get(*id).is_some_and(|n| n.kind == ObjectKind::Sound && n.prop("autoplay").is_some_and(|v| v.as_bool()));
            if auto {
                if let Err(e) = crate::commands::play_object(&mut st, *id) {
                    st.log(LogKind::Error, e);
                }
            }
        }
    }

    pub(super) fn attach_all(&mut self, ids: &[ObjectId]) {
        for id in ids {
            let scripts = match self.st.borrow().tree.get(*id) {
                Some(n) => n.scripts.clone(),
                None => continue,
            };
            for res in scripts {
                self.attach(*id, &res);
            }
        }
    }

    pub(super) fn attach(&mut self, id: ObjectId, res: &str) {
        let st = self.st.clone();
        if let Some(inst) = load_script(&st, &mut self.it, id, res) {
            self.scripts.entry(id).or_default().push(inst);
            self.scripts_rev += 1;
        }
    }

    /// Loads a script on the objects that have it but where it couldn't be loaded before (a
    /// mistake in it, now put right): it starts like on a new object, on_create and all.
    fn attach_missing(&mut self, res: &str) -> usize {
        if !self.started {
            return 0;
        }
        let missing: Vec<ObjectId> = {
            let st = self.st.borrow();
            let count = |id: &ObjectId| self.scripts.get(id).map_or(0, |l| l.iter().filter(|s| s.res == res).count());
            st.tree.walk().into_iter().filter(|id| st.tree.objects[*id].scripts.iter().filter(|s| *s == res).count() > count(id)).collect()
        };
        let mut done = 0;
        for id in missing {
            let st = self.st.clone();
            let Some(inst) = load_script(&st, &mut self.it, id, res) else { continue };
            let Some(order) = self.st.borrow().tree.get(id).map(|n| n.scripts.clone()) else { continue };
            // In its place among the object's scripts.
            let list = self.scripts.entry(id).or_default();
            let place = |r: &str| order.iter().position(|s| s == r).unwrap_or(usize::MAX);
            let at = list.iter().position(|s| place(&s.res) > place(res)).unwrap_or(list.len());
            list.insert(at, inst);
            self.scripts_rev += 1;
            self.run_one(id, at, "on_create", vec![]);
            done += 1;
        }
        if done > 0 {
            self.drain();
        }
        done
    }

    /// This frame's handler times (when profiling), into the stats.
    pub fn take_profile(&mut self) {
        if let Some(p) = self.profile.take() {
            self.stats.handlers = p.into_iter().map(|((r, h), (ms, n))| (r, h, ms, n)).collect();
        }
    }

    /// Gives the interpreter a debugger hook (breakpoints and stepping).
    pub fn set_pause_hook(&mut self, hook: jlb::host::PauseHook) {
        self.it.pause = Some(hook);
    }

    /// Loads a changed script again on every object that uses it, keeping the values of
    /// outside variables it still has (so a running game keeps its state). The scripts that
    /// IMPORT or LOAD it are loaded again too, and objects it had failed to load on get it now.
    pub fn reload_script(&mut self, res: &str) -> usize {
        let Some(path) = self.st.borrow().project.res_to_path(res) else { return 0 };
        let mut done = self.reload_file(res);
        // Every script in use, by file, and which of them take this one in.
        let mut others: Vec<String> = Vec::new();
        for n in self.st.borrow().tree.objects.values() {
            for s in &n.scripts {
                if s != res && !others.contains(s) {
                    others.push(s.clone());
                }
            }
        }
        others.sort();
        for o in others {
            let file = self.st.borrow().project.res_to_path(&o);
            if let Some(f) = file.filter(|f| crate::casing::takes_in(f, &path)) {
                self.it.forget_parsed(&f);
                done += self.reload_file(&o);
            }
        }
        done
    }

    fn reload_file(&mut self, res: &str) -> usize {
        let Some(path) = self.st.borrow().project.res_to_path(res) else { return 0 };
        let handlers = scan_handlers(&path);
        let users: Vec<(ObjectId, usize)> = self
            .scripts
            .iter()
            .flat_map(|(id, list)| list.iter().enumerate().filter(|(_, s)| s.res == res).map(move |(i, _)| (*id, i)))
            .collect();
        // $variables new in it start at 0, as when it's first loaded.
        let vars = gex_core::object::script_vars(&crate::casing::source(&path.to_string_lossy(), gex_core::fs::read_to_string(&path).unwrap_or_default()));
        let mut done = 0;
        for (id, i) in users {
            if let Some(n) = self.st.borrow_mut().tree.objects.get_mut(id) {
                for v in &vars {
                    if !n.props.contains_key(v) {
                        n.props.insert(v.clone(), Variant::Num(0.0));
                    }
                }
            }
            let old = self.scripts[&id][i].env.clone();
            let (me, before) = self.self_table(id);
            self.st.borrow_mut().current = Some(id);
            match self.it.load_module(&path, &[("self", me)]) {
                Ok(env) => {
                    self.read_self_back(id, &env, &before);
                    for (k, v) in Interp::env_vars(&old) {
                        if !v.is_func() && &*k != "self" && Interp::env_get(&env, &k).is_some() {
                            Interp::env_set(&env, &k, v);
                        }
                    }
                    // (The script's own code may have destroyed its object meanwhile.)
                    if let Some(s) = self.scripts.get_mut(&id).and_then(|l| l.get_mut(i)) {
                        s.handlers = with_imported_handlers(&env, handlers.clone()).into_iter().collect();
                        s.env = env;
                        self.scripts_rev += 1;
                        s.dead = false;
                        done += 1;
                    }
                }
                Err(f) => self.report(&f, res),
            }
        }
        done += self.attach_missing(res);
        if done > 0 {
            self.st.borrow_mut().log(LogKind::Info, format!("reloaded {} on {} {}", res, done, if done == 1 { "object" } else { "objects" }));
        }
        done
    }

}

/// `jlb::value::repr`, stopped once `out` is past `limit` bytes (what's written is the same).
fn short_repr(out: &mut String, v: &jlb::Value, limit: usize, depth: usize) {
    use jlb::value::{is_ident, quote_text};
    let jlb::Value::Table(t, _) = v else {
        out.push_str(&jlb::value::repr(v));
        return;
    };
    if let Some(r) = &t.report {
        out.push_str(r);
        return;
    }
    if depth > 40 {
        out.push_str("[...]");
        return;
    }
    out.push('[');
    let mut first = true;
    for s in &t.items {
        if out.len() > limit {
            return;
        }
        if !first {
            out.push_str(", ");
        }
        first = false;
        short_repr(out, &s.borrow(), limit, depth + 1);
    }
    for (k, s) in t.named.iter() {
        if out.len() > limit {
            return;
        }
        if !first {
            out.push_str(", ");
        }
        first = false;
        out.push_str(&if is_ident(k) { k.to_string() } else { quote_text(k) });
        out.push_str(": ");
        short_repr(out, &s.borrow(), limit, depth + 1);
    }
    out.push(']');
}
