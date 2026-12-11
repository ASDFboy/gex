//! Engine commands: settings. Changing project display, graphics, physics and input settings while the game runs. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "SET_GRAPHICS" | "SET_PHYSICS" | "SET_DISPLAY" => {
            let key = text_arg(name, &a, 0)?;
            let v = a.get(1).cloned().unwrap_or(Value::Null);
            let what = &name[4..];
            let c = &mut st.project.config;
            let like = match what {
                "GRAPHICS" => c.graphics.get(&key),
                "DISPLAY" => c.display.get(&key),
                _ => st.physics.settings.get(&key),
            };
            let Some(like) = like else { return err(format!("there's no {} setting called {}", what.to_lowercase(), key)) };
            let Some(var) = to_variant(&v, Some(&like)) else { return err(format!("{} can't take a {}", key, v.type_name())) };
            let r = match what {
                "GRAPHICS" => c.graphics.set(&key, &var),
                "DISPLAY" => c.display.set(&key, &var),
                _ => st.physics.settings.set(&key, &var),
            };
            r.or_else(err)?;
            Ok(Value::Null)
        }
        "GRAPHICS" | "PHYSICS" | "DISPLAY" => {
            use gex_core::settings::{Display, Graphics, PhysicsSettings};
            let c = &st.project.config;
            let all: Vec<(&str, gex_core::Variant)> = match name {
                "GRAPHICS" => Graphics::FIELDS.iter().filter_map(|f| c.graphics.get(f.name).map(|v| (f.name, v))).collect(),
                "DISPLAY" => Display::FIELDS.iter().filter_map(|f| c.display.get(f.name).map(|v| (f.name, v))).collect(),
                _ => PhysicsSettings::FIELDS.iter().filter_map(|f| st.physics.settings.get(f.name).map(|v| (f.name, v))).collect(),
            };
            match a.first() {
                None | Some(Value::Null) => Ok(jlb::embed::named_table(all.iter().map(|(k, v)| (*k, to_value(v))).collect())),
                Some(_) => {
                    let key = text_arg(name, &a, 0)?;
                    match all.iter().find(|(k, _)| *k == key) {
                        Some((_, v)) => Ok(to_value(v)),
                        None => err(format!("there's no setting called {}", key)),
                    }
                }
            }
        }
        "SAVE_DISPLAY" => {
            let keep = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
            // Only a built game keeps them: in the editor, Project settings stay in charge.
            if !crate::world::STANDALONE.load(std::sync::atomic::Ordering::Relaxed) {
                st.log(crate::LogKind::Info, "SAVE_DISPLAY: display settings are only kept by the built game (Build or an export), not when playing in the editor");
                return Ok(Value::Null);
            }
            let c = &st.project.config;
            crate::extras::save_display(&c.name, keep.then_some(&c.display)).or_else(err)?;
            Ok(Value::Null)
        }
        "SET_ACTION" => {
            let action = text_arg(name, &a, 0)?.trim().to_lowercase().replace(' ', "_");
            let keys: Vec<String> = match a.get(1) {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Text(t)) => t.split([',', ' ']).map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect(),
                Some(Value::Table(rc, _)) => rc.items.iter().filter_map(|k| match &*k.borrow() {
                    Value::Text(t) => Some(t.trim().to_lowercase()),
                    _ => None,
                }).filter(|k| !k.is_empty()).collect(),
                Some(o) => return err(format!("SET_ACTION needs keys as a list or a text, not a {}", o.type_name())),
            };
            if keys.is_empty() {
                st.input.actions.remove(&action);
            } else {
                st.input.actions.insert(action, keys);
            }
            Ok(Value::Null)
        }
        "ACTION" => {
            let keys = |ks: &Vec<String>| jlb::embed::list_table(ks.iter().map(|k| Value::Text(k.as_str().into())).collect());
            match a.first() {
                None | Some(Value::Null) => Ok(jlb::embed::named_table(st.input.actions.iter().map(|(k, v)| (k.as_str(), keys(v))).collect())),
                Some(_) => {
                    let action = text_arg(name, &a, 0)?.to_lowercase();
                    Ok(st.input.actions.get(&action).map(keys).unwrap_or(Value::Null))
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
