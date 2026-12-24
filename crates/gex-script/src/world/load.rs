//! Loading scripts and their handlers, project paths, and the self table kept in step with objects.

use super::*;

/// A loaded script's events: the ones its own file defines, plus those that came in with
/// IMPORT (a shared file of events, used by many objects' scripts).
pub(super) fn with_imported_handlers(env: &jlb::Env, mut own: HashSet<String>) -> HashSet<String> {
    for k in Interp::env_funcs(env) {
        if (k.starts_with("on_") || k.starts_with("when_")) && !own.contains(&*k) {
            own.insert(k.to_string());
        }
    }
    own
}

/// The `on_...` and `when_...` functions a script file defines (top-level DEFs).
pub fn scan_handlers(path: &Path) -> HashSet<String> {
    gex_core::fs::read_to_string(path).map(|t| scan_handlers_text(&t)).unwrap_or_default()
}

pub fn scan_handlers_text(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for line in text.lines() {
        let Some(rest) = crate::casing::def_rest(line) else { continue };
        let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if name.starts_with("on_") || name.starts_with("when_") {
            out.insert(name);
        }
    }
    out
}

/// Where project files live, for tests and tools.
pub fn project_at(dir: PathBuf) -> Result<Project, String> {
    Project::open(&dir)
}

/// A value from a script's `self` put on the object: the transform shortcuts, name and
/// visible, or a property.
pub(crate) fn apply_prop(n: &mut gex_core::Object, k: &str, v: Variant) {
    let f = v.as_f64().unwrap_or(0.0) as f32;
    let tr = &mut n.transform;
    match k {
        "name" => n.name = v.as_str().unwrap_or(&n.name).to_string(),
        "x" => tr.position.x = f,
        "y" => tr.position.y = f,
        "z" => tr.position.z = f,
        "rotation" | "rotation_z" => tr.rotation.z = f,
        "rotation_x" => tr.rotation.x = f,
        "rotation_y" => tr.rotation.y = f,
        "scale_x" => tr.scale.x = f,
        "scale_y" => tr.scale.y = f,
        "scale_z" => tr.scale.z = f,
        "origin_x" => tr.origin.x = f,
        "origin_y" => tr.origin.y = f,
        "origin_z" => tr.origin.z = f,
        "origin_rotation" | "origin_rotation_z" => tr.origin_rotation.z = f,
        "visible" => n.visible = v.as_bool(),
        _ => match n.props.get_mut(k) {
            Some(slot) => *slot = v,
            None => {
                n.props.insert(k.to_string(), v);
            }
        },
    }
}

/// What went into an object's `self` table: each name, the value put in, and for tables
/// (which a script can change in place) the property they came from.
pub(crate) type SelfSnap = Vec<(Rc<str>, Value, Option<Variant>)>;

/// In a SelfSnap: this entry is to be taken from the object again.
pub(super) const STALE: &str = "<stale>";

