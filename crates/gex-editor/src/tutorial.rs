//! The tutorials: GEX itself, on a project made for the tutorial, with a pop-up for each step
//! joined by a line to the part of GEX it's about. A step either waits for Next or for the
//! thing it asks to be done (then it moves on by itself).
//!
//! 1: the very basics, short; at the end it takes you back to the start screen.
//! 2: a small game with scripts; at the end it's kept as a project of your own.
//! 3: the harder parts: blueprints and instances, objects talking, timers, the origin, solids
//!    and colliders, data that lasts; kept as a project too, if you like.

use gex_core::disk::PathExt as _;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Pos2, Rect, RichText, Stroke, Vec2};
use gex_core::{ObjectId, ObjectKind};

use crate::docs::Tip;
use crate::state::EditorState;
use crate::theme;

pub const TITLES: [(&str, &str); 3] = [
    ("The basics", "Objects, the view, properties and playing. About 5 minutes."),
    ("Your first script", "A player that moves and coins to pick up: events, scripts and collisions. Kept as a project at the end."),
    ("Going further", "Blueprints and instances, objects talking to each other, timers, the origin, solids and colliders, data that lasts."),
];

/// What a step waits for: Next, or something done in GEX (`first` is true the first time it's
/// asked, for remembering how things were; `memo` is the step's own notes).
type Done = fn(st: &EditorState, memo: &mut HashMap<&'static str, f64>, first: bool) -> bool;

struct Step {
    /// What it points at, first found wins (see docs::find); none: the middle of the window.
    at: &'static [&'static str],
    title: &'static str,
    text: &'static str,
    done: Option<Done>,
}

const fn s(at: &'static [&'static str], title: &'static str, text: &'static str, done: Option<Done>) -> Step {
    Step { at, title, text, done }
}

/// A tutorial under way.
pub struct Run {
    pub which: usize,
    step: usize,
    memo: HashMap<&'static str, f64>,
    asked: bool,
    pub dir: PathBuf,
}

/// How a tutorial ended.
pub enum End {
    /// Back to the start screen (the tutorial's project goes).
    Leave,
    /// Kept as a project of your own.
    Keep,
}

// ---------------------------------------------------------------- what's in GEX

fn find(st: &EditorState, name: &str) -> Option<ObjectId> {
    st.tree.objects.iter().find(|(_, n)| n.name == name).map(|(id, _)| id)
}

fn any_kind(st: &EditorState, k: ObjectKind) -> Option<ObjectId> {
    st.tree.objects.iter().find(|(_, n)| n.kind == k).map(|(id, _)| id)
}

/// The text of every script on an object (open ones as they are now).
fn scripts_of(st: &EditorState, id: Option<ObjectId>) -> String {
    let Some(n) = id.and_then(|id| st.tree.objects.get(id)) else { return String::new() };
    n.scripts.iter().map(|r| st.scripts.get(r).map(|s| s.text.clone()).or_else(|| st.project.read_text(r).ok()).unwrap_or_default()).collect::<Vec<_>>().join("\n").to_uppercase()
}

/// An object's scripts say `needle` (in capitals) and read without mistakes.
fn says(st: &EditorState, name: &str, needle: &str) -> bool {
    let id = find(st, name);
    let clean = id.and_then(|id| st.tree.objects.get(id)).is_some_and(|n| n.scripts.iter().all(|r| st.scripts.get(r).is_none_or(|s| s.checked_text == s.text && s.problems.is_empty())));
    clean && scripts_of(st, id).contains(needle)
}

/// Something that changes as any open script is typed in.
fn typing(st: &EditorState) -> f64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut texts: Vec<&String> = st.scripts.values().map(|s| &s.text).collect();
    texts.sort();
    texts.hash(&mut h);
    (h.finish() % 1_000_000_007) as f64
}

fn has_child(st: &EditorState, id: Option<ObjectId>, k: ObjectKind) -> bool {
    id.and_then(|id| st.tree.objects.get(id)).is_some_and(|n| n.children.iter().any(|c| st.tree.objects.get(*c).is_some_and(|c| c.kind == k)))
}

