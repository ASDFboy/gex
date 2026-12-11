//! Engine commands: objects. Finding objects, reading and changing their properties, making and removing them. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "OBJECT" => {
            let p = text_arg(name, &a, 0)?;
            Ok(find(st, &p).map(id_value).unwrap_or(Value::Null))
        }
        "GET" => {
            let id = target(st, a.first())?;
            Ok(get_prop(st, id, &text_arg(name, &a, 1)?))
        }
        "SET" => {
            let id = target(st, a.first())?;
            let k = text_arg(name, &a, 1)?;
            set_prop(st, id, &k, a.get(2).unwrap_or(&Value::Null))?;
            Ok(Value::Null)
        }
        "OBJECTS" => Ok(ids(st.tree.in_group(&text_arg(name, &a, 0)?))),
        "CHILDREN" => {
            let id = target(st, a.first())?;
            Ok(ids(st.tree.objects[id].children.clone()))
        }
        "PARENT" => {
            let id = target(st, a.first())?;
            Ok(st.tree.objects[id].parent.map(id_value).unwrap_or(Value::Null))
        }
        "NAME_OF" => {
            let id = target(st, a.first())?;
            Ok(Value::text(&st.tree.objects[id].name))
        }
        "PATH_OF" => {
            let id = target(st, a.first())?;
            Ok(Value::text(&st.tree.path_of(id)))
        }
        "DESTROY" => {
            let id = target(st, a.first())?;
            st.queue.push_back(Pending::Destroy(id));
            Ok(Value::Null)
        }
        "OBJECTS_AT" => {
            let p = glam::Vec2::new(num_arg(&a, 0, 0.0) as f32, num_arg(&a, 1, 0.0) as f32);
            let ids = crate::hit::objects_at(st, p, truthy(a.get(2), false));
            Ok(jlb::embed::list_table(ids.into_iter().map(id_value).collect()))
        }
        "OBJECTS_IN" => {
            let (x, y, w, h) = (num_arg(&a, 0, 0.0) as f32, num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32, num_arg(&a, 3, 0.0) as f32);
            let (lo, hi) = (glam::Vec2::new(x.min(x + w), y.min(y + h)), glam::Vec2::new(x.max(x + w), y.max(y + h)));
            let ids = crate::hit::objects_in(st, lo, hi);
            Ok(jlb::embed::list_table(ids.into_iter().map(id_value).collect()))
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
