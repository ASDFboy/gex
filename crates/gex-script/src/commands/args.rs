//! Reading commands' inputs (objects, texts, numbers, colours, options) and getting or setting a property.

use super::*;

pub(super) fn target(st: &WorldState, v: Option<&Value>) -> R<ObjectId> {
    let cur = st.current;
    let id = match v {
        None | Some(Value::Null) => cur,
        Some(Value::Text(p)) => find(st, p),
        Some(v @ Value::Num(_)) => value_id(v),
        Some(o) => return err(format!("an object is given as an id, a path or NULL, not a {}", o.type_name())),
    };
    match id {
        Some(i) if st.tree.contains(i) => Ok(i),
        _ => err(match v {
            Some(Value::Text(p)) => format!("there's no object at {}", p),
            _ => "that object doesn't exist (was it destroyed?)".into(),
        }),
    }
}

/// An object by path from the current one; a bare name not found there is looked for in
/// the whole blueprint ("Player" finds the Player wherever it is).
pub(super) fn find(st: &WorldState, p: &str) -> Option<ObjectId> {
    st.tree.find_path(st.current, p).or_else(|| (!p.contains('/') && !p.is_empty() && p != "..").then(|| st.tree.find_named(p)).flatten())
}

pub(super) fn text_arg(name: &str, a: &[Value], i: usize) -> R<String> {
    match a.get(i) {
        Some(Value::Text(s)) => Ok(s.to_string()),
        Some(o) => err(format!("{} needs text here, not a {}", name, o.type_name())),
        None => err(format!("{} needs more inputs", name)),
    }
}

/// SPAWN's last input may be a table of starting values: [hp: 5, speed: 300].
pub(super) fn spawn_vars(a: &[Value]) -> (Vec<Value>, Vec<(String, Value)>) {
    let mut a = a.to_vec();
    let mut vars = Vec::new();
    if let Some(Value::Table(t, _)) = a.last() {
        for (k, v) in t.named.iter() {
            vars.push((k.to_string(), v.borrow().clone()));
        }
        a.pop();
    }
    (a, vars)
}

pub(super) fn num_arg(a: &[Value], i: usize, default: f64) -> f64 {
    a.get(i).and_then(as_f64).unwrap_or(default)
}

pub(super) fn ids(list: Vec<ObjectId>) -> Value {
    list_table(list.into_iter().map(id_value).collect())
}

/// An object property by name, including the transform shortcuts that `self` has.
pub(super) fn get_prop(st: &WorldState, id: ObjectId, k: &str) -> Value {
    let n = &st.tree.objects[id];
    let t = &n.transform;
    match k {
        "name" => Value::text(&n.name),
        "kind" => Value::text(n.kind.name()),
        "id" => id_value(id),
        "x" => num(t.position.x as f64),
        "y" => num(t.position.y as f64),
        "z" => num(t.position.z as f64),
        "rotation" | "rotation_z" => num(t.rotation.z as f64),
        "rotation_x" => num(t.rotation.x as f64),
        "rotation_y" => num(t.rotation.y as f64),
        "scale_x" => num(t.scale.x as f64),
        "scale_y" => num(t.scale.y as f64),
        "scale_z" => num(t.scale.z as f64),
        "origin_x" => num(t.origin.x as f64),
        "origin_y" => num(t.origin.y as f64),
        "origin_z" => num(t.origin.z as f64),
        "origin_rotation" | "origin_rotation_z" => num(t.origin_rotation.z as f64),
        "origin_rotation_x" => num(t.origin_rotation.x as f64),
        "origin_rotation_y" => num(t.origin_rotation.y as f64),
        "visible" => Value::Bool(n.visible),
        _ => n.props.get(k).map(to_value).unwrap_or(Value::Null),
    }
}