fn selected_is(st: &EditorState, name: &str) -> bool {
    st.selected.and_then(|id| st.tree.objects.get(id)).is_some_and(|n| n.name == name)
}

/// Played and stopped again since the step began.
fn played(st: &EditorState, memo: &mut HashMap<&'static str, f64>, _: bool) -> bool {
    if st.playing.is_some() {
        memo.insert("played", 1.0);
    }
    st.playing.is_none() && memo.contains_key("played")
}

// ---------------------------------------------------------------- the steps

const VIEW: &[&str] = &["ui:blueprint_view"];
const TREE: &[&str] = &["ui:instances"];
const PROPS: &[&str] = &["ui:properties", "ui:events"];
const EVENTS: &[&str] = &["named:Add event", "tab:Events", "ui:properties"];
const SCRIPT: &[&str] = &["ui:script_editor"];
const PLAY: &[&str] = &["ui:play"];
const ADD: &[&str] = &["named:+ Object"];
const ASSETS: &[&str] = &["ui:assets"];

fn steps(which: usize) -> &'static [Step] {
    match which {
        0 => &BASICS,
        1 => &SCRIPTS,
        _ => &FURTHER,
    }
}

static BASICS: [Step; 10] = [
    s(&[], "Welcome to GEX", "This is GEX as you'll use it, on a project made for this tutorial. Each box points at the part of GEX it's about. When a box asks you to do something, do it and it moves on by itself; otherwise press Next.", None),
    s(VIEW, "The blueprint view", "A blueprint is a scene of your game (a level, a menu...). This is it; the frame is the game's window. Click the view, then W A S D move around (faster with Shift) and the mouse wheel zooms.", None),
    s(ADD, "Add an object", "Everything in a game is an object. Click + Object and pick Sprite2D (a picture, or a coloured box).", Some(|st, _, _| any_kind(st, ObjectKind::Sprite2D).is_some())),
    s(TREE, "The blueprint's objects", "Your sprite is listed here, inside Main: a blueprint is a tree of objects, and things inside an object move with it. Click one here to select it.", None),
    s(VIEW, "Move it", "Drag the sprite to another place in the view. (1, 2 and 3 pick moving, turning and sizing; drag an arrow to move along one line.)", Some(|st, memo, first| {
        let p = any_kind(st, ObjectKind::Sprite2D).map(|id| st.tree.objects[id].transform.position);
        let Some(p) = p else { return false };
        if first {
            memo.insert("x", p.x as f64);
            memo.insert("y", p.y as f64);
        }
        (p.x as f64 - memo["x"]).abs() + (p.y as f64 - memo["y"]).abs() > 4.0
    })),
    s(PROPS, "Properties", "What the selected object is like. Make the sprite wider: change its Width (drag the number, or click and type).", Some(|st, memo, first| {
        let w = any_kind(st, ObjectKind::Sprite2D).map(|id| st.tree.objects[id].num("width", 0.0));
        let Some(w) = w else { return false };
        if first {
            memo.insert("w", w);
        }
        (w - memo["w"]).abs() > 0.5
    })),
    s(ASSETS, "Assets", "The project's files: blueprints, scripts, pictures, sounds. Open the assets folder here (its arrow) and drag ball onto the sprite's Texture in Properties.", Some(|st, _, _| any_kind(st, ObjectKind::Sprite2D).is_some_and(|id| !st.tree.objects[id].text("texture").is_empty()))),
    s(PLAY, "Play", "Press Play (or F5) to run the game.", Some(|st, _, _| st.playing.is_some())),
    s(PLAY, "It's running", "This is your game. Nothing moves yet: that's what scripts are for (the next tutorial). Press Stop (or F5 again) to go back to editing.", Some(|st, _, _| st.playing.is_none())),
    s(&[], "That's the basics", "Ctrl+S saves (GEX also saves by itself every couple of minutes), and File has the rest: exporting the game, project settings. Middle-click anything in GEX for what it does.\n\nFinish takes you back to the start screen. Tutorial 2 makes a small game with scripts.", None),
];

