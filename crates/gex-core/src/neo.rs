//! neoScripts: scripts made of rows instead of typed code. Each row (an event) has a trigger
//! (when it's looked at: every frame, on create, a key, a collision...), conditions (all true,
//! or any one true; each can be turned around with "not"), actions (done when they are), and
//! sub-events (looked at after the actions, only when the row's conditions were true).
//! Conditions and actions can be small pieces of JLB too.
//!
//! A neoScript (`.neo`, kept as text so it merges and syncs like any file) is turned into a
//! JLB script wherever a script is read (`source`), so it runs exactly like typed code: in the
//! editor, in every exported game, with the debugger, at the same speed.

use serde::{Deserialize, Serialize};

pub const EXT: &str = ".neo";
pub const FORMAT: u32 = 1;

/// Is this file a script (typed .jlb, or a neoScript)?
pub fn is_script(path: &str) -> bool {
    path.ends_with(".jlb") || path.ends_with(EXT)
}

/// The script's name: its file's, without the folder or ending.
pub fn script_name(res: &str) -> &str {
    let f = res.rsplit('/').next().unwrap_or(res);
    f.strip_suffix(".jlb").or_else(|| f.strip_suffix(EXT)).unwrap_or(f)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub format: u32,
    /// The script's own variables and their starting values (JLB expressions).
    pub variables: Vec<(String, String)>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    /// The JLB event it runs in ("on_step", "on_create", "on_press_space"...). Sub-events
    /// run in their parent's.
    pub trigger: String,
    pub conditions: Vec<Cond>,
    /// Any one condition true is enough (not all of them).
    pub any: bool,
    pub actions: Vec<Act>,
    pub children: Vec<Event>,
    /// Left out of the game (kept in the sheet).
    pub off: bool,
    /// A note shown above the row.
    pub note: String,
}

