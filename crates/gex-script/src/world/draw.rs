//! What to draw (render_list) and videos.

use super::*;

impl Game {
    /// What to draw this frame: the tree plus anything scripts drew with DRAW_*.
    pub fn render_list(&self) -> gex_core::render::RenderList {
        let st = self.st.borrow();
        let mut list = gex_core::render::extract(&st.tree);
        // A Sprite2D playing a video shows its newest frame.
        if !st.videos.is_empty() {
            for s in &mut list.sprites {
                if let Some(Video { player: Some(p), .. }) = st.videos.get(&s.object) {
                    s.texture = p.key.clone();
                    s.region = gex_core::render::Region::Whole;
                }
            }
        }
        // Sprites in layer order so far (particles and drawings are added after).
        let drawn = list.sprites.len();
        list.graphics = st.project.config.graphics.clone();
        crate::particles::draw(&st.tree, &st.particles, &mut list);
        crate::particles::draw_3d(&st.tree, &st.particles_3d, &mut list);
        let ragdolls: HashMap<ObjectId, std::sync::Arc<Vec<glam::Mat4>>> = st.physics.ragdoll_poses(&st.tree).into_iter().map(|(id, p)| (id, std::sync::Arc::new(p))).collect();
        for m in &mut list.meshes {
            if let Some(p) = ragdolls.get(&m.object) {
                m.pose = Some(p.clone());
            }
            if let Some((prev, t, k, _)) = st.anim_blends.get(&m.object) {
                m.prev_animation = prev.clone();
                m.prev_time = *t;
                m.blend = k.clamp(0.0, 1.0);
            }
        }
        list.mouse_locked = st.mouse_locked;
        list.ui_focus = st.ui_focus.filter(|f| list.ui.iter().any(|u| u.object == *f));
        list.display = st.project.config.display.clone();
        list.window_title = st.window_title.clone();
        list.window = st.window.clone();
        let jolt = Self::shake_offset(&st);
        if let Some(cam) = &mut list.camera2d {
            if let Some(c) = st.cam2_center {
                cam.center = c;
            }
            cam.center += jolt;
        }
        if let Some(cam) = &mut list.camera3d {
            // (Across what the camera sees, whichever way it looks.)
            cam.world *= glam::Mat4::from_translation(glam::Vec3::new(jolt.x, jolt.y, 0.0) * 0.01);
        }
        if let Some(f) = &st.fade {
            let mut c = f.color;
            c[3] *= f.amount();
            list.fade = c;
        }
        // Pictures with their own sprite settings: their frames and origin.
        if st.images.any_meta(&st.vfs) {
            let tree = &st.tree;
            let frames = |id: ObjectId| tree.get(id).map_or(0.0, |n| n.num("frame", 0.0));
            gex_core::render::apply_picture_settings(&mut list.sprites[..drawn], &frames, &mut |t: &str| st.images.meta(&st.vfs, t));
        }
        crate::commands::append_draws(&st.draws, &mut list);
        // Screen space: (0, 0) the top-left of the game window, in its pixels, whatever the
        // camera does (as with no camera).
        let design = glam::Vec2::new(st.project.config.display.width.max(1) as f32, st.project.config.display.height.max(1) as f32);
        let fix = match list.camera2d {
            Some(c) => glam::Mat4::from_translation(c.center.extend(0.0)) * glam::Mat4::from_rotation_z(c.rotation) * glam::Mat4::from_scale(glam::Vec3::new(1.0 / c.zoom.max(1e-4), 1.0 / c.zoom.max(1e-4), 1.0)) * glam::Mat4::from_translation((-design / 2.0).extend(0.0)),
            None => glam::Mat4::IDENTITY,
        };
        st.screen_fix.set(fix);
        crate::commands::append_screen_draws(&st.draws_screen, fix, &mut list);
        if let Some((file, size, pivot)) = &st.cursor {
            let unscale = glam::Mat4::from_cols(fix.x_axis, fix.y_axis, fix.z_axis, glam::Vec4::W);
            list.sprites.push(gex_core::render::Sprite {
                model: glam::Mat4::from_translation(glam::Vec3::new(st.input.mouse[0], st.input.mouse[1], 0.0)) * unscale,
                size: glam::Vec2::from(*size),
                pivot: glam::Vec2::from(*pivot),
                texture: file.clone(),
                layer: 3.0e6,
                lit: false,
                ..Default::default()
            });
        }
        list.hide_cursor = st.cursor.is_some() || st.cursor_hidden;
        list.post_values = st.post_values;
        // Canvases: the Canvas2Ds (from extract) and surfaces, with what's drawn into them.
        for (k, size) in &st.surfaces {
            list.canvases.push(gex_core::render::CanvasDraw { key: k.clone(), size: *size, ..Default::default() });
        }
        for c in &mut list.canvases {
            if let Some(clear) = st.canvas_clear.get(&c.key) {
                c.clear = true;
                if let Some(col) = clear {
                    c.clear_color = *col;
                }
            }
            if let Some(d) = st.canvas_draws.get(&c.key) {
                crate::commands::append_canvas_draws(d, c);
            }
        }
        list.canvases_freed = std::mem::take(&mut *st.surfaces_freed.borrow_mut());
        // (Stable: the same layer keeps tree order, then drawing order.)
        if list.sprites.len() != drawn {
            gex_core::render::sort_by_layer(&mut list.sprites);
        }
        drop(st);
        list.warm = true;
        // (Someone may be looking at the tree right now: then the preloads go with a later list.)
        if let Ok(mut st) = self.st.try_borrow_mut() {
            list.preload = std::mem::take(&mut st.preload);
        }
        list
    }