static SCRIPTS: [Step; 14] = [
    s(&[], "Your first script", "This tutorial makes a small game: a ball you move with the arrow keys, and coins it picks up. Along the way: events, scripts, colliders and the Console.", None),
    s(TREE, "Pick the player", "Click Player to select it.", Some(|st, _, _| selected_is(st, "Player"))),
    s(EVENTS, "Events", "Scripts answer events: things the engine tells an object (every frame, a key, a touch...). With Player selected, click the Events tab, then Add event, and pick Step.", Some(|st, _, _| says(st, "Player", "ON_STEP("))),
    s(SCRIPT, "The script", "GEX made player_step.jlb, put it on Player and opened it here. on_step(dt) runs every frame; dt is the seconds since the last one. Inside it (between { and }), type:\n\n    x += AXIS(\"left\", \"right\") * 300 * dt\n\nAXIS gives -1, 0 or 1 from two keys; x is the object's own x. Commands can be typed in lowercase too, and the editor offers them as you type (Tab takes one).", Some(|st, _, _| says(st, "Player", "AXIS("))),
    s(PLAY, "Try it", "Press Play (F5) and use the left and right arrows. Stop when you've tried it.", Some(played)),
    s(SCRIPT, "Up and down", "Add a second line under the first:\n\n    y += AXIS(\"up\", \"down\") * 300 * dt\n\nIn 2D, y goes down the screen.", Some(|st, _, _| says(st, "Player", "AXIS(") && scripts_of(st, find(st, "Player")).matches("AXIS(").count() >= 2)),
    s(ADD, "Colliders", "To notice touching, things need a collider. Select Coin, then + Object → Collider2D: it goes on the coin, its size. Then select Player and do the same.", Some(|st, _, _| has_child(st, find(st, "Player"), ObjectKind::Collider2D) && has_child(st, find(st, "Coin"), ObjectKind::Collider2D))),
    s(EVENTS, "A touch", "Select Player; in Events, Add event → Collision → Start.", Some(|st, _, _| says(st, "Player", "ON_COLLIDE_START("))),
    s(SCRIPT, "Pick it up", "on_collide_start(other) runs when Player starts touching something; other is what it touched. Inside it, type:\n\n    PRINT(\"got a coin\")\n    DESTROY(other)", Some(|st, _, _| says(st, "Player", "DESTROY("))),
    s(PLAY, "Try it", "Play and touch the coin with the ball. Stop when it's gone.", Some(played)),
    s(&["ui:console", "ui:status"], "The Console", "PRINT's lines show in the Console. If a script has a mistake, it's here in red with its line: click it to go there. The script with the mistake stops; the rest of the game goes on.", None),
    s(SCRIPT, "Help as you go", "Hover a command in a script (like AXIS) to see what it does, or middle-click it for its page. F1 opens the GEX Docs: every command, with examples.", None),
    s(VIEW, "More coins", "Coins are objects like any other: select Coin and press Ctrl+D to make another, and move it. Each copy has its own collider and the player's script picks them all up. (Tutorial 3 shows a better way: one coin blueprint, placed many times.)", None),
    s(&[], "Your game", "That's a game: input, movement, touching, and something happening. Finish keeps it as a project of your own, on the start screen with your others.", None),
];

