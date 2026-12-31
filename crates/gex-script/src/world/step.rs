//! One frame (step): input, the network, UI events.

use super::*;
use gex_core::sequence::{Engine, Slot, Stage};

impl Game {
    /// One frame of the game (the simple form, for tools and tests).
    pub fn frame(&mut self, dt: f64, keys_down: HashSet<String>, mouse: [f32; 2], mouse_down: HashSet<String>) {
        self.step(FrameInput { dt, keys: keys_down, mouse, buttons: mouse_down, ..Default::default() });
    }

    /// One frame of the game.
    pub fn step(&mut self, input: FrameInput) {
        self.profile = input.profile.then(HashMap::new);
        {
            // (Before on_create runs: what it draws into canvases is kept.)
            let mut st = self.st.borrow_mut();
            st.canvas_draws.clear();
            st.canvas_clear.clear();
        }
        self.start();
        let real_dt = input.dt.clamp(0.0, 0.25);
        let moved;
        let paused;
        let dt;
        {
            let mut st = self.st.borrow_mut();
            moved = st.input.mouse != input.mouse;
            st.input.next_frame(input.keys, input.mouse, input.buttons);
            if let Some(f) = input.fullscreen {
                st.project.config.display.fullscreen = f;
            }
            st.axes = input.axes;
            st.wheel = input.wheel;
            st.wheel_x = input.wheel_x;
            st.mouse_delta = input.mouse_delta;
            st.touches = input.touches;
            st.view = input.view;
            paused = st.paused;
            // While paused, the objects that still run see real time; the rest is frozen.
            dt = if paused { real_dt } else { real_dt * st.time_scale.max(0.0) };
            st.dt = dt;
            st.real_time += real_dt;
            if !paused {
                st.time += dt;
            }
            st.draws.clear();
            st.draws_screen.clear();
        }
        // The frame, in the project's order (Assets → Sequence; the default is gex_core::sequence::FRAME).
        let frame = self.st.borrow().project.config.sequence.frame();
        let mut ui = Some(input.ui);
        for slot in frame {
            match slot {
                Slot::Engine(Engine::Network) => {
                    self.net_poll(real_dt);
                    self.online_poll();
                }
                Slot::Script(Stage::Input) => self.input_events(ui.take().unwrap_or_default(), moved, input.wheel),
                Slot::Script(Stage::Physics) => self.physics_stage(dt, paused),
                Slot::Script(Stage::Step) => self.broadcast("on_step", vec![num(dt)]),
                Slot::Script(Stage::Draw) => self.broadcast("on_draw", vec![]),
                Slot::Script(Stage::DrawGui) => {
                    // Drawing over everything, in the window's pixels (GameMaker's Draw GUI).
                    self.st.borrow_mut().gui = true;
                    self.broadcast("on_draw_gui", vec![]);
                    self.st.borrow_mut().gui = false;
                }
                Slot::Engine(Engine::Animation) => self.animation_stage(dt),
                Slot::Script(Stage::Timers) => self.timers(dt),
                Slot::Engine(Engine::Videos) => self.videos(),
                Slot::Script(Stage::Tweens) => self.tweens_stage(dt),
                Slot::Engine(Engine::Clips) => self.play_clips(dt as f32),
                Slot::Script(Stage::Waits) => self.run_tasks(dt),
                Slot::Engine(Engine::CameraSound) => self.camera_sound_stage(dt, real_dt),
                Slot::Script(Stage::Conditions) => self.conditions(),
                Slot::Engine(Engine::Queue) => self.drain(),
            }
        }
        crate::net::send_states(&mut self.st.borrow_mut(), real_dt);
    }

    /// UI events, keys, mouse buttons and the wheel, then the mouse over objects.
    fn input_events(&mut self, ui: Vec<UiEvent>, moved: bool, wheel: f32) {
        // UI first: a click belongs to the frame it happened in.
        for ev in ui {
            self.ui_event(ev);
        }
        self.ui_navigate();
        // Input events.
        let (pressed, released, clicks, mouse) = {
            let st = self.st.borrow();
            let mut p: Vec<String> = st.input.pressed.iter().cloned().collect();
            let mut r: Vec<String> = st.input.released.iter().cloned().collect();
            let mut c: Vec<String> = st.input.mouse_pressed.iter().cloned().collect();
            p.sort();
            r.sort();
            c.sort();
            (p, r, c, st.input.mouse)
        };
        for k in pressed {
            self.broadcast("on_key_pressed", vec![Value::text(&k)]);
            self.broadcast(&format!("on_press_{}", k), vec![]);
        }
        for k in released {
            self.broadcast("on_key_released", vec![Value::text(&k)]);
            self.broadcast(&format!("on_release_{}", k), vec![]);
        }
        for b in clicks {
            self.broadcast("on_mouse_pressed", vec![Value::text(&b), num(mouse[0] as f64), num(mouse[1] as f64)]);
        }
        if moved {
            self.broadcast("on_mouse_moved", vec![num(mouse[0] as f64), num(mouse[1] as f64)]);
        }
        if wheel != 0.0 {
            self.broadcast("on_mouse_wheel", vec![num(wheel as f64)]);
        }
        self.object_mouse();
    }

