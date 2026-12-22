//! Engine commands: physics. Moving bodies, pushing them, and asking what's where. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "COLLIDING" => {
            let id = target(st, a.first())?;
            // As things are now, not at the last physics step: the object running the script
            // counts where its script has just put it (`x += 16` the line before).
            let saved = if st.current == Some(id) { live_transform(_it, st, id) } else { None };
            let tree = &st.tree;
            let now = crate::world::touching_pairs(st, Some(id), |o| tree.get(o).is_some_and(|n| !n.scripts.is_empty()));
            if let Some(t) = saved {
                st.tree.objects[id].transform = t;
            }
            // COLLIDING(a child collider): what that one part touches.
            let mut v: Vec<ObjectId> = now.iter().filter(|(x, part, _)| *x == id || *part == id).map(|(_, _, y)| *y).collect();
            v.sort();
            v.dedup();
            Ok(ids(v))
        }
        "MOVE" => {
            let id = target(st, a.first())?;
            let d = glam::Vec3::new(num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32, num_arg(a, 3, 0.0) as f32);
            st.area_cache.get_mut().moved(id);
            let g = st.physics.move_object(&mut st.tree, id, d).map_err(jlb::value::fault)?;
            Ok(Value::Bool(g))
        }
        "IMPULSE" => {
            let id = target(st, a.first())?;
            let v = glam::Vec3::new(num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32, num_arg(a, 3, 0.0) as f32);
            st.physics.impulse(&st.tree, id, v);
            Ok(Value::Null)
        }
        "RAYCAST" | "RAYCAST_3D" => {
            let three = name == "RAYCAST_3D";
            let n = |i| num_arg(a, i, 0.0) as f32;
            let (len_i, ign_i) = if three { (6, 7) } else { (4, 5) };
            let max = num_arg(a, len_i, if three { 1000.0 } else { 100000.0 }) as f32;
            let ignore = match a.get(ign_i) {
                None | Some(Value::Null) => None,
                v => Some(target(st, v)?),
            };
            // Before the first physics step (in on_create) the bodies are only just being made.
            if !st.physics.stepped && st.physics.early_wanted(st.tree.rev) {
                crate::world::tile_statics(st);
                st.physics.look_early(&st.tree);
            }
            let physics = st.physics.seen();
            let mask = match a.get(ign_i + 1) {
                Some(Value::Text(t)) => physics.layers.bits(t, u32::MAX),
                _ => u32::MAX,
            };
            let hit = if three {
                physics.raycast_3d(glam::Vec3::new(n(0), n(1), n(2)), glam::Vec3::new(n(3), n(4), n(5)), max, ignore, mask)
            } else {
                physics.raycast_2d(glam::Vec2::new(n(0), n(1)), glam::Vec2::new(n(2), n(3)), max, ignore, mask)
            };
            // Asked for: Collider2Ds / Collider3Ds too, whichever is nearer.
            let hit = if truthy(a.get(ign_i + 2), false) {
                let (from, dir) = if three { (glam::Vec3::new(n(0), n(1), n(2)), glam::Vec3::new(n(3), n(4), n(5))) } else { (glam::Vec3::new(n(0), n(1), 0.0), glam::Vec3::new(n(2), n(3), 0.0)) };
                let mask = match a.get(ign_i + 1) {
                    Some(Value::Text(t)) => st.physics.layers.bits(t, u32::MAX),
                    _ => u32::MAX,
                };
                let area = crate::world::raycast_colliders(st, from, dir, max, ignore, mask, three);
                match (hit, area) {
                    (Some(h), Some(a)) => Some(if a.distance < h.distance { a } else { h }),
                    (h, a) => h.or(a),
                }
            } else {
                hit
            };
            Ok(match hit {
                None => Value::Null,
                Some(h) => jlb::embed::named_table(vec![
                    ("object", id_value(h.object)),
                    ("x", num(h.point.x as f64)),
                    ("y", num(h.point.y as f64)),
                    ("z", num(h.point.z as f64)),
                    ("nx", num(h.normal.x as f64)),
                    ("ny", num(h.normal.y as f64)),
                    ("nz", num(h.normal.z as f64)),
                    ("distance", num(h.distance as f64)),
                ]),
            })
        }
        "HEIGHT_AT" => {
            let id = target(st, a.first())?;
            let n = &st.tree.objects[id];
            let detail = n.num("terrain_detail", 128.0).clamp(1.0, 1024.0) as u32;
            let t = gex_assets::terrain::cached(&st.vfs, n.text("heightmap"), detail).map_err(|e| jlb::value::fault(format!("HEIGHT_AT: {}", e)))?;
            let m = st.tree.global_matrix(id);
            // Into the ground's own space, then the height there back out to the world.
            let p = m.inverse().transform_point3(glam::Vec3::new(num_arg(a, 1, 0.0) as f32, 0.0, num_arg(a, 2, 0.0) as f32));
            if p.x.abs() > 0.5 || p.z.abs() > 0.5 {
                return Ok(Value::Null);
            }
            Ok(num(m.transform_point3(glam::Vec3::new(p.x, t.height_at(p.x, p.z), p.z)).y as f64))
        }
        "DISTANCE" => {
            let x = target(st, a.first())?;
            let y = target(st, a.get(1))?;
            let p = |i| st.tree.pivot(i);
            Ok(num(p(x).distance(p(y)) as f64))
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