impl Default for Event {
    fn default() -> Self {
        Event { trigger: "on_step".into(), conditions: Vec::new(), any: false, actions: Vec::new(), children: Vec::new(), off: false, note: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cond {
    pub kind: CondKind,
    /// Turned around: true when it isn't.
    #[serde(default)]
    pub not: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CondKind {
    /// `left op right`, with op one of == != < <= > >=.
    Compare { left: String, op: String, right: String },
    /// A command that answers true or false: `KEY_DOWN("right")`.
    Check { command: String, args: Vec<String> },
    /// A JLB expression.
    Code(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Act {
    /// `target op value`, with op one of = += -= *= /=.
    Set { target: String, op: String, value: String },
    /// A command: `DESTROY(other)`.
    Call { command: String, args: Vec<String> },
    /// JLB lines.
    Code(String),
}

/// The inputs a trigger's event function gets, by its name (JLB needs them named).
pub fn trigger_inputs(trigger: &str) -> &'static [&'static str] {
    match trigger {
        "on_step" | "on_physics" => &["dt"],
        "on_key_pressed" | "on_key_released" => &["key"],
        "on_mouse_pressed" => &["button", "x", "y"],
        "on_mouse_moved" => &["x", "y"],
        "on_mouse_wheel" => &["amount"],
        "on_clicked" | "on_click_held" | "on_click_released" => &["button"],
        "on_collide_start" | "on_collide" | "on_collide_end" => &["other"],
        "on_timer" | "on_timeout" | "on_achievement" => &["name"],
        "on_online" => &["service", "what", "ok", "message"],
        "on_text_changed" | "on_text_submitted" => &["text"],
        "on_toggled" => &["checked"],
        "on_value_changed" => &["value"],
        "on_clip_end" => &["clip"],
        "on_tween_end" => &["property"],
        "on_animation_end" => &["name"],
        "on_connected" | "on_player_joined" | "on_player_left" => &["id"],
        "on_join_failed" | "on_disconnected" => &["reason"],
        t if t.starts_with("on_toggled_") => &["checked"],
        t if t.starts_with("on_value_changed_") => &["value"],
        _ => &[],
    }
}

/// Triggers to pick from: (event, what it's called in the sheet, when it happens). Others can
/// be typed (any `on_...` event, such as one SEND or EMIT starts).
pub const TRIGGERS: &[(&str, &str, &str)] = &[
    ("on_step", "Every frame", "every frame (dt: the seconds since the last one)"),
    ("on_create", "When created", "once, when the blueprint is loaded or the object is made"),
    ("on_physics", "Physics step", "60 times a second, before bodies move (for movement)"),
    ("on_draw", "Draw", "every frame after Every frame: the place for DRAW commands"),
    ("on_draw_gui", "Draw on screen", "DRAW commands in the window's pixels, over everything"),
    ("on_destroy", "When destroyed", "before the object is removed"),
    ("on_key_pressed", "Any key pressed", "a key went down (key: which)"),
    ("on_key_released", "Any key released", "a key came up (key: which)"),
    ("on_press_space", "Key pressed: space", "change the key in its name: on_press_a, on_press_left..."),
    ("on_mouse_pressed", "Mouse pressed", "a mouse button went down (button, x, y)"),
    ("on_clicked", "Clicked", "this 2D object was clicked (button)"),
    ("on_click_held", "Held down", "every frame while a mouse button is held over this 2D object (button)"),
    ("on_click_released", "Click released", "a mouse button came up over this 2D object (button)"),
    ("on_mouse_enter", "Mouse over", "the mouse went over this 2D object"),
    ("on_mouse_leave", "Mouse off", "the mouse went off this 2D object"),
    ("on_collide_start", "Starts touching", "this collider or body started touching another (other)"),
    ("on_collide", "Touching", "every frame while touching another (other)"),
    ("on_collide_end", "Stops touching", "stopped touching another (other)"),
    ("on_timer", "Timer done", "a TIMER finished (name)"),
    ("on_pressed", "Button pressed", "on a Button: it was clicked"),
    ("on_tween_end", "Tween done", "a TWEEN on this object finished (property)"),
    ("on_animation_end", "Animation done", "a non-looping animation finished (name)"),
    ("on_clip_end", "Clip done", "a clip of an Animator here finished (clip)"),
    ("on_achievement", "Achievement", "an achievement was unlocked (name)"),
    ("on_online", "Online reply", "an online service answered (service, what, ok, message)"),
];

/// Reads a neoScript (an empty or unreadable one is an empty sheet, so a half-written file
/// never stops a game).
pub fn parse(text: &str) -> Result<Sheet, String> {
    if text.trim().is_empty() {
        return Ok(Sheet { format: FORMAT, ..Default::default() });
    }
    ron::from_str(text).map_err(|e| e.to_string())
}

/// A neoScript as text (what's kept in its file).
pub fn to_text(sheet: &Sheet) -> String {
    let mut s = sheet.clone();
    s.format = FORMAT;
    ron::ser::to_string_pretty(&s, ron::ser::PrettyConfig::new().struct_names(false).indentor("  ")).unwrap_or_default()
}

/// Where each line of the made JLB came from: the event (by its place: [3] is the fourth
/// row, [3, 0] its first sub-event), or None for lines of no row.
pub type LineMap = Vec<Option<Vec<usize>>>;

/// The JLB a sheet runs as, and where each of its lines came from.
pub fn to_jlb(sheet: &Sheet) -> (String, LineMap) {
    let mut out = Out { text: String::new(), map: Vec::new() };
    out.line(0, ">> Made from a neoScript: change the sheet, not this.", None);
    for (name, value) in &sheet.variables {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let value = if value.trim().is_empty() { "0" } else { value.trim() };
        out.line(0, &format!("{} = {}", name, value), None);
    }
    // One function per trigger: its rows in order.
    let mut triggers: Vec<&str> = Vec::new();
    for e in &sheet.events {
        let t = e.trigger.trim();
        if !t.is_empty() && !triggers.contains(&t) {
            triggers.push(t);
        }
    }
    for t in triggers {
        out.line(0, &format!("DEF {}({}) {{", t, trigger_inputs(t).join(", ")), None);
        // The sheet's own variables its rows change, shared into the event (JLB would
        // make new ones inside it).
        let mut changed = Vec::new();
        for e in sheet.events.iter().filter(|e| e.trigger.trim() == t) {
            sets(e, sheet, &mut changed);
        }
        changed.retain(|n| !trigger_inputs(t).contains(&n.as_str()));
        for n in &changed {
            out.line(1, &format!("{} @= {} >> the script's own {}", n, n, n), None);
        }
        for (i, e) in sheet.events.iter().enumerate() {
            if e.trigger.trim() == t {
                event(&mut out, e, &[i], 1);
            }
        }
        out.line(0, "}", None);
    }
    (out.text, out.map)
}

/// The sheet's variables a row (and its sub-events) sets, each once.
fn sets(e: &Event, sheet: &Sheet, out: &mut Vec<String>) {
    if e.off {
        return;
    }
    for a in &e.actions {
        // (Typed lines follow JLB's own rules: GLOBAL hp += 1.)
        let Act::Set { target, .. } = a else { continue };
        let name = target.trim();
        if sheet.variables.iter().any(|(v, _)| v.trim() == name) && !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    for c in &e.children {
        sets(c, sheet, out);
    }
}

struct Out {
    text: String,
    map: LineMap,
}

impl Out {
    fn line(&mut self, depth: usize, s: &str, at: Option<&[usize]>) {
        for l in s.lines() {
            for _ in 0..depth {
                self.text.push('\t');
            }
            self.text.push_str(l);
            self.text.push('\n');
            self.map.push(at.map(|a| a.to_vec()));
        }
        if s.is_empty() {
            self.text.push('\n');
            self.map.push(at.map(|a| a.to_vec()));
        }
    }
}

/// A command's inputs: empty ones at the end are left out (they take their defaults), empty
/// ones before a filled one are NULL.
fn args(a: &[String]) -> String {
    let n = a.iter().rposition(|x| !x.trim().is_empty()).map_or(0, |i| i + 1);
    a[..n].iter().map(|x| if x.trim().is_empty() { "NULL" } else { x.trim() }).collect::<Vec<_>>().join(", ")
}

/// A condition as a JLB expression.
pub fn cond_expr(c: &Cond) -> String {
    let e = match &c.kind {
        CondKind::Compare { left, op, right } => format!("{} {} {}", or_null(left), if op.trim().is_empty() { "==" } else { op.trim() }, or_null(right)),
        // (A list of what's touched: true when there's anything in it.)
        CondKind::Check { command, args: a } if command.trim() == "COLLIDING" => format!("LEN(COLLIDING({})) > 0", args(a)),
        CondKind::Check { command, args: a } => format!("{}({})", command.trim(), args(a)),
        CondKind::Code(x) => or_null(x).to_string(),
    };
    if c.not {
        format!("!({})", e)
    } else {
        format!("({})", e)
    }
}

/// An action as JLB lines.
pub fn act_code(a: &Act) -> String {
    match a {
        Act::Set { target, op, value } => format!("{} {} {}", target.trim(), if op.trim().is_empty() { "=" } else { op.trim() }, or_null(value)),
        Act::Call { command, args: a } => format!("{}({})", command.trim(), args(a)),
        Act::Code(x) => x.trim_end().to_string(),
    }
}

fn or_null(s: &str) -> &str {
    if s.trim().is_empty() {
        "NULL"
    } else {
        s.trim()
    }
}

fn event(out: &mut Out, e: &Event, at: &[usize], depth: usize) {
    if e.off {
        return;
    }
    if !e.note.trim().is_empty() {
        for l in e.note.lines() {
            out.line(depth, &format!(">> {}", l), Some(at));
        }
    }
    let conds: Vec<String> = e.conditions.iter().map(cond_expr).collect();
    let inner = if conds.is_empty() {
        depth
    } else {
        out.line(depth, &format!("IF {} {{", conds.join(if e.any { " OR " } else { " AND " })), Some(at));
        depth + 1
    };
    for a in &e.actions {
        let code = act_code(a);
        if !code.trim().is_empty() {
            out.line(inner, &code, Some(at));
        }
    }
    for (i, c) in e.children.iter().enumerate() {
        let mut p = at.to_vec();
        p.push(i);
        event(out, c, &p, inner);
    }
    if !conds.is_empty() {
        out.line(depth, "}", Some(at));
    }
}

/// What a script file holds as JLB: a typed script as it is, a neoScript turned into JLB.
pub fn source(path: &str, text: String) -> String {
    if !path.ends_with(EXT) {
        return text;
    }
    match parse(&text) {
        Ok(s) => to_jlb(&s).0,
        // A sheet that can't be read runs as nothing, and says so.
        Err(e) => format!("PRINT(\"this neoScript can't be read: {}\")\n", e.replace(['"', '\n'], " ")),
    }
}

/// A new neoScript: one row, every frame, with nothing in it yet.
pub fn new_sheet() -> Sheet {
    Sheet { format: FORMAT, variables: Vec::new(), events: vec![Event { trigger: "on_create".into(), ..Default::default() }] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_become_jlb() {
        let sheet = Sheet {
            format: FORMAT,
            variables: vec![("speed".into(), "200".into())],
            events: vec![
                Event {
                    trigger: "on_step".into(),
                    conditions: vec![Cond { kind: CondKind::Check { command: "KEY_DOWN".into(), args: vec!["\"right\"".into()] }, not: false }],
                    actions: vec![Act::Set { target: "x".into(), op: "+=".into(), value: "speed * dt".into() }],
                    children: vec![Event {
                        conditions: vec![Cond { kind: CondKind::Compare { left: "x".into(), op: ">".into(), right: "600".into() }, not: true }],
                        actions: vec![Act::Code("PRINT(\"far\")\nPRINT(x)".into())],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Event { trigger: "on_create".into(), actions: vec![Act::Call { command: "PRINT".into(), args: vec!["\"hi\"".into(), "".into()] }], ..Default::default() },
                Event { trigger: "on_step".into(), off: true, actions: vec![Act::Code("NOPE".into())], ..Default::default() },
                Event { trigger: "on_step".into(), any: true, conditions: vec![Cond { kind: CondKind::Code("a".into()), not: false }, Cond { kind: CondKind::Code("b".into()), not: false }], ..Default::default() },
            ],
        };
        let (jlb, map) = to_jlb(&sheet);
        let want = ">> Made from a neoScript: change the sheet, not this.
speed = 200
DEF on_step(dt) {
\tIF (KEY_DOWN(\"right\")) {
\t\tx += speed * dt
\t\tIF !(x > 600) {
\t\t\tPRINT(\"far\")
\t\t\tPRINT(x)
\t\t}
\t}
\tIF (a) OR (b) {
\t}
}
DEF on_create() {
\tPRINT(\"hi\")
}
";
        assert_eq!(jlb, want);
        assert_eq!(map.len(), jlb.lines().count());
        assert_eq!(map[6], Some(vec![0, 0]), "PRINT(\"far\") is the first row's sub-event");
        assert_eq!(map[14], Some(vec![1]));
        // A row that changes the sheet's variable changes that one, not a new one in the event.
        let mut sets = sheet.clone();
        sets.events[0].children[0].actions.push(Act::Set { target: "speed".into(), op: "-=".into(), value: "1".into() });
        let (jlb, map) = to_jlb(&sets);
        assert!(jlb.contains("DEF on_step(dt) {\n\tspeed @= speed"), "{}", jlb);
        assert_eq!(jlb.matches("@=").count(), 1);
        assert_eq!(map.len(), jlb.lines().count());
        // COLLIDING gives a list: a condition asks whether there's anything in it.
        let c = Cond { kind: CondKind::Check { command: "COLLIDING".into(), args: vec!["".into()] }, not: true };
        assert_eq!(cond_expr(&c), "!(LEN(COLLIDING()) > 0)");
        // Kept as text and read back the same.
        assert_eq!(parse(&to_text(&sheet)).unwrap(), sheet);
        assert!(source("res://a.neo", to_text(&sheet)).contains("DEF on_create()"));
        assert_eq!(source("res://a.jlb", "x = 1".into()), "x = 1");
    }
}
