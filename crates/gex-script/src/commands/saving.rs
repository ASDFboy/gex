//! Engine commands: saving and remembering. Keeping values between blueprints, and on disk between runs. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "HAS_GLOBAL" => {
            let n = text_arg(name, &a, 0)?;
            Ok(Value::Bool(_it.shared.contains_key(n.trim_start_matches("GLOBAL."))))
        }
        "GLOBAL_OR" => {
            let n = text_arg(name, &a, 0)?;
            Ok(_it.shared.get(n.trim_start_matches("GLOBAL.")).map(|s| s.borrow().clone()).unwrap_or_else(|| a.get(1).cloned().unwrap_or(Value::Null)))
        }
        "READ_FILE" => {
            let f = text_arg(name, &a, 0)?;
            Ok(st.vfs.read(&f).ok().map(|b| Value::text(&String::from_utf8_lossy(&b))).unwrap_or(Value::Null))
        }
        "READ_JSON" => {
            let f = text_arg(name, &a, 0)?;
            let Ok(b) = st.vfs.read(&f) else { return Ok(Value::Null) };
            match serde_json::from_slice::<serde_json::Value>(&b) {
                Ok(j) => Ok(crate::extras::plain_json(&j)),
                Err(e) => err(format!("{} isn't readable JSON: {}", f, e)),
            }
        }
        "SAVE_DATA" => {
            let key = text_arg(name, &a, 0)?;
            crate::extras::save(&st.project.config.name, &key, a.get(1).unwrap_or(&Value::Null)).map_err(jlb::value::fault)?;
            Ok(Value::Null)
        }
        "LOAD_DATA" => crate::extras::load(&st.project.config.name, &text_arg(name, &a, 0)?).map_err(jlb::value::fault),
        "DELETE_DATA" => {
            crate::extras::delete(&st.project.config.name, &text_arg(name, &a, 0)?).map_err(jlb::value::fault)?;
            Ok(Value::Null)
        }
        "REMEMBER" => {
            let key = text_arg(name, &a, 0)?;
            let v = crate::extras::to_json(a.get(1).unwrap_or(&Value::Null), 0).map_err(jlb::value::fault)?;
            st.shared.insert(key, v);
            Ok(Value::Null)
        }
        "RECALL" => Ok(st.shared.get(&text_arg(name, &a, 0)?).map(crate::extras::from_json).unwrap_or(Value::Null)),
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
