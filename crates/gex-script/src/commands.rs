//! Engine commands available to every script, ALL CAPS like the rest of .jlb's built-ins.
//! Wherever a command takes an object, it accepts an object id (a number), a path text
//! ("Gun", "../Enemy", "/Level/Door"; relative to the running object), or NULL for the
//! running object itself.

use std::cell::RefCell;
use std::rc::Rc;

use gex_core::{blueprint, ObjectId, Variant};
use jlb::embed::{as_f64, list_table, num};
use jlb::host::Host;
use jlb::value::{display, err};
use jlb::{Interp, Value, R};

use crate::convert::{id_value, to_value, to_variant, value_id};
use crate::world::{Pending, Timer, WorldState};

/// (name, inputs, what it does) — the editor shows these as help and completions.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("OBJECT", "(path)", "the object at a path (relative to this one), or by bare name anywhere in the blueprint, or NULL"),
    ("GET", "(object, property)", "a property of another object"),
    ("SET", "(object, property, value)", "changes a property of another object"),
    ("OBJECTS", "(group)", "every object in a group, as a table of ids"),
    ("CHILDREN", "(object)", "an object's children, as a table of ids"),
    ("PARENT", "(object)", "an object's parent, or NULL"),
    ("NAME_OF", "(object)", "an object's name"),
    ("PATH_OF", "(object)", "an object's full path"),
    ("SPAWN", "(blueprint, x, y, z, parent, [values])", "adds an instance of a blueprint file; gives its id. A last table like [hp: 5, speed: 300] sets those variables of its scripts (or properties) before on_create"),
    ("DESTROY", "(object)", "removes an object (at the end of the frame); runs on_destroy"),
    ("SEND", "(object, event, inputs...)", "runs on_<event>(inputs...) on one object"),
    ("EMIT", "(event, inputs...)", "runs on_<event>(inputs...) on every object that has it"),
    ("BROADCAST", "(event, inputs...)", "the same as EMIT: every object with on_<event> receives it"),
    ("TIMER", "(name, seconds, repeat)", "runs on_timer(name) and on_timer_<name>() later"),
    ("TWEEN", "(object, property, to, seconds, ease)", "slides a number, position or color to a new value; ease: linear, in, out (default), in_out, back, bounce, elastic; then on_tween_end(property)"),
    ("VIDEO_PLAY", "(object)", "plays a Sprite2D's video (from the start if it had finished): sets its video_playing"),
    ("VIDEO_PAUSE", "(object)", "pauses a Sprite2D's video where it is"),
    ("VIDEO_SEEK", "(object, seconds)", "jumps a Sprite2D's video (and its sound) to that time"),
    ("VIDEO_TIME", "(object)", "where a Sprite2D's video is, in seconds"),
    ("VIDEO_LENGTH", "(object)", "how long a Sprite2D's video is, in seconds (0 until it's open)"),
    ("TWEEN_STOP", "(object, property)", "stops an object's tweens (just that property's, if given), leaving the value where it is"),
    ("TIMER_STOP", "(name)", "cancels this object's timer"),
    ("COLLIDING", "(object)", "the objects touching this one right now (colliders, bodies, and anything solid: solid tiles and sprites), as a table of ids; for the object running the script, where the script has just moved it"),
    ("MOVE", "(object, dx, dy, dz)", "moves a body, sliding along walls; gives TRUE when it's on the floor after"),
    ("IMPULSE", "(object, x, y, z)", "adds to a dynamic body's velocity at once (a kick or a jump), whatever its mass"),
    ("RAYCAST", "(x, y, dx, dy, length, ignore, layers)", "the first 2D body along a line: [object:, x:, y:, nx:, ny:, distance:] or NULL; layers (like \"world, enemies\") limits what it can hit"),
    ("RAYCAST_3D", "(x, y, z, dx, dy, dz, length, ignore, layers)", "the same in 3D"),
    ("DISTANCE", "(a, b)", "how far apart two objects are"),
    ("HEIGHT_AT", "(terrain, x, z)", "how high a terrain Mesh3D's ground is at a world x, z (the world y there), or NULL off its edges"),
    ("PLAY_SOUND", "(file, volume, pitch, pan, echo)", "plays a sound file once (res:// or hl2://...); pan -1 left to 1 right, echo 0 to 1; gives its id"),
    ("ACHIEVE", "(name)", "unlocks an achievement: kept on this computer and sent to Steam, Newgrounds, Game Jolt, Game Center and Google Play Games where it's set up (Project settings → Online); gives TRUE the first time, and runs on_achievement(name)"),
    ("ACHIEVED", "(name)", "TRUE if an achievement has been unlocked (on this computer)"),
    ("ACHIEVEMENTS", "()", "every achievement unlocked so far, as a table of names"),
    ("POST_SCORE", "(board, score, shown)", "posts a score to a board: the best is kept on this computer and it goes to Newgrounds, Game Jolt, Game Center and Google Play Games where the board's set up; shown is how it reads (\"1:23\")"),
    ("BEST_SCORE", "(board)", "the best score posted to a board on this computer, or NULL"),
    ("ONLINE_LOGIN", "(service, name, token)", "signs in: \"newgrounds\" opens its sign-in page; \"gamejolt\" takes the player's name and game token; then on_online(service, \"login\", ok, message)"),
    ("ONLINE_USER", "(service)", "the signed-in player's name on a service (newgrounds, gamejolt, steam, game_center, google_play), or NULL"),
    ("SFX", "(kind, seed, volume, pitch)", "plays a new retro sound effect made on the spot: coin, laser, explosion, powerup, hurt, jump, blip or random (a seed gives the same sound each time); or a .sfx file, a little different each time; gives its id"),
    ("STOP_SOUND", "(id)", "stops a sound from PLAY_SOUND (NULL stops every sound)"),
    ("PLAY", "(object)", "starts a Sound object, or starts a Timer over"),
    ("STOP", "(object)", "stops a Sound object or a Timer"),
    ("MUSIC", "(file, volume)", "plays a looping music track, replacing the last one (\"\" stops it)"),
    ("VOLUME", "(level)", "the master volume, 0 to 1"),
    ("BURST", "(object, count)", "a Particles2D or Particles3D throws out this many particles at once (an explosion, a puff)"),
    ("RAGDOLL", "(object, vx, vy, vz)", "a Mesh3D with a skinned model (a character) goes limp and falls as a ragdoll, starting at that velocity; IMPULSE shoves it"),
    ("USE_DOOR", "(door, open)", "opens or closes one of a map's doors (in the group map_doors); with no second input, toggles it"),
    ("MAP_ENTITIES", "(map, classname)", "the entities in a map (a Mesh3D showing a .bsp): a table of [classname:, name:, x:, y:, z:, rotation_y:, keys:, bounds:] (keys holds every setting as written; bounds is a brush entity's box, like a ladder's); classname picks one kind, \"info_player*\" any that start so"),
    ("PLAY_CLIP", "(animator, clip)", "an Animator plays one of its clips (made in the Timeline) from the start; on_clip_end(clip) runs on its parent when it ends"),
    ("STOP_CLIP", "(animator)", "stops an Animator's clip where it is"),
    ("CLIP_PLAYING", "(animator)", "the name of the clip an Animator is playing, or NULL"),
    ("ANIMATE", "(object, name, restart)", "plays an animation: a Sprite2D's (from its animations property) or a model's; the one already playing carries on unless restart is TRUE"),
    ("ANIMATIONS", "(object)", "the names of a Mesh3D model's animations"),
    ("TILE", "(object, col, row)", "a TileMap2D's tile id at a cell (-1 = empty)"),
    ("SET_TILE", "(object, col, row, id)", "changes a tile (-1 clears it)"),
    ("TILE_AT", "(object, x, y)", "the cell under a world position: [col:, row:]"),
    ("FIND_PATH", "(tilemap, x1, y1, x2, y2)", "a walkable path through a TileMap2D: a table of [x:, y:] points, or NULL"),
    ("SAVE_DATA", "(name, value)", "keeps a value (a table, number, text...) on disk between runs"),
    ("LOAD_DATA", "(name)", "a value kept with SAVE_DATA, or NULL"),
    ("DELETE_DATA", "(name)", "forgets a value kept with SAVE_DATA"),
    ("DRAW_RECT", "(x, y, w, h, color, filled, [options])", "draws a rectangle this frame (2D world); options: [layer:, rotation:, blend:]. Every DRAW_* also takes screen: TRUE (in the window's pixels over everything, as in on_draw_gui) and target: a Canvas2D or surface to draw into"),
    ("DRAW_LINE", "(x1, y1, x2, y2, color)", "draws a line this frame"),
    ("DRAW_CIRCLE", "(x, y, radius, color, filled, [options])", "draws a circle this frame; options: [layer:, blend:]"),
    ("DRAW_TEXT", "(x, y, text, size, color, [options])", "draws text this frame (tags like [color=red] work); options: [layer:, font:, align:, valign:, wrap:, outline:, outline_color:, rotation:, scale:]"),
    ("DRAW_IMAGE", "(file, x, y, w, h, [options])", "draws an image this frame; options as DRAW_SPRITE"),
    ("DRAW_SPRITE", "(file, x, y, [options])", "draws a picture this frame at its own size: options [frame:, hframes:, vframes:, region: [x, y, w, h], w:, h:, scale:, scale_x:, scale_y:, rotation:, pivot_x:, pivot_y:, color:, alpha:, layer:, blend:, flip_h:, flip_v:, brightness:, hue:, saturation:, invert:, shader:, values: [a, b, c, d], filter:, lit:]"),
    ("LOADING_PROGRESS", "()", "0 to 1: how much of the pictures being got ready (everything in the project when the game starts, and PRELOADs) is ready; 1 when nothing's loading. A loading screen can wait for 1"),
    ("PRELOAD", "(files...)", "gets pictures ready in the background so they show without a pause the first time: files, a table of them, or a folder (every picture in it)"),
    ("IMAGE_SIZE", "(file)", "a picture's size in pixels: [w:, h:] (NULL if it can't be read)"),
    ("SET_PICTURE", "(object, file)", "gives a Sprite2D another picture the way the editor does: its size (one frame of it) and its origin (from its sprite settings) come with it"),
    ("OBJECTS_AT", "(x, y, precise)", "the 2D objects at a world point (sprites by their picture, labels by their text, colliders and bodies by their shape), the one on top first; precise: only a sprite's visible pixels"),
    ("OBJECTS_IN", "(x, y, w, h)", "the 2D objects whose box overlaps a world rectangle (x, y its top-left corner), the one on top first"),
    ("TEXT_SIZE", "(text, size, font, wrap)", "how big text is drawn, as [w:, h:] in pixels: laid out exactly as a Label2D or DRAW_TEXT does it (size 16 and the built-in font if left out; wrap: the width it wraps at)"),
    ("HAS_GLOBAL", "(name)", "TRUE once GLOBAL name has been made (reading one that hasn't is an error)"),
    ("GLOBAL_OR", "(name, fallback)", "GLOBAL name's value, or fallback when it hasn't been made"),
    ("READ_FILE", "(file)", "a text file of the project (res://...) as text, or NULL if it can't be read"),
    ("READ_JSON", "(file)", "a JSON file of the project read into tables and values, or NULL if it can't be read"),
    ("POINT_ON", "(object, x, y, precise)", "TRUE when a 2D world point is on an object: a Sprite2D's picture (precise: only its visible pixels), a Collider2D's or Body2D's shape, a Label2D's text"),
    ("KEY_DOWN", "(key)", "TRUE while a key is held (mouse buttons: \"mouse_left\", \"mouse_right\", \"mouse_middle\")"),
    ("KEY_PRESSED", "(key)", "TRUE on the frame a key went down"),
    ("KEY_RELEASED", "(key)", "TRUE on the frame a key went up"),
    ("MOUSE_SCREEN_X", "()", "mouse x in screen space: the game window's pixels, (0, 0) its top-left, whatever the camera does (what on_draw_gui and screen: TRUE draw in)"),
    ("MOUSE_SCREEN_Y", "()", "mouse y in screen space"),
    ("TO_SCREEN", "(x, y)", "a 2D world point in screen space, as [x:, y:]"),
    ("TO_WORLD", "(x, y)", "a screen-space point in the 2D world, as [x:, y:]"),
    ("CLEAR_CANVAS", "(canvas, color)", "empties a Canvas2D or surface (fills it with color, or its clear_color / see-through)"),
    ("SURFACE_CREATE", "(w, h)", "makes a picture to draw into (DRAW_* with target: it) that keeps what's drawn; gives its name, which DRAW_SPRITE / textures take like a file"),
    ("SURFACE_FREE", "(surface)", "lets go of a surface made with SURFACE_CREATE"),
    ("POST_SHADER", "(file, [a, b, c, d])", "runs a full-screen shader (.wgsl with fn post(color, uv, time, values)) over the finished picture, with four values it reads as values.x...w; NULL turns it off"),
    ("SET_CURSOR", "(file, x, y)", "draws a picture as the mouse pointer (x, y: its hot spot, in its pixels); \"hidden\" hides the pointer; NULL brings the normal one back"),
    ("MOUSE_X", "()", "mouse x in game coordinates"),
    ("MOUSE_Y", "()", "mouse y in game coordinates"),
    ("MOUSE_WHEEL", "()", "how far the wheel turned this frame"),
    ("MOUSE_LOCK", "(on)", "hides the mouse and keeps it in the window, for mouse-look (Escape frees it in the editor)"),
    ("MOUSE_DX", "()", "how far the mouse moved sideways this frame, in screen pixels (works while locked)"),
    ("MOUSE_DY", "()", "how far the mouse moved up or down this frame (down is positive)"),
    ("AXIS", "(name) or (key_minus, key_plus)", "a gamepad stick or trigger, -1 to 1: left_x, left_y, right_x, right_y, lt, rt. With two keys: -1 while the first is held, 1 for the second, 0 for both or neither (x += AXIS(\"a\", \"d\") * speed * dt)"),
    ("DELTA_TIME", "()", "seconds since the last frame"),
    ("GAME_TIME", "()", "seconds since the game started"),
    ("CHANGE_BLUEPRINT", "(blueprint, fade, color)", "switches to another blueprint file; with fade (seconds) the screen fades to color (default black) and back"),
    ("REMEMBER", "(name, value)", "keeps a value while the game runs, across CHANGE_BLUEPRINT (lives, score, inventory)"),
    ("RECALL", "(name)", "a value kept with REMEMBER, or NULL"),
    ("SHAKE", "(strength, seconds)", "shakes the camera: strength in pixels (2D), dying away over seconds"),
    ("PAUSE", "(on)", "pauses the game (TRUE) or carries on (FALSE): only objects in the group while_paused keep running, for a pause menu"),
    ("PAUSED", "()", "TRUE while the game is paused"),
    ("TIME_SCALE", "(scale)", "how fast game time runs: 1 normal, 0.3 slow motion, 2 double; with no input, gives the current scale"),
    ("FULLSCREEN", "(on)", "switches the game window to full screen (TRUE) or back (FALSE); with no input, gives whether it is"),
    ("WINDOW_TITLE", "(text)", "changes the game window's title"),
    ("WINDOW_BORDERS", "(on)", "shows (TRUE) or hides (FALSE) the game window's title bar and edges"),
    ("WINDOW_ON_TOP", "(on)", "keeps the game window in front of other windows (TRUE) or not (FALSE)"),
    ("WINDOW_CLICK_THROUGH", "(on)", "lets clicks go through the game window to what's behind it (TRUE) or not (FALSE)"),
    ("WINDOW_POSITION", "(x, y)", "moves the game window to x, y on the screen (in pixels)"),
    ("WINDOW_ICON", "(picture)", "changes the game window's icon to a picture in the project"),
    ("WINDOW_MINIMIZE", "(on)", "minimizes the game window (TRUE) or brings it back (FALSE)"),
    ("QUIT", "()", "stops the game"),
    ("SET_GRAPHICS", "(setting, value)", "changes a project graphics setting while the game runs (render_scale, shadows, bloom, tonemap, exposure, saturation, vignette...; see Project settings)"),
    ("GRAPHICS", "(setting)", "a graphics setting's value; with no input, a table of all of them"),
    ("SET_PHYSICS", "(setting, value)", "changes a project physics setting while the game runs (gravity_2d, gravity_3d, tick_rate, solver_iterations, max_slope...)"),
    ("PHYSICS", "(setting)", "a physics setting's value; with no input, a table of all of them"),
    ("SET_DISPLAY", "(setting, value)", "changes a display setting while the game runs: width, height (the resolution), window_scale, fullscreen, resizable, scale_mode, scale_filter, bar_color"),
    ("DISPLAY", "(setting)", "a display setting's value; with no input, a table of all of them"),
    ("SAVE_DISPLAY", "(keep)", "keeps the current display settings for the next time the game starts (an options menu's Apply); FALSE forgets them"),
    ("SET_ACTION", "(action, keys)", "gives an input action new keys (a list or a text like \"space, w\"), for key rebinding; no keys removes it"),
    ("ACTION", "(action)", "an input action's keys as a list; with no input, a table of every action"),
    ("HOST_GAME", "(port)", "starts a multiplayer game other players can join (port 7777 if left out); you're player 1"),
    ("JOIN_GAME", "(address, port)", "joins a multiplayer game someone hosts (\"192.168.1.20\", \"localhost\", \"host:port\"); then on_connected(id), or on_join_failed(reason)"),
    ("LEAVE_GAME", "()", "leaves the multiplayer game, or stops hosting it"),
    ("ONLINE", "()", "TRUE while hosting or in someone's game"),
    ("IS_HOST", "()", "TRUE while hosting"),
    ("MY_ID", "()", "your player number: 1 for the host, 2, 3... for players who join; 0 when not online"),
    ("PLAYERS", "()", "every player's number (yours too), as a table"),
    ("NET_EMIT", "(event, inputs...)", "runs on_<event>(inputs...) on every object in every other player's game"),
    ("NET_SEND", "(player, event, inputs...)", "runs on_<event>(inputs...) on every object in one player's game"),
    ("SENDER", "()", "in an event from another player's game: that player's number (NULL otherwise)"),
    ("NET_SPAWN", "(blueprint, x, y, z, parent)", "SPAWN for everyone: the instance appears in every player's game and follows yours (position, rotation, size, visibility and properties); gives its id"),
    ("NET_SYNC", "(object)", "shares an object placed in the blueprint so it's the same in every game; the host's game moves it until SET_OWNER"),
    ("OWNER", "(object)", "the number of the player whose game moves a shared object"),
    ("IS_MINE", "(object)", "TRUE when your game moves this object: one you shared, or any that isn't shared; FALSE for other players' copies"),
    ("SET_OWNER", "(object, player)", "hands a shared object to another player's game, which moves it from then on"),
    ("NET_ID", "(object)", "a shared object's name, the same in every game (ids aren't): send it, then NET_OBJECT it"),
    ("NET_OBJECT", "(net_id)", "the object in this game for a NET_ID, or NULL"),
    ("MY_ADDRESS", "()", "this computer's address for friends to join: ZeroTier (or Tailscale) when it has one, otherwise the local network one"),
];

