//! Grid pathfinding over tilemaps, and save data that lasts between runs.

use std::collections::{BinaryHeap, HashMap};
use std::path::PathBuf;

use gex_core::{ObjectId, BlueprintTree};
use jlb::embed::{as_f64, list_table, named_table, num};
use jlb::Value;

/// GRID_STEPS: the steps (right, down, left, up) from `start` to every cell of `cells` ("x,y" -> what's
/// there) that can be reached through those holding one of `open` and not in `blocked`, up to `most` away.
pub fn grid_steps(cells: &jlb::value::Table, start: (i32, i32), open: &[Value], blocked: Option<&jlb::value::Table>, most: f64) -> Value {
    use std::fmt::Write;
    let is_open = |v: &Value| {
        open.iter().any(|o| match (o, v) {
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a.to_f64() == b.to_f64(),
            _ => false,
        })
    };
    let mut met = std::collections::HashSet::with_capacity_and_hasher(cells.named.len(), jlb::value::FastHash);
    met.insert(start);
    let mut key = format!("{},{}", start.0, start.1);
    let mut out = jlb::value::Table::new();
    out.named.reserve(cells.named.len() + 1);
    out.named.insert(key.as_str().into(), jlb::value::new_slot(jlb::embed::num(0.0)));
    let (mut ring, mut next) = (vec![start], Vec::new());
    let mut n = 0.0;
    while !ring.is_empty() && n < most {
        n += 1.0;
        for &(x, y) in &ring {
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let c = (x.wrapping_add(dx), y.wrapping_add(dy));
                if !met.insert(c) {
                    continue;
                }
                key.clear();
                let _ = write!(key, "{},{}", c.0, c.1);
                let there = |t: &jlb::value::Table| t.named.get(&key).is_some_and(|s| !matches!(&*s.borrow(), Value::Null));
                if cells.named.get(&key).is_some_and(|s| is_open(&s.borrow())) && !blocked.is_some_and(there) {
                    out.named.insert(key.as_str().into(), jlb::value::new_slot(jlb::embed::num(n)));
                    next.push(c);
                }
            }
        }
        std::mem::swap(&mut ring, &mut next);
        next.clear();
    }
    Value::new_table(out)
}

/// A* over a TileMap2D's grid: solid tiles block, everything else (empty cells too) is
/// walkable. Gives world-space cell centers from start to goal, or None. Diagonal steps
/// are allowed when they don't cut a corner. The search stays within the map's bounds
/// plus a margin of a few cells.
pub fn find_path(tree: &BlueprintTree, map: ObjectId, from: glam::Vec2, to: glam::Vec2) -> Option<Vec<glam::Vec2>> {
    let n = &tree.objects[map];
    let grid = gex_core::tiles::parse(n.text("tiles"));
    let only = gex_core::autotile::tile_list(n, "solid_tiles");
    let (tw, th) = (n.num("tile_width", 32.0) as f32, n.num("tile_height", 32.0) as f32);
    // (The tiles as drawn: from the map's origin point.)
    let m = tree.content_matrix(map);
    let inv = m.inverse();
    let cell = |p: glam::Vec2| {
        let l = inv.transform_point3(p.extend(0.0));
        ((l.x / tw).floor() as i32, (l.y / th).floor() as i32)
    };
    let (c0, r0, cols, rows) = grid.bounds();
    let margin = 4;
    let blocked = |c: i32, r: i32| {
        if c < c0 - margin || r < r0 - margin || c >= cols + margin || r >= rows + margin {
            return true;
        }
        let t = grid.get(c, r);
        t >= 0 && only.as_ref().is_none_or(|o| o.contains(&t))
    };
    let (start, goal) = (cell(from), cell(to));
    if blocked(goal.0, goal.1) {
        return None;
    }
    let h = |a: (i32, i32)| {
        let (dx, dy) = ((a.0 - goal.0).abs(), (a.1 - goal.1).abs());
        (dx.max(dy) * 10 + dx.min(dy) * 4) as i64
    };
    let mut open = BinaryHeap::new();
    let mut came: HashMap<(i32, i32), (i32, i32)> = HashMap::new();
    let mut cost: HashMap<(i32, i32), i64> = HashMap::new();
    cost.insert(start, 0);
    open.push(std::cmp::Reverse((h(start), start)));
    let mut steps = 0;
    while let Some(std::cmp::Reverse((_, cur))) = open.pop() {
        steps += 1;
        if cur == goal || steps > 200_000 {
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let nb = (cur.0 + dx, cur.1 + dy);
            if blocked(nb.0, nb.1) || (dx != 0 && dy != 0 && (blocked(cur.0 + dx, cur.1) || blocked(cur.0, cur.1 + dy))) {
                continue;
            }
            let c = cost[&cur] + if dx != 0 && dy != 0 { 14 } else { 10 };
            if cost.get(&nb).is_none_or(|old| c < *old) {
                cost.insert(nb, c);
                came.insert(nb, cur);
                open.push(std::cmp::Reverse((c + h(nb), nb)));
            }
        }
    }
    if !came.contains_key(&goal) && start != goal {
        return None;
    }
    let mut path = vec![goal];
    let mut cur = goal;
    while cur != start {
        cur = came[&cur];
        path.push(cur);
    }
    path.reverse();
    Some(path.into_iter().map(|(c, r)| m.transform_point3(glam::Vec3::new((c as f32 + 0.5) * tw, (r as f32 + 0.5) * th, 0.0)).truncate()).collect())
}

