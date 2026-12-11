//! Theme effects written in JLB. The script's `draw(w, h, state, t)` is called for a surface
//! `w` by `h` points big (state: "normal", "hovered", "pressed", "on" or "focused"; t: seconds)
//! and draws in the surface's own coordinates with:
//!
//!   DRAW_RECT(x, y, w, h, color, [filled], [corner radius])
//!   DRAW_GRADIENT(x, y, w, h, color from, color to, [angle], [corner radius])
//!   DRAW_LINE(x1, y1, x2, y2, color, [width])
//!   DRAW_CIRCLE(x, y, radius, color, [filled])
//!
//! Colors are "#rrggbb", "#rrggbbaa" or a name. What it draws is kept for each size and state;
//! a script with `animated = TRUE` at the top is called every frame instead.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use eframe::egui::{self, epaint, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use jlb::Value;

#[derive(Clone, Debug)]
enum Cmd {
    Rect { r: Rect, color: Color32, filled: bool, radius: f32 },
    Gradient { r: Rect, a: Color32, b: Color32, angle: f32, radius: f32 },
    Line { a: Pos2, b: Pos2, color: Color32, width: f32 },
    Circle { c: Pos2, radius: f32, color: Color32, filled: bool },
}

struct Host(Rc<RefCell<Vec<Cmd>>>);

fn f(v: Option<&Value>, d: f64) -> f32 {
    match v {
        Some(Value::Num(n)) => n.to_f64() as f32,
        Some(Value::Bool(b)) => *b as u8 as f32,
        _ => d as f32,
    }
}

fn truthy(v: Option<&Value>, d: bool) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Num(n)) => n.to_f64() != 0.0,
        Some(Value::Null) | None => d,
        _ => d,
    }
}

fn color(v: Option<&Value>) -> Color32 {
    let Some(Value::Text(t)) = v else { return Color32::WHITE };
    let named = match t.trim().to_ascii_lowercase().as_str() {
        "white" => Some(Color32::WHITE),
        "black" => Some(Color32::BLACK),
        "clear" | "none" => Some(Color32::TRANSPARENT),
        "red" => Some(Color32::from_rgb(230, 51, 51)),
        "green" => Some(Color32::from_rgb(77, 204, 77)),
        "blue" => Some(Color32::from_rgb(64, 115, 242)),
        "yellow" => Some(Color32::from_rgb(242, 217, 51)),
        "orange" => Some(Color32::from_rgb(242, 140, 38)),
        "purple" => Some(Color32::from_rgb(153, 77, 217)),
        "gray" | "grey" => Some(Color32::from_rgb(128, 128, 128)),
        _ => None,
    };
    named.or_else(|| crate::themes::Col::parse(t).map(|c| c.c())).unwrap_or(Color32::WHITE)
}

const NAMES: [&str; 4] = ["DRAW_RECT", "DRAW_GRADIENT", "DRAW_LINE", "DRAW_CIRCLE"];

impl jlb::host::Host for Host {
    fn call(&mut self, _it: &mut jlb::interp::Interp, name: &'static str, a: Vec<Value>) -> Result<jlb::value::R<Value>, Vec<Value>> {
        let n = |i: usize| f(a.get(i), 0.0);
        let cmd = match name {
            "DRAW_RECT" => Cmd::Rect { r: Rect::from_min_size(Pos2::new(n(0), n(1)), Vec2::new(n(2), n(3))), color: color(a.get(4)), filled: truthy(a.get(5), true), radius: f(a.get(6), 0.0) },
            "DRAW_GRADIENT" => Cmd::Gradient { r: Rect::from_min_size(Pos2::new(n(0), n(1)), Vec2::new(n(2), n(3))), a: color(a.get(4)), b: color(a.get(5)), angle: f(a.get(6), 90.0), radius: f(a.get(7), 0.0) },
            "DRAW_LINE" => Cmd::Line { a: Pos2::new(n(0), n(1)), b: Pos2::new(n(2), n(3)), color: color(a.get(4)), width: f(a.get(5), 1.0) },
            "DRAW_CIRCLE" => Cmd::Circle { c: Pos2::new(n(0), n(1)), radius: n(2), color: color(a.get(3)), filled: truthy(a.get(4), true) },
            _ => return Err(a),
        };
        let mut list = self.0.borrow_mut();
        // (A runaway script can't fill memory.)
        if list.len() < 4000 {
            list.push(cmd);
        }
        Ok(Ok(Value::Null))
    }
}

struct Loaded {
    it: jlb::interp::Interp,
    draw: Value,
    params: usize,
    animated: bool,
    out: Rc<RefCell<Vec<Cmd>>>,
    /// (w, h, flags) -> what it drew.
    kept: HashMap<(u32, u32, u16), Rc<Vec<Cmd>>>,
}

struct Script {
    checked: gex_core::time::Instant,
    modified: Option<std::time::SystemTime>,
    loaded: Option<Loaded>,
}

thread_local! {
    static SCRIPTS: RefCell<HashMap<PathBuf, Script>> = RefCell::new(HashMap::new());
}

static PROBLEMS: Mutex<Option<HashMap<PathBuf, String>>> = Mutex::new(None);

fn set_problem(path: &Path, p: Option<String>) {
    let mut g = PROBLEMS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    match p {
        Some(p) => m.insert(path.to_path_buf(), p),
        None => m.remove(path),
    };
}

/// What's wrong with a theme script, if anything.
pub fn problem(path: &Path) -> Option<String> {
    PROBLEMS.lock().unwrap().as_ref().and_then(|m| m.get(path).cloned())
}

