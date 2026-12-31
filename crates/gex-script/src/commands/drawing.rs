//! Engine commands: drawing. Shapes, text and pictures drawn for one frame (call them from on_draw, or on_draw_gui for the screen), canvases and surfaces they draw into, and full-screen shaders. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "VIDEO_PLAY" | "VIDEO_PAUSE" => {
            let id = target(st, a.first())?;
            if let Some(n) = st.tree.get_mut(id) {
                n.props.insert("video_playing".into(), gex_core::Variant::Bool(name == "VIDEO_PLAY"));
            }
            Ok(Value::Null)
        }
        "VIDEO_SEEK" => {
            let id = target(st, a.first())?;
            let t = num_arg(a, 1, 0.0).max(0.0);
            if let Some(crate::world::Video { player: Some(p), path }) = st.videos.get_mut(&id) {
                p.seek(t);
                st.audio.stop(p.sound);
                let vol = st.tree.get(id).map(|n| n.num("video_volume", 1.0) as f32).unwrap_or(1.0);
                p.sound = st.audio.play_track(&st.vfs, path, vol, t).unwrap_or(0);
                if !p.playing() {
                    st.audio.set_playing(p.sound, false);
                }
            }
            Ok(Value::Null)
        }
        "VIDEO_TIME" | "VIDEO_LENGTH" => {
            let id = target(st, a.first())?;
            let v = match st.videos.get(&id) {
                Some(crate::world::Video { player: Some(p), .. }) => if name == "VIDEO_TIME" { p.time().min(p.length.max(p.time())) } else { p.length },
                _ => 0.0,
            };
            Ok(num(v))
        }
        "DRAW_RECT" | "DRAW_CIRCLE" | "DRAW_LINE" | "DRAW_TEXT" | "DRAW_IMAGE" | "DRAW_SPRITE" => {
            use gex_core::render::{Label, Region, Sprite};
            let (a, o) = split_opts(a);
            let o = o.as_ref();
            let n = |i| num_arg(a, i, 0.0) as f32;
            let rot = opt_num(o, "rotation", 0.0) as f32;
            let sc = opt_num(o, "scale", 1.0);
            let (sx, sy) = (opt_num(o, "scale_x", sc) as f32, opt_num(o, "scale_y", sc) as f32);
            let mut out: Vec<Draw> = Vec::new();
            let shape = |x: f32, y: f32, w: f32, h: f32, pivot: glam::Vec2, color: [f32; 4], tex: &str| {
                let mut s = Sprite { model: place(x, y, rot, sx, sy), size: glam::Vec2::new(w, h), pivot, color, texture: tex.to_string(), ..Default::default() };
                look(&mut s, o);
                s
            };
            // An outline's color with the alpha option.
            let faded = |mut c: [f32; 4]| {
                c[3] *= opt_num(o, "alpha", 1.0) as f32;
                c
            };
            match name {
                "DRAW_RECT" => {
                    let (x, y, w, h, color) = (n(0), n(1), n(2), n(3), color_arg(a.get(4)));
                    if truthy(a.get(5), true) {
                        out.push(Draw::Sprite(Box::new(shape(x, y, w, h, glam::Vec2::ZERO, color, ""))));
                    } else {
                        let color = faded(color);
                        let m = place(x, y, rot, sx, sy);
                        let p = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|q: [f32; 2]| {
                            let v = m.transform_point3(glam::Vec3::new(q[0], q[1], 0.0));
                            [v.x, v.y]
                        });
                        for k in 0..4 {
                            out.push(Draw::Line { a: p[k], b: p[(k + 1) % 4], color });
                        }
                    }
                }
                "DRAW_CIRCLE" => {
                    let (x, y, r, color) = (n(0), n(1), n(2), color_arg(a.get(3)));
                    if truthy(a.get(4), true) {
                        out.push(Draw::Sprite(Box::new(shape(x, y, r * 2.0, r * 2.0, glam::Vec2::splat(0.5), color, "@circle"))));
                    } else {
                        let color = faded(color);
                        // (Turned and stretched like a filled one.)
                        let m = (sx != 1.0 || sy != 1.0).then(|| place(x, y, rot, sx, sy));
                        let at = |t: f32| match &m {
                            Some(m) => {
                                let v = m.transform_point3(glam::Vec3::new(r * t.cos(), r * t.sin(), 0.0));
                                [v.x, v.y]
                            }
                            None => [x + r * t.cos(), y + r * t.sin()],
                        };
                        let k = 32;
                        for i in 0..k {
                            let a0 = i as f32 / k as f32 * std::f32::consts::TAU;
                            let a1 = (i + 1) as f32 / k as f32 * std::f32::consts::TAU;
                            out.push(Draw::Line { a: at(a0), b: at(a1), color });
                        }
                    }
                }
                "DRAW_LINE" => out.push(Draw::Line { a: [n(0), n(1)], b: [n(2), n(3)], color: color_arg(a.get(4)) }),
                "DRAW_TEXT" => {
                    let mut color = color_arg(a.get(4));
                    color[3] *= opt_num(o, "alpha", 1.0) as f32;
                    let anchor = glam::Vec2::new(
                        match opt_text(o, "align").as_str() { "center" | "middle" => 0.5, "right" => 1.0, _ => 0.0 },
                        match opt_text(o, "valign").as_str() { "center" | "middle" => 0.5, "bottom" => 1.0, _ => 0.0 },
                    );
                    out.push(Draw::Text(Box::new(Label {
                        object: ObjectId::default(),
                        pos: glam::Vec2::new(n(0), n(1)),
                        model: place(n(0), n(1), rot, sx, sy),
                        text: a.get(2).map(display).unwrap_or_default(),
                        size: num_arg(a, 3, 16.0) as f32,
                        color,
                        layer: opt_num(o, "layer", DRAW_LAYER as f64) as f32,
                        font: opt_text(o, "font"),
                        anchor,
                        wrap: opt_num(o, "wrap", 0.0) as f32,
                        outline: opt_num(o, "outline", 0.0) as f32,
                        outline_color: opt(o, "outline_color").map(|c| color_arg(Some(&c))).unwrap_or([0.0, 0.0, 0.0, 1.0]),
                    })));
                }
                _ => {
                    let file = text_arg(name, a, 0)?;
                    let (x, y) = (n(1), n(2));
                    // A picture with its own sprite settings: its frames and origin unless the options say.
                    let meta = st.images.meta(&st.vfs, &file);
                    let (dh, dv) = meta.as_ref().map_or((1.0, 1.0), |(p, _)| (p.hframes.max(1) as f64, p.vframes.max(1) as f64));
                    let (hf, vf) = (opt_num(o, "hframes", dh).max(1.0) as u32, opt_num(o, "vframes", dv).max(1.0) as u32);
                    let region = match opt(o, "region") {
                        Some(Value::Table(r, _)) => {
                            let g = |i: usize, k: &str| r.items.get(i).map(|s| s.borrow().clone()).or_else(|| r.named.get(k).map(|s| s.borrow().clone())).as_ref().and_then(as_f64).unwrap_or(0.0) as f32;
                            Region::Rect { x: g(0, "x"), y: g(1, "y"), w: g(2, "w"), h: g(3, "h") }
                        }
                        _ if hf * vf > 1 => Region::Frame { h: hf, v: vf, frame: opt_num(o, "frame", 0.0).max(0.0) as u32 },
                        _ => Region::Whole,
                    };
                    // Its own size (of one frame / the region) unless given.
                    let given = (opt(o, "w").as_ref().and_then(as_f64), opt(o, "h").as_ref().and_then(as_f64));
                    let (w, h) = if name == "DRAW_IMAGE" {
                        (num_arg(a, 3, 64.0) as f32, num_arg(a, 4, 64.0) as f32)
                    } else if let (Some(w), Some(h)) = given {
                        // Sized by the script: no need to look at the picture.
                        (w as f32, h as f32)
                    } else {
                        let own = match region {
                            Region::Rect { w, h, .. } => Some([w, h]),
                            _ => {
                                let vfs = &st.vfs;
                                let size = match st.surfaces.get(&file) {
                                    Some(s) => Some(*s),
                                    None => st.images.size(vfs, &file),
                                };
                                size.map(|[w, h]| [w as f32 / hf as f32, h as f32 / vf as f32])
                            }
                        };
                        let own = own.unwrap_or([64.0, 64.0]);
                        (opt_num(o, "w", own[0] as f64) as f32, opt_num(o, "h", own[1] as f64) as f32)
                    };
                    let dp = meta.as_ref().map_or(glam::Vec2::ZERO, |(p, size)| p.pivot(*size));
                    let pivot = glam::Vec2::new(opt_num(o, "pivot_x", dp.x as f64) as f32, opt_num(o, "pivot_y", dp.y as f64) as f32);
                    let color = opt(o, "color").map(|c| color_arg(Some(&c))).unwrap_or([1.0; 4]);
                    let mut s = shape(x, y, w, h, pivot, color, &file);
                    s.region = region;
                    s.flip = [opt_bool(o, "flip_h", false), opt_bool(o, "flip_v", false)];
                    out.push(Draw::Sprite(Box::new(s)));
                }
            }
            // Where it goes: into a canvas, over everything in screen space, or the world.
            match opt(o, "target").filter(|v| !matches!(v, Value::Null)) {
                Some(t) => {
                    let key = canvas_target(st, &t)?;
                    let list = st.canvas_draws.entry(key).or_default();
                    if list.len() < 100_000 {
                        list.extend(out);
                    }
                }
                None if opt_bool(o, "screen", st.gui) => {
                    if st.draws_screen.len() < 100_000 {
                        st.draws_screen.extend(out);
                    }
                }
                None => {
                    if st.draws.len() < 100_000 {
                        st.draws.extend(out);
                    }
                }
            }
            Ok(Value::Null)
        }
        "LOADING_PROGRESS" => Ok(num(gex_core::loading::progress())),
        "PRELOAD" => {
            let mut files = Vec::new();
            let add = |v: &Value, files: &mut Vec<String>| {
                if let Value::Text(t) = v {
                    files.push(t.to_string());
                }
            };
            for v in a {
                match v {
                    Value::Table(t, _) => {
                        for s in &t.items {
                            add(&s.borrow(), &mut files);
                        }
                    }
                    v => add(v, &mut files),
                }
            }
            for f in files {
                // A folder: every picture in it (and its folders).
                match st.project.res_to_path(&f).filter(|p| gex_core::fs::is_dir(p)) {
                    Some(dir) => {
                        let base = f.trim_end_matches('/').to_string();
                        let mut stack = vec![(dir, base)];
                        while let Some((d, res)) = stack.pop() {
                            let Ok(rd) = gex_core::fs::read_dir(&d) else { continue };
                            let mut names: Vec<_> = rd;
                            names.sort_by_key(|e| e.file_name());
                            for e in names {
                                let name = e.file_name().to_string_lossy().to_string();
                                let r = format!("{}/{}", res, name);
                                if e.is_dir() {
                                    stack.push((e.path(), r));
                                } else if gex_assets::image_load::is_image(&r) {
                                    st.preload.push(r);
                                }
                            }
                        }
                    }
                    None => st.preload.push(f),
                }
            }
            Ok(Value::Null)
        }
        "IMAGE_SIZE" => {
            let file = text_arg(name, a, 0)?;
            let vfs = &st.vfs;
            Ok(match st.images.size(vfs, &file) {
                Some([w, h]) => {
                    let mut t = jlb::value::Table::new();
                    t.named.insert(Rc::from("w"), jlb::value::new_slot(num(w as f64)));
                    t.named.insert(Rc::from("h"), jlb::value::new_slot(num(h as f64)));
                    Value::new_table(t)
                }
                None => Value::Null,
            })
        }
        "SET_PICTURE" => {
            let id = target(st, a.first())?;
            let file = text_arg(name, a, 1)?;
            let Some(size) = st.images.size(&st.vfs, &file) else {
                return err(format!("can't read the picture {}", file));
            };
            let settings = st.vfs.read_text(&gex_core::render::PictureSettings::file_for(&file)).ok().and_then(|t| gex_core::render::PictureSettings::parse(&t));
            let frame = settings.as_ref().map(|p| p.frame_size(size)).unwrap_or(glam::Vec2::new(size[0] as f32, size[1] as f32));
            let n = &mut st.tree.objects[id];
            // Without settings, the origin keeps its place on the picture (the middle stays the middle).
            let old = glam::Vec2::new(n.num("width", 32.0) as f32, n.num("height", 32.0) as f32).max(glam::Vec2::splat(1e-3));
            let origin = match &settings {
                Some(p) => glam::Vec2::from(p.origin),
                None => glam::Vec2::new(n.transform.origin.x, n.transform.origin.y) / old * frame,
            };
            n.props.insert("texture".into(), gex_core::Variant::Res(file));
            n.props.insert("width".into(), gex_core::Variant::Num(frame.x as f64));
            n.props.insert("height".into(), gex_core::Variant::Num(frame.y as f64));
            n.transform.origin.x = origin.x;
            n.transform.origin.y = origin.y;
            st.area_cache.get_mut().moved(id);
            st.props_gen += 1;
            Ok(Value::Null)
        }
        "TEXT_SIZE" => {
            let text = match a.first() {
                Some(Value::Text(t)) => t.to_string(),
                Some(v) => jlb::value::display(v),
                None => return err("TEXT_SIZE needs the text to measure"),
            };
            let font = match a.get(2) {
                Some(Value::Text(f)) => f.to_string(),
                _ => String::new(),
            };
            let vfs = &st.vfs;
            let [w, h] = st.images.text_size(vfs, &text, num_arg(a, 1, 16.0) as f32, &font, num_arg(a, 3, 0.0) as f32);
            Ok(jlb::embed::named_table(vec![("w", crate::convert::decimal_num((w as f64 * 100.0).round() / 100.0)), ("h", crate::convert::decimal_num((h as f64 * 100.0).round() / 100.0))]))
        }
        "TO_SCREEN" | "TO_WORLD" => {
            let m = if name == "TO_SCREEN" { st.screen_fix.get().inverse() } else { st.screen_fix.get() };
            let p = m.transform_point3(glam::Vec3::new(num_arg(a, 0, 0.0) as f32, num_arg(a, 1, 0.0) as f32, 0.0));
            Ok(jlb::embed::named_table(vec![("x", num(p.x as f64)), ("y", num(p.y as f64))]))
        }
        "VIEW_SIZE" => {
            let [w, h] = match st.view {
                [w, h] if w > 0.0 && h > 0.0 => [w as f64, h as f64],
                _ => st.project.config.display.size().map(f64::from),
            };
            Ok(jlb::embed::named_table(vec![("w", num(w)), ("h", num(h))]))
        }
        "CLEAR_CANVAS" => {
            let key = canvas_target(st, a.first().unwrap_or(&Value::Null))?;
            let c = a.get(1).filter(|v| !matches!(v, Value::Null)).map(|v| color_arg(Some(v)));
            st.canvas_clear.insert(key.clone(), c);
            // What was drawn into it earlier this frame goes too.
            st.canvas_draws.remove(&key);
            Ok(Value::Null)
        }
        "SURFACE_CREATE" => {
            let (w, h) = (num_arg(a, 0, 256.0).clamp(1.0, 8192.0) as u32, num_arg(a, 1, 256.0).clamp(1.0, 8192.0) as u32);
            if st.surfaces.len() >= 256 {
                return err("too many surfaces (256): let go of ones not needed with SURFACE_FREE");
            }
            st.surface_count += 1;
            let key = format!("@surface:{}", st.surface_count);
            st.surfaces.insert(key.clone(), [w, h]);
            Ok(Value::text(&key))
        }
        "SURFACE_FREE" => {
            let key = text_arg(name, a, 0)?;
            if st.surfaces.remove(&key).is_some() {
                st.surfaces_freed.borrow_mut().push(key);
            }
            Ok(Value::Null)
        }
        "POST_SHADER" => {
            let file = match a.first() {
                None | Some(Value::Null) => String::new(),
                Some(Value::Text(t)) => t.to_string(),
                Some(o) => return err(format!("POST_SHADER takes a .wgsl file or NULL, not a {}", o.type_name())),
            };
            st.project.config.graphics.post_shader = gex_core::settings::FileSetting(file);
            if let Some(Value::Table(t, _)) = a.get(1) {
                for (i, s) in t.items.iter().take(4).enumerate() {
                    st.post_values[i] = as_f64(&s.borrow()).unwrap_or(0.0) as f32;
                }
            }
            Ok(Value::Null)
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