static FURTHER: [Step; 15] = [
    s(&[], "Going further", "This one is about the parts of GEX that take a while to get: blueprints placed many times, objects talking to each other, timers, the origin, solids and colliders, and data that lasts. The project already has a player that moves (with arrow keys) and picks up coins.", None),
    s(ASSETS, "Blueprints, placed many times", "coin.jblueprint is a coin of its own: a blueprint. The Coin in the level is an instance of it: change the blueprint and every coin changes. Drag coin.jblueprint from Assets into the view twice.", Some(|st, _, _| st.tree.objects.values().filter(|n| n.instance_of.as_deref() == Some("res://blueprints/coin.jblueprint")).count() >= 3)),
    s(TREE, "Instances", "Each placed coin is its own object: move it, or change a property of only this one in Properties. Right-click one → Open its blueprint to change them all. In the blueprint's Properties, Object type puts it in + Object like a kind of object of its own.", None),
    s(EVENTS, "Talking: an event of your own", "When a coin is taken, Main should count it. Select Main; in Events, Add event → Custom, call it coin_taken and add it.", Some(|st, _, _| says(st, "Main", "ON_COIN_TAKEN("))),
    s(SCRIPT, "Count them", "Variables written at the top of a script, outside any DEF, belong to the object. Make main_coin_taken.jlb read:\n\n    score = 0\n\n    DEF on_coin_taken() {\n    \tGLOBAL score += 1\n    \tSET(\"Score\", \"text\", \"Score: \" + score)\n    }\n\nInside a DEF, GLOBAL changes the object's variable (without it, score would be a new one just for that run). \"Score\" is a path: the Score label inside Main.", Some(|st, _, _| {
        says(st, "Main", "SET(") && says(st, "Main", "SCORE")
    })),
    s(TREE, "Send it", "Now the player has to say so. Select Player and open its player_collide_start script (Events, double-click it), and add this line in on_collide_start:\n\n    EMIT(\"coin_taken\")\n\nEMIT runs on_coin_taken on every object that has it. SEND(object, \"coin_taken\") runs it on one.", Some(|st, _, _| {
        says(st, "Player", "EMIT(") || says(st, "Player", "BROADCAST(")
    })),
    s(PLAY, "Try it", "Play and pick up the coins: the score counts.", Some(played)),
    s(TREE, "Paths", "Commands that take an object take a path. From Main, \"Score\" is its child; from the player, the same label is \"../Score\" (.. is the parent), and \"/Main/Score\" works from anywhere. SELF is the object the script is on.", None),
    s(SCRIPT, "Timers", "Main's script can make coins: add these to it (outside the other DEF):\n\n    DEF on_create() {\n    \tTIMER(\"spawn\", 2, TRUE)\n    }\n\n    DEF on_timer_spawn() {\n    \tSPAWN(\"res://blueprints/coin.jblueprint\", RANDOM(80, 1200), RANDOM(80, 640))\n    }\n\non_create runs once at the start; TIMER calls on_timer_spawn every 2 seconds.", Some(|st, _, _| {
        says(st, "Main", "TIMER(") && says(st, "Main", "SPAWN(")
    })),
    s(PLAY, "Try it", "Play: a coin every two seconds. Stop when you've seen it.", Some(played)),
    s(&["tip:Origin: they move"], "The origin", "Every object turns and sizes around its origin, a point of its own picture (the handles sit on it), and the objects inside it are placed from it. Switch to Origin here, then the move and turn handles move the origin itself: the drawing stays where it is.", None),
    s(PROPS, "Solid and colliders", "Two different things. A Collider2D only notices touches (on_collide_start, COLLIDING()). Solid (on sprites, canvases and tile maps) is a wall: MOVE stops at it. And each switch does one thing only: a hidden object still collides, Clickable alone decides whether it gets the mouse, Lit alone decides lighting.", None),
    s(ASSETS, "Data that lasts", "GLOBAL.name variables (the Data tab here) belong to the whole game. REMEMBER(\"lives\", 3) and RECALL(\"lives\") keep a value when the blueprint changes; SAVE_DATA and LOAD_DATA keep it after the game closes.", None),
    s(&["ui:menubar"], "Finding out more", "View → GEX Docs has every command, with examples; View → Profiler shows what takes the time in a running game. Middle-click anything in GEX, or a command in a script, for its documentation.", None),
    s(&[], "That's the lot", "Keep it as a project of your own, or leave it: either way the tutorials stay on the start screen and in Help.", None),
];

// ---------------------------------------------------------------- the projects

const MAIN_1: &str = r#"(
  format: 1,
  root: (name: "Main", kind: Some(Object2D), children: []),
)
"#;

