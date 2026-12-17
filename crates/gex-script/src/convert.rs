//! Moving values between object properties (Variant) and .jlb values.

use gex_core::{ObjectId, Variant};
use jlb::embed::{as_f64, list_table, named_table, num, table_get};
use jlb::Value;
use slotmap::{Key, KeyData};

/// Object handles are plain numbers in .jlb.
pub fn id_value(id: ObjectId) -> Value {
    num(id.data().as_ffi() as f64)
}

pub fn value_id(v: &Value) -> Option<ObjectId> {
    let n = as_f64(v)?;
    if n < 0.0 || n.fract() != 0.0 {
        return None;
    }
    Some(ObjectId::from(KeyData::from_ffi(n as u64)))
}

/// A number kept as a plain float (a property, a save) back as a .jlb number: one that is a
/// short decimal comes back exact, as the script wrote it (0.3 is 0.3 again, so `== 0.3`
/// holds after SET/GET or SAVE_DATA/LOAD_DATA); anything else stays approximate.
pub fn decimal_num(x: f64) -> Value {
    if x.fract() != 0.0 && x.abs() < 1e9 {
        let mut p = 1.0f64;
        for _ in 0..9 {
            p *= 10.0;
            let n = (x * p).round();
            if n.abs() < 9.0e15 && n / p == x {
                if let Ok(v) = jlb::number::Number::int(n as i64).div(&jlb::number::Number::int(p as i64)) {
                    return Value::Num(v);
                }
            }
        }
    }
    num(x)
}

pub fn to_value(v: &Variant) -> Value {
    match v {
        Variant::Null => Value::Null,
        Variant::Bool(b) => Value::Bool(*b),
        Variant::Num(n) => decimal_num(*n),
        Variant::Text(s) | Variant::Res(s) => Value::text(s),
        Variant::Color(c) => named_table(vec![("r", num(c[0] as f64)), ("g", num(c[1] as f64)), ("b", num(c[2] as f64)), ("a", num(c[3] as f64))]),
        Variant::Vec2(p) => named_table(vec![("x", decimal_num(p[0])), ("y", decimal_num(p[1]))]),
        Variant::Vec3(p) => named_table(vec![("x", decimal_num(p[0])), ("y", decimal_num(p[1])), ("z", decimal_num(p[2]))]),
        Variant::List(l) => list_table(l.iter().map(to_value).collect()),
        Variant::Table(entries) => {
            let mut t = jlb::value::Table::from_values(entries.iter().filter(|(k, _)| k.is_empty()).map(|(_, v)| to_value(v)).collect());
            for (k, v) in entries.iter().filter(|(k, _)| !k.is_empty()) {
                t.named.insert(std::rc::Rc::from(k.as_str()), jlb::value::new_slot(to_value(v)));
            }
            Value::new_table(t)
        }
    }
}

/// A .jlb table's entries: numbered ones (with no name) first, then named ones.
fn table_entries(t: &jlb::value::Table) -> Vec<(String, Variant)> {
    let mut out: Vec<(String, Variant)> = t.items.iter().filter_map(|s| to_variant(&s.borrow(), None)).map(|v| (String::new(), v)).collect();
    for (k, s) in t.named.iter() {
        if let Some(v) = to_variant(&s.borrow(), None) {
            out.push((k.to_string(), v));
        }
    }
    out
}

fn field(v: &Value, k: &str, default: f64) -> f64 {
    table_get(v, k).as_ref().and_then(as_f64).unwrap_or(default)
}

fn is_rgba(e: &[(std::rc::Rc<str>, jlb::value::Slot)]) -> bool {
    e.len() == 4 && &*e[0].0 == "r" && &*e[1].0 == "g" && &*e[2].0 == "b" && &*e[3].0 == "a"
}

/// A .jlb value as a property, shaped like `like` (the property's current value) when
/// there is one, so a color stays a color and a resource path stays a resource.
/// None for values properties can't hold (functions, tasks, ...).
pub fn to_variant(v: &Value, like: Option<&Variant>) -> Option<Variant> {
    Some(match (v, like) {
        (Value::Null, _) => Variant::Null,
        (Value::Bool(b), _) => Variant::Bool(*b),
        (Value::Num(_), _) => Variant::Num(as_f64(v)?),
        (Value::Text(s), Some(Variant::Res(_))) => Variant::Res(s.to_string()),
        // "#ff8800" or "red" into a color property.
        (Value::Text(_), Some(Variant::Color(_))) => Variant::Color(crate::commands::color_arg(Some(v))),
        // [1, 0.5, 0, 1] (no names) into a color property.
        (Value::Table(rc, _), Some(Variant::Color(_))) if rc.named.len() == 0 => Variant::Color(crate::commands::color_arg(Some(v))),
        (Value::Text(s), _) => Variant::Text(s.to_string()),
        // A color table as `self` hands it out (r, g, b, a in that order): read in place (this
        // is checked after every event of every object with a color property).
        (Value::Table(rc, _), Some(Variant::Color(c))) if is_rgba(rc.named.iter().as_slice()) => {
            let e = rc.named.iter().as_slice();
            let f = |i: usize| as_f64(&e[i].1.borrow()).unwrap_or(c[i] as f64) as f32;
            Variant::Color([f(0), f(1), f(2), f(3)])
        }
        (Value::Table(..), Some(Variant::Color(c))) => Variant::Color([
            field(v, "r", c[0] as f64) as f32,
            field(v, "g", c[1] as f64) as f32,
            field(v, "b", c[2] as f64) as f32,
            field(v, "a", c[3] as f64) as f32,
        ]),
        // [x, y] / [x, y, z] (no names) into a vector.
        (Value::Table(rc, _), Some(Variant::Vec2(_) | Variant::Vec3(_))) if rc.named.len() == 0 => {
            let n: Vec<f64> = rc.items.iter().map(|s| as_f64(&s.borrow()).unwrap_or(0.0)).collect();
            match like {
                Some(Variant::Vec2(p)) => Variant::Vec2([n.first().copied().unwrap_or(p[0]), n.get(1).copied().unwrap_or(p[1])]),
                Some(Variant::Vec3(p)) => Variant::Vec3([n.first().copied().unwrap_or(p[0]), n.get(1).copied().unwrap_or(p[1]), n.get(2).copied().unwrap_or(p[2])]),
                _ => unreachable!(),
            }
        }
        (Value::Table(..), Some(Variant::Vec2(p))) => Variant::Vec2([field(v, "x", p[0]), field(v, "y", p[1])]),
        (Value::Table(..), Some(Variant::Vec3(p))) => Variant::Vec3([field(v, "x", p[0]), field(v, "y", p[1]), field(v, "z", p[2])]),
        // A table that was one (a Data value, a table property) stays one.
        (Value::Table(rc, _), Some(Variant::Table(_))) => Variant::Table(table_entries(rc)),
        (Value::Table(rc, _), _) => {
            if rc.named.len() == 0 {
                Variant::List(rc.items.iter().filter_map(|s| to_variant(&s.borrow(), None)).collect())
            } else {
                Variant::Table(table_entries(rc))
            }
        }
        _ => return None,
    })
}
