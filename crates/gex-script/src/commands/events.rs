//! Engine commands: events and timers. Calling events on other objects, doing things later, sliding values over time. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "SEND" => {
            let id = target(st, a.first())?;
            let ev = text_arg(name, &a, 1)?;
            st.queue.push_back(Pending::Event { target: Some(id), handler: format!("on_{}", ev), args: a[2..].to_vec() });
            Ok(Value::Null)
        }
        "EMIT" | "BROADCAST" => {
            let ev = text_arg(name, &a, 0)?;
            st.queue.push_back(Pending::Event { target: None, handler: format!("on_{}", ev), args: a[1..].to_vec() });
            Ok(Value::Null)
        }
        "TIMER" => {
            let object = target(st, None)?;
            let n = text_arg(name, &a, 0)?;
            let secs = num_arg(&a, 1, 1.0);
            let repeat = a.get(2).is_some_and(|v| jlb::ops::truth(v).unwrap_or(false));
            st.timers.retain(|t| !(t.object == object && t.name == n));
            st.timers.push(Timer { object, name: n, left: secs, every: repeat.then_some(secs) });
            Ok(Value::Null)
        }
        "TIMER_STOP" => {
            let object = target(st, None)?;
            let n = text_arg(name, &a, 0)?;
            st.timers.retain(|t| !(t.object == object && t.name == n));
            Ok(Value::Null)
        }
        "TWEEN" => {
            let id = target(st, a.first())?;
            let prop = text_arg(name, &a, 1)?;
            let Some(from) = crate::tween::read(&st.tree, id, &prop) else {
                return err(format!("{} has no number or color property {:?} to tween", st.tree.objects[id].name, prop));
            };
            let to = match (from, a.get(2)) {
                (crate::tween::Val::Color(_), Some(v)) => crate::tween::Val::Color(color_arg(Some(v))),
                (_, Some(v)) => match as_f64(v) {
                    Some(x) => crate::tween::Val::Num(x),
                    None => return err("TWEEN needs a number to go to"),
                },
                _ => return err("TWEEN needs a value to go to"),
            };
            let ease = match a.get(4) {
                Some(Value::Null) | None => "out".to_string(),
                Some(_) => text_arg(name, &a, 4)?,
            };
            if !crate::tween::EASES.contains(&ease.as_str()) {
                return err(format!("no ease called {:?}; try {}", ease, crate::tween::EASES.join(", ")));
            }
            st.tweens.retain(|t| !(t.object == id && t.prop == prop));
            st.tweens.push(crate::tween::Tween { object: id, prop, from, to, time: 0.0, length: num_arg(&a, 3, 0.5).max(0.0), ease });
            Ok(Value::Null)
        }
        "TWEEN_STOP" => {
            let id = target(st, a.first())?;
            let prop = match a.get(1) {
                Some(Value::Null) | None => None,
                Some(_) => Some(text_arg(name, &a, 1)?),
            };
            st.tweens.retain(|t| !(t.object == id && prop.as_ref().is_none_or(|p| *p == t.prop)));
            Ok(Value::Null)
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