const MAIN_2: &str = r#"(
  format: 1,
  root: (
    name: "Main",
    kind: Some(Object2D),
    children: [
      (name: "Player", kind: Some(Sprite2D), transform: Some((position: (320.0, 360.0, 0.0))),
        props: {"width": Num(48.0), "height": Num(48.0), "texture": Res("res://assets/ball.png")}),
      (name: "Coin", kind: Some(Sprite2D), transform: Some((position: (880.0, 360.0, 0.0))),
        props: {"width": Num(24.0), "height": Num(24.0), "color": Color((0.95, 0.78, 0.2, 1.0))}),
    ],
  ),
)
"#;

const MAIN_3: &str = r#"(
  format: 1,
  root: (
    name: "Main",
    kind: Some(Object2D),
    children: [
      (name: "Player", kind: Some(Sprite2D), transform: Some((position: (320.0, 360.0, 0.0))),
        props: {"width": Num(48.0), "height": Num(48.0), "texture": Res("res://assets/ball.png")},
        scripts: ["res://blueprints/player_step.jlb", "res://blueprints/player_collide_start.jlb"],
        children: [(name: "Hitbox", kind: Some(Collider2D), props: {"width": Num(48.0), "height": Num(48.0)})]),
      (name: "Coin", instance: Some("res://blueprints/coin.jblueprint"), transform: Some((position: (880.0, 360.0, 0.0)))),
      (name: "Score", kind: Some(Label), transform: Some((position: (20.0, 16.0, 0.0))), props: {"text": Text("Score: 0")}),
    ],
  ),
)
"#;

const COIN_3: &str = r#"(
  format: 1,
  root: (
    name: "Coin",
    kind: Some(Sprite2D),
    props: {"width": Num(24.0), "height": Num(24.0), "color": Color((0.95, 0.78, 0.2, 1.0))},
    children: [(name: "Hitbox", kind: Some(Collider2D), props: {"width": Num(24.0), "height": Num(24.0)})],
  ),
)
"#;

const STEP_3: &str = ">> Player's script. `self` is the object.\n\nDEF on_step(dt) {\n\tx += AXIS(\"left\", \"right\") * 300 * dt\n\ty += AXIS(\"up\", \"down\") * 300 * dt\n}\n";
/// The main blueprint's script tutorial 3 ends with (its test types it in).
#[cfg(test)]
const COIN_TAKEN_3: &str = "score = 0\n\nDEF on_coin_taken() {\n\tGLOBAL score += 1\n\tSET(\"Score\", \"text\", \"Score: \" + score)\n}\n\nDEF on_create() {\n\tTIMER(\"spawn\", 2, TRUE)\n}\n\nDEF on_timer_spawn() {\n\tSPAWN(\"res://blueprints/coin.jblueprint\", RANDOM(80, 1200), RANDOM(80, 640))\n}\n";

/// The scripts the tutorials have you write (for tests).
#[cfg(test)]
pub fn scripts_for_tests() -> Vec<(&'static str, &'static str)> {
    vec![("step", STEP_3), ("touch", TOUCH_3), ("coin taken", COIN_TAKEN_3)]
}

const TOUCH_3: &str = ">> Player's script. `self` is the object.\n\nDEF on_collide_start(other) {\n\tDESTROY(other)\n}\n";
const BALL: &[u8] = include_bytes!("demo/assets/ball.png");

/// Where a tutorial's project is made (afresh each time it starts).
fn dir_of(which: usize) -> PathBuf {
    crate::state::config_dir().join("tutorials").join(format!("{}", which + 1))
}

/// Makes the tutorial's project, ready to open.
pub fn make(which: usize) -> Result<Run, String> {
    make_in(dir_of(which), which)
}

