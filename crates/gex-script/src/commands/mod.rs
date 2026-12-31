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

mod args;
pub(crate) use args::*;
mod draws;
pub use draws::*;
mod host;
pub use host::*;
mod objects;
mod events;
mod physics;
mod input;
mod flow;
mod sound;
mod scores;
mod animation;
mod tiles;
mod drawing;
mod saving;
mod settings;
mod maps;
mod multiplayer;

/// The command groups, in the order the Command reference shows them (command_guide::GROUPS).
const GROUPS: &[fn(&mut WorldState, &mut Interp, &'static str, &[Value]) -> Option<R<Value>>] = &[
    objects::run,
    events::run,
    physics::run,
    input::run,
    flow::run,
    sound::run,
    scores::run,
    animation::run,
    tiles::run,
    drawing::run,
    saving::run,
    settings::run,
    maps::run,
    multiplayer::run,
];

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
    ("RAYCAST", "(x, y, dx, dy, length, ignore, layers, colliders)", "the first 2D body along a line: [object:, x:, y:, nx:, ny:, distance:] or NULL; layers (like \"world, enemies\") limits what it can hit; colliders TRUE: Collider2Ds too"),
    ("RAYCAST_3D", "(x, y, z, dx, dy, dz, length, ignore, layers, colliders)", "the same in 3D"),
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
    ("MUSIC", "(file, volume)", "plays a looping music track, replacing the last one (\"\" stops it); gives its id"),
    ("VOLUME", "(level)", "the master volume, 0 to 1, for every sound (also ones already playing); VOLUME() gives it"),
    ("SOUND_VOLUME", "(id, volume)", "changes one playing sound's own volume (an id from PLAY_SOUND, SFX or MUSIC, or \"music\"); SOUND_VOLUME(id) gives it"),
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
    ("TERRAIN", "(object, col, row)", "the autotile type at a cell of a TileMap2D, like \"grass\" (NULL: none)"),
    ("SET_TERRAIN", "(object, col, row, type)", "makes a cell an autotile type (NULL clears it): its tile and those around it follow"),
    ("TILE_AT", "(object, x, y)", "the cell under a world position: [col:, row:]"),
    ("FIND_PATH", "(tilemap, x1, y1, x2, y2)", "a walkable path through a TileMap2D: a table of [x:, y:] points, or NULL"),
    ("GRID_STEPS", "(cells, from, open, blocked, most)", "how many steps every cell of a grid kept in a table (\"x,y\" names) is from one of them"),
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
    ("KEY_DOWN", "(key)", "TRUE while a key is held: any key on the keyboard (\"a\", \".\" or \"period\", \"?\", \"numpad1\", \"left_shift\"...), mouse buttons (\"mouse_left\", \"mouse_right\", \"mouse_middle\", \"mouse_back\", \"mouse_forward\"), pad buttons, or \"any\""),
    ("KEY_PRESSED", "(key)", "TRUE on the frame a key went down"),
    ("KEY_RELEASED", "(key)", "TRUE on the frame a key went up"),
    ("KEYS_DOWN", "()", "every key, pad button and mouse button held now, by name: a list"),
    ("KEYS_PRESSED", "()", "every key, pad button and mouse button that went down this frame, by name (for \"press a key\" screens and rebinding keys)"),
    ("MOUSE_SCREEN_X", "()", "mouse x in screen space: the game window's pixels, (0, 0) its top-left, whatever the camera does (what on_draw_gui and screen: TRUE draw in)"),
    ("MOUSE_SCREEN_Y", "()", "mouse y in screen space"),
    ("TO_SCREEN", "(x, y)", "a 2D world point in screen space, as [x:, y:]"),
    ("TO_WORLD", "(x, y)", "a screen-space point in the 2D world, as [x:, y:]"),
    ("VIEW_SIZE", "()", "how much of the game shows in the window, in its own pixels, as [w:, h:]: more than its resolution with scale mode expand on a wider or taller window"),
    ("CLEAR_CANVAS", "(canvas, color)", "empties a Canvas2D or surface (fills it with color, or its clear_color / see-through)"),
    ("SURFACE_CREATE", "(w, h)", "makes a picture to draw into (DRAW_* with target: it) that keeps what's drawn; gives its name, which DRAW_SPRITE / textures take like a file"),
    ("SURFACE_FREE", "(surface)", "lets go of a surface made with SURFACE_CREATE"),
    ("POST_SHADER", "(file, [a, b, c, d])", "runs a full-screen shader (.wgsl with fn post(color, uv, time, values)) over the finished picture, with four values it reads as values.x...w; NULL turns it off"),
    ("SET_CURSOR", "(file, x, y)", "draws a picture as the mouse pointer (x, y: its hot spot, in its pixels); \"hidden\" hides the pointer; NULL brings the normal one back"),
    ("MOUSE_X", "()", "mouse x in game coordinates"),
    ("MOUSE_Y", "()", "mouse y in game coordinates"),
    ("MOUSE_WHEEL", "()", "how far the wheel turned this frame"),
    ("MOUSE_WHEEL_X", "()", "how far the wheel went sideways this frame (a tilting wheel, a touchpad): positive is right"),
    ("FOCUS", "(object)", "puts the keyboard and gamepad focus on a Button, Checkbox or Slider (NULL: none); arrows / d-pad move it, Enter / A presses"),
    ("FOCUSED", "()", "the UI object with the keyboard and gamepad focus, or NULL"),
    ("TOUCHES", "()", "every finger on a touch screen: a list of {id, x, y} (in the world, like MOUSE_X)"),
    ("MOUSE_LOCK", "(on)", "hides the mouse and keeps it in the window, for mouse-look (Escape frees it in the editor)"),
    ("MOUSE_DX", "()", "how far the mouse moved sideways this frame, in screen pixels (works while locked)"),
    ("MOUSE_DY", "()", "how far the mouse moved up or down this frame (down is positive)"),
    ("AXIS", "(name) or (key_minus, key_plus)", "a gamepad stick or trigger, -1 to 1: left_x, left_y, right_x, right_y, lt, rt. With two keys: -1 while the first is held, 1 for the second, 0 for both or neither (x += AXIS(\"a\", \"d\") * speed * dt)"),
    ("DELTA_TIME", "()", "seconds since the last frame"),
    ("GAME_TIME", "()", "seconds since this blueprint started"),
    ("DATE", "(local = FALSE)", "today's date and time, in UTC or with local TRUE in this computer's time zone: a table of year, month, day, hour, minute, second, weekday (1 Monday ... 7 Sunday), unix (seconds since 1970), local, offset (minutes ahead of UTC) and zone (\"Europe/London\", \"\" if unknown)"),
    ("LANGUAGE", "()", "the player's language and region, like \"en-US\" or \"fr-FR\" (\"\" if unknown)"),
    ("GEX_VERSION", "()", "the GEX version the game runs on, like \"0.9.5\""),
    ("PLATFORM", "()", "what the game runs on: \"windows\", \"linux\", \"mac\", \"web\", \"android\" or \"ios\""),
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
    // GEX lets a script's own names have capitals (Score, MAX_SPEED, spawnEnemy).
    jlb::host::any_case_names(true);
    // What a task's thread (START) kept goes before it ends.
    jlb::host::on_task_end(|| {
        crate::world::forget_keys();
        gex_core::blueprint::forget_kept();
        gex_core::render::forget_tiles();
    });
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
        full_path: gex_core::fs::full_path,
        is_folder: |p| gex_core::fs::metadata(p).ok().map(|m| m.is_dir),
        remove: gex_core::fs::remove_file,
    });
}

