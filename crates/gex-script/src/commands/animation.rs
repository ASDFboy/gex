//! Engine commands: animation. Sprite and model animations, Timeline clips, ragdolls, particles. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "BURST" => {
            let id = target(st, a.first())?;
            let n = num_arg(a, 1, 20.0).max(0.0) as usize;
            let st = &mut *st;
            match st.tree.objects[id].kind {
                gex_core::ObjectKind::Particles2D => st.particles.entry(id).or_default().spawn(&st.tree, id, n),
                gex_core::ObjectKind::Particles3D => st.particles_3d.entry(id).or_default().spawn(&st.tree, id, n),
                _ => return err(format!("{} isn't a Particles2D or Particles3D", st.tree.objects[id].name)),
            }
            Ok(Value::Null)
        }
        "RAGDOLL" => {
            let id = target(st, a.first())?;
            let n = &st.tree.objects[id];
            let mesh = n.text("mesh").to_string();
            if n.kind != gex_core::ObjectKind::Mesh3D || !gex_assets::model::is_model(&mesh) {
                return err(format!("{} isn't a Mesh3D with a model", n.name));
            }
            let model = gex_assets::model::cached(&st.vfs, &mesh).map_err(jlb::value::fault)?;
            if model.joints.is_empty() {
                return err(format!("{} has no skeleton to make a ragdoll from", mesh));
            }
            // Where the bones are right now (as animated), in the world.
            let anim = model.animation(n.text("animation"));
            let t = st.anims.get(&id).map(|a| a.1 as f32).unwrap_or(n.num("anim_time", 0.0) as f32);
            let world = st.tree.global_matrix(id);
            let joints: Vec<glam::Mat4> = model.pose(anim, t).iter().zip(&model.joints).map(|(m, j)| world * *m * j.inverse_bind.inverse()).collect();
            let parents: Vec<Option<usize>> = model.joints.iter().map(|j| j.parent).collect();
            let ibs: Vec<glam::Mat4> = model.joints.iter().map(|j| j.inverse_bind).collect();
            let v = glam::Vec3::new(num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32, num_arg(a, 3, 0.0) as f32);
            st.anims.remove(&id);
            let st = &mut *st;
            st.physics.ragdoll(&st.tree, id, &joints, &parents, &ibs, v);
            Ok(Value::Null)
        }
        "PLAY_CLIP" => {
            let id = target(st, a.first())?;
            let name = text_arg(name, a, 1)?;
            if st.tree.objects[id].kind != gex_core::ObjectKind::Animator {
                return err(format!("{} isn't an Animator", st.tree.objects[id].name));
            }
            let file = st.anim_file(id).map_err(jlb::value::fault)?;
            if file.clip(&name).is_none() {
                let names: Vec<&str> = file.clips.iter().map(|c| c.name.as_str()).collect();
                return err(format!("no clip called {:?} (there's {})", name, names.join(", ")));
            }
            st.clips_playing.insert(id, (name, crate::world::CLIP_START));
            Ok(Value::Null)
        }
        "STOP_CLIP" => {
            let id = target(st, a.first())?;
            st.clips_playing.remove(&id);
            Ok(Value::Null)
        }
        "CLIP_PLAYING" => {
            let id = target(st, a.first())?;
            Ok(st.clips_playing.get(&id).map(|c| Value::text(&c.0)).unwrap_or(Value::Null))
        }
        "ANIMATE" => {
            let id = target(st, a.first())?;
            let anim = text_arg(name, a, 1)?;
            // Already playing it: carry on (so calling ANIMATE every frame is fine).
            let restart = a.get(2).is_some_and(|v| matches!(v, Value::Bool(true)));
            // Ended: asked for again, it starts over; but one asked for all along (ANIMATE every
            // frame or physics step) stays at its end instead of playing over and over.
            let every = 2.0 * st.dt.max(1.0 / st.physics.settings.tick_rate.clamp(10.0, 480.0) as f64) + 1e-6;
            let all_along = st.anim_asked.insert(id, st.real_time).is_some_and(|t| st.real_time - t <= every);
            let same = st.tree.objects[id].text("animation") == anim && st.anims.get(&id).is_none_or(|(n, _, ended)| *n == anim && (!ended || all_along));
            if same && !restart {
                return Ok(Value::Null);
            }
            st.anims.remove(&id);
            let n = &mut st.tree.objects[id];
            n.props.insert("animation".into(), gex_core::Variant::Text(anim));
            if n.kind == gex_core::ObjectKind::Mesh3D {
                n.props.insert("anim_time".into(), gex_core::Variant::Num(0.0));
            }
            Ok(Value::Null)
        }
        "ANIMATIONS" => {
            let id = target(st, a.first())?;
            let mesh = st.tree.objects[id].text("mesh").to_string();
            let names = match gex_assets::model::cached(&st.vfs, &mesh) {
                Ok(m) => m.animations.iter().map(|a| Value::text(&a.name)).collect(),
                Err(_) => Vec::new(),
            };
            Ok(list_table(names))
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
