//! Playing in the editor: play, stop, and taking the running game's news each frame.

use super::*;

impl EditorState {
    /// Before Play (F5): the main blueprint is opened, to run the game from its start; the
    /// one being edited opens again when the game stops.
    pub fn play_from_start(&mut self) {
        let main = self.project.config.main_blueprint.clone();
        if self.blueprint_res.as_deref() == Some(main.as_str()) || !self.project.res_to_path(&main).is_some_and(|p| p.fs_is_file()) {
            return;
        }
        let back = self.blueprint_res.clone();
        self.open_blueprint(&main);
        if self.blueprint_res.as_deref() == Some(main.as_str()) {
            self.return_to = back;
        }
    }

    pub fn play(&mut self) {
        if self.playing.is_some() {
            return;
        }
        if self.blueprint_res.is_none() {
            self.status = "nothing to play yet: make a blueprint first (+ in Assets)".into();
            return;
        }
        // Scripts and the blueprints a game switches to run from disk: everything is saved first.
        self.save_all();
        self.logs.retain(|l| l.kind == LogKind::Error && l.file.is_none());
        self.sync_breakpoints();
        let handle = GameHandle::start_with(self.project.clone(), self.tree.clone(), self.blueprint_res.as_deref().unwrap_or(""), self.game_breakpoints.clone());
        self.playing = Some(Playing {
            frozen: false,
            steps: 0,
            handle,
            profiled: None,
            list: gex_core::render::before_first_frame(gex_core::render::extract(&self.tree)),
            tree: self.tree.clone(),
            last: Instant::now(),
            keys: HashSet::new(),
            taps: HashSet::new(),
            wheel: 0.0,
            wheel_x: 0.0,
            key_reader: Default::default(),
            fingers: Default::default(),
            view: [0.0; 2],
            ui_events: Vec::new(),
            axes: Default::default(),
            mouse: [0.0; 2],
            buttons: HashSet::new(),
            game_camera: true,
            blueprint: String::new(),
            focus_view: true,
            mouse_delta: [0.0; 2],
            stats: Default::default(),
            last_frame: Instant::now(),
            hitch: crate::hitch::HitchLog::new(&self.project.config.name),
            step: None,
            still: 0,
            locked: false,
            lock_suspended: false,
            globals: Vec::new(),
        });
        self.status = "F5 or F6 stops the game".into();
    }

    pub fn stop(&mut self) {
        if let Some(mut p) = self.playing.take() {
            p.handle.stop();
            for m in p.handle.poll() {
                if let FromGame::Stopped { logs } | FromGame::Frame { logs, .. } = m {
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                }
            }
            if let Some(s) = p.hitch.summary() {
                self.log(gex_script::LogKind::Info, s);
            }
            self.status = "stopped".into();
        }
    }

    /// Runs one step of the play loop: ask for a frame, take what came back.
    pub fn pump_game(&mut self) {
        let Some(p) = &mut self.playing else { return };
        let mut stopped = false;
        let mut paused_at = None;
        for m in p.handle.poll() {
            match m {
                FromGame::Frame { list, tree, blueprint, globals, logs, stats } => {
                    if let Some(b) = blueprint {
                        p.blueprint = b;
                    }
                    if let Some(g) = globals {
                        p.globals = g;
                    }
                    p.step = Some(stats.clone());
                    p.stats.push_back((p.last_frame.elapsed().as_secs_f32() * 1000.0, stats));
                    p.last_frame = Instant::now();
                    while p.stats.len() > 240 {
                        p.stats.pop_front();
                    }
                    p.still = if list.graphics.idle_fps > 0 && *list == p.list { p.still.saturating_add(1) } else { 0 };
                    p.list = *list;
                    if let Some(t) = tree {
                        p.tree = t;
                    }
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                }
                FromGame::Stopped { logs } => {
                    self.logs.extend(logs);
                    trim_logs(&mut self.logs);
                    stopped = true;
                }
                FromGame::Paused(mut at) => {
                    self.logs.append(&mut at.logs);
                    trim_logs(&mut self.logs);
                    paused_at = Some(at);
                }
            }
        }
        if stopped {
            if let Some(s) = self.playing.as_ref().and_then(|p| p.hitch.summary()) {
                self.log(gex_script::LogKind::Info, s);
            }
            self.playing = None;
            self.status = "the game ended".into();
            return;
        }
        if let Some(at) = paused_at {
            // Show where it stopped.
            if let Some(res) = self.project.dir.canonicalize().ok().and_then(|d| std::path::Path::new(&at.file).strip_prefix(&d).ok().map(|r| format!("res://{}", r.to_string_lossy().replace('\\', "/")))) {
                self.open_script(&res, Some(at.line));
            }
            self.status = format!("paused at line {}: {} continue, {} step, {} stop", at.line, crate::shortcuts::label("resume"), crate::shortcuts::label("step"), crate::shortcuts::label("stop"));
            return;
        }
        let Some(p) = &mut self.playing else { return };
        if p.handle.paused.is_some() {
            return;
        }
        let now = Instant::now();
        if p.frozen && p.steps == 0 {
            // Paused: time doesn't pass for the game.
            p.last = now;
            return;
        }
        if !p.handle.waiting {
            let mut dt = now.duration_since(p.last).as_secs_f64();
            if p.frozen {
                // Next frame: one ordinary frame's time.
                dt = 1.0 / 60.0;
                p.steps -= 1;
            }
            p.last = now;
            let mut keys = p.keys.clone();
            keys.extend(p.taps.drain());
            p.handle.request_frame(gex_script::FrameInput {
                dt,
                keys,
                mouse: p.mouse,
                buttons: p.buttons.clone(),
                wheel: std::mem::take(&mut p.wheel),
                wheel_x: std::mem::take(&mut p.wheel_x),
                mouse_delta: std::mem::take(&mut p.mouse_delta),
                axes: p.axes.clone(),
                ui: std::mem::take(&mut p.ui_events),
                touches: p.fingers.take(|f| [f.x, f.y]),
                view: p.view,
                fullscreen: None,
                profile: p.profiled.is_some_and(|t| t.elapsed().as_secs_f32() < 1.0),
            });
        }
    }

}
