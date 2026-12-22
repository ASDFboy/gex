//! What changes each frame: sprite animation, solid tiles, animation clips, camera shake and fade.

use super::*;

impl Game {
    /// Sprite sheet animations: moves each animated Sprite2D to its current frame.
    pub(super) fn animate(&mut self, dt: f64) {
        let mut ended = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let ids = st.tree.of_kinds(&[ObjectKind::Sprite2D]);
            let any_meta = st.images.any_meta(&st.vfs);
            for &id in ids.iter() {
                if st.frozen(id) {
                    continue;
                }
                let n = &st.tree.objects[id];
                // Most sprites have no animation: skip them without making anything.
                if !gex_core::render::has_animation(&n.props) {
                    if !st.anims.is_empty() {
                        st.anims.remove(&id);
                    }
                    // A picture with its own settings plays through its frames by itself (at
                    // its fps, times the sprite's picture_speed).
                    if let Some((p, _)) = any_meta.then(|| st.images.meta(&st.vfs, n.text("texture"))).flatten() {
                        if p.fps > 0.0 && p.count() > 1 {
                            let count = p.count() as f64;
                            let f = (n.num("frame", 0.0) + p.fps as f64 * n.num("picture_speed", 1.0) * dt).rem_euclid(count);
                            st.tree.objects[id].props.insert("frame".into(), Variant::Num(f));
                        }
                    }
                    continue;
                }
                let name = n.text("animation").to_string();
                // Its own animations, or the ones its picture's sprite settings name.
                let own = n.text("animations");
                let from_picture = if own.is_empty() { st.images.meta(&st.vfs, n.text("texture")).map(|(p, _)| p.animations.clone()) } else { None };
                let Some(frames) = gex_core::tiles::animation_frames(from_picture.as_deref().unwrap_or(own), &name) else { continue };
                if frames.is_empty() {
                    continue;
                }
                // (A speed below 0 plays it backwards.)
                let fps = n.num("anim_fps", 10.0);
                let (fps, backwards) = (fps.abs(), fps < 0.0);
                let looped = n.prop("anim_loop").is_none_or(|v| v.as_bool());
                let a = st.anims.entry(id).or_insert_with(|| (name.clone(), 0.0, false));
                if a.0 != name {
                    *a = (name.clone(), 0.0, false);
                } else {
                    a.1 += dt;
                }
                let mut k = (a.1 * fps).floor() as usize;
                if k >= frames.len() {
                    if looped {
                        k %= frames.len();
                    } else {
                        k = frames.len() - 1;
                        if !a.2 {
                            a.2 = true;
                            ended.push((id, name.clone()));
                        }
                    }
                }
                let k = if backwards { frames.len() - 1 - k } else { k };
                st.tree.objects[id].props.insert("frame".into(), Variant::Num(frames[k] as f64));
            }
        }
        // Model (Mesh3D) animations.
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let ids: Vec<ObjectId> = st.tree.of_kinds(&[ObjectKind::Mesh3D]).iter().copied().filter(|i| !st.frozen(*i)).collect();
            for id in ids {
                let n = &st.tree.objects[id];
                let name = n.text("animation").to_string();
                let mesh = n.text("mesh").to_string();
                if name.is_empty() || !gex_assets::model::is_model(&mesh) {
                    continue;
                }
                let Ok(model) = gex_assets::model::cached(&st.vfs, &mesh) else { continue };
                let Some(anim) = model.animation(&name) else { continue };
                let speed = n.num("anim_speed", 1.0);
                let looped = n.prop("anim_loop").is_none_or(|v| v.as_bool());
                let blend_len = n.num("anim_blend", 0.2).max(0.0) as f32;
                let dur = anim.duration as f64;
                // Playing backwards, an animation starts at its end.
                let start = |t: f64| if speed < 0.0 && t <= 0.0 { dur } else { t };
                let a = st.anims.entry(id).or_insert_with(|| (name.clone(), start(n.num("anim_time", 0.0)), false));
                if a.0 != name {
                    // Crossfade from the old animation, frozen where it was.
                    if blend_len > 0.0 && !a.0.is_empty() {
                        st.anim_blends.insert(id, (a.0.clone(), a.1 as f32, 0.0, blend_len));
                    }
                    *a = (name.clone(), start(0.0), false);
                }
                a.1 += dt * speed;
                if let Some(b) = st.anim_blends.get_mut(&id) {
                    b.2 += dt as f32 / b.3.max(1e-3);
                    if b.2 >= 1.0 {
                        st.anim_blends.remove(&id);
                    }
                }
                let Some(a) = st.anims.get_mut(&id) else { continue };
                if dur > 0.0 && (a.1 >= dur || (speed < 0.0 && a.1 <= 0.0)) {
                    if looped {
                        a.1 = a.1.rem_euclid(dur);
                    } else {
                        a.1 = if speed < 0.0 { a.1.clamp(0.0, dur) } else { dur };
                        // (Turned around at its end: it hasn't ended this way yet.)
                        if (speed >= 0.0 || a.1 <= 0.0) && !a.2 {
                            a.2 = true;
                            ended.push((id, name.clone()));
                        }
                    }
                } else {
                    a.2 = false;
                }
                let t = a.1;
                st.tree.objects[id].props.insert("anim_time".into(), Variant::Num(t));
            }
        }
        for (id, name) in ended {
            self.run(id, "on_animation_end", vec![Value::text(&name)]);
        }
    }

    pub(super) fn tile_statics(&mut self) {
        tile_statics(&mut self.st.borrow_mut());
    }

    /// Animators move their clips on; a clip that ends tells the Animator's parent.
    pub(super) fn play_clips(&mut self, dt: f32) {
        let mut ended = Vec::new();
        let mut events: Vec<(ObjectId, String)> = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let ids: Vec<ObjectId> = st.clips_playing.keys().copied().collect();
            for id in ids {
                if !st.tree.contains(id) {
                    st.clips_playing.remove(&id);
                    continue;
                }
                if st.frozen(id) {
                    continue;
                }
                let Ok(file) = st.anim_file(id) else { continue };
                let (name, mut t) = st.clips_playing[&id].clone();
                let Some(clip) = file.clip(&name) else {
                    st.clips_playing.remove(&id);
                    continue;
                };
                let speed = st.tree.objects[id].num("speed", 1.0) as f32;
                let len = clip.length.max(0.001);
                // Playing backwards (a speed below 0), it starts at its end (see CLIP_START).
                if t == CLIP_START {
                    t = if speed < 0.0 { len } else { 0.0 };
                }
                let was = t;
                t += dt * speed;
                let mut done = false;
                let mut wrapped = false;
                if t >= len && speed >= 0.0 {
                    if clip.looped {
                        t %= len;
                        wrapped = true;
                    } else {
                        t = len;
                        done = true;
                    }
                } else if t < 0.0 {
                    // Played backwards (speed below 0): the end is the beginning.
                    if clip.looped {
                        t = t.rem_euclid(len);
                    } else {
                        t = 0.0;
                        done = true;
                    }
                }
                gex_core::anim::apply(&mut st.tree, id, clip, t);
                for (path, ev) in gex_core::anim::calls(clip, was, t, wrapped, done) {
                    if let Some(target) = gex_core::anim::target(&st.tree, id, &path) {
                        events.push((target, format!("on_{}", ev)));
                    }
                }
                if done {
                    st.clips_playing.remove(&id);
                    ended.push((st.tree.objects[id].parent.unwrap_or(id), id, name));
                } else {
                    st.clips_playing.insert(id, (name, t));
                }
            }
        }
        // Event keys: on_<name>() on the track's object.
        for (target, ev) in events {
            self.run(target, &ev, vec![]);
        }
        // on_clip_end(clip, animator): the Animator's name tells a parent with several apart.
        for (owner, id, name) in ended {
            let animator = self.st.borrow().tree.get(id).map(|n| n.name.clone()).unwrap_or_default();
            let args = vec![Value::text(&name), Value::text(&animator)];
            self.run(owner, "on_clip_end", args.clone());
            if owner != id {
                self.run(id, "on_clip_end", args);
            }
        }
    }

    /// Smooths and limits the 2D camera, runs down SHAKE, and moves fades along (in real time:
    /// a CHANGE_BLUEPRINT with a fade gets there with TIME_SCALE at 0 too).
    pub(super) fn camera_and_fade(&mut self, dt: f32, real_dt: f32) {
        let mut st = self.st.borrow_mut();
        let st = &mut *st;
        if let Some(f) = &mut st.fade {
            f.time += real_dt;
            if f.time >= f.length {
                match f.to_blueprint.clone() {
                    Some(blueprint) => {
                        if st.change_blueprint.is_none() {
                            st.change_blueprint = Some(blueprint);
                        }
                    }
                    None => st.fade = None,
                }
            }
        }
        st.shake.0 = (st.shake.0 - st.shake.1 * dt).max(0.0);
        let cam = st.tree.of_kinds(&[ObjectKind::Camera2D]).iter().copied().find(|i| {
            let n = &st.tree.objects[*i];
            n.kind == ObjectKind::Camera2D && n.prop("current").is_none_or(|v| v.as_bool())
        });
        let Some(cam) = cam else {
            st.cam2_center = None;
            return;
        };
        let n = &st.tree.objects[cam];
        let target = st.tree.pivot(cam).truncate();
        let speed = n.num("smoothing", 0.0) as f32;
        let mut c = match st.cam2_center {
            Some(prev) if speed > 0.0 => prev + (target - prev) * (1.0 - (-speed * dt).exp()),
            _ => target,
        };
        if n.prop("limits").is_some_and(|v| v.as_bool()) {
            let zoom = n.num("zoom", 1.0).max(0.01) as f32;
            let [w, h] = st.project.config.display.size();
            let half = glam::Vec2::new(w as f32, h as f32) / (2.0 * zoom);
            let (l, t, r, b) = (n.num("limit_left", 0.0) as f32, n.num("limit_top", 0.0) as f32, n.num("limit_right", w as f64) as f32, n.num("limit_bottom", h as f64) as f32);
            c.x = if r - l < half.x * 2.0 { (l + r) / 2.0 } else { c.x.clamp(l + half.x, r - half.x) };
            c.y = if b - t < half.y * 2.0 { (t + b) / 2.0 } else { c.y.clamp(t + half.y, b - half.y) };
        }
        st.cam2_center = Some(c);
    }

    pub(super) fn shake_offset(st: &WorldState) -> glam::Vec2 {
        if st.shake.0 <= 0.0 {
            return glam::Vec2::ZERO;
        }
        // Cheap noise from the time: a new jolt every frame.
        let k = (st.time * 1000.0) as u32 ^ st.shake_seed;
        let h = |x: u32| {
            let x = x.wrapping_mul(0x9E37_79B1).rotate_left(13).wrapping_mul(0x85EB_CA77);
            (x >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        glam::Vec2::new(h(k), h(k ^ 0xABCD)) * st.shake.0
    }

}

/// Where a clip that was just told to play is: its start (or its end, played backwards).
pub(crate) const CLIP_START: f32 = -1.0;

/// Solid tiles (rows of tiles merged into one box) and solid sprites become static physics
/// boxes.
pub(crate) fn tile_statics(st: &mut WorldState) {
    let mut boxes = Vec::new();
    let mut keep = HashSet::new();
    for &id in st.tree.of_kinds(&[ObjectKind::TileMap2D]).iter() {
        let n = &st.tree.objects[id];
        if n.kind != ObjectKind::TileMap2D || !n.prop("solid").is_none_or(|v| v.as_bool()) {
            continue;
        }
        keep.insert(id);
        let m = st.tree.content_matrix(id);
        // (A hash, not the text: a big map's tiles would be copied every frame.)
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (n.text("tiles"), n.text("solid_tiles"), n.text("ramps_up"), n.text("ramps_down"), n.text("one_way_tiles"), n.text("terrains")).hash(&mut h);
            format!("{:x}|{:?}|{:?}|{:?}", h.finish(), n.props.get("tile_width"), n.props.get("tile_height"), m)
        };
        if let Some((k, b)) = st.tile_boxes.get(&id) {
            if *k == key {
                boxes.extend_from_slice(b);
                continue;
            }
        }
        let first = boxes.len();
        let grid = gex_core::tiles::parse(n.text("tiles"));
        let only = gex_core::autotile::tile_list(n, "solid_tiles");
        let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
        // Ramps: solid below a slant that goes up to the right, or down to the right.
        let (up, down) = (gex_core::autotile::tile_list(n, "ramps_up").unwrap_or_default(), gex_core::autotile::tile_list(n, "ramps_down").unwrap_or_default());
        let ramp = |t: i32| if t < 0 { 0 } else if up.contains(&t) { 1 } else if down.contains(&t) { -1 } else { 0 };
        // One-way tiles: platforms, solid only from above.
        let platform = gex_core::autotile::tile_list(n, "one_way_tiles").unwrap_or_default();
        // 0: open, 1: wall, 2: platform (runs join tiles of one kind).
        let solid = |t: i32| if t < 0 || ramp(t) != 0 { 0 } else if platform.contains(&t) { 2 } else if only.as_ref().is_none_or(|o| o.contains(&t)) { 1 } else { 0 };
        let (sx, sy) = (m.x_axis.truncate().length(), m.y_axis.truncate().length());
        let angle = m.x_axis.y.atan2(m.x_axis.x);
        for (c, r, t) in grid.cells() {
            let slant = ramp(t);
            if slant != 0 {
                let mid = m.transform_point3(jle_vec((c as f32 + 0.5) * tw, (r as f32 + 0.5) * th)).truncate();
                boxes.push(crate::physics::StaticBox2 { owner: id, center: mid, half: glam::Vec2::new(tw * sx, th * sy) / 2.0, angle, circle: false, ramp: slant, one_way: false });
            }
        }
        for (r, row) in grid.rows.iter().enumerate() {
            let (c0, r) = (grid.col0 as f32, r as f32 + grid.row0 as f32);
            let mut c = 0;
            while c < row.len() {
                let kind = solid(row[c]);
                if kind == 0 {
                    c += 1;
                    continue;
                }
                let start = c;
                while c < row.len() && solid(row[c]) == kind {
                    c += 1;
                }
                // The run of tiles as a box turned and scaled with the map (a turned map's
                // walls turn with it).
                let mid = m.transform_point3(jle_vec(((start + c) as f32 / 2.0 + c0) * tw, (r + 0.5) * th)).truncate();
                let half = glam::Vec2::new((c - start) as f32 * tw * sx / 2.0, th * sy / 2.0);
                boxes.push(crate::physics::StaticBox2 { owner: id, center: mid, half, angle, circle: false, ramp: 0, one_way: kind == 2 });
            }
        }
        st.tile_boxes.insert(id, (key, boxes[first..].to_vec()));
    }
    st.tile_boxes.retain(|k, _| keep.contains(k));
    // Sprites and canvases switched to solid are walls their own size.
    for &id in st.tree.of_kinds(&[ObjectKind::Sprite2D, ObjectKind::Canvas2D]).iter() {
        let n = &st.tree.objects[id];
        if !matches!(n.kind, ObjectKind::Sprite2D | ObjectKind::Canvas2D) || !gex_core::render::is_solid(&n.props) {
            continue;
        }
        // Its own box (or circle), turned and scaled the way it is.
        let m = st.tree.content_matrix(id);
        let d = if n.kind == ObjectKind::Canvas2D { 256.0 } else { 32.0 };
        let (w, h) = (n.num("width", d) as f32, n.num("height", d) as f32);
        let mid = (glam::Vec2::splat(0.5) - gex_core::render::pivot_of(n)) * glam::Vec2::new(w, h);
        let center = m.transform_point3(mid.extend(0.0)).truncate();
        let (sx, sy) = (m.x_axis.truncate().length(), m.y_axis.truncate().length());
        let half = glam::Vec2::new(w * sx / 2.0, h * sy / 2.0);
        let angle = m.x_axis.y.atan2(m.x_axis.x);
        let circle = n.text("solid_shape") == "circle";
        let half = if circle { glam::Vec2::splat(half.max_element()) } else { half };
        if half.min_element() > 0.0 {
            boxes.push(crate::physics::StaticBox2 { owner: id, center, half, angle, circle, ramp: 0, one_way: false });
        }
    }
    st.physics.statics_2d = boxes;
    // Mesh3D objects with collision on become static triangle meshes (and solid Sprite3Ds
    // thin boxes their size).
    let mut meshes = Vec::new();
    let mut keep = HashSet::new();
    for &id in st.tree.of_kinds(&[ObjectKind::Mesh3D, ObjectKind::Sprite3D]).iter() {
        let n = &st.tree.objects[id];
        let sprite = n.kind == ObjectKind::Sprite3D;
        let on = if sprite { n.prop("solid") } else { n.prop("collision") };
        if !matches!(n.kind, ObjectKind::Mesh3D | ObjectKind::Sprite3D) || !on.is_some_and(|v| v.as_bool()) {
            continue;
        }
        let mesh = if sprite { "cube".to_string() } else { n.text("mesh").to_string() };
        let terrain = mesh.eq_ignore_ascii_case("terrain");
        let detail = n.num("terrain_detail", 128.0).clamp(1.0, 1024.0) as u32;
        let m = st.tree.content_matrix(id);
        let m = if sprite { m * glam::Mat4::from_scale(glam::Vec3::new(n.num("width", 1.0) as f32, n.num("height", 1.0) as f32, 0.05)) } else { m };
        let key = if terrain { format!("terrain {} {} {:?}", n.text("heightmap"), detail, m) } else { format!("{}{:?}", mesh, m) };
        keep.insert(id);
        if st.mesh_colliders.get(&id).is_none_or(|c| c.0 != key) {
            let (v, t) = if terrain {
                // Ground from a heightmap: its own triangles.
                match gex_assets::terrain::cached(&st.vfs, n.text("heightmap"), detail) {
                    Ok(g) => (g.positions.clone(), g.indices.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect()),
                    Err(e) => {
                        st.logs.push(LogLine { kind: LogKind::Error, text: format!("collision for {}: {}", n.name, e), file: None, line: 0, details: String::new() });
                        (Vec::new(), Vec::new())
                    }
                }
            } else if gex_assets::model::is_model(&mesh) {
                match gex_assets::model::cached(&st.vfs, &mesh) {
                    Ok(model) => model.triangles(),
                    Err(e) => {
                        st.logs.push(LogLine { kind: LogKind::Error, text: format!("collision for {}: {}", n.name, e), file: None, line: 0, details: String::new() });
                        (Vec::new(), Vec::new())
                    }
                }
            } else {
                // Primitives: their unit box (a plane is a thin slab under its surface).
                let (lo, hi) = if mesh == "plane" { (-0.05, 0.0) } else { (-0.5, 0.5) };
                let c: Vec<glam::Vec3> = (0..8).map(|i| glam::Vec3::new(if i & 1 == 0 { -0.5 } else { 0.5 }, if i & 2 == 0 { lo } else { hi }, if i & 4 == 0 { -0.5 } else { 0.5 })).collect();
                let t = vec![[0, 1, 3], [0, 3, 2], [4, 6, 7], [4, 7, 5], [0, 4, 5], [0, 5, 1], [2, 3, 7], [2, 7, 6], [0, 2, 6], [0, 6, 4], [1, 5, 7], [1, 7, 3]];
                (c, t)
            };
            let v: Vec<glam::Vec3> = v.into_iter().map(|p| m.transform_point3(p)).collect();
            st.mesh_colliders.insert(id, (key, (id, std::sync::Arc::new(v), std::sync::Arc::new(t))));
        }
        if let Some((_, c)) = st.mesh_colliders.get(&id) {
            if !c.1.is_empty() {
                meshes.push(c.clone());
            }
        }
    }
    st.mesh_colliders.retain(|k, _| keep.contains(k));
    st.physics.meshes_3d = meshes;
    // Body3D with shape "hull": the outline of its first Mesh3D child's model.
    let mut keep = HashSet::new();
    for &id in st.tree.of_kinds(&[ObjectKind::Body3D]).iter() {
        let n = &st.tree.objects[id];
        if n.kind != ObjectKind::Body3D || !matches!(n.text("shape"), "hull" | "model") {
            continue;
        }
        let Some(child) = n.children.iter().copied().find(|c| st.tree.objects[*c].kind == ObjectKind::Mesh3D) else { continue };
        let c = &st.tree.objects[child];
        let mesh = c.text("mesh").to_string();
        let local = c.transform.matrix();
        let key = format!("{}{:?}", mesh, local);
        keep.insert(id);
        if st.physics.hulls.get(&id).is_some_and(|h| h.0 == key) {
            continue;
        }
        let pts: Vec<glam::Vec3> = if gex_assets::model::is_model(&mesh) {
            match gex_assets::model::cached(&st.vfs, &mesh) {
                Ok(model) => model.parts.iter().flat_map(|p| p.positions.iter().map(|v| local.transform_point3(*v))).collect(),
                Err(_) => Vec::new(),
            }
        } else {
            (0..8).map(|i| local.transform_point3(glam::Vec3::new(if i & 1 == 0 { -0.5 } else { 0.5 }, if i & 2 == 0 { -0.5 } else { 0.5 }, if i & 4 == 0 { -0.5 } else { 0.5 }))).collect()
        };
        st.physics.hulls.insert(id, (key, std::sync::Arc::new(pts)));
    }
    st.physics.hulls.retain(|k, _| keep.contains(k));
}