/// Names from before nodes were called objects and scenes blueprints: scripts using them
/// keep working.
pub const OLD_NAMES: &[(&str, &str)] = &[("NODE", "OBJECT"), ("NODES", "OBJECTS"), ("CHANGE_SCENE", "CHANGE_BLUEPRINT")];

pub fn register() {
    let names: Vec<&str> = COMMANDS.iter().map(|c| c.0).chain(OLD_NAMES.iter().map(|o| o.0)).collect();
    jlb::host::register(&names);
    // Scripts are read through GEX's files (in a browser, the game's pack); a neoScript is
    // read as the JLB it runs as.
    jlb::files::set(jlb::files::Files {
        read_to_string: |p| gex_core::fs::read_to_string(p).map(|t| crate::casing::source(&p.to_string_lossy(), t)),
        write: |p, b| gex_core::fs::write(p, b),
        stamp: |p| {
            let m = gex_core::fs::metadata(p).ok()?;
            #[cfg(not(target_arch = "wasm32"))]
            let t = m.modified;
            #[cfg(target_arch = "wasm32")]
            let t = None;
            Some((t, m.len))
        },
    });
}

pub struct EngineHost {
    pub st: Rc<RefCell<WorldState>>,
}

fn target(st: &WorldState, v: Option<&Value>) -> R<ObjectId> {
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
fn find(st: &WorldState, p: &str) -> Option<ObjectId> {
    st.tree.find_path(st.current, p).or_else(|| (!p.contains('/') && !p.is_empty() && p != "..").then(|| st.tree.find_named(p)).flatten())
}

fn text_arg(name: &str, a: &[Value], i: usize) -> R<String> {
    match a.get(i) {
        Some(Value::Text(s)) => Ok(s.to_string()),
        Some(o) => err(format!("{} needs text here, not a {}", name, o.type_name())),
        None => err(format!("{} needs more inputs", name)),
    }
}

/// SPAWN's last input may be a table of starting values: [hp: 5, speed: 300].
fn spawn_vars(a: &[Value]) -> (Vec<Value>, Vec<(String, Value)>) {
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

fn num_arg(a: &[Value], i: usize, default: f64) -> f64 {
    a.get(i).and_then(as_f64).unwrap_or(default)
}

fn ids(list: Vec<ObjectId>) -> Value {
    list_table(list.into_iter().map(id_value).collect())
}

/// An object property by name, including the transform shortcuts that `self` has.
fn get_prop(st: &WorldState, id: ObjectId, k: &str) -> Value {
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

/// Something a script drew this frame (2D world coordinates).
#[derive(Clone, Debug)]
pub enum Draw {
    Sprite(Box<gex_core::render::Sprite>),
    Text(Box<gex_core::render::Label>),
    Line { a: [f32; 2], b: [f32; 2], color: [f32; 4] },
}

/// Draws go on top of the blueprint unless they say otherwise.
const DRAW_LAYER: f32 = 1000.0;

/// An entry of an options table.
fn opt(t: Option<&Rc<jlb::value::Table>>, k: &str) -> Option<Value> {
    t.and_then(|t| t.named.get(k)).map(|s| s.borrow().clone())
}
fn opt_num(t: Option<&Rc<jlb::value::Table>>, k: &str, d: f64) -> f64 {
    opt(t, k).as_ref().and_then(as_f64).unwrap_or(d)
}
fn opt_bool(t: Option<&Rc<jlb::value::Table>>, k: &str, d: bool) -> bool {
    match opt(t, k) {
        None | Some(Value::Null) => d,
        Some(Value::Bool(b)) => b,
        Some(v) => as_f64(&v).is_some_and(|n| n != 0.0),
    }
}
fn opt_text(t: Option<&Rc<jlb::value::Table>>, k: &str) -> String {
    match opt(t, k) {
        Some(Value::Text(s)) => s.to_string(),
        _ => String::new(),
    }
}

/// A command's last input, when it's a table of options; the other inputs.
fn split_opts(a: &[Value]) -> (&[Value], Option<Rc<jlb::value::Table>>) {
    match a.last() {
        Some(Value::Table(t, _)) => (&a[..a.len() - 1], Some(t.clone())),
        _ => (a, None),
    }
}

/// A 2D transform: at (x, y), turned by `rotation` degrees, scaled.
fn place(x: f32, y: f32, rotation: f32, sx: f32, sy: f32) -> glam::Mat4 {
    glam::Mat4::from_scale_rotation_translation(glam::Vec3::new(sx, sy, 1.0), glam::Quat::from_rotation_z(rotation.to_radians()), glam::Vec3::new(x, y, 0.0))
}

/// The look options every drawn picture takes: layer, blend, effects, shader, filter, lit.
fn look(s: &mut gex_core::render::Sprite, o: Option<&Rc<jlb::value::Table>>) {
    s.layer = opt_num(o, "layer", DRAW_LAYER as f64) as f32;
    s.blend = gex_core::render::Blend::from_name(&opt_text(o, "blend"));
    let inv = opt(o, "invert").map(|v| match v { Value::Bool(b) => b as u8 as f64, v => as_f64(&v).unwrap_or(0.0) }).unwrap_or(0.0);
    s.effects = [
        opt_num(o, "brightness", 0.0) as f32,
        (opt_num(o, "hue", 0.0) / 360.0) as f32,
        (1.0 - opt_num(o, "saturation", 1.0)).clamp(-4.0, 1.0) as f32,
        inv.clamp(0.0, 1.0) as f32,
    ];
    s.shader = opt_text(o, "shader");
    if let Some(Value::Table(v, _)) = opt(o, "values") {
        for (i, it) in v.items.iter().take(4).enumerate() {
            s.values[i] = as_f64(&it.borrow()).unwrap_or(0.0) as f32;
        }
    }
    s.pixel = match opt_text(o, "filter").as_str() {
        "pixel" => Some(true),
        "smooth" => Some(false),
        _ => None,
    };
    s.lit = opt_bool(o, "lit", true);
    s.slice = opt_num(o, "slice", 0.0).max(0.0) as f32;
    let a = opt_num(o, "alpha", 1.0) as f32;
    s.color[3] *= a;
}

/// Adds DRAW_* commands' sprites, lines and labels to the blueprint's, in layer order.
pub fn append_draws(draws: &[Draw], list: &mut gex_core::render::RenderList) {
    let (mut sprites, mut labels) = (false, false);
    for d in draws {
        match d {
            Draw::Sprite(s) => {
                list.sprites.push((**s).clone());
                sprites = true;
            }
            Draw::Text(l) => {
                list.labels.push((**l).clone());
                labels = true;
            }
            Draw::Line { a, b, color } => list.lines_2d.push((*a, *b, *color)),
        }
    }
    // (Sprites are put in layer order with the rest by render_list. Stable: the same layer
    // keeps the order things were made / drawn in.)
    let _ = sprites;
    if labels {
        list.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
    }
}

/// Screen-space draws (see WorldState::screen_fix) into the world: over everything, unlit.
pub fn append_screen_draws(draws: &[Draw], fix: glam::Mat4, list: &mut gex_core::render::RenderList) {
    const OVER: f32 = 1.0e6;
    for d in draws {
        match d {
            Draw::Sprite(s) => {
                let mut s = (**s).clone();
                s.model = fix * s.model;
                s.layer += OVER;
                s.lit = false;
                list.sprites.push(s);
            }
            Draw::Text(l) => {
                let mut l = (**l).clone();
                l.model = fix * l.model;
                l.pos = fix.transform_point3(l.pos.extend(0.0)).truncate();
                l.layer += OVER;
                list.labels.push(l);
            }
            Draw::Line { a, b, color } => {
                let p = |q: &[f32; 2]| {
                    let v = fix.transform_point3(glam::Vec3::new(q[0], q[1], 0.0));
                    [v.x, v.y]
                };
                list.lines_2d.push((p(a), p(b), *color));
            }
        }
    }
    if draws.iter().any(|d| matches!(d, Draw::Text(_))) {
        list.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
    }
}

/// Draws into a canvas, in its own pixels.
pub fn append_canvas_draws(draws: &[Draw], c: &mut gex_core::render::CanvasDraw) {
    for d in draws {
        match d {
            Draw::Sprite(s) => c.sprites.push((**s).clone()),
            Draw::Text(l) => c.labels.push((**l).clone()),
            Draw::Line { a, b, color } => c.lines.push((*a, *b, *color)),
        }
    }
    gex_core::render::sort_by_layer(&mut c.sprites);
    c.labels.sort_by(|a, b| a.layer.total_cmp(&b.layer));
}

/// A canvas named by a DRAW_* target or CLEAR_CANVAS: a surface's name, or a Canvas2D (its
/// name, path or id).
fn canvas_target(st: &WorldState, v: &Value) -> R<String> {
    if let Value::Text(t) = v {
        if t.starts_with("@surface:") {
            return if st.surfaces.contains_key(&**t) { Ok(t.to_string()) } else { err(format!("{} was let go of (SURFACE_FREE) or never made", t)) };
        }
    }
    let id = target(st, Some(v))?;
    if st.tree.objects[id].kind != gex_core::ObjectKind::Canvas2D {
        return err(format!("{} isn't a Canvas2D or a surface, so it can't be drawn into", st.tree.objects[id].name));
    }
    Ok(gex_core::render::canvas_key(id))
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

fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None | Some(Value::Null) => default,
        Some(v) => jlb::ops::truth(v).unwrap_or(default),
    }
}

/// Starts a Sound object's stream (restarting it if it's playing).
pub fn play_object(st: &mut WorldState, id: ObjectId) -> Result<(), String> {
    let n = &st.tree.objects[id];
    if n.kind != gex_core::ObjectKind::Sound {
        return Err(format!("{} isn't a Sound object", n.name));
    }
    let file = n.text("stream").to_string();
    if file.is_empty() {
        return Err(format!("the Sound object {} has no stream file", n.name));
    }
    let (vol, pitch, looped) = (n.num("volume", 1.0) as f32, n.num("pitch", 1.0) as f32, n.prop("loop").is_some_and(|v| v.as_bool()));
    if let Some(old) = st.audio.by_object.remove(&id) {
        st.audio.stop(old);
    }
    let echo = n.num("echo", 0.0) as f32;
    let fx = crate::audio::SoundFx { pan: n.num("pan", 0.0) as f32, echo: (echo > 0.0).then_some((n.num("echo_delay", 0.15) as f32, echo)) };
    let r = st.audio.play_fx(&st.vfs, &file, vol, pitch, looped, fx);
    let s = r?;
    if s != 0 {
        st.audio.by_object.insert(id, s);
    }
    Ok(())
}

impl EngineHost {
    /// SPAWN: the blueprint is placed, its scripts attached and on_create run (its starting
    /// values given first) before SPAWN gives back the new object's id, so the next line can
    /// use what on_create set up. The scripts join the game's own list at the next
    /// Pending::Adopt (before anything on_create asked for).
    fn spawn(&mut self, it: &mut Interp, a: &[Value]) -> R<Value> {
        let rc = self.st.clone();
        let (a, vars) = spawn_vars(a);
        let a = &a[..];
        let (root, ids, before_cur) = {
            let mut st = rc.borrow_mut();
            let st = &mut *st;
            let before_cur = st.current;
            if let Some(tag) = it.running_tag() {
                st.current = Some(crate::world::tag_object(tag));
            }
            let res = text_arg("SPAWN", a, 0)?;
            let parent = match a.get(4) {
                None | Some(Value::Null) => st.tree.root,
                v => Some(target(st, v)?),
            };
            let project = st.project.clone();
            let id = blueprint::instance(&mut st.tree, parent, &res, &|p: &str| project.read_text(p)).map_err(|e| jlb::value::fault(e.0))?;
            let t = &mut st.tree.objects[id].transform;
            t.position.x = num_arg(a, 1, t.position.x as f64) as f32;
            t.position.y = num_arg(a, 2, t.position.y as f64) as f32;
            t.position.z = num_arg(a, 3, t.position.z as f64) as f32;
            let mut ids = Vec::new();
            st.tree.walk_from(id, &mut ids);
            st.queue.push_back(Pending::Adopt(id));
            (id, ids, before_cur)
        };
        // Scripts called from here reach the engine through a host of their own (this one
        // is out of the interpreter while it runs a command).
        let tag = it.event_tag;
        it.host = Some(Box::new(EngineHost { st: rc.clone() }));
        let mut made: Vec<(ObjectId, Vec<crate::world::ScriptInst>)> = Vec::new();
        for id in &ids {
            let scripts = rc.borrow().tree.get(*id).map(|n| n.scripts.clone()).unwrap_or_default();
            let list: Vec<_> = scripts.iter().filter_map(|res| crate::world::load_script(&rc, it, *id, res)).collect();
            made.push((*id, list));
        }
        // The starting values: a script's own variable of that name, or else a property.
        for (k, v) in vars {
            let mut found = false;
            for s in &made[0].1 {
                if Interp::env_get(&s.env, &k).is_some_and(|old| !old.is_func()) {
                    Interp::env_set(&s.env, &k, v.clone());
                    found = true;
                }
            }
            if !found {
                let mut st = rc.borrow_mut();
                if let Err(f) = set_prop(&mut st, root, &k, &v) {
                    let msg = match f { jlb::Fault::Error(e) | jlb::Fault::TaskError(e) => e.msg.clone(), _ => String::new() };
                    st.log(crate::LogKind::Error, format!("SPAWN's {}: {}", k, msg));
                }
            }
        }
        for (id, list) in &mut made {
            for s in list.iter_mut() {
                if !s.handlers.contains("on_create") || !rc.borrow().tree.contains(*id) {
                    continue;
                }
                let Some(f) = Interp::env_get(&s.env, "on_create").filter(|f| f.is_func()) else { continue };
                let (me, before) = crate::world::self_table(&rc, *id);
                Interp::env_set(&s.env, "self", me);
                rc.borrow_mut().current = Some(*id);
                it.event_tag = crate::world::object_tag(*id);
                let r = it.call_value(&f, vec![]);
                read_self_back_checked(&rc, *id, &s.env, &before);
                if let Err(f) = r {
                    crate::world::report(&rc, &f, &s.res);
                    if !matches!(f, jlb::Fault::End) {
                        s.dead = true;
                    }
                }
            }
        }
        it.host = None;
        it.event_tag = tag;
        let mut st = rc.borrow_mut();
        st.current = before_cur;
        st.adopt.extend(made);
        Ok(id_value(root))
    }
}

/// Puts the running script's `self` position, turn and size on its object for a moment (they
/// reach the object when the event ends), giving back what the object had.
fn live_transform(it: &Interp, st: &mut WorldState, id: ObjectId) -> Option<gex_core::Transform> {
    let slot = it.lookup("self")?;
    let v = slot.borrow();
    let Value::Table(t, _) = &*v else { return None };
    let n = st.tree.get_mut(id)?;
    let old = n.transform;
    for k in ["x", "y", "z", "rotation", "rotation_x", "rotation_y", "scale_x", "scale_y", "scale_z", "origin_x", "origin_y", "origin_z", "origin_rotation"] {
        if let Some(s) = t.named.get(k) {
            if let Value::Num(f) = &*s.borrow() {
                crate::world::apply_prop(n, k, gex_core::Variant::Num(f.to_f64()));
            }
        }
    }
    Some(old)
}

fn read_self_back_checked(rc: &Rc<RefCell<WorldState>>, id: ObjectId, env: &jlb::Env, before: &crate::world::SelfSnap) {
    if rc.borrow().tree.contains(id) {
        crate::world::read_self_back(rc, id, env, before);
    }
}

impl Host for EngineHost {
    fn call(&mut self, _it: &mut Interp, name: &'static str, a: Vec<Value>) -> Result<R<Value>, Vec<Value>> {
        let name = OLD_NAMES.iter().find(|o| o.0 == name).map_or(name, |o| o.1);
        if !COMMANDS.iter().any(|c| c.0 == name) {
            return Err(a);
        }
        if name == "SPAWN" {
            return Ok(self.spawn(_it, &a));
        }
        let mut st = self.st.borrow_mut();
        let st = &mut *st;
        // Inside a task (START), NULL means the object the task belongs to.
        if let Some(tag) = _it.running_tag() {
            st.current = Some(crate::world::tag_object(tag));
        }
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
            "SEND" => {
                let id = target(st, a.first())?;
                let ev = text_arg(name, &a, 1)?;
                st.queue.push_back(Pending::Event { target: Some(id), handler: format!("on_{}", ev), args: a[2..].to_vec() });
                Ok(Value::Null)
            }
            "EMIT" | "BROADCAST" => {
                let ev = text_arg(name, &a, 0)?;
                st.queue.push_back(Pending::Event { target: None, handler: format!("on_{}", ev), args: a[1..].to_vec() });
                Ok(Value::Null)
            }
            "TIMER" => {
                let object = target(st, None)?;
                let n = text_arg(name, &a, 0)?;
                let secs = num_arg(&a, 1, 1.0);
                let repeat = a.get(2).is_some_and(|v| jlb::ops::truth(v).unwrap_or(false));
                st.timers.retain(|t| !(t.object == object && t.name == n));
                st.timers.push(Timer { object, name: n, left: secs, every: repeat.then_some(secs) });
                Ok(Value::Null)
            }
            "TIMER_STOP" => {
                let object = target(st, None)?;
                let n = text_arg(name, &a, 0)?;
                st.timers.retain(|t| !(t.object == object && t.name == n));
                Ok(Value::Null)
            }
            "COLLIDING" => {
                let id = target(st, a.first())?;
                // As things are now, not at the last physics step: the object running the script
                // counts where its script has just put it (`x += 16` the line before).
                let saved = if st.current == Some(id) { live_transform(_it, st, id) } else { None };
                let tree = &st.tree;
                let now = crate::world::touching_pairs(st, Some(id), |o| tree.get(o).is_some_and(|n| !n.scripts.is_empty()));
                if let Some(t) = saved {
                    st.tree.objects[id].transform = t;
                }
                let mut v: Vec<ObjectId> = now.iter().filter(|(x, _)| *x == id).map(|(_, y)| *y).collect();
                v.sort();
                Ok(ids(v))
            }
            "BURST" => {
                let id = target(st, a.first())?;
                let n = num_arg(&a, 1, 20.0).max(0.0) as usize;
                let st = &mut *st;
                match st.tree.objects[id].kind {
                    gex_core::ObjectKind::Particles2D => st.particles.entry(id).or_default().spawn(&st.tree, id, n),
                    gex_core::ObjectKind::Particles3D => st.particles_3d.entry(id).or_default().spawn(&st.tree, id, n),
                    _ => return err(format!("{} isn't a Particles2D or Particles3D", st.tree.objects[id].name)),
                }
                Ok(Value::Null)
            }
            "TWEEN" => {
                let id = target(st, a.first())?;
                let prop = text_arg(name, &a, 1)?;
                let Some(from) = crate::tween::read(&st.tree, id, &prop) else {
                    return err(format!("{} has no number or color property {:?} to tween", st.tree.objects[id].name, prop));
                };
                let to = match (from, a.get(2)) {
                    (crate::tween::Val::Color(_), Some(v)) => crate::tween::Val::Color(color_arg(Some(v))),
                    (_, Some(v)) => match as_f64(v) {
                        Some(x) => crate::tween::Val::Num(x),
                        None => return err("TWEEN needs a number to go to"),
                    },
                    _ => return err("TWEEN needs a value to go to"),
                };
                let ease = match a.get(4) {
                    Some(Value::Null) | None => "out".to_string(),
                    Some(_) => text_arg(name, &a, 4)?,
                };
                if !crate::tween::EASES.contains(&ease.as_str()) {
                    return err(format!("no ease called {:?}; try {}", ease, crate::tween::EASES.join(", ")));
                }
                st.tweens.retain(|t| !(t.object == id && t.prop == prop));
                st.tweens.push(crate::tween::Tween { object: id, prop, from, to, time: 0.0, length: num_arg(&a, 3, 0.5).max(0.0), ease });
                Ok(Value::Null)
            }
            "VIDEO_PLAY" | "VIDEO_PAUSE" => {
                let id = target(st, a.first())?;
                if let Some(n) = st.tree.get_mut(id) {
                    n.props.insert("video_playing".into(), gex_core::Variant::Bool(name == "VIDEO_PLAY"));
                }
                Ok(Value::Null)
            }
            "VIDEO_SEEK" => {
                let id = target(st, a.first())?;
                let t = num_arg(&a, 1, 0.0).max(0.0);
                if let Some(crate::world::Video { player: Some(p), path }) = st.videos.get_mut(&id) {
                    p.seek(t);
                    st.audio.stop(p.sound);
                    let vol = st.tree.get(id).map(|n| n.num("video_volume", 1.0) as f32).unwrap_or(1.0);
                    p.sound = st.audio.play_track(&st.vfs, path, vol, t).unwrap_or(0);
                    if !p.playing() {
                        st.audio.set_playing(p.sound, false);
                    }
                }
                Ok(Value::Null)
            }
            "VIDEO_TIME" | "VIDEO_LENGTH" => {
                let id = target(st, a.first())?;
                let v = match st.videos.get(&id) {
                    Some(crate::world::Video { player: Some(p), .. }) => if name == "VIDEO_TIME" { p.time().min(p.length.max(p.time())) } else { p.length },
                    _ => 0.0,
                };
                Ok(num(v))
            }
            "TWEEN_STOP" => {
                let id = target(st, a.first())?;
                let prop = match a.get(1) {
                    Some(Value::Null) | None => None,
                    Some(_) => Some(text_arg(name, &a, 1)?),
                };
                st.tweens.retain(|t| !(t.object == id && prop.as_ref().is_none_or(|p| *p == t.prop)));
                Ok(Value::Null)
            }
            "MOVE" => {
                let id = target(st, a.first())?;
                let d = glam::Vec3::new(num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32, num_arg(&a, 3, 0.0) as f32);
                st.area_cache.get_mut().moved(id);
                let g = st.physics.move_object(&mut st.tree, id, d).map_err(jlb::value::fault)?;
                Ok(Value::Bool(g))
            }
            "IMPULSE" => {
                let id = target(st, a.first())?;
                let v = glam::Vec3::new(num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32, num_arg(&a, 3, 0.0) as f32);
                st.physics.impulse(&st.tree, id, v);
                Ok(Value::Null)
            }
            "RAYCAST" | "RAYCAST_3D" => {
                let three = name == "RAYCAST_3D";
                let n = |i| num_arg(&a, i, 0.0) as f32;
                let (len_i, ign_i) = if three { (6, 7) } else { (4, 5) };
                let max = num_arg(&a, len_i, if three { 1000.0 } else { 100000.0 }) as f32;
                let ignore = match a.get(ign_i) {
                    None | Some(Value::Null) => None,
                    v => Some(target(st, v)?),
                };
                let mask = match a.get(ign_i + 1) {
                    Some(Value::Text(t)) => st.physics.layers.bits(t, u32::MAX),
                    _ => u32::MAX,
                };
                let hit = if three {
                    st.physics.raycast_3d(glam::Vec3::new(n(0), n(1), n(2)), glam::Vec3::new(n(3), n(4), n(5)), max, ignore, mask)
                } else {
                    st.physics.raycast_2d(glam::Vec2::new(n(0), n(1)), glam::Vec2::new(n(2), n(3)), max, ignore, mask)
                };
                Ok(match hit {
                    None => Value::Null,
                    Some(h) => jlb::embed::named_table(vec![
                        ("object", id_value(h.object)),
                        ("x", num(h.point.x as f64)),
                        ("y", num(h.point.y as f64)),
                        ("z", num(h.point.z as f64)),
                        ("nx", num(h.normal.x as f64)),
                        ("ny", num(h.normal.y as f64)),
                        ("nz", num(h.normal.z as f64)),
                        ("distance", num(h.distance as f64)),
                    ]),
                })
            }
            "HEIGHT_AT" => {
                let id = target(st, a.first())?;
                let n = &st.tree.objects[id];
                let detail = n.num("terrain_detail", 128.0).clamp(1.0, 1024.0) as u32;
                let t = gex_assets::terrain::cached(&st.vfs, n.text("heightmap"), detail).map_err(|e| jlb::value::fault(format!("HEIGHT_AT: {}", e)))?;
                let m = st.tree.global_matrix(id);
                // Into the ground's own space, then the height there back out to the world.
                let p = m.inverse().transform_point3(glam::Vec3::new(num_arg(&a, 1, 0.0) as f32, 0.0, num_arg(&a, 2, 0.0) as f32));
                if p.x.abs() > 0.5 || p.z.abs() > 0.5 {
                    return Ok(Value::Null);
                }
                Ok(num(m.transform_point3(glam::Vec3::new(p.x, t.height_at(p.x, p.z), p.z)).y as f64))
            }
            "DISTANCE" => {
                let x = target(st, a.first())?;
                let y = target(st, a.get(1))?;
                let p = |i| st.tree.pivot(i);
                Ok(num(p(x).distance(p(y)) as f64))
            }
            "PLAY_SOUND" => {
                let f = text_arg(name, &a, 0)?;
                let echo = num_arg(&a, 4, 0.0) as f32;
                let fx = crate::audio::SoundFx { pan: num_arg(&a, 3, 0.0) as f32, echo: (echo > 0.0).then_some((0.18, echo)) };
                let r = st.audio.play_fx(&st.vfs, &f, num_arg(&a, 1, 1.0) as f32, num_arg(&a, 2, 1.0) as f32, false, fx);
                Ok(num(r.map_err(jlb::value::fault)? as f64))
            }
            "ACHIEVE" => {
                let n = text_arg(name, &a, 0)?;
                let new = online(st).achieve(&n).map_err(|e| jlb::value::fault(format!("ACHIEVE: {}", e)))?;
                if new {
                    st.queue.push_back(Pending::Event { target: None, handler: "on_achievement".into(), args: vec![Value::Text(n.as_str().into())] });
                }
                Ok(Value::Bool(new))
            }
            "ACHIEVED" => {
                let n = text_arg(name, &a, 0)?;
                Ok(Value::Bool(online(st).achieved(&n)))
            }
            "ACHIEVEMENTS" => Ok(list_table(online(st).achievements().into_iter().map(|n| Value::Text(n.as_str().into())).collect())),
            "POST_SCORE" => {
                let board = text_arg(name, &a, 0)?;
                let v = num_arg(&a, 1, 0.0);
                let shown = match a.get(2) {
                    Some(Value::Text(t)) => t.to_string(),
                    _ => String::new(),
                };
                online(st).post_score(&board, v, &shown).map_err(|e| jlb::value::fault(format!("POST_SCORE: {}", e)))?;
                Ok(Value::Null)
            }
            "BEST_SCORE" => {
                let board = text_arg(name, &a, 0)?;
                Ok(online(st).best(&board).map(num).unwrap_or(Value::Null))
            }
            "ONLINE_LOGIN" => {
                let service = text_arg(name, &a, 0)?.to_ascii_lowercase();
                let (u, t) = (match a.get(1) { Some(Value::Text(t)) => t.to_string(), _ => String::new() }, match a.get(2) { Some(Value::Text(t)) => t.to_string(), _ => String::new() });
                online(st).login(&service, &u, &t).map_err(|e| jlb::value::fault(format!("ONLINE_LOGIN: {}", e)))?;
                Ok(Value::Null)
            }
            "ONLINE_USER" => {
                let service = text_arg(name, &a, 0)?.to_ascii_lowercase();
                Ok(online(st).user(&service).map(|u| Value::Text(u.as_str().into())).unwrap_or(Value::Null))
            }
            "SFX" => {
                let what = text_arg(name, &a, 0)?;
                let seed = match a.get(1) {
                    Some(v) if !matches!(v, Value::Null) => as_f64(v).unwrap_or(0.0) as u64,
                    _ => next_sfx_seed(),
                };
                let key = if gex_core::sfx::is_sfx(&what) {
                    // A made sound, a little different each time (unless a seed is given).
                    let text = st.vfs.read(&what).ok().and_then(|b| String::from_utf8(b).ok()).ok_or_else(|| jlb::value::fault(format!("SFX: can't read {}", what)))?;
                    let p = gex_core::sfx::parse(&text).map_err(|e| jlb::value::fault(format!("SFX: {}: {}", what, e)))?.mutate(seed, 0.03);
                    let id = st.audio.play_bytes(p.wav(), num_arg(&a, 2, 1.0) as f32, num_arg(&a, 3, 1.0) as f32).map_err(jlb::value::fault)?;
                    return Ok(num(id as f64));
                } else {
                    let kind = what.to_ascii_lowercase();
                    if gex_core::sfx::make(&kind, 0).is_none() {
                        return err(format!("SFX: {} isn't a kind of sound (coin, laser, explosion, powerup, hurt, jump, blip, random) or a .sfx file", what));
                    }
                    format!("sfx:{}:{}", kind, seed)
                };
                let r = st.audio.play_fx(&st.vfs, &key, num_arg(&a, 2, 1.0) as f32, num_arg(&a, 3, 1.0) as f32, false, Default::default());
                Ok(num(r.map_err(jlb::value::fault)? as f64))
            }
            "STOP_SOUND" => {
                match a.first() {
                    None | Some(Value::Null) => st.audio.stop_all(),
                    Some(v) => st.audio.stop(as_f64(v).unwrap_or(0.0) as u64),
                }
                Ok(Value::Null)
            }
            "PLAY" => {
                let id = target(st, a.first())?;
                if st.tree.objects[id].kind == gex_core::ObjectKind::Timer {
                    let n = &mut st.tree.objects[id];
                    let wait = n.num("wait_time", 1.0).max(0.001);
                    n.props.insert("running".into(), Variant::Bool(true));
                    n.props.insert("time_left".into(), Variant::Num(wait));
                    return Ok(Value::Null);
                }
                play_object(st, id).map_err(jlb::value::fault)?;
                Ok(Value::Null)
            }
            "STOP" => {
                let id = target(st, a.first())?;
                if st.tree.objects[id].kind == gex_core::ObjectKind::Timer {
                    let n = &mut st.tree.objects[id];
                    n.props.insert("running".into(), Variant::Bool(false));
                    n.props.insert("time_left".into(), Variant::Num(0.0));
                    return Ok(Value::Null);
                }
                if let Some(s) = st.audio.by_object.remove(&id) {
                    st.audio.stop(s);
                }
                Ok(Value::Null)
            }
            "MUSIC" => {
                let f = text_arg(name, &a, 0)?;
                let r = st.audio.music(&st.vfs, &f, num_arg(&a, 1, 1.0) as f32);
                r.map_err(jlb::value::fault)?;
                Ok(Value::Null)
            }
            "VOLUME" => {
                st.audio.master = num_arg(&a, 0, 1.0).clamp(0.0, 4.0) as f32;
                Ok(Value::Null)
            }
            "RAGDOLL" => {
                let id = target(st, a.first())?;
                let n = &st.tree.objects[id];
                let mesh = n.text("mesh").to_string();
                if n.kind != gex_core::ObjectKind::Mesh3D || !gex_assets::model::is_model(&mesh) {
                    return err(format!("{} isn't a Mesh3D with a model", n.name));
                }
                let model = gex_assets::model::cached(&st.vfs, &mesh).map_err(jlb::value::fault)?;
                if model.joints.is_empty() {
                    return err(format!("{} has no skeleton to make a ragdoll from", mesh));
                }
                // Where the bones are right now (as animated), in the world.
                let anim = model.animation(n.text("animation"));
                let t = st.anims.get(&id).map(|a| a.1 as f32).unwrap_or(n.num("anim_time", 0.0) as f32);
                let world = st.tree.global_matrix(id);
                let joints: Vec<glam::Mat4> = model.pose(anim, t).iter().zip(&model.joints).map(|(m, j)| world * *m * j.inverse_bind.inverse()).collect();
                let parents: Vec<Option<usize>> = model.joints.iter().map(|j| j.parent).collect();
                let ibs: Vec<glam::Mat4> = model.joints.iter().map(|j| j.inverse_bind).collect();
                let v = glam::Vec3::new(num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32, num_arg(&a, 3, 0.0) as f32);
                st.anims.remove(&id);
                let st = &mut *st;
                st.physics.ragdoll(&st.tree, id, &joints, &parents, &ibs, v);
                Ok(Value::Null)
            }
            "USE_DOOR" => {
                let id = target(st, a.first())?;
                let n = &st.tree.objects[id];
                if n.text("door").is_empty() {
                    return err(format!("{} isn't one of a map's doors", n.name));
                }
                let open_now = n.prop("door_open").is_some_and(|v| v.as_bool());
                let want = match a.get(1) {
                    Some(Value::Bool(b)) => *b,
                    _ => !open_now,
                };
                if want == open_now {
                    return Ok(Value::Null);
                }
                let time = n.num("door_time", 1.0);
                // Remember where it started, the first time.
                let n = &mut st.tree.objects[id];
                if n.prop("door_home_x").is_none() {
                    let t = n.transform;
                    for (k, v) in [("door_home_x", t.position.x), ("door_home_y", t.position.y), ("door_home_z", t.position.z), ("door_home_ry", t.rotation.y)] {
                        n.props.insert(k.into(), gex_core::Variant::Num(v as f64));
                    }
                }
                n.props.insert("door_open".into(), gex_core::Variant::Bool(want));
                let k = if want { 1.0 } else { 0.0 };
                let mut go: Vec<(&str, f64)> = Vec::new();
                if n.prop("door_turn").is_some() {
                    go.push(("rotation_y", n.num("door_home_ry", 0.0) + n.num("door_turn", 90.0) * k));
                } else {
                    for (axis, key) in [("x", "door_move_x"), ("y", "door_move_y"), ("z", "door_move_z")] {
                        go.push((axis, n.num(&format!("door_home_{}", axis), 0.0) + n.num(key, 0.0) * k));
                    }
                }
                for (prop, to) in go {
                    let from = crate::tween::read(&st.tree, id, prop).unwrap_or(crate::tween::Val::Num(0.0));
                    st.tweens.retain(|t| !(t.object == id && t.prop == prop));
                    st.tweens.push(crate::tween::Tween { object: id, prop: prop.to_string(), from, to: crate::tween::Val::Num(to), time: 0.0, length: time, ease: "in_out".into() });
                }
                Ok(Value::Null)
            }
            "MAP_ENTITIES" => {
                let id = target(st, a.first())?;
                let mesh = st.tree.objects[id].text("mesh").to_string();
                if !gex_assets::model::map_base(&mesh).to_ascii_lowercase().ends_with(".bsp") {
                    return err(format!("{} doesn't show a map (.bsp)", st.tree.objects[id].name));
                }
                let want = match a.get(1) {
                    Some(Value::Text(t)) => t.to_ascii_lowercase(),
                    _ => String::new(),
                };
                let model = gex_assets::model::cached(&st.vfs, &mesh).map_err(jlb::value::fault)?;
                let world = st.tree.global_matrix(id);
                let mut out = Vec::new();
                for e in &model.entities {
                    let get = |k: &str| e.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()).unwrap_or_default();
                    let class = get("classname").to_ascii_lowercase();
                    let hit = want.is_empty() || match want.strip_suffix('*') {
                        Some(p) => class.starts_with(p),
                        None => class == want,
                    };
                    if !hit {
                        continue;
                    }
                    let m = world * gex_assets::model::entity_transform(e);
                    let (_, r, t) = m.to_scale_rotation_translation();
                    let yaw = r.to_euler(glam::EulerRot::YXZ).0.to_degrees();
                    let keys = jlb::embed::named_table(e.iter().map(|(k, v)| (k.as_str(), Value::text(v))).collect());
                    // Brush entities (ladders, triggers): their box in the world.
                    let mut bounds = Value::Null;
                    if let Some(n) = get("model").strip_prefix('*') {
                        let sub = format!("{}#*{}", gex_assets::model::map_base(&mesh), n);
                        if let Ok(b) = gex_assets::model::cached(&st.vfs, &sub) {
                            let o = world * gex_assets::model::entity_transform(e);
                            let (lo, hi) = (o.transform_point3(b.min), o.transform_point3(b.max));
                            let (lo, hi) = (lo.min(hi), lo.max(hi));
                            bounds = jlb::embed::named_table(vec![("min_x", num(lo.x as f64)), ("min_y", num(lo.y as f64)), ("min_z", num(lo.z as f64)), ("max_x", num(hi.x as f64)), ("max_y", num(hi.y as f64)), ("max_z", num(hi.z as f64))]);
                        }
                    }
                    out.push(jlb::embed::named_table(vec![
                        ("classname", Value::text(&class)),
                        ("name", Value::text(&get("targetname"))),
                        ("x", num(t.x as f64)),
                        ("y", num(t.y as f64)),
                        ("z", num(t.z as f64)),
                        ("rotation_y", num(yaw as f64)),
                        ("keys", keys),
                        ("bounds", bounds),
                    ]));
                }
                Ok(list_table(out))
            }
            "PLAY_CLIP" => {
                let id = target(st, a.first())?;
                let name = text_arg(name, &a, 1)?;
                if st.tree.objects[id].kind != gex_core::ObjectKind::Animator {
                    return err(format!("{} isn't an Animator", st.tree.objects[id].name));
                }
                let file = st.anim_file(id).map_err(jlb::value::fault)?;
                if file.clip(&name).is_none() {
                    let names: Vec<&str> = file.clips.iter().map(|c| c.name.as_str()).collect();
                    return err(format!("no clip called {:?} (there's {})", name, names.join(", ")));
                }
                st.clips_playing.insert(id, (name, 0.0));
                Ok(Value::Null)
            }
            "STOP_CLIP" => {
                let id = target(st, a.first())?;
                st.clips_playing.remove(&id);
                Ok(Value::Null)
            }
            "CLIP_PLAYING" => {
                let id = target(st, a.first())?;
                Ok(st.clips_playing.get(&id).map(|c| Value::text(&c.0)).unwrap_or(Value::Null))
            }
            "ANIMATE" => {
                let id = target(st, a.first())?;
                let anim = text_arg(name, &a, 1)?;
                // Already playing it: carry on (so calling ANIMATE every frame is fine).
                let restart = a.get(2).is_some_and(|v| matches!(v, Value::Bool(true)));
                let same = st.tree.objects[id].text("animation") == anim && st.anims.get(&id).is_none_or(|(n, _, ended)| *n == anim && !ended);
                if same && !restart {
                    return Ok(Value::Null);
                }
                st.anims.remove(&id);
                let n = &mut st.tree.objects[id];
                n.props.insert("animation".into(), gex_core::Variant::Text(anim));
                if n.kind == gex_core::ObjectKind::Mesh3D {
                    n.props.insert("anim_time".into(), gex_core::Variant::Num(0.0));
                }
                Ok(Value::Null)
            }
            "ANIMATIONS" => {
                let id = target(st, a.first())?;
                let mesh = st.tree.objects[id].text("mesh").to_string();
                let names = match gex_assets::model::cached(&st.vfs, &mesh) {
                    Ok(m) => m.animations.iter().map(|a| Value::text(&a.name)).collect(),
                    Err(_) => Vec::new(),
                };
                Ok(list_table(names))
            }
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
            "DRAW_RECT" | "DRAW_CIRCLE" | "DRAW_LINE" | "DRAW_TEXT" | "DRAW_IMAGE" | "DRAW_SPRITE" => {
                use gex_core::render::{Label, Region, Sprite};
                let (a, o) = split_opts(&a);
                let o = o.as_ref();
                let n = |i| num_arg(a, i, 0.0) as f32;
                let rot = opt_num(o, "rotation", 0.0) as f32;
                let sc = opt_num(o, "scale", 1.0);
                let (sx, sy) = (opt_num(o, "scale_x", sc) as f32, opt_num(o, "scale_y", sc) as f32);
                let mut out: Vec<Draw> = Vec::new();
                let shape = |x: f32, y: f32, w: f32, h: f32, pivot: glam::Vec2, color: [f32; 4], tex: &str| {
                    let mut s = Sprite { model: place(x, y, rot, sx, sy), size: glam::Vec2::new(w, h), pivot, color, texture: tex.to_string(), ..Default::default() };
                    look(&mut s, o);
                    s
                };
                match name {
                    "DRAW_RECT" => {
                        let (x, y, w, h, color) = (n(0), n(1), n(2), n(3), color_arg(a.get(4)));
                        if truthy(a.get(5), true) {
                            out.push(Draw::Sprite(Box::new(shape(x, y, w, h, glam::Vec2::ZERO, color, ""))));
                        } else {
                            let m = place(x, y, rot, sx, sy);
                            let p = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|q: [f32; 2]| {
                                let v = m.transform_point3(glam::Vec3::new(q[0], q[1], 0.0));
                                [v.x, v.y]
                            });
                            for k in 0..4 {
                                out.push(Draw::Line { a: p[k], b: p[(k + 1) % 4], color });
                            }
                        }
                    }
                    "DRAW_CIRCLE" => {
                        let (x, y, r, color) = (n(0), n(1), n(2), color_arg(a.get(3)));
                        if truthy(a.get(4), true) {
                            out.push(Draw::Sprite(Box::new(shape(x, y, r * 2.0, r * 2.0, glam::Vec2::splat(0.5), color, "@circle"))));
                        } else {
                            let k = 32;
                            for i in 0..k {
                                let a0 = i as f32 / k as f32 * std::f32::consts::TAU;
                                let a1 = (i + 1) as f32 / k as f32 * std::f32::consts::TAU;
                                out.push(Draw::Line { a: [x + r * a0.cos(), y + r * a0.sin()], b: [x + r * a1.cos(), y + r * a1.sin()], color });
                            }
                        }
                    }
                    "DRAW_LINE" => out.push(Draw::Line { a: [n(0), n(1)], b: [n(2), n(3)], color: color_arg(a.get(4)) }),
                    "DRAW_TEXT" => {
                        let mut color = color_arg(a.get(4));
                        color[3] *= opt_num(o, "alpha", 1.0) as f32;
                        let anchor = glam::Vec2::new(
                            match opt_text(o, "align").as_str() { "center" | "middle" => 0.5, "right" => 1.0, _ => 0.0 },
                            match opt_text(o, "valign").as_str() { "center" | "middle" => 0.5, "bottom" => 1.0, _ => 0.0 },
                        );
                        out.push(Draw::Text(Box::new(Label {
                            object: ObjectId::default(),
                            pos: glam::Vec2::new(n(0), n(1)),
                            model: place(n(0), n(1), rot, sx, sy),
                            text: a.get(2).map(display).unwrap_or_default(),
                            size: num_arg(a, 3, 16.0) as f32,
                            color,
                            layer: opt_num(o, "layer", DRAW_LAYER as f64) as f32,
                            font: opt_text(o, "font"),
                            anchor,
                            wrap: opt_num(o, "wrap", 0.0) as f32,
                            outline: opt_num(o, "outline", 0.0) as f32,
                            outline_color: opt(o, "outline_color").map(|c| color_arg(Some(&c))).unwrap_or([0.0, 0.0, 0.0, 1.0]),
                        })));
                    }
                    _ => {
                        let file = text_arg(name, a, 0)?;
                        let (x, y) = (n(1), n(2));
                        // A picture with its own sprite settings: its frames and origin unless the options say.
                        let meta = st.images.meta(&st.vfs, &file);
                        let (dh, dv) = meta.as_ref().map_or((1.0, 1.0), |(p, _)| (p.hframes.max(1) as f64, p.vframes.max(1) as f64));
                        let (hf, vf) = (opt_num(o, "hframes", dh).max(1.0) as u32, opt_num(o, "vframes", dv).max(1.0) as u32);
                        let region = match opt(o, "region") {
                            Some(Value::Table(r, _)) => {
                                let g = |i: usize, k: &str| r.items.get(i).map(|s| s.borrow().clone()).or_else(|| r.named.get(k).map(|s| s.borrow().clone())).as_ref().and_then(as_f64).unwrap_or(0.0) as f32;
                                Region::Rect { x: g(0, "x"), y: g(1, "y"), w: g(2, "w"), h: g(3, "h") }
                            }
                            _ if hf * vf > 1 => Region::Frame { h: hf, v: vf, frame: opt_num(o, "frame", 0.0).max(0.0) as u32 },
                            _ => Region::Whole,
                        };
                        // Its own size (of one frame / the region) unless given.
                        let given = (opt(o, "w").as_ref().and_then(as_f64), opt(o, "h").as_ref().and_then(as_f64));
                        let (w, h) = if name == "DRAW_IMAGE" {
                            (num_arg(a, 3, 64.0) as f32, num_arg(a, 4, 64.0) as f32)
                        } else if let (Some(w), Some(h)) = given {
                            // Sized by the script: no need to look at the picture.
                            (w as f32, h as f32)
                        } else {
                            let own = match region {
                                Region::Rect { w, h, .. } => Some([w, h]),
                                _ => {
                                    let vfs = &st.vfs;
                                    let size = match st.surfaces.get(&file) {
                                        Some(s) => Some(*s),
                                        None => st.images.size(vfs, &file),
                                    };
                                    size.map(|[w, h]| [w as f32 / hf as f32, h as f32 / vf as f32])
                                }
                            };
                            let own = own.unwrap_or([64.0, 64.0]);
                            (opt_num(o, "w", own[0] as f64) as f32, opt_num(o, "h", own[1] as f64) as f32)
                        };
                        let dp = meta.as_ref().map_or(glam::Vec2::ZERO, |(p, size)| p.pivot(*size));
                        let pivot = glam::Vec2::new(opt_num(o, "pivot_x", dp.x as f64) as f32, opt_num(o, "pivot_y", dp.y as f64) as f32);
                        let color = opt(o, "color").map(|c| color_arg(Some(&c))).unwrap_or([1.0; 4]);
                        let mut s = shape(x, y, w, h, pivot, color, &file);
                        s.region = region;
                        s.flip = [opt_bool(o, "flip_h", false), opt_bool(o, "flip_v", false)];
                        out.push(Draw::Sprite(Box::new(s)));
                    }
                }
                // Where it goes: into a canvas, over everything in screen space, or the world.
                match opt(o, "target").filter(|v| !matches!(v, Value::Null)) {
                    Some(t) => {
                        let key = canvas_target(st, &t)?;
                        let list = st.canvas_draws.entry(key).or_default();
                        if list.len() < 100_000 {
                            list.extend(out);
                        }
                    }
                    None if opt_bool(o, "screen", st.gui) => {
                        if st.draws_screen.len() < 100_000 {
                            st.draws_screen.extend(out);
                        }
                    }
                    None => {
                        if st.draws.len() < 100_000 {
                            st.draws.extend(out);
                        }
                    }
                }
                Ok(Value::Null)
            }
            "LOADING_PROGRESS" => Ok(num(gex_core::loading::progress())),
            "PRELOAD" => {
                let mut files = Vec::new();
                let add = |v: &Value, files: &mut Vec<String>| {
                    if let Value::Text(t) = v {
                        files.push(t.to_string());
                    }
                };
                for v in &a {
                    match v {
                        Value::Table(t, _) => {
                            for s in &t.items {
                                add(&s.borrow(), &mut files);
                            }
                        }
                        v => add(v, &mut files),
                    }
                }
                for f in files {
                    // A folder: every picture in it (and its folders).
                    match st.project.res_to_path(&f).filter(|p| gex_core::fs::is_dir(p)) {
                        Some(dir) => {
                            let base = f.trim_end_matches('/').to_string();
                            let mut stack = vec![(dir, base)];
                            while let Some((d, res)) = stack.pop() {
                                let Ok(rd) = gex_core::fs::read_dir(&d) else { continue };
                                let mut names: Vec<_> = rd;
                                names.sort_by_key(|e| e.file_name());
                                for e in names {
                                    let name = e.file_name().to_string_lossy().to_string();
                                    let r = format!("{}/{}", res, name);
                                    if e.is_dir() {
                                        stack.push((e.path(), r));
                                    } else if gex_assets::image_load::is_image(&r) {
                                        st.preload.push(r);
                                    }
                                }
                            }
                        }
                        None => st.preload.push(f),
                    }
                }
                Ok(Value::Null)
            }
            "IMAGE_SIZE" => {
                let file = text_arg(name, &a, 0)?;
                let vfs = &st.vfs;
                Ok(match st.images.size(vfs, &file) {
                    Some([w, h]) => {
                        let mut t = jlb::value::Table::new();
                        t.named.insert(Rc::from("w"), jlb::value::new_slot(num(w as f64)));
                        t.named.insert(Rc::from("h"), jlb::value::new_slot(num(h as f64)));
                        Value::new_table(t)
                    }
                    None => Value::Null,
                })
            }
            "SET_PICTURE" => {
                let id = target(st, a.first())?;
                let file = text_arg(name, &a, 1)?;
                let Some(size) = st.images.size(&st.vfs, &file) else {
                    return err(format!("can't read the picture {}", file));
                };
                let settings = st.vfs.read_text(&gex_core::render::PictureSettings::file_for(&file)).ok().and_then(|t| gex_core::render::PictureSettings::parse(&t));
                let frame = settings.as_ref().map(|p| p.frame_size(size)).unwrap_or(glam::Vec2::new(size[0] as f32, size[1] as f32));
                let n = &mut st.tree.objects[id];
                // Without settings, the origin keeps its place on the picture (the middle stays the middle).
                let old = glam::Vec2::new(n.num("width", 32.0) as f32, n.num("height", 32.0) as f32).max(glam::Vec2::splat(1e-3));
                let origin = match &settings {
                    Some(p) => glam::Vec2::from(p.origin),
                    None => glam::Vec2::new(n.transform.origin.x, n.transform.origin.y) / old * frame,
                };
                n.props.insert("texture".into(), gex_core::Variant::Res(file));
                n.props.insert("width".into(), gex_core::Variant::Num(frame.x as f64));
                n.props.insert("height".into(), gex_core::Variant::Num(frame.y as f64));
                n.transform.origin.x = origin.x;
                n.transform.origin.y = origin.y;
                st.area_cache.get_mut().moved(id);
                st.props_gen += 1;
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
            "TEXT_SIZE" => {
                let text = match a.first() {
                    Some(Value::Text(t)) => t.to_string(),
                    Some(v) => jlb::value::display(v),
                    None => return err("TEXT_SIZE needs the text to measure"),
                };
                let font = match a.get(2) {
                    Some(Value::Text(f)) => f.to_string(),
                    _ => String::new(),
                };
                let vfs = &st.vfs;
                let [w, h] = st.images.text_size(vfs, &text, num_arg(&a, 1, 16.0) as f32, &font, num_arg(&a, 3, 0.0) as f32);
                Ok(jlb::embed::named_table(vec![("w", crate::convert::decimal_num((w as f64 * 100.0).round() / 100.0)), ("h", crate::convert::decimal_num((h as f64 * 100.0).round() / 100.0))]))
            }
            "HAS_GLOBAL" => {
                let n = text_arg(name, &a, 0)?;
                Ok(Value::Bool(_it.shared.contains_key(n.trim_start_matches("GLOBAL."))))
            }
            "GLOBAL_OR" => {
                let n = text_arg(name, &a, 0)?;
                Ok(_it.shared.get(n.trim_start_matches("GLOBAL.")).map(|s| s.borrow().clone()).unwrap_or_else(|| a.get(1).cloned().unwrap_or(Value::Null)))
            }
            "READ_FILE" => {
                let f = text_arg(name, &a, 0)?;
                Ok(st.vfs.read(&f).ok().map(|b| Value::text(&String::from_utf8_lossy(&b))).unwrap_or(Value::Null))
            }
            "READ_JSON" => {
                let f = text_arg(name, &a, 0)?;
                let Ok(b) = st.vfs.read(&f) else { return Ok(Value::Null) };
                match serde_json::from_slice::<serde_json::Value>(&b) {
                    Ok(j) => Ok(crate::extras::plain_json(&j)),
                    Err(e) => err(format!("{} isn't readable JSON: {}", f, e)),
                }
            }
            "POINT_ON" => {
                let id = target(st, a.first())?;
                let p = glam::Vec2::new(num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32);
                Ok(Value::Bool(crate::hit::point_on(st, id, p, truthy(a.get(3), false))))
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
            "SAVE_DATA" => {
                let key = text_arg(name, &a, 0)?;
                crate::extras::save(&st.project.config.name, &key, a.get(1).unwrap_or(&Value::Null)).map_err(jlb::value::fault)?;
                Ok(Value::Null)
            }
            "LOAD_DATA" => crate::extras::load(&st.project.config.name, &text_arg(name, &a, 0)?).map_err(jlb::value::fault),
            "DELETE_DATA" => {
                crate::extras::delete(&st.project.config.name, &text_arg(name, &a, 0)?).map_err(jlb::value::fault)?;
                Ok(Value::Null)
            }
            "MOUSE_WHEEL" => Ok(num(st.wheel as f64)),
            "MOUSE_LOCK" => {
                st.mouse_locked = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
                Ok(Value::Null)
            }
            "MOUSE_DX" => Ok(num(st.mouse_delta[0] as f64)),
            "MOUSE_DY" => Ok(num(st.mouse_delta[1] as f64)),
            "AXIS" => {
                let k = text_arg(name, &a, 0)?.to_ascii_lowercase();
                // Two keys: -1 while the first is held, 1 for the second, 0 for both or neither.
                if a.len() >= 2 {
                    let k2 = text_arg(name, &a, 1)?.to_ascii_lowercase();
                    return Ok(num(st.input.key_down(&k2) as i32 as f64 - st.input.key_down(&k) as i32 as f64));
                }
                Ok(num(st.axes.get(&k).copied().unwrap_or(0.0) as f64))
            }
            "KEY_DOWN" => Ok(Value::Bool(st.input.key_down(&text_arg(name, &a, 0)?.to_lowercase()))),
            "KEY_PRESSED" => Ok(Value::Bool(st.input.key_pressed(&text_arg(name, &a, 0)?.to_lowercase()))),
            "KEY_RELEASED" => Ok(Value::Bool(st.input.key_released(&text_arg(name, &a, 0)?.to_lowercase()))),
            "MOUSE_SCREEN_X" | "MOUSE_SCREEN_Y" => {
                let p = st.screen_fix.get().inverse().transform_point3(glam::Vec3::new(st.input.mouse[0], st.input.mouse[1], 0.0));
                Ok(num(if name == "MOUSE_SCREEN_X" { p.x } else { p.y } as f64))
            }
            "TO_SCREEN" | "TO_WORLD" => {
                let m = if name == "TO_SCREEN" { st.screen_fix.get().inverse() } else { st.screen_fix.get() };
                let p = m.transform_point3(glam::Vec3::new(num_arg(&a, 0, 0.0) as f32, num_arg(&a, 1, 0.0) as f32, 0.0));
                Ok(jlb::embed::named_table(vec![("x", num(p.x as f64)), ("y", num(p.y as f64))]))
            }
            "CLEAR_CANVAS" => {
                let key = canvas_target(st, a.first().unwrap_or(&Value::Null))?;
                let c = a.get(1).filter(|v| !matches!(v, Value::Null)).map(|v| color_arg(Some(v)));
                st.canvas_clear.insert(key.clone(), c);
                // What was drawn into it earlier this frame goes too.
                st.canvas_draws.remove(&key);
                Ok(Value::Null)
            }
            "SURFACE_CREATE" => {
                let (w, h) = (num_arg(&a, 0, 256.0).clamp(1.0, 8192.0) as u32, num_arg(&a, 1, 256.0).clamp(1.0, 8192.0) as u32);
                if st.surfaces.len() >= 256 {
                    return err("too many surfaces (256): let go of ones not needed with SURFACE_FREE");
                }
                st.surface_count += 1;
                let key = format!("@surface:{}", st.surface_count);
                st.surfaces.insert(key.clone(), [w, h]);
                Ok(Value::text(&key))
            }
            "SURFACE_FREE" => {
                let key = text_arg(name, &a, 0)?;
                if st.surfaces.remove(&key).is_some() {
                    st.surfaces_freed.borrow_mut().push(key);
                }
                Ok(Value::Null)
            }
            "POST_SHADER" => {
                let file = match a.first() {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::Text(t)) => t.to_string(),
                    Some(o) => return err(format!("POST_SHADER takes a .wgsl file or NULL, not a {}", o.type_name())),
                };
                st.project.config.graphics.post_shader = gex_core::settings::FileSetting(file);
                if let Some(Value::Table(t, _)) = a.get(1) {
                    for (i, s) in t.items.iter().take(4).enumerate() {
                        st.post_values[i] = as_f64(&s.borrow()).unwrap_or(0.0) as f32;
                    }
                }
                Ok(Value::Null)
            }
            "SET_CURSOR" => {
                match a.first() {
                    None | Some(Value::Null) => {
                        st.cursor = None;
                        st.cursor_hidden = false;
                    }
                    Some(Value::Text(t)) if t.is_empty() || &**t == "default" => {
                        st.cursor = None;
                        st.cursor_hidden = false;
                    }
                    Some(Value::Text(t)) if &**t == "hidden" || &**t == "none" => {
                        st.cursor = None;
                        st.cursor_hidden = true;
                    }
                    Some(Value::Text(t)) => {
                        let vfs = &st.vfs;
                        let [w, h] = st.images.size(vfs, t).ok_or_else(|| jlb::value::fault(format!("SET_CURSOR: can't read the picture {}", t)))?;
                        let (px, py) = (num_arg(&a, 1, 0.0) as f32, num_arg(&a, 2, 0.0) as f32);
                        st.cursor = Some((t.to_string(), [w as f32, h as f32], [px / w.max(1) as f32, py / h.max(1) as f32]));
                        st.cursor_hidden = false;
                    }
                    Some(o) => return err(format!("SET_CURSOR takes a picture, \"hidden\" or NULL, not a {}", o.type_name())),
                }
                Ok(Value::Null)
            }
            "MOUSE_X" => Ok(num(st.input.mouse[0] as f64)),
            "MOUSE_Y" => Ok(num(st.input.mouse[1] as f64)),
            "DELTA_TIME" => Ok(num(st.dt)),
            "GAME_TIME" => Ok(num(st.time)),
            "CHANGE_BLUEPRINT" => {
                let blueprint = text_arg(name, &a, 0)?;
                let fade = num_arg(&a, 1, 0.0) as f32;
                if fade > 0.0 {
                    if st.fade.as_ref().is_none_or(|f| f.to_blueprint.is_none()) {
                        let color = match a.get(2) {
                            Some(v) if !matches!(v, Value::Null) => color_arg(Some(v)),
                            _ => [0.0, 0.0, 0.0, 1.0],
                        };
                        st.fade = Some(crate::world::Fade { to_blueprint: Some(blueprint), time: 0.0, length: fade / 2.0, color });
                    }
                } else {
                    st.change_blueprint = Some(blueprint);
                }
                Ok(Value::Null)
            }
            "REMEMBER" => {
                let key = text_arg(name, &a, 0)?;
                let v = crate::extras::to_json(a.get(1).unwrap_or(&Value::Null), 0).map_err(jlb::value::fault)?;
                st.shared.insert(key, v);
                Ok(Value::Null)
            }
            "RECALL" => Ok(st.shared.get(&text_arg(name, &a, 0)?).map(crate::extras::from_json).unwrap_or(Value::Null)),
            "SHAKE" => {
                let s = num_arg(&a, 0, 8.0).max(0.0) as f32;
                let t = num_arg(&a, 1, 0.4).max(0.01) as f32;
                if s >= st.shake.0 {
                    st.shake = (s, s / t);
                }
                Ok(Value::Null)
            }
            "PAUSE" => {
                st.paused = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
                Ok(Value::Null)
            }
            "PAUSED" => Ok(Value::Bool(st.paused)),
            "SET_GRAPHICS" | "SET_PHYSICS" | "SET_DISPLAY" => {
                let key = text_arg(name, &a, 0)?;
                let v = a.get(1).cloned().unwrap_or(Value::Null);
                let what = &name[4..];
                let c = &mut st.project.config;
                let like = match what {
                    "GRAPHICS" => c.graphics.get(&key),
                    "DISPLAY" => c.display.get(&key),
                    _ => st.physics.settings.get(&key),
                };
                let Some(like) = like else { return err(format!("there's no {} setting called {}", what.to_lowercase(), key)) };
                let Some(var) = to_variant(&v, Some(&like)) else { return err(format!("{} can't take a {}", key, v.type_name())) };
                let r = match what {
                    "GRAPHICS" => c.graphics.set(&key, &var),
                    "DISPLAY" => c.display.set(&key, &var),
                    _ => st.physics.settings.set(&key, &var),
                };
                r.or_else(err)?;
                Ok(Value::Null)
            }
            "GRAPHICS" | "PHYSICS" | "DISPLAY" => {
                use gex_core::settings::{Display, Graphics, PhysicsSettings};
                let c = &st.project.config;
                let all: Vec<(&str, gex_core::Variant)> = match name {
                    "GRAPHICS" => Graphics::FIELDS.iter().filter_map(|f| c.graphics.get(f.name).map(|v| (f.name, v))).collect(),
                    "DISPLAY" => Display::FIELDS.iter().filter_map(|f| c.display.get(f.name).map(|v| (f.name, v))).collect(),
                    _ => PhysicsSettings::FIELDS.iter().filter_map(|f| st.physics.settings.get(f.name).map(|v| (f.name, v))).collect(),
                };
                match a.first() {
                    None | Some(Value::Null) => Ok(jlb::embed::named_table(all.iter().map(|(k, v)| (*k, to_value(v))).collect())),
                    Some(_) => {
                        let key = text_arg(name, &a, 0)?;
                        match all.iter().find(|(k, _)| *k == key) {
                            Some((_, v)) => Ok(to_value(v)),
                            None => err(format!("there's no setting called {}", key)),
                        }
                    }
                }
            }
            "SAVE_DISPLAY" => {
                let keep = a.first().is_none_or(|v| !matches!(v, Value::Bool(false) | Value::Null));
                // Only a built game keeps them: in the editor, Project settings stay in charge.
                if !crate::world::STANDALONE.load(std::sync::atomic::Ordering::Relaxed) {
                    st.log(crate::LogKind::Info, "SAVE_DISPLAY: display settings are only kept by the built game (Build or an export), not when playing in the editor");
                    return Ok(Value::Null);
                }
                let c = &st.project.config;
                crate::extras::save_display(&c.name, keep.then_some(&c.display)).or_else(err)?;
                Ok(Value::Null)
            }
            "HOST_GAME" => {
                let port = num_arg(&a, 0, crate::net::DEFAULT_PORT as f64);
                if !(1.0..=65535.0).contains(&port) {
                    return err("HOST_GAME's port is a number from 1 to 65535");
                }
                crate::net::host(st, port as u16).or_else(err)?;
                Ok(Value::Null)
            }
            "JOIN_GAME" => {
                let addr = match a.first() {
                    None | Some(Value::Null) => "localhost".to_string(),
                    _ => text_arg(name, &a, 0)?,
                };
                let (host, port) = crate::wire::split_address(&addr, num_arg(&a, 1, crate::net::DEFAULT_PORT as f64) as u16);
                crate::net::join(st, &host, port).or_else(err)?;
                Ok(Value::Null)
            }
            "LEAVE_GAME" => {
                for id in crate::net::leave(st) {
                    st.queue.push_back(Pending::Destroy(id));
                }
                Ok(Value::Null)
            }
            "ONLINE" => Ok(Value::Bool(st.net.as_ref().is_some_and(|n| !n.joining()))),
            "IS_HOST" => Ok(Value::Bool(st.net.as_ref().is_some_and(|n| n.host))),
            "MY_ID" => Ok(num(st.net.as_ref().map(|n| n.me).unwrap_or(0) as f64)),
            "PLAYERS" => {
                let mut p: Vec<u32> = st.net.as_ref().map(|n| n.players.clone()).unwrap_or_default();
                p.sort();
                Ok(list_table(p.into_iter().map(|i| num(i as f64)).collect()))
            }
            "SENDER" => Ok(st.net.as_ref().and_then(|n| n.sender).map(|i| num(i as f64)).unwrap_or(Value::Null)),
            "NET_EMIT" => {
                let ev = text_arg(name, &a, 0)?;
                crate::net::send_event(st, None, &ev, &a[1..]).or_else(err)?;
                Ok(Value::Null)
            }
            "NET_SEND" => {
                let to = match a.first() {
                    Some(v @ Value::Num(_)) => as_f64(v).unwrap_or(0.0) as u32,
                    _ => return err("NET_SEND needs a player number first (from PLAYERS, SENDER or on_player_joined)"),
                };
                let ev = text_arg(name, &a, 1)?;
                let me = st.net.as_ref().map(|n| n.me);
                if me == Some(to) {
                    st.queue.push_back(Pending::Event { target: None, handler: format!("on_{}", ev), args: a[2..].to_vec() });
                } else {
                    crate::net::send_event(st, Some(to), &ev, &a[2..]).or_else(err)?;
                }
                Ok(Value::Null)
            }
            "NET_SPAWN" => {
                let (a, vars) = spawn_vars(&a);
                let a = &a[..];
                let res = text_arg(name, a, 0)?;
                let parent = match a.get(4) {
                    None | Some(Value::Null) => st.tree.root,
                    v => Some(target(st, v)?),
                };
                let project = st.project.clone();
                let id = blueprint::instance(&mut st.tree, parent, &res, &|p: &str| project.read_text(p)).map_err(|e| jlb::value::fault(e.0))?;
                let t = &mut st.tree.objects[id].transform;
                t.position.x = num_arg(a, 1, t.position.x as f64) as f32;
                t.position.y = num_arg(a, 2, t.position.y as f64) as f32;
                t.position.z = num_arg(a, 3, t.position.z as f64) as f32;
                crate::net::spawned(st, id, &res);
                st.queue.push_back(Pending::Created(id, vars));
                Ok(id_value(id))
            }
            "NET_SYNC" => {
                let id = target(st, a.first())?;
                crate::net::sync(st, id).or_else(err)?;
                Ok(Value::Null)
            }
            "OWNER" => {
                let id = target(st, a.first())?;
                let me = st.net.as_ref().map(|n| n.me).unwrap_or(0);
                Ok(num(crate::net::shared_root(st, id).and_then(|(_, net)| st.net.as_ref()?.owner_of(&net)).unwrap_or(me) as f64))
            }
            "IS_MINE" => {
                let id = target(st, a.first())?;
                let Some(n) = st.net.as_ref() else { return Ok(Value::Bool(true)) };
                let owner = crate::net::shared_root(st, id).and_then(|(_, net)| n.owner_of(&net));
                Ok(Value::Bool(owner.is_none_or(|o| o == n.me)))
            }
            "SET_OWNER" => {
                let id = target(st, a.first())?;
                let p = match a.get(1) {
                    Some(v @ Value::Num(_)) => as_f64(v).unwrap_or(0.0) as u32,
                    _ => return err("SET_OWNER needs a player number"),
                };
                if st.net.is_none() {
                    return Ok(Value::Null);
                }
                crate::net::set_owner(st, id, p).or_else(err)?;
                Ok(Value::Null)
            }
            "NET_ID" => {
                let id = target(st, a.first())?;
                Ok(crate::net::shared_root(st, id).filter(|(r, _)| *r == id).map(|(_, n)| Value::text(&n)).unwrap_or(Value::Null))
            }
            "NET_OBJECT" => {
                let n = text_arg(name, &a, 0)?;
                Ok(crate::net::net_object(st, &n).map(id_value).unwrap_or(Value::Null))
            }
            "MY_ADDRESS" => Ok(crate::wire::local_ip().map(|s| Value::text(&s)).unwrap_or(Value::Null)),
            "SET_ACTION" => {
                let action = text_arg(name, &a, 0)?.trim().to_lowercase().replace(' ', "_");
                let keys: Vec<String> = match a.get(1) {
                    None | Some(Value::Null) => Vec::new(),
                    Some(Value::Text(t)) => t.split([',', ' ']).map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect(),
                    Some(Value::Table(rc, _)) => rc.items.iter().filter_map(|k| match &*k.borrow() {
                        Value::Text(t) => Some(t.trim().to_lowercase()),
                        _ => None,
                    }).filter(|k| !k.is_empty()).collect(),
                    Some(o) => return err(format!("SET_ACTION needs keys as a list or a text, not a {}", o.type_name())),
                };
                if keys.is_empty() {
                    st.input.actions.remove(&action);
                } else {
                    st.input.actions.insert(action, keys);
                }
                Ok(Value::Null)
            }
            "ACTION" => {
                let keys = |ks: &Vec<String>| jlb::embed::list_table(ks.iter().map(|k| Value::Text(k.as_str().into())).collect());
                match a.first() {
                    None | Some(Value::Null) => Ok(jlb::embed::named_table(st.input.actions.iter().map(|(k, v)| (k.as_str(), keys(v))).collect())),
                    Some(_) => {
                        let action = text_arg(name, &a, 0)?.to_lowercase();
                        Ok(st.input.actions.get(&action).map(keys).unwrap_or(Value::Null))
                    }
                }
            }
            "TIME_SCALE" => {
                if let Some(v) = a.first().and_then(as_f64) {
                    st.time_scale = v.clamp(0.0, 100.0);
                }
                Ok(num(st.time_scale))
            }
            "FULLSCREEN" => {
                if let Some(v) = a.first() {
                    st.project.config.display.fullscreen = !matches!(v, Value::Bool(false) | Value::Null);
                }
                Ok(Value::Bool(st.project.config.display.fullscreen))
            }
            "WINDOW_TITLE" => {
                st.window_title = Some(text_arg(name, &a, 0)?);
                Ok(Value::Null)
            }
            "WINDOW_BORDERS" => {
                st.window.borders = Some(truthy(a.first(), true));
                Ok(Value::Null)
            }
            "WINDOW_ON_TOP" => {
                st.window.on_top = Some(truthy(a.first(), true));
                Ok(Value::Null)
            }
            "WINDOW_CLICK_THROUGH" => {
                st.window.click_through = Some(truthy(a.first(), true));
                Ok(Value::Null)
            }
            "WINDOW_POSITION" => {
                let n = st.window.position.map(|p| p.1 + 1).unwrap_or(0);
                st.window.position = Some(([num_arg(&a, 0, 0.0) as f32, num_arg(&a, 1, 0.0) as f32], n));
                Ok(Value::Null)
            }
            "WINDOW_ICON" => {
                let p = text_arg(name, &a, 0)?;
                if st.project.res_to_path(&p).is_none_or(|f| !f.is_file()) && !p.starts_with("gex://") {
                    return err(format!("WINDOW_ICON: {} isn't a file in the project", p));
                }
                st.window.icon = Some(p);
                Ok(Value::Null)
            }
            "WINDOW_MINIMIZE" => {
                let n = st.window.minimized.map(|p| p.1 + 1).unwrap_or(0);
                st.window.minimized = Some((truthy(a.first(), true), n));
                Ok(Value::Null)
            }
            "QUIT" => {
                st.quit = true;
                Ok(Value::Null)
            }
            _ => err(format!("{} isn't an engine command", name)),
        })();
        Ok(r)
    }
}

/// A different seed for each SFX without one.
fn next_sfx_seed() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    #[cfg(not(target_arch = "wasm32"))]
    let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    #[cfg(target_arch = "wasm32")]
    let start = 0x1234_5678u64;
    let n = N.fetch_add(1, Ordering::Relaxed);
    start.wrapping_add(n.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// The game's achievements and online services (started the first time they're used).
pub(crate) fn online(st: &mut crate::world::WorldState) -> &mut crate::online::Online {
    if st.online.is_none() {
        let keys = st.project.read_text(&format!("res://{}", gex_core::project::ONLINE_KEYS_FILE)).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
        let live = crate::world::STANDALONE.load(std::sync::atomic::Ordering::Relaxed);
        st.online = Some(crate::online::Online::new(st.project.config.online.clone(), keys, &st.project.config.name, live));
    }
    st.online.as_mut().expect("made above")
}
