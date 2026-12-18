//! Engine commands: input. Keys, mouse, gamepad. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "POINT_ON" => {
            let id = target(st, a.first())?;
            let p = glam::Vec2::new(num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32);
            Ok(Value::Bool(crate::hit::point_on(st, id, p, truthy(a.get(3), false))))
        }
        "MOUSE_WHEEL" => Ok(num(st.wheel as f64)),
        "MOUSE_WHEEL_X" => Ok(num(st.wheel_x as f64)),
        // Every key, pad button and mouse button held / pressed this frame, by name.
        "KEYS_DOWN" => Ok(jlb::embed::list_table(st.input.held().iter().map(|k| Value::text(k)).collect())),
        "KEYS_PRESSED" => Ok(jlb::embed::list_table(st.input.just_pressed().iter().map(|k| Value::text(k)).collect())),
        "FOCUS" => {
            st.ui_focus = match a.first() {
                None | Some(Value::Null) => None,
                Some(_) => Some(target(st, a.first())?),
            };
            Ok(Value::Null)
        }
        "FOCUSED" => Ok(st.ui_focus.filter(|f| st.tree.contains(*f)).map(id_value).unwrap_or(Value::Null)),
        // Every finger on a touch screen: [{id, x, y}...], in the world like MOUSE_X/Y.
        "TOUCHES" => Ok(jlb::embed::list_table(st.touches.iter().map(|(id, p)| jlb::embed::named_table(vec![("id", num(*id as f64)), ("x", num(p[0] as f64)), ("y", num(p[1] as f64))])).collect())),
        "MOUSE_LOCK" => {
            st.mouse_locked = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
            Ok(Value::Null)
        }
        "MOUSE_DX" => Ok(num(st.mouse_delta[0] as f64)),
        "MOUSE_DY" => Ok(num(st.mouse_delta[1] as f64)),
        "AXIS" => {
            let k = text_arg(name, a, 0)?.to_ascii_lowercase();
            // Two keys: -1 while the first is held, 1 for the second, 0 for both or neither.
            if a.len() >= 2 {
                let k2 = text_arg(name, a, 1)?.to_ascii_lowercase();
                return Ok(num(st.input.key_down(&k2) as i32 as f64 - st.input.key_down(&k) as i32 as f64));
            }
            Ok(num(st.axes.get(&k).copied().unwrap_or(0.0) as f64))
        }
        "KEY_DOWN" => Ok(Value::Bool(st.input.key_down(&text_arg(name, a, 0)?.to_lowercase()))),
        "KEY_PRESSED" => Ok(Value::Bool(st.input.key_pressed(&text_arg(name, a, 0)?.to_lowercase()))),
        "KEY_RELEASED" => Ok(Value::Bool(st.input.key_released(&text_arg(name, a, 0)?.to_lowercase()))),
        "MOUSE_SCREEN_X" | "MOUSE_SCREEN_Y" => {
            let p = st.screen_fix.get().inverse().transform_point3(glam::Vec3::new(st.input.mouse[0], st.input.mouse[1], 0.0));
            Ok(num(if name == "MOUSE_SCREEN_X" { p.x } else { p.y } as f64))
        }
        "SET_CURSOR" => {
            match a.first() {
                None | Some(Value::Null) => {
                    st.cursor = None;
                    st.cursor_hidden = false;
                }
                Some(Value::Text(t)) if t.is_empty() || &**t == "default" => {
                    st.cursor = None;
                    st.cursor_hidden = false;
                }
                Some(Value::Text(t)) if &**t == "hidden" || &**t == "none" => {
                    st.cursor = None;
                    st.cursor_hidden = true;
                }
                Some(Value::Text(t)) => {
                    let vfs = &st.vfs;
                    let [w, h] = st.images.size(vfs, t).ok_or_else(|| jlb::value::fault(format!("SET_CURSOR: can't read the picture {}", t)))?;
                    let (px, py) = (num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32);
                    st.cursor = Some((t.to_string(), [w as f32, h as f32], [px / w.max(1) as f32, py / h.max(1) as f32]));
                    st.cursor_hidden = false;
                }
                Some(o) => return err(format!("SET_CURSOR takes a picture, \"hidden\" or NULL, not a {}", o.type_name())),
            }
            Ok(Value::Null)
        }
        "MOUSE_X" => Ok(num(st.input.mouse[0] as f64)),
        "MOUSE_Y" => Ok(num(st.input.mouse[1] as f64)),
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