pub struct EngineHost {
    pub st: Rc<RefCell<WorldState>>,
}

impl Host for EngineHost {
    fn call(&mut self, _it: &mut Interp, name: &'static str, a: Vec<Value>) -> Result<R<Value>, Vec<Value>> {
        // Which engine command a name is, and which group runs it, worked out once per name
        // (the names come from the scripts' parsed text, so the same name is the same piece
        // of text): looking through ~200 commands and 14 groups for every call cost more than
        // many commands themselves.
        thread_local! {
            static KNOWN: std::cell::RefCell<std::collections::HashMap<(usize, usize), Option<(&'static str, usize)>, jlb::value::FastHash>> = std::cell::RefCell::new(Default::default());
        }
        let key = (name.as_ptr() as usize, name.len());
        let known = KNOWN.with(|k| k.borrow().get(&key).copied());
        let (name, group) = match known {
            Some(None) => return Err(a),
            Some(Some(k)) => k,
            None => {
                let canon = OLD_NAMES.iter().find(|o| o.0 == name).map_or(name, |o| o.1);
                if !COMMANDS.iter().any(|c| c.0 == canon) {
                    KNOWN.with(|k| k.borrow_mut().insert(key, None));
                    return Err(a);
                }
                (canon, usize::MAX)
            }
        };
        if name == "SPAWN" {
            return Ok(self.spawn(_it, &a));
        }
        let mut st = self.st.borrow_mut();
        let st = &mut *st;
        // Inside a task (START), NULL means the object the task belongs to.
        if let Some(tag) = _it.running_tag() {
            st.current = Some(crate::world::tag_object(tag));
        }
        let a = &a[..];
        let r: R<Value> = (|| {
            // Each group of commands (commands/<group>.rs) runs its own (only names in its own
            // list, so the one that ran a name before is the one to ask).
            if let Some(g) = GROUPS.get(group) {
                if let Some(r) = g(st, _it, name, a) {
                    return r;
                }
            }
            for (i, g) in GROUPS.iter().enumerate() {
                if let Some(r) = g(st, _it, name, a) {
                    KNOWN.with(|k| k.borrow_mut().insert(key, Some((name, i))));
                    return r;
                }
            }
            err(format!("{} isn't an engine command", name))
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