fn make_in(dir: PathBuf, which: usize) -> Result<Run, String> {
    let _ = gex_core::disk::remove_dir_all(&dir);
    let name = format!("Tutorial {}: {}", which + 1, TITLES[which].0);
    let p = crate::templates::create_project(&dir, &name)?;
    let mut files: Vec<(&str, &[u8])> = vec![("assets/ball.png", BALL)];
    match which {
        0 => files.push(("blueprints/main.jblueprint", MAIN_1.as_bytes())),
        1 => files.push(("blueprints/main.jblueprint", MAIN_2.as_bytes())),
        _ => files.extend([
            ("blueprints/main.jblueprint", MAIN_3.as_bytes()),
            ("blueprints/coin.jblueprint", COIN_3.as_bytes()),
            ("blueprints/player_step.jlb", STEP_3.as_bytes()),
            ("blueprints/player_collide_start.jlb", TOUCH_3.as_bytes()),
        ]),
    }
    for (path, bytes) in files {
        let full = dir.join(path);
        let _ = gex_core::disk::create_dir_all(full.parent().unwrap_or(&dir));
        gex_core::disk::write(&full, bytes).map_err(|e| format!("{}: {}", full.display(), e))?;
    }
    let mut p = p;
    p.config.main_blueprint = "res://blueprints/main.jblueprint".into();
    p.save()?;
    Ok(Run { which, step: 0, memo: HashMap::new(), asked: false, dir })
}

/// A copy of a finished tutorial's project, as a project of its own in `into` (a new folder).
pub fn keep(run: &Run, into: &Path) -> Result<PathBuf, String> {
    let base = match run.which {
        1 => "My first script",
        _ => "Going further",
    };
    let mut dir = into.join(base);
    let mut n = 2;
    while dir.fs_exists() {
        dir = into.join(format!("{} {}", base, n));
        n += 1;
    }
    copy_dir(&run.dir, &dir).map_err(|e| e.to_string())?;
    let mut p = gex_core::project::Project::open(&dir)?;
    p.config.name = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| base.into());
    p.save()?;
    Ok(dir)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    gex_core::disk::create_dir_all(to)?;
    for e in gex_core::disk::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &t)?;
        } else {
            gex_core::disk::copy(e.path(), t)?;
        }
    }
    Ok(())
}

/// Whether a project folder is one of the tutorials' (not kept on the start screen).
pub fn is_tutorial(dir: &Path) -> bool {
    dir.starts_with(crate::state::config_dir().join("tutorials"))
}

// ---------------------------------------------------------------- the pop-up

