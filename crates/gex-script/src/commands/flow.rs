//! Engine commands: time and game flow. Time, switching blueprints, pausing, the window, the camera. (Guide text: command_guide.rs.)

use gex_core::disk::PathExt as _;
use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "DELTA_TIME" => Ok(num(st.dt)),
        "GAME_TIME" => Ok(num(st.time)),
        "DATE" => {
            let secs = gex_core::time::system_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            let d = utc_date(secs);
            Ok(jlb::embed::named_table(vec![
                ("year", num(d[0] as f64)),
                ("month", num(d[1] as f64)),
                ("day", num(d[2] as f64)),
                ("hour", num(d[3] as f64)),
                ("minute", num(d[4] as f64)),
                ("second", num(d[5] as f64)),
                ("weekday", num(d[6] as f64)),
                ("unix", num(secs as f64)),
            ]))
        }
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

/// Seconds since 1970 (UTC) as [year, month, day, hour, minute, second, weekday 1 = Monday]
/// (Howard Hinnant's days-from-civil, backwards).
pub(crate) fn utc_date(secs: i64) -> [i64; 7] {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    // 1970-01-01 was a Thursday (4).
    let weekday = (days + 3).rem_euclid(7) + 1;
    [year, month, day, rest / 3600, rest % 3600 / 60, rest % 60, weekday]
}

#[cfg(test)]
mod date_tests {
    #[test]
    fn utc_dates() {
        assert_eq!(super::utc_date(0), [1970, 1, 1, 0, 0, 0, 4]);
        // 2000-02-29 12:34:56 UTC, a Tuesday
        assert_eq!(super::utc_date(951_827_696), [2000, 2, 29, 12, 34, 56, 2]);
        // 2026-12-19 00:00:00 UTC, a Saturday
        assert_eq!(super::utc_date(1_797_638_400), [2026, 12, 19, 0, 0, 0, 6]);
        // before 1970
        assert_eq!(super::utc_date(-86_400), [1969, 12, 31, 0, 0, 0, 3]);
    }
}