pub(crate) fn set_prop(st: &mut WorldState, id: ObjectId, k: &str, v: &Value) -> R<()> {
    st.area_cache.get_mut().moved(id);
    let n = &mut st.tree.objects[id];
    let like = n.props.get(k).cloned();
    let Some(var) = to_variant(v, like.as_ref()) else {
        return err(format!("a {} can't be stored in an object property", v.type_name()));
    };
    let f = var.as_f64().unwrap_or(0.0) as f32;
    let t = &mut n.transform;
    match k {
        "id" | "kind" => return err(format!("{} can't be changed", k)),
        "name" => n.name = display(v),
        "x" => t.position.x = f,
        "y" => t.position.y = f,
        "z" => t.position.z = f,
        "rotation" | "rotation_z" => t.rotation.z = f,
        "rotation_x" => t.rotation.x = f,
        "rotation_y" => t.rotation.y = f,
        "scale_x" => t.scale.x = f,
        "scale_y" => t.scale.y = f,
        "scale_z" => t.scale.z = f,
        "origin_x" => t.origin.x = f,
        "origin_y" => t.origin.y = f,
        "origin_z" => t.origin.z = f,
        "origin_rotation" | "origin_rotation_z" => t.origin_rotation.z = f,
        "origin_rotation_x" => t.origin_rotation.x = f,
        "origin_rotation_y" => t.origin_rotation.y = f,
        "visible" => n.visible = var.as_bool(),
        _ => {
            if let ("width" | "height" | "radius", Some(new)) = (k, var.as_f64()) {
                n.keep_origin_on_resize(k, new);
            }
            n.props.insert(k.to_string(), var);
        }
    }
    Ok(())
}

/// A color given as a table ([r:, g:, b:, a:] or [r, g, b, a], 0 to 1), as text ("#ff8800",
/// "red"...), or NULL for white.
pub(crate) fn color_arg(v: Option<&Value>) -> [f32; 4] {
    match v {
        None | Some(Value::Null) => [1.0; 4],
        Some(Value::Text(t)) => {
            let t = t.trim().to_ascii_lowercase();
            let named = match t.as_str() {
                "white" => Some([1.0, 1.0, 1.0]),
                "black" => Some([0.0, 0.0, 0.0]),
                "red" => Some([0.9, 0.2, 0.2]),
                "green" => Some([0.3, 0.8, 0.3]),
                "blue" => Some([0.25, 0.45, 0.95]),
                "yellow" => Some([0.95, 0.85, 0.2]),
                "orange" => Some([0.95, 0.55, 0.15]),
                "purple" => Some([0.6, 0.3, 0.85]),
                "gray" | "grey" => Some([0.5, 0.5, 0.5]),
                _ => None,
            };
            if let Some(c) = named {
                return [c[0], c[1], c[2], 1.0];
            }
            let h = t.trim_start_matches('#');
            let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255) as f32 / 255.0;
            let q = |i: usize| u8::from_str_radix(h.get(i..i + 1).unwrap_or("f"), 16).unwrap_or(15) as f32 / 15.0;
            if h.len() == 3 || h.len() == 4 {
                [q(0), q(1), q(2), if h.len() == 4 { q(3) } else { 1.0 }]
            } else if h.len() >= 6 {
                [p(0), p(2), p(4), if h.len() >= 8 { p(6) } else { 1.0 }]
            } else {
                [1.0; 4]
            }
        }
        Some(t @ Value::Table(rc, _)) if rc.named.len() > 0 => match to_variant(t, Some(&gex_core::Variant::Color([1.0; 4]))) {
            Some(gex_core::Variant::Color(c)) => c,
            _ => [1.0; 4],
        },
        Some(Value::Table(rc, _)) => {
            let g = |i: usize, d: f32| rc.items.get(i).and_then(|s| as_f64(&s.borrow())).map(|v| v as f32).unwrap_or(d);
            [g(0, 1.0), g(1, 1.0), g(2, 1.0), g(3, 1.0)]
        }
        Some(_) => [1.0; 4],
    }
}

pub(super) fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(v) => jlb::ops::truth(v).unwrap_or(default),
    }
}