/// The step's pop-up and its line; what ended, when it did.
pub fn show(ctx: &egui::Context, run: &mut Run, st: &EditorState) -> Option<End> {
    let all = steps(run.which);
    let step = &all[run.step.min(all.len() - 1)];
    // Done what it asked: on to the next.
    if let Some(done) = step.done {
        let first = !run.asked;
        run.asked = true;
        if done(st, &mut run.memo, first) && run.step + 1 < all.len() {
            // Typed into a script: it waits until the typing stops for a moment (not on
            // the first letters that happen to fit).
            let now = ctx.input(|i| i.time);
            let text = typing(st);
            if run.memo.get("text") != Some(&text) {
                run.memo.insert("text", text);
                run.memo.insert("since", now);
            }
            let wait = if std::ptr::eq(step.at, SCRIPT) { 1.5 } else { 0.0 } - (now - run.memo["since"]);
            if wait <= 0.0 {
                run.step += 1;
                run.memo.clear();
                run.asked = false;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
        }
    }
    let step = &all[run.step.min(all.len() - 1)];
    let screen = ctx.content_rect();
    let target = step.at.iter().find_map(|p| crate::docs::find(ctx, p)).map(|r| r.intersect(screen)).filter(|r| r.is_positive());
    let size_id = egui::Id::new("tutorial box size");
    let size: Vec2 = ctx.data(|d| d.get_temp(size_id)).unwrap_or(Vec2::new(360.0, 200.0));
    let gap = 48.0;
    let fits = |r: Rect| screen.shrink(8.0).contains_rect(r) && r.top() >= screen.top() + 30.0;
    let place = |t: Rect| -> (Pos2, bool) {
        // Beside it, then under or over it; a big area gets the box in its own corner.
        // (Clear of the menu bar, which steps often need.)
        let y = (t.center().y - size.y / 2.0).clamp(screen.top() + 36.0, (screen.bottom() - size.y - 8.0).max(screen.top() + 36.0));
        let x = (t.center().x - size.x / 2.0).clamp(screen.left() + 8.0, screen.right() - size.x - 8.0);
        for (p, line) in [
            (Pos2::new(t.right() + gap, y), true),
            (Pos2::new(t.left() - gap - size.x, y), true),
            (Pos2::new(x, t.bottom() + gap), true),
            (Pos2::new(x, t.top() - gap - size.y), true),
        ] {
            if fits(Rect::from_min_size(p, size)) && t.area() < screen.area() * 0.3 {
                return (p, line);
            }
        }
        (Pos2::new(t.right() - size.x - 24.0, t.bottom() - size.y - 24.0).max(screen.min + Vec2::splat(8.0)), false)
    };
    let (pos, line) = match target {
        Some(t) => place(t),
        // (Low in the window, clear of the middle of the scene.)
        None => (Pos2::new(screen.center().x - size.x / 2.0, (screen.bottom() - size.y - 64.0).max(screen.top() + 36.0)), false),
    };
    let mut end = None;
    let mut go: i32 = 0;
    let last = run.step + 1 == all.len();
    let r = egui::Area::new(egui::Id::new("tutorial box")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::window(ui.style()).inner_margin(14.0).stroke(Stroke::new(1.5, theme::accent())).show(ui, |ui| {
            ui.set_width(330.0);
            ui.label(RichText::new(format!("Tutorial {} · {} of {}", run.which + 1, run.step + 1, all.len())).small().color(theme::text_dim()));
            ui.label(RichText::new(step.title).size(17.0).strong().color(theme::accent()));
            ui.add_space(4.0);
            for line in step.text.lines() {
                if let Some(code) = line.strip_prefix("    ") {
                    ui.label(RichText::new(code.replace('\t', "    ")).monospace().color(theme::green()));
                } else if line.is_empty() {
                    ui.add_space(4.0);
                } else {
                    ui.label(line);
                }
            }
            if !step.at.is_empty() && target.is_none() {
                ui.label(RichText::new("(What this is about isn't on the screen just now.)").small().color(theme::text_dim()));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(run.step > 0, egui::Button::new("Back")).clicked() {
                    go = -1;
                }
                if last {
                    match run.which {
                        0 => {
                            if theme::primary_button(ui, "Finish", theme::accent_dim()).clicked() {
                                end = Some(End::Leave);
                            }
                        }
                        1 => {
                            if theme::primary_button(ui, "Finish", theme::accent_dim()).tip("Keeps it as a project of your own").clicked() {
                                end = Some(End::Keep);
                            }
                        }
                        _ => {
                            if theme::primary_button(ui, "Keep it as a project", theme::accent_dim()).clicked() {
                                end = Some(End::Keep);
                            }
                            if ui.button("Leave").clicked() {
                                end = Some(End::Leave);
                            }
                        }
                    }
                } else {
                    let label = if step.done.is_some() { "Skip" } else { "Next" };
                    if ui.button(label).tip(if step.done.is_some() { "Goes on without doing it (later steps may need it)" } else { "The next step" }).clicked() {
                        go = 1;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(RichText::new("Leave the tutorial").small()).tip("Back to the start screen (this tutorial's project goes)").clicked() {
                            end = Some(End::Leave);
                        }
                    });
                }
            });
        });
    });
    let rect = r.response.rect;
    ctx.data_mut(|d| d.insert_temp(size_id, rect.size()));
    if go != 0 {
        run.step = (run.step as i32 + go).clamp(0, all.len() as i32 - 1) as usize;
        run.memo.clear();
        run.asked = false;
    }
    // The line, from the box to what it's about, which is outlined.
    if let Some(t) = target {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tutorial line")));
        let c = theme::accent();
        p.rect_stroke(t.expand(3.0), 4.0, Stroke::new(2.0, c), egui::StrokeKind::Outside);
        if line {
            let to = Pos2::new(rect.center().x.clamp(t.left(), t.right()), rect.center().y.clamp(t.top(), t.bottom()));
            let from = Pos2::new(to.x.clamp(rect.left(), rect.right()), to.y.clamp(rect.top(), rect.bottom()));
            p.line_segment([from, to], Stroke::new(2.0, c));
            p.circle_filled(to, 4.5, c);
            p.circle_filled(from, 3.0, c);
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gex_script::{Game, LogKind};

    /// Runs a project's main blueprint with the right arrow held, and gives the game back.
    fn run_right(dir: &std::path::Path, frames: usize) -> Game {
        let p = gex_core::project::Project::open(dir).unwrap();
        let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
        for _ in 0..frames {
            g.frame(1.0 / 60.0, ["right".to_string()].into(), [0.0; 2], HashSet::new());
        }
        let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
        assert!(errs.is_empty(), "{:#?}", errs);
        g
    }

    /// What tutorials 2 and 3 have you write works, on the projects they start from.
    #[test]
    fn the_tutorials_games_work() {
        let base = std::env::temp_dir().join(format!("gex-tutorials-{}", gex_core::disk::pid()));
        // 2: the scripts as typed, and the colliders added.
        let dir = base.join("2");
        super::make_in(dir.clone(), 1).unwrap();
        let bp = dir.join("blueprints/main.jblueprint");
        let text = gex_core::disk::read_to_string(&bp).unwrap()
            .replace(r#""texture": Res("res://assets/ball.png")}),"#, r#""texture": Res("res://assets/ball.png")}, scripts: ["res://blueprints/player_step.jlb", "res://blueprints/player_collide_start.jlb"], children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(48.0), "height": Num(48.0)})]),"#)
            .replace(r#""color": Color((0.95, 0.78, 0.2, 1.0))}),"#, r#""color": Color((0.95, 0.78, 0.2, 1.0))}, children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(24.0), "height": Num(24.0)})]),"#);
        gex_core::disk::write(&bp, text).unwrap();
        gex_core::disk::write(dir.join("blueprints/player_step.jlb"), "DEF on_step(dt) {\n\tx += AXIS(\"left\", \"right\") * 300 * dt\ny += AXIS(\"up\", \"down\") * 300 * dt\n}\n").unwrap();
        gex_core::disk::write(dir.join("blueprints/player_collide_start.jlb"), "DEF on_collide_start(other) {\n\tPRINT(\"got a coin\")\n\tDESTROY(other)\n}\n").unwrap();
        let g = run_right(&dir, 150);
        let t = g.tree();
        assert!(t.find_path(None, "Main/Coin").is_none(), "the coin was picked up");
        drop(t);
        // 3: counting with an event of Main's own, and a timer spawning coins.
        let dir = base.join("3");
        super::make_in(dir.clone(), 2).unwrap();
        let bp = dir.join("blueprints/main.jblueprint");
        let text = gex_core::disk::read_to_string(&bp).unwrap().replacen(r#"kind: Some(Object2D),"#, r#"kind: Some(Object2D), scripts: ["res://blueprints/main_coin_taken.jlb"],"#, 1);
        gex_core::disk::write(&bp, text).unwrap();
        gex_core::disk::write(dir.join("blueprints/main_coin_taken.jlb"), super::COIN_TAKEN_3).unwrap();
        let touch = dir.join("blueprints/player_collide_start.jlb");
        let t = gex_core::disk::read_to_string(&touch).unwrap().replace("DESTROY(other)", "DESTROY(other)\n\tEMIT(\"coin_taken\")");
        gex_core::disk::write(&touch, t).unwrap();
        let g = run_right(&dir, 200);
        let t = g.tree();
        let score = t.find_path(None, "Main/Score").unwrap();
        // (At least 1: a coin the timer drops at random can land in the player's way too.)
        let n: u32 = t.objects[score].text("text").trim_start_matches("Score: ").parse().unwrap_or(0);
        assert!(n >= 1, "{}", t.objects[score].text("text"));
        // The one there from the start was picked up; the timer's is picked up too or still lies there.
        let coins = t.objects.values().filter(|n| n.name.to_lowercase().starts_with("coin")).count();
        assert!(n as usize + coins >= 2, "coins spawn");
        drop(t);
        let _ = gex_core::disk::remove_dir_all(&base);
    }
}
