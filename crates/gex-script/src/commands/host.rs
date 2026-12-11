//! SPAWN, playing a Sound object, and keeping the self table right around engine calls.

use super::*;

/// Starts a Sound object's stream (restarting it if it's playing).
pub fn play_object(st: &mut WorldState, id: ObjectId) -> Result<(), String> {
    let n = &st.tree.objects[id];
    if n.kind != gex_core::ObjectKind::Sound {
        return Err(format!("{} isn't a Sound object", n.name));
    }
    let file = n.text("stream").to_string();
    if file.is_empty() {
        return Err(format!("the Sound object {} has no stream file", n.name));
    }
    let (vol, pitch, looped) = (n.num("volume", 1.0) as f32, n.num("pitch", 1.0) as f32, n.prop("loop").is_some_and(|v| v.as_bool()));
    if let Some(old) = st.audio.by_object.remove(&id) {
        st.audio.stop(old);
    }
    let echo = n.num("echo", 0.0) as f32;
    let fx = crate::audio::SoundFx { pan: n.num("pan", 0.0) as f32, echo: (echo > 0.0).then_some((n.num("echo_delay", 0.15) as f32, echo)) };
    let r = st.audio.play_fx(&st.vfs, &file, vol, pitch, looped, fx);
    let s = r?;
    if s != 0 {
        st.audio.by_object.insert(id, s);
    }
    Ok(())
}

impl EngineHost {
    /// SPAWN: the blueprint is placed, its scripts attached and on_create run (its starting
    /// values given first) before SPAWN gives back the new object's id, so the next line can
    /// use what on_create set up. The scripts join the game's own list at the next
    /// Pending::Adopt (before anything on_create asked for).
    pub(super) fn spawn(&mut self, it: &mut Interp, a: &[Value]) -> R<Value> {
        let rc = self.st.clone();
        let (a, vars) = spawn_vars(a);
        let a = &a[..];
        let (root, ids, before_cur) = {
            let mut st = rc.borrow_mut();
            let st = &mut *st;
            let before_cur = st.current;
            if let Some(tag) = it.running_tag() {
                st.current = Some(crate::world::tag_object(tag));
            }
            let res = text_arg("SPAWN", a, 0)?;
            let parent = match a.get(4) {
                None | Some(Value::Null) => st.tree.root,
                v => Some(target(st, v)?),
            };
            let project = st.project.clone();
            let id = blueprint::instance(&mut st.tree, parent, &res, &|p: &str| project.read_text(p)).map_err(|e| jlb::value::fault(e.0))?;
            let t = &mut st.tree.objects[id].transform;
            t.position.x = num_arg(a, 1, t.position.x as f64) as f32;
            t.position.y = num_arg(a, 2, t.position.y as f64) as f32;
            t.position.z = num_arg(a, 3, t.position.z as f64) as f32;
            let mut ids = Vec::new();
            st.tree.walk_from(id, &mut ids);
            st.queue.push_back(Pending::Adopt(id));
            (id, ids, before_cur)
        };
        // Scripts called from here reach the engine through a host of their own (this one
        // is out of the interpreter while it runs a command).
        let tag = it.event_tag;
        it.host = Some(Box::new(EngineHost { st: rc.clone() }));
        let mut made: Vec<(ObjectId, Vec<crate::world::ScriptInst>)> = Vec::new();
        for id in &ids {
            let scripts = rc.borrow().tree.get(*id).map(|n| n.scripts.clone()).unwrap_or_default();
            let list: Vec<_> = scripts.iter().filter_map(|res| crate::world::load_script(&rc, it, *id, res)).collect();
            made.push((*id, list));
        }
        // The starting values: a script's own variable of that name, or else a property.
        for (k, v) in vars {
            let mut found = false;
            for s in &made[0].1 {
                if Interp::env_get(&s.env, &k).is_some_and(|old| !old.is_func()) {
                    Interp::env_set(&s.env, &k, v.clone());
                    found = true;
                }
            }
            if !found {
                let mut st = rc.borrow_mut();
                if let Err(f) = set_prop(&mut st, root, &k, &v) {
                    let msg = match f { jlb::Fault::Error(e) | jlb::Fault::TaskError(e) => e.msg.clone(), _ => String::new() };
                    st.log(crate::LogKind::Error, format!("SPAWN's {}: {}", k, msg));
                }
            }
        }
        for (id, list) in &mut made {
            for s in list.iter_mut() {
                if !s.handlers.contains("on_create") || !rc.borrow().tree.contains(*id) {
                    continue;
                }
                let Some(f) = Interp::env_get(&s.env, "on_create").filter(|f| f.is_func()) else { continue };
                let (me, before) = crate::world::self_table(&rc, *id);
                Interp::env_set(&s.env, "self", me);
                rc.borrow_mut().current = Some(*id);
                it.event_tag = crate::world::object_tag(*id);
                let r = it.call_value(&f, vec![]);
                read_self_back_checked(&rc, *id, &s.env, &before);
                if let Err(f) = r {
                    crate::world::report(&rc, &f, &s.res);
                    if !matches!(f, jlb::Fault::End) {
                        s.dead = true;
                    }
                }
            }
        }
        it.host = None;
        it.event_tag = tag;
        let mut st = rc.borrow_mut();
        st.current = before_cur;
        st.adopt.extend(made);
        Ok(id_value(root))
    }
}

/// Puts the running script's `self` position, turn and size on its object for a moment (they
/// reach the object when the event ends), giving back what the object had.
pub(super) fn live_transform(it: &Interp, st: &mut WorldState, id: ObjectId) -> Option<gex_core::Transform> {
    let slot = it.lookup("self")?;
    let v = slot.borrow();
    let Value::Table(t, _) = &*v else { return None };
    let n = st.tree.get_mut(id)?;
    let old = n.transform;
    for k in ["x", "y", "z", "rotation", "rotation_x", "rotation_y", "scale_x", "scale_y", "scale_z", "origin_x", "origin_y", "origin_z", "origin_rotation"] {
        if let Some(s) = t.named.get(k) {
            if let Value::Num(f) = &*s.borrow() {
                crate::world::apply_prop(n, k, gex_core::Variant::Num(f.to_f64()));
            }
        }
    }
    Some(old)
}

pub(super) fn read_self_back_checked(rc: &Rc<RefCell<WorldState>>, id: ObjectId, env: &jlb::Env, before: &crate::world::SelfSnap) {
    if rc.borrow().tree.contains(id) {
        crate::world::read_self_back(rc, id, env, before);
    }
}