    /// Sprite2D videos: started, paused, looped and stopped as their properties say, with their
    /// sound; on_video_end() when one finishes.
    pub(super) fn videos(&mut self) {
        let mut ended = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            if st.videos.is_empty() {
                // Nothing playing: a look for new videos every few frames is plenty (big
                // games with no videos don't pay for it every frame).
                st.video_look += 1;
                if st.video_look % 8 != 1 || !st.tree.objects.values().any(|n| n.kind == ObjectKind::Sprite2D && !n.text("video").is_empty()) {
                    return;
                }
            }
            let wanted: Vec<(ObjectId, String, bool, bool, f32)> = st
                .tree
                .objects
                .iter()
                .filter(|(_, n)| n.kind == ObjectKind::Sprite2D && !n.text("video").is_empty())
                .map(|(id, n)| (id, n.text("video").to_string(), n.prop("video_playing").is_none_or(|v| v.as_bool()), n.prop("video_loop").is_some_and(|v| v.as_bool()), n.num("video_volume", 1.0) as f32))
                .collect();
            // Gone, or showing another video now.
            let gone: Vec<ObjectId> = st.videos.iter().filter(|(id, v)| !wanted.iter().any(|w| w.0 == **id && w.1 == v.path)).map(|(id, _)| *id).collect();
            for id in gone {
                if let Some(Video { player: Some(p), .. }) = st.videos.remove(&id) {
                    st.audio.stop(p.sound);
                }
            }
            for (id, path, on, looping, volume) in wanted {
                let on = on && !(st.paused && st.frozen(id));
                if !st.videos.contains_key(&id) {
                    let player = match st.vfs.disk_file(&path) {
                        Some(f) => crate::video::VideoPlayer::start(f, on, looping),
                        None => Err("a video has to be a file in the project".into()),
                    };
                    let player = match player {
                        Ok(mut p) => {
                            if on {
                                p.sound = st.audio.play_track(&st.vfs, &path, volume, 0.0).unwrap_or(0);
                            }
                            Some(p)
                        }
                        Err(e) => {
                            st.log(LogKind::Error, format!("video {}: {}", path, e));
                            None
                        }
                    };
                    st.videos.insert(id, Video { path: path.clone(), player });
                }
                let Some(Video { player: Some(p), .. }) = st.videos.get_mut(&id) else { continue };
                p.pump();
                if let Some(e) = p.take_error() {
                    st.log(LogKind::Error, format!("video {}: {}", path, e));
                    continue;
                }
                p.set_looping(looping);
                if p.take_ended() {
                    ended.push(id);
                    continue;
                }
                if p.ended() {
                    // video_playing set back to TRUE after the end: from the start again.
                    if on {
                        p.set_playing(true);
                        st.audio.stop(p.sound);
                        p.sound = st.audio.play_track(&st.vfs, &path, volume, 0.0).unwrap_or(0);
                    }
                    continue;
                }
                if p.take_looped() {
                    st.audio.stop(p.sound);
                    p.sound = st.audio.play_track(&st.vfs, &path, volume, 0.0).unwrap_or(0);
                }
                if p.playing() != on && !p.ended() {
                    p.set_playing(on);
                    if p.sound == 0 && on {
                        p.sound = st.audio.play_track(&st.vfs, &path, volume, p.time()).unwrap_or(0);
                    } else {
                        st.audio.set_playing(p.sound, on);
                    }
                }
                st.audio.set_volume(p.sound, volume);
            }
            // Finished: video_playing goes to FALSE (setting it to TRUE plays it again).
            for id in &ended {
                if let Some(n) = st.tree.get_mut(*id) {
                    n.props.insert("video_playing".into(), gex_core::Variant::Bool(false));
                }
            }
        }
        for id in ended {
            self.run(id, "on_video_end", vec![]);
        }
    }

}
