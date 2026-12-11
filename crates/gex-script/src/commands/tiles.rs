//! Engine commands: tiles. Reading and changing TileMap2D tiles, and finding paths through them. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "TILE" | "SET_TILE" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind != gex_core::ObjectKind::TileMap2D {
                return err(format!("{} isn't a TileMap2D", st.tree.objects[id].name));
            }
            let (c, r) = (num_arg(&a, 1, 0.0).floor() as i32, num_arg(&a, 2, 0.0).floor() as i32);
            let mut grid = gex_core::tiles::parse(st.tree.objects[id].text("tiles"));
            if name == "TILE" {
                return Ok(num(gex_core::tiles::get(&grid, c, r) as f64));
            }
            gex_core::tiles::set(&mut grid, c, r, num_arg(&a, 3, -1.0) as i32);
            st.tree.objects[id].props.insert("tiles".into(), gex_core::Variant::Text(gex_core::tiles::to_text(&grid)));
            Ok(Value::Null)
        }
        "TILE_AT" => {
            let id = target(st, a.first())?;
            let n = &st.tree.objects[id];
            let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
            let local = st.tree.content_matrix(id).inverse().transform_point3(glam::Vec3::new(num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32, 0.0));
            Ok(jlb::embed::named_table(vec![("col", num((local.x / tw).floor() as f64)), ("row", num((local.y / th).floor() as f64))]))
        }
        "FIND_PATH" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind != gex_core::ObjectKind::TileMap2D {
                return err("FIND_PATH needs a TileMap2D to walk through");
            }
            let n = |i| num_arg(&a, i, 0.0) as f32;
            let p = crate::extras::find_path(&st.tree, id, glam::Vec2::new(n(1), n(2)), glam::Vec2::new(n(3), n(4)));
            Ok(crate::extras::path_value(p))
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
