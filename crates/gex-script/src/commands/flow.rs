//! Engine commands: time and game flow. Time, switching blueprints, pausing, the window, the camera. (Guide text: command_guide.rs.)

use gex_core::disk::PathExt as _;
use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "DELTA_TIME" => Ok(num(st.dt)),
        "GAME_TIME" => Ok(num(st.time)),
        "CHANGE_BLUEPRINT" => {
            let blueprint = text_arg(name, a, 0)?;
            let fade = num_arg(a, 1, 0.0) as f32;
            if fade > 0.0 {
                if st.fade.as_ref().is_none_or(|f| f.to_blueprint.is_none()) {
                    let color = match a.get(2) {
                        Some(v) if !matches!(v, Value::Null) => color_arg(Some(v)),
                        _ => [0.0, 0.0, 0.0, 1.0],
                    };
                    st.fade = Some(crate::world::Fade { to_blueprint: Some(blueprint), time: 0.0, length: fade / 2.0, color });
                }
            } else {
                st.change_blueprint = Some(blueprint);
            }
            Ok(Value::Null)
        }
        "SHAKE" => {
            let s = num_arg(a, 0, 8.0).max(0.0) as f32;
            let t = num_arg(a, 1, 0.4).max(0.01) as f32;
            if s >= st.shake.0 {
                st.shake = (s, s / t);
            }
            Ok(Value::Null)
        }
        "PAUSE" => {
            st.paused = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
            Ok(Value::Null)
        }
        "PAUSED" => Ok(Value::Bool(st.paused)),
        "TIME_SCALE" => {
            if let Some(v) = a.first().and_then(as_f64) {
                st.time_scale = v.clamp(0.0, 100.0);
            }
            Ok(num(st.time_scale))
        }
        "FULLSCREEN" => {
            if let Some(v) = a.first() {
                st.project.config.display.fullscreen = !matches!(v, Value::Bool(false) | Value::Null);
            }
            Ok(Value::Bool(st.project.config.display.fullscreen))
        }
        "WINDOW_TITLE" => {
            st.window_title = Some(text_arg(name, a, 0)?);
            Ok(Value::Null)
        }
        "WINDOW_BORDERS" => {
            st.window.borders = Some(truthy(a.first(), true));
            Ok(Value::Null)
        }
        "WINDOW_ON_TOP" => {
            st.window.on_top = Some(truthy(a.first(), true));
            Ok(Value::Null)
        }
        "WINDOW_CLICK_THROUGH" => {
            st.window.click_through = Some(truthy(a.first(), true));
            Ok(Value::Null)
        }
        "WINDOW_POSITION" => {
            let n = st.window.position.map(|p| p.1 + 1).unwrap_or(0);
            st.window.position = Some(([num_arg(a, 0, 0.0) as f32, num_arg(a, 1, 0.0) as f32], n));
            Ok(Value::Null)
        }
        "WINDOW_ICON" => {
            let p = text_arg(name, a, 0)?;
            if st.project.res_to_path(&p).is_none_or(|f| !f.fs_is_file()) && !p.starts_with("gex://") {
                return err(format!("WINDOW_ICON: {} isn't a file in the project", p));
            }
            st.window.icon = Some(p);
            Ok(Value::Null)
        }
        "WINDOW_MINIMIZE" => {
            let n = st.window.minimized.map(|p| p.1 + 1).unwrap_or(0);
            st.window.minimized = Some((truthy(a.first(), true), n));
            Ok(Value::Null)
        }
        "QUIT" => {
            st.quit = true;
            Ok(Value::Null)
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