fn fault_text(e: &jlb::value::Fault) -> String {
    match e {
        jlb::value::Fault::Error(i) => if i.line > 0 { format!("Line {}: {}", i.line, i.msg) } else { i.msg.clone() },
        _ => "The script stopped.".into(),
    }
}

fn load(path: &Path) -> Result<Loaded, String> {
    jlb::host::register(&NAMES);
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut it = jlb::interp::Interp::embedded(dir);
    it.set_output(Box::new(std::io::sink()));
    let out = Rc::new(RefCell::new(Vec::new()));
    it.host = Some(Box::new(Host(out.clone())));
    let env = it.load_module(path, &[]).map_err(|e| fault_text(&e))?;
    let draw = jlb::interp::Interp::env_get(&env, "draw").ok_or("It needs a function: DEF draw(w, h, state, t) { ... }")?;
    let params = match &draw {
        Value::Func(func) => func.decl.params.len(),
        _ => return Err("draw isn't a function.".into()),
    };
    let animated = jlb::interp::Interp::env_get(&env, "animated").is_some_and(|v| matches!(v, Value::Bool(true)));
    Ok(Loaded { it, draw, params, animated, out, kept: HashMap::new() })
}

fn state_name(flags: u16) -> &'static str {
    use epaint::surface as s;
    if flags & s::PRESSED != 0 {
        "pressed"
    } else if flags & s::FOCUSED != 0 {
        "focused"
    } else if flags & s::ON != 0 {
        "on"
    } else if flags & s::HOVERED != 0 {
        "hovered"
    } else {
        "normal"
    }
}

/// Adds what the script at `path` draws for a surface to `out`.
pub fn draw(path: &Path, rect: Rect, flags: u16, time: f64, opacity: f32, out: &mut Vec<Shape>, animated: &mut bool) {
    let cmds = SCRIPTS.with(|s| {
        let mut s = s.borrow_mut();
        let now = gex_core::time::Instant::now();
        let entry = s.entry(path.to_path_buf()).or_insert(Script { checked: now - std::time::Duration::from_secs(5), modified: None, loaded: None });
        // The file changed: read again.
        if now.duration_since(entry.checked).as_secs_f32() > 1.0 {
            entry.checked = now;
            let m = gex_core::disk::metadata(path).and_then(|m| m.modified()).ok();
            if m != entry.modified || (entry.loaded.is_none() && m.is_some() && problem(path).is_none()) {
                entry.modified = m;
                match load(path) {
                    Ok(l) => {
                        entry.loaded = Some(l);
                        set_problem(path, None);
                    }
                    Err(e) => {
                        entry.loaded = None;
                        set_problem(path, Some(e));
                    }
                }
            }
        }
        let l = entry.loaded.as_mut()?;
        *animated |= l.animated;
        let key = (rect.width().round() as u32, rect.height().round() as u32, flags);
        if !l.animated {
            if let Some(k) = l.kept.get(&key) {
                return Some(k.clone());
            }
        }
        l.out.borrow_mut().clear();
        let mut args = vec![jlb::embed::num(rect.width() as f64), jlb::embed::num(rect.height() as f64), Value::Text(state_name(flags).into()), jlb::embed::num(time)];
        args.truncate(l.params);
        if let Err(e) = l.it.call_value(&l.draw, args) {
            set_problem(path, Some(fault_text(&e)));
            entry.loaded = None;
            return None;
        }
        let cmds = Rc::new(std::mem::take(&mut *l.out.borrow_mut()));
        if !l.animated {
            if l.kept.len() > 512 {
                l.kept.clear();
            }
            l.kept.insert(key, cmds.clone());
        }
        Some(cmds)
    });
    let Some(cmds) = cmds else { return };
    let at = rect.min.to_vec2();
    let op = |c: Color32| c.gamma_multiply(opacity.clamp(0.0, 1.0));
    let cr = |r: f32| egui::CornerRadius::same(r.round().clamp(0.0, 255.0) as u8);
    for c in cmds.iter() {
        match c {
            Cmd::Rect { r, color, filled, radius } => out.push(if *filled {
                Shape::Rect(epaint::RectShape::filled(r.translate(at), cr(*radius), op(*color)))
            } else {
                Shape::Rect(epaint::RectShape::stroke(r.translate(at), cr(*radius), Stroke::new(1.0, op(*color)), egui::StrokeKind::Inside))
            }),
            Cmd::Gradient { r, a, b, angle, radius } => {
                let mut sub = Vec::new();
                let look = crate::effects::Look {
                    effects: vec![crate::effects::Effect { fx: crate::effects::Fx::Gradient { angle: *angle, stops: vec![(0.0, col(*a)), (1.0, col(*b))] }, opacity, ..Default::default() }],
                    radius: Some(*radius),
                    hide_base: true,
                };
                crate::effects::draw_look(&look, r.translate(at), &mut sub);
                out.extend(sub);
            }
            Cmd::Line { a, b, color, width } => out.push(Shape::line_segment([*a + at, *b + at], Stroke::new(*width, op(*color)))),
            Cmd::Circle { c, radius, color, filled } => out.push(if *filled { Shape::circle_filled(*c + at, *radius, op(*color)) } else { Shape::circle_stroke(*c + at, *radius, Stroke::new(1.0, op(*color))) }),
        }
    }
}

fn col(c: Color32) -> crate::themes::Col {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    crate::themes::Col::rgba(r, g, b, a)
}
