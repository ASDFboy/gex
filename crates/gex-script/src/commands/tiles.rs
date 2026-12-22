//! Engine commands: tiles. Reading and changing TileMap2D tiles, and finding paths through them. (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &[Value]) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "TILE" | "SET_TILE" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind != gex_core::ObjectKind::TileMap2D {
                return err(format!("{} isn't a TileMap2D", st.tree.objects[id].name));
            }
            let (c, r) = (num_arg(a, 1, 0.0).floor() as i32, num_arg(a, 2, 0.0).floor() as i32);
            let mut grid = gex_core::tiles::parse(st.tree.objects[id].text("tiles"));
            if name == "TILE" {
                return Ok(num(grid.get(c, r) as f64));
            }
            grid.set(c, r, num_arg(a, 3, -1.0) as i32);
            st.tree.objects[id].props.insert("tiles".into(), gex_core::Variant::Text(grid.to_text()));
            Ok(Value::Null)
        }
        "TERRAIN" | "SET_TERRAIN" => {
            let id = target(st, a.first())?;
            let n = &st.tree.objects[id];
            if n.kind != gex_core::ObjectKind::TileMap2D {
                return err(format!("{} isn't a TileMap2D", n.name));
            }
            let types = gex_core::autotile::Terrains::of_object(n);
            if types.0.is_empty() {
                return err(format!("{} has no autotile types: set its autotile to simple or complex and make them under Tiles in Properties", n.name));
            }
            let (c, r) = (num_arg(a, 1, 0.0).floor() as i32, num_arg(a, 2, 0.0).floor() as i32);
            let mut grid = gex_core::tiles::parse(n.text("tiles"));
            if name == "TERRAIN" {
                return Ok(types.kinds().get(&grid.get(c, r)).map_or(Value::Null, |k| Value::text(&types.0[*k].name)));
            }
            let tile = match a.get(3) {
                None | Some(Value::Null) => -1,
                Some(_) => {
                    let want = text_arg(name, a, 3)?;
                    let Some(t) = types.find(&want).map(|i| &types.0[i]) else {
                        let names = types.0.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
                        return err(format!("{} has no autotile type called \"{}\" (it has {})", n.name, want, names));
                    };
                    match t.icon() {
                        Some(i) => i,
                        None => return err(format!("the autotile type {} has no tiles yet", t.name)),
                    }
                }
            };
            grid.set(c, r, tile);
            types.changed(&mut grid, &[(c, r)], None);
            st.tree.objects[id].props.insert("tiles".into(), gex_core::Variant::Text(grid.to_text()));
            Ok(Value::Null)
        }
        "TILE_AT" => {
            let id = target(st, a.first())?;
            let n = &st.tree.objects[id];
            let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
            let local = st.tree.content_matrix(id).inverse().transform_point3(glam::Vec3::new(num_arg(a, 1, 0.0) as f32, num_arg(a, 2, 0.0) as f32, 0.0));
            Ok(jlb::embed::named_table(vec![("col", num((local.x / tw).floor() as f64)), ("row", num((local.y / th).floor() as f64))]))
        }
        "FIND_PATH" => {
            let id = target(st, a.first())?;
            if st.tree.objects[id].kind != gex_core::ObjectKind::TileMap2D {
                return err("FIND_PATH needs a TileMap2D to walk through");
            }
            let n = |i| num_arg(a, i, 0.0) as f32;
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