pub fn path_value(points: Option<Vec<glam::Vec2>>) -> Value {
    match points {
        None => Value::Null,
        Some(p) => list_table(p.into_iter().map(|v| named_table(vec![("x", num(v.x as f64)), ("y", num(v.y as f64))])).collect()),
    }
}

// ---------------------------------------------------------------- save data

/// Where a game's saves live: <user data>/GEX/saves/<game name>/.
pub fn save_dir(game: &str) -> PathBuf {
    let safe: String = game.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    gex_core::user_data_dir().join("saves").join(if safe.trim().is_empty() { "game".to_string() } else { safe })
}

fn slot_path(game: &str, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err(format!("save names are letters, digits, - and _ (not {:?})", name));
    }
    Ok(save_dir(game).join(format!("{}.json", name)))
}

pub(crate) fn to_json(v: &Value, depth: usize) -> Result<serde_json::Value, String> {
    if depth > 64 {
        return Err("that table is nested too deeply to save".into());
    }
    Ok(match v {
        Value::Null => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Num(_) => serde_json::Number::from_f64(as_f64(v).unwrap_or(0.0)).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
        Value::Text(t) => serde_json::Value::String(t.to_string()),
        Value::Table(rc, _) => {
            let mut items = Vec::new();
            for s in &rc.items {
                items.push(to_json(&s.borrow(), depth + 1)?);
            }
            let mut named = serde_json::Map::new();
            for (k, s) in rc.named.iter() {
                named.insert(k.to_string(), to_json(&s.borrow(), depth + 1)?);
            }
            serde_json::json!({ "items": items, "named": named })
        }
        o => return Err(format!("a {} can't be saved", o.type_name())),
    })
}

/// Any JSON (READ_JSON): objects become named tables, arrays lists.
pub(crate) fn plain_json(j: &serde_json::Value) -> Value {
    match j {
        serde_json::Value::Array(a) => list_table(a.iter().map(plain_json).collect()),
        serde_json::Value::Object(o) => {
            let mut t = jlb::value::Table::new();
            for (k, v) in o {
                t.named.insert(std::rc::Rc::from(k.as_str()), jlb::value::new_slot(plain_json(v)));
            }
            Value::new_table(t)
        }
        o => from_json(o),
    }
}

pub(crate) fn from_json(j: &serde_json::Value) -> Value {
    match j {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => crate::convert::decimal_num(n.as_f64().unwrap_or(0.0)),
        serde_json::Value::String(s) => Value::text(s),
        serde_json::Value::Array(a) => list_table(a.iter().map(from_json).collect()),
        serde_json::Value::Object(o) => {
            let mut t = jlb::value::Table::new();
            if let Some(serde_json::Value::Array(items)) = o.get("items") {
                for i in items {
                    t.items.push(jlb::value::new_slot(from_json(i)));
                }
            }
            if let Some(serde_json::Value::Object(named)) = o.get("named") {
                for (k, v) in named {
                    t.named.insert(std::rc::Rc::from(k.as_str()), jlb::value::new_slot(from_json(v)));
                }
            }
            Value::new_table(t)
        }
    }
}

