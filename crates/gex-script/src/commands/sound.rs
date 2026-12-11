//! Engine commands: sound. Sound effects, Sound objects and music. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "PLAY_SOUND" => {
            let f = text_arg(name, a, 0)?;
            let echo = num_arg(a, 4, 0.0) as f32;
            let fx = crate::audio::SoundFx { pan: num_arg(a, 3, 0.0) as f32, echo: (echo > 0.0).then_some((0.18, echo)) };
            let r = st.audio.play_fx(&st.vfs, &f, num_arg(a, 1, 1.0) as f32, num_arg(a, 2, 1.0) as f32, false, fx);
            Ok(num(r.map_err(jlb::value::fault)? as f64))
        }
        "SFX" => {
            let what = text_arg(name, a, 0)?;
            let seed = match a.get(1) {
                Some(v) if !matches!(v, Value::Null) => as_f64(v).unwrap_or(0.0) as u64,
                _ => next_sfx_seed(),
            };
            let key = if gex_core::sfx::is_sfx(&what) {
                // A made sound, a little different each time (unless a seed is given).
                let text = st.vfs.read(&what).ok().and_then(|b| String::from_utf8(b).ok()).ok_or_else(|| jlb::value::fault(format!("SFX: can't read {}", what)))?;
                let p = gex_core::sfx::parse(&text).map_err(|e| jlb::value::fault(format!("SFX: {}: {}", what, e)))?.mutate(seed, 0.03);
                let id = st.audio.play_bytes(p.wav(), num_arg(a, 2, 1.0) as f32, num_arg(a, 3, 1.0) as f32).map_err(jlb::value::fault)?;
                return Ok(num(id as f64));
            } else {
                let kind = what.to_ascii_lowercase();
                if gex_core::sfx::make(&kind, 0).is_none() {
                    return err(format!("SFX: {} isn't a kind of sound (coin, laser, explosion, powerup, hurt, jump, blip, random) or a .sfx file", what));
                }
                format!("sfx:{}:{}", kind, seed)
            };
            let r = st.audio.play_fx(&st.vfs, &key, num_arg(a, 2, 1.0) as f32, num_arg(a, 3, 1.0) as f32, false, Default::default());
            Ok(num(r.map_err(jlb::value::fault)? as f64))
        }
        "STOP_SOUND" => {
            match a.first() {
                None | Some(Value::Null) => st.audio.stop_all(),
                Some(v) => st.audio.stop(as_f64(v).unwrap_or(0.0) as u64),
            }
            Ok(Value::Null)
        }
        "PLAY" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind == gex_core::ObjectKind::Timer {
                let n = &mut st.tree.objects[id];
                let wait = n.num("wait_time", 1.0).max(0.001);
                n.props.insert("running".into(), Variant::Bool(true));
                n.props.insert("time_left".into(), Variant::Num(wait));
                return Ok(Value::Null);
            }
            play_object(st, id).map_err(jlb::value::fault)?;
            Ok(Value::Null)
        }
        "STOP" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind == gex_core::ObjectKind::Timer {
                let n = &mut st.tree.objects[id];
                n.props.insert("running".into(), Variant::Bool(false));
                n.props.insert("time_left".into(), Variant::Num(0.0));
                return Ok(Value::Null);
            }
            if let Some(s) = st.audio.by_object.remove(&id) {
                st.audio.stop(s);
            }
            Ok(Value::Null)
        }
        "MUSIC" => {
            let f = text_arg(name, a, 0)?;
            let r = st.audio.music(&st.vfs, &f, num_arg(a, 1, 1.0) as f32);
            Ok(num(r.map_err(jlb::value::fault)? as f64))
        }
        "VOLUME" => {
            match a.first() {
                None | Some(Value::Null) => return Ok(num(st.audio.master as f64)),
                Some(_) => st.audio.set_master(num_arg(a, 0, 1.0).clamp(0.0, 4.0) as f32),
            }
            Ok(Value::Null)
        }
        "SOUND_VOLUME" => {
            // A sound from PLAY_SOUND, SFX or MUSIC by its id, or "music".
            let id = match a.first() {
                Some(Value::Text(t)) if t.eq_ignore_ascii_case("music") => st.audio.music_id(),
                Some(v) => as_f64(v).unwrap_or(0.0) as u64,
                None => return err("SOUND_VOLUME: which sound? SOUND_VOLUME(id, volume)"),
            };
            match a.get(1) {
                None | Some(Value::Null) => Ok(st.audio.volume_of(id).map(|v| num(v as f64)).unwrap_or(Value::Null)),
                Some(_) => {
                    st.audio.set_volume(id, num_arg(a, 1, 1.0).clamp(0.0, 4.0) as f32);
                    Ok(Value::Null)
                }
            }
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