    /// Fixed-rate physics steps (on_physics before each) and their collision events.
    fn physics_stage(&mut self, dt: f64, paused: bool) {
        self.tile_statics();
        if !paused {
            self.physics_acc += dt;
        }
        let (step, max_steps) = {
            let st = self.st.borrow();
            let s = &st.physics.settings;
            (1.0 / s.tick_rate.clamp(10.0, 480.0) as f64, s.max_steps.max(1))
        };
        let mut steps = 0;
        while self.physics_acc >= step && steps < max_steps {
            self.physics_acc -= step;
            steps += 1;
            self.broadcast("on_physics", vec![num(step)]);
            {
                let t0 = gex_core::time::Instant::now();
                let mut st = self.st.borrow_mut();
                let st = &mut *st;
                st.physics.step(&mut st.tree);
                self.stats.physics_ms += t0.elapsed().as_secs_f32() * 1000.0;
            }
            self.collisions();
        }
        // Too far behind to catch up: drop the backlog instead of fast-forwarding later.
        if steps == max_steps && self.physics_acc > step {
            self.physics_acc = step;
        }
        {
            let alpha = (self.physics_acc / step) as f32;
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            st.physics.present(&mut st.tree, alpha);
        }
    }

    fn animation_stage(&mut self, dt: f64) {
        self.animate(dt);
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let frozen: Vec<ObjectId> = if st.paused { st.particles.keys().copied().filter(|i| st.frozen(*i)).collect() } else { Vec::new() };
            let amount = st.project.config.graphics.particles.clamp(0.0, 1.0) as f64;
            crate::particles::update(&st.tree, &mut st.particles, dt as f32, &frozen, amount);
            let frozen3: Vec<ObjectId> = if st.paused { st.particles_3d.keys().copied().filter(|i| st.frozen(*i)).collect() } else { Vec::new() };
            crate::particles::update_3d(&st.tree, &mut st.particles_3d, dt as f32, &frozen3, amount);
        }
    }

    fn tweens_stage(&mut self, dt: f64) {
        let finished = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let frozen: Vec<ObjectId> = if st.paused { st.tweens.iter().map(|t| t.object).filter(|i| st.frozen(*i)).collect() } else { Vec::new() };
            crate::tween::update(&mut st.tree, &mut st.tweens, dt, &frozen)
        };
        for (id, prop) in finished {
            self.run(id, "on_tween_end", vec![Value::text(&prop)]);
        }
    }

    fn camera_sound_stage(&mut self, dt: f64, real_dt: f64) {
        self.camera_and_fade(dt as f32, real_dt as f32);
        {
            // Sound objects report whether they're still playing.
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            st.audio.tidy();
            let playing: Vec<(ObjectId, bool)> = st.tree.of_kinds(&[ObjectKind::Sound]).iter().map(|&i| (i, st.audio.by_object.contains_key(&i))).collect();
            // Where the "ears" are: the 3D camera, else the 2D camera (or the screen's middle).
            let cam3 = st.tree.of_kinds(&[ObjectKind::Camera3D]).iter().copied().find(|i| st.tree.objects[*i].prop("current").is_none_or(|v| v.as_bool()));
            // ...and which way is right, for the balance.
            let (ear, right) = match cam3 {
                Some(c) => {
                    let m = st.tree.global_matrix(c);
                    (Some((m.w_axis.truncate(), true)), m.x_axis.truncate().normalize_or(glam::Vec3::X))
                }
                None => {
                    let [w, h] = st.project.config.display.size();
                    let c = st.cam2_center.unwrap_or(glam::Vec2::new(w as f32 / 2.0, h as f32 / 2.0));
                    (Some((c.extend(0.0), false)), glam::Vec3::X)
                }
            };
            for (i, p) in playing {
                let n = &st.tree.objects[i];
                if p {
                    let mut vol = n.num("volume", 1.0) as f32;
                    if let (true, Some((ear, three))) = (n.prop("spatial").is_some_and(|v| v.as_bool()), ear) {
                        let at = st.tree.pivot(i);
                        let range = match n.num("range", 0.0) as f32 {
                            r if r > 0.0 => r,
                            _ if three => 25.0,
                            _ => 1000.0,
                        };
                        let d = if three { at.distance(ear) } else { at.truncate().distance(ear.truncate()) };
                        let g = (1.0 - d / range).clamp(0.0, 1.0);
                        vol *= g * g;
                        // Left or right of the listener.
                        let off = at - ear;
                        let side = if three { off.normalize_or_zero().dot(right) } else { (off.x / (range * 0.5)).clamp(-1.0, 1.0) };
                        if let Some(id) = st.audio.by_object.get(&i).copied() {
                            st.audio.set_pan(id, (side * 0.9).clamp(-1.0, 1.0));
                        }
                    } else if let Some(id) = st.audio.by_object.get(&i).copied() {
                        st.audio.set_pan(id, n.num("pan", 0.0) as f32);
                    }
                    if let Some(id) = st.audio.by_object.get(&i).copied() {
                        st.audio.set_volume(id, vol);
                        st.audio.set_pitch(id, n.num("pitch", 1.0) as f32);
                    }
                }
                st.tree.objects[i].props.insert("playing".into(), Variant::Bool(p));
            }
        }
    }

    /// Multiplayer: what other players' games sent since the last frame.
    pub(super) fn net_poll(&mut self, dt: f64) {
        if self.st.borrow().net.is_none() {
            return;
        }
        let actions = crate::net::poll(&mut self.st.borrow_mut(), dt);
        for a in actions {
            match a {
                crate::net::Action::Event { handler, args, from } => {
                    if let Some(n) = self.st.borrow_mut().net.as_mut() {
                        n.sender = (from > 0).then_some(from);
                    }
                    self.broadcast(&handler, args);
                    if let Some(n) = self.st.borrow_mut().net.as_mut() {
                        n.sender = None;
                    }
                }
                crate::net::Action::Created(id) => self.st.borrow_mut().queue.push_back(Pending::Created(id, Vec::new())),
                crate::net::Action::Destroy(id) => self.st.borrow_mut().queue.push_back(Pending::Destroy(id)),
            }
        }
    }

    /// A click or text change from the UI.
    pub fn ui_event(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::Pressed(id) => {
                let name = match self.st.borrow().tree.get(id) {
                    Some(n) => n.name.clone(),
                    None => return,
                };
                self.run(id, "on_pressed", vec![]);
                let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
                self.broadcast(&format!("on_pressed_{}", slug), vec![]);
            }
            UiEvent::Changed(id, text) => {
                if let Some(n) = self.st.borrow_mut().tree.get_mut(id) {
                    n.props.insert("text".into(), Variant::Text(text.clone()));
                }
                self.run(id, "on_text_changed", vec![Value::text(&text)]);
            }
            UiEvent::Submitted(id, text) => self.run(id, "on_text_submitted", vec![Value::text(&text)]),
            UiEvent::Toggled(id, on) => {
                let Some(slug) = self.set_ui(id, "checked", Variant::Bool(on)) else { return };
                self.run(id, "on_toggled", vec![Value::Bool(on)]);
                self.broadcast(&format!("on_toggled_{}", slug), vec![Value::Bool(on)]);
            }
            UiEvent::Slid(id, v) => {
                let Some(slug) = self.set_ui(id, "value", Variant::Num(v)) else { return };
                self.run(id, "on_value_changed", vec![num(v)]);
                self.broadcast(&format!("on_value_changed_{}", slug), vec![num(v)]);
            }
            UiEvent::Scrolled(id, v) => {
                self.set_ui(id, "scroll", Variant::Num(v.max(0.0)));
            }
        }
    }

    /// Sets a property a UI object's use changed; gives its name for on_..._<name> events.
    pub(super) fn set_ui(&mut self, id: ObjectId, prop: &str, v: Variant) -> Option<String> {
        let mut st = self.st.borrow_mut();
        let n = st.tree.get_mut(id)?;
        n.props.insert(prop.into(), v);
        Some(n.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect())
    }

}