/// Saves written so far but maybe not on disk yet, by file: the newest text of each
/// (None: deleted). Reading a save checks here first, so a load right after a save sees it.
static PENDING: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, Option<String>>>> = std::sync::Mutex::new(None);

/// The thread that writes saves, so a game never waits on the disk (or a virus scanner
/// looking at each new file) in the middle of a frame.
fn writer() -> &'static std::sync::mpsc::Sender<PathBuf> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<PathBuf>> = std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
        let _ = std::thread::Builder::new().name("saves".into()).spawn(move || {
            while let Ok(p) = rx.recv() {
                // The newest text for this file (later saves of it replace earlier ones).
                let text = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().and_then(|m| m.get(&p).cloned());
                let Some(text) = text else { continue };
                match &text {
                    Some(t) => {
                        write_save(&p, t);
                    }
                    None => {
                        let _ = gex_core::fs::remove_file(&p);
                    }
                }
                let mut g = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(m) = g.as_mut() {
                    if m.get(&p) == Some(&text) {
                        m.remove(&p);
                    }
                }
            }
        });
        tx
    })
}

fn write_save(p: &std::path::Path, t: &str) {
    if let Some(dir) = p.parent() {
        let _ = gex_core::fs::create_dir_all(dir);
    }
    // Written beside it, then swapped in: a crash mid-write can't damage a save.
    let tmp = p.with_extension("json.tmp");
    if gex_core::fs::write(&tmp, t.as_bytes()).is_ok() && gex_core::fs::rename(&tmp, p).is_err() {
        let _ = gex_core::fs::write(p, t.as_bytes());
    }
}

fn queue_write(p: PathBuf, text: Option<String>) {
    // In a browser there are no threads, and writing is quick (it's memory): at once.
    if cfg!(target_arch = "wasm32") {
        match text {
            Some(t) => write_save(&p, &t),
            None => {
                let _ = gex_core::fs::remove_file(&p);
            }
        }
        return;
    }
    PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(Default::default).insert(p.clone(), text);
    let _ = writer().send(p);
}

/// Waits (up to a few seconds) until every save is on disk: when a game stops.
pub fn flush_saves() {
    for _ in 0..300 {
        if PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().is_none_or(|m| m.is_empty()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn save(game: &str, name: &str, v: &Value) -> Result<(), String> {
    let p = slot_path(game, name)?;
    let j = to_json(v, 0)?;
    queue_write(p, Some(serde_json::to_string_pretty(&j).unwrap()));
    Ok(())
}

pub fn load(game: &str, name: &str) -> Result<Value, String> {
    let p = slot_path(game, name)?;
    let pending = PENDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().and_then(|m| m.get(&p).cloned());
    let text = match pending {
        Some(Some(t)) => Ok(t),
        Some(None) => return Ok(Value::Null),
        None => gex_core::fs::read_to_string(&p),
    };
    match text {
        Ok(t) => serde_json::from_str(&t).map(|j| from_json(&j)).map_err(|e| format!("save {} is damaged: {}", name, e)),
        Err(_) => Ok(Value::Null),
    }
}

pub fn delete(game: &str, name: &str) -> Result<(), String> {
    let p = slot_path(game, name)?;
    queue_write(p, None);
    Ok(())
}

/// The display settings a game kept with SAVE_DISPLAY (a name no save slot can have).
fn display_path(game: &str) -> PathBuf {
    save_dir(game).join("display.settings.json")
}

/// Keeps display settings for the next time the game starts (None forgets them).
pub fn save_display(game: &str, d: Option<&gex_core::settings::Display>) -> Result<(), String> {
    let p = display_path(game);
    match d {
        None => {
            let _ = gex_core::fs::remove_file(&p);
            Ok(())
        }
        Some(d) => {
            gex_core::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            gex_core::fs::write(&p, serde_json::to_string_pretty(d).unwrap().as_bytes()).map_err(|e| format!("couldn't keep the display settings: {}", e))
        }
    }
}

/// The display settings kept with SAVE_DISPLAY, if any.
pub fn saved_display(game: &str) -> Option<gex_core::settings::Display> {
    serde_json::from_str(&gex_core::fs::read_to_string(display_path(game)).ok()?).ok()
}