/// The same value as went in (a number equal, a switch equal, the very same text).
pub(super) fn same_value(now: &Value, put: &Value) -> bool {
    match (now, put) {
        (Value::Num(a), Value::Num(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Null, Value::Null) => true,
        (Value::Text(a), Value::Text(b)) => Rc::ptr_eq(a, b) || a == b,
        _ => false,
    }
}

thread_local! {
    static KEYS: RefCell<HashMap<String, Rc<str>>> = RefCell::new(HashMap::new());
}

/// Lets this thread's names go (a task's thread, before it ends).
pub(crate) fn forget_keys() {
    KEYS.with(|m| m.borrow_mut().clear());
}

/// A property name as a shared piece of text (made once per name).
pub(super) fn key(k: &str) -> Rc<str> {
    KEYS.with(|m| {
        if let Some(r) = m.borrow().get(k) {
            return r.clone();
        }
        let r: Rc<str> = Rc::from(k);
        m.borrow_mut().insert(k.to_string(), r.clone());
        r
    })
}

/// Loads one of an object's scripts (its outside code runs, with `self`).
pub(crate) fn load_script(rc: &Rc<RefCell<WorldState>>, it: &mut Interp, id: ObjectId, res: &str) -> Option<ScriptInst> {
    let Some(path) = rc.borrow().project.res_to_path(res) else {
        rc.borrow_mut().log(LogKind::Error, format!("{} isn't a project path (scripts live in res://)", res));
        return None;
    };
    let _loading = crate::casing::Loading::begin();
    // What the file has (events, $variables): read once per file, not per object (SPAWN
    // of a bullet happens often).
    let meta = gex_core::fs::metadata(&path).ok();
    let stamp = (meta.as_ref().and_then(|m| m.modified), meta.as_ref().map_or(0, |m| m.len));
    let cached = rc.borrow().script_info.get(&path).cloned();
let info = match cached {
        Some((s, info)) if meta.is_some() && s == stamp => info,
        _ => {
            let text = crate::casing::source(&path.to_string_lossy(), gex_core::fs::read_to_string(&path).unwrap_or_default());
            let info = Rc::new((scan_handlers_text(&text), gex_core::object::script_vars(&text)));
            rc.borrow_mut().script_info.insert(path.clone(), (stamp, info.clone()));
            info
        }
    };
    let handlers = info.0.clone();
    // $variables nobody gave this object a value for start at 0.
    {
        let mut st = rc.borrow_mut();
        if let Some(n) = st.tree.objects.get_mut(id) {
            for v in &info.1 {
                n.props.entry(v.clone()).or_insert(Variant::Num(0.0));
            }
        }
    }
    let (me, before) = self_table(rc, id);
    rc.borrow_mut().current = Some(id);
    match it.load_module(&path, &[("self", me)]) {
        Ok(env) => {
            read_self_back(rc, id, &env, &before);
            let handlers = with_imported_handlers(&env, handlers);
            Some(ScriptInst {
                res: res.to_string(),
                env,
                handlers: handlers.into_iter().collect(),
                when_was: HashMap::new(),
                dead: false,
                sync: Vec::new(),
                props_ver: u64::MAX,
                sync_gen: 0,
            })
        }
        Err(f) => {
            report(rc, &f, res);
            None
        }
    }
}

pub(crate) fn report(rc: &Rc<RefCell<WorldState>>, f: &Fault, res: &str) {
    report_as(rc, f, res, true)
}

/// An error in an event: only that call stops (the script runs its next events as usual), and
/// the same error isn't shown again.
pub(crate) fn report_event(rc: &Rc<RefCell<WorldState>>, f: &Fault, res: &str) {
    report_as(rc, f, res, false)
}

fn report_as(rc: &Rc<RefCell<WorldState>>, f: &Fault, res: &str, script_off: bool) {
    let mut st = rc.borrow_mut();
    match f {
        Fault::End => st.quit = true,
        Fault::Cancelled => st.log(LogKind::Info, "stopped"),
        Fault::Error(e) | Fault::TaskError(e) => {
            let (head, details) = crate::errors::friendly(e);
            // Keyed on the place, not the text: the text can hold values that change every
            // frame, which would show it again each frame and grow the set without end.
            let key = (e.path.clone(), e.line, if e.line > 0 { String::new() } else { e.msg.clone() });
            if !script_off && (st.shown_errors.len() >= 1000 || !st.shown_errors.insert(key)) {
                return;
            }
            let file = res.rsplit('/').next().unwrap_or(res);
            let note = if script_off { format!("({} is off until it's fixed and saved, or the game restarts)", file) } else { "(the rest of that event was skipped; the script carries on)".to_string() };
            st.logs.push(LogLine {
                kind: LogKind::Error,
                text: format!("{}\n    {}", head, note),
                file: Some(e.path.clone()).filter(|f| !f.is_empty()),
                line: e.line,
                details,
            });
        }
    }
}

pub(crate) fn self_table(rc: &Rc<RefCell<WorldState>>, id: ObjectId) -> (Value, SelfSnap) {
    let st = rc.borrow();
    let Some(n) = st.tree.get(id) else { return (Value::Null, Vec::new()) };
    let t = &n.transform;
    let base: [(&str, Variant); 15] = [
        ("name", Variant::Text(n.name.clone())),
        ("x", Variant::Num(t.position.x as f64)),
        ("y", Variant::Num(t.position.y as f64)),
        ("z", Variant::Num(t.position.z as f64)),
        ("rotation", Variant::Num(t.rotation.z as f64)),
        ("rotation_x", Variant::Num(t.rotation.x as f64)),
        ("rotation_y", Variant::Num(t.rotation.y as f64)),
        ("scale_x", Variant::Num(t.scale.x as f64)),
        ("scale_y", Variant::Num(t.scale.y as f64)),
        ("scale_z", Variant::Num(t.scale.z as f64)),
        ("origin_x", Variant::Num(t.origin.x as f64)),
        ("origin_y", Variant::Num(t.origin.y as f64)),
        ("origin_z", Variant::Num(t.origin.z as f64)),
        ("origin_rotation", Variant::Num(t.origin_rotation.z as f64)),
        ("visible", Variant::Bool(n.visible)),
    ];
    let mut snap: SelfSnap = Vec::with_capacity(base.len() + n.props.len());
    for (k, v) in base.iter() {
        snap.push((key(k), to_value(v), None));
    }
    for (k, v) in &n.props {
        let val = to_value(v);
        let keep = matches!(val, Value::Table(..)).then(|| v.clone());
        snap.push((key(k), val, keep));
    }
    let mut entries: Vec<(Rc<str>, Value)> = Vec::with_capacity(snap.len() + 2);
    entries.push((key("id"), id_value(id)));
    entries.push((key("kind"), Value::text(n.kind.name())));
    entries.extend(snap.iter().map(|(k, v, _)| (k.clone(), v.clone())));
    (jlb::embed::named_table_rc(entries), snap)
}

pub(crate) fn read_self_back(rc: &Rc<RefCell<WorldState>>, id: ObjectId, env: &Env, before: &SelfSnap) {
    let Some(Value::Table(t, _)) = Interp::env_get(env, "self") else { return };
    let mut st = rc.borrow_mut();
    st.area_cache.get_mut().moved(id);
    let Some(n) = st.tree.get_mut(id) else { return };
    for (i, (k, slot)) in t.named.iter().enumerate() {
        let k: &str = k;
        if k == "id" || k == "kind" {
            continue;
        }
        // The table keeps the order it was made in, so the entry is usually at the same place.
        let was = before.get(i.wrapping_sub(2)).filter(|b| &*b.0 == k).or_else(|| before.iter().find(|b| &*b.0 == k));
        let now = slot.borrow();
        let v = match was {
            // Untouched: the same number, switch or piece of text that went in.
            Some((_, put, None)) if same_value(&now, put) => continue,
            Some((_, _, Some(keep))) => match to_variant(&now, Some(keep)) {
                Some(v) if v == *keep => continue,
                Some(v) => v,
                None => continue,
            },
            _ => match to_variant(&now, n.props.get(k)) {
                Some(v) => v,
                None => continue,
            },
        };
        drop(now);
        apply_prop(n, k, v);
    }
}
