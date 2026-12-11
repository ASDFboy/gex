//! Prefabs: ready-made objects to drop into a blueprint (a player with its scripts set up, a
//! coin, a checkpoint...). Adding one copies its blueprint and script into the project's
//! prefabs folder (once: later changes there are yours) and places an instance of it.
//!
//! They talk to each other with events, so any of them work together: pickups and hazards
//! find the player through GLOBAL.player, and EMIT score_changed, health_changed, player_hurt,
//! heal, bounce, checkpoint, key_taken and level_done.

use gex_core::disk::PathExt as _;
pub struct Prefab {
    pub name: &'static str,
    pub help: &'static str,
    /// "Players" are always offered; the rest only with GEX settings → Editor → More prefabs.
    pub group: &'static str,
    /// For 2D blueprints (else 3D).
    pub two_d: bool,
    /// Its files (project path, content); the first is the blueprint placed.
    pub files: &'static [(&'static str, &'static str)],
    /// Input actions it uses, added to the project when missing.
    pub actions: &'static [(&'static str, &'static [&'static str])],
}

const MOVE_LR: [(&str, &[&str]); 3] = [("move_left", &["left", "a", "pad_left"]), ("move_right", &["right", "d", "pad_right"]), ("jump", &["space", "w", "up", "pad_a"])];

pub const ALL: &[Prefab] = &[
    Prefab {
        name: "Platformer player",
        help: "Runs and jumps (with coyote time, jump buffering and short hops), takes hits, falls back to the last checkpoint. A camera follows it.",
        group: "Players",
        two_d: true,
        files: &[("prefabs/platformer_player.jblueprint", PLATFORMER_BP), ("prefabs/platformer_player.jlb", PLATFORMER)],
        actions: &MOVE_LR,
    },
    Prefab {
        name: "Top-down player",
        help: "Walks in eight directions (keys or a stick), takes hits. A camera follows it.",
        group: "Players",
        two_d: true,
        files: &[("prefabs/topdown_player.jblueprint", TOPDOWN_BP), ("prefabs/topdown_player.jlb", TOPDOWN)],
        actions: &[("move_left", &["left", "a", "pad_left"]), ("move_right", &["right", "d", "pad_right"]), ("move_up", &["up", "w", "pad_up"]), ("move_down", &["down", "s", "pad_down"])],
    },
    Prefab {
        name: "First-person player",
        help: "Mouse look, walking, sprinting and jumping, with a camera for its head. Esc lets go of the mouse.",
        group: "Players",
        two_d: false,
        files: &[("prefabs/fps_player.jblueprint", FPS_BP), ("prefabs/fps_player.jlb", FPS)],
        actions: &[("move_left", &["a", "left", "pad_left"]), ("move_right", &["d", "right", "pad_right"]), ("move_forward", &["w", "up", "pad_up"]), ("move_back", &["s", "down", "pad_down"]), ("jump", &["space", "pad_a"]), ("sprint", &["shift", "pad_ls"])],
    },
    Prefab { name: "Score and health", help: "Shows the score and the player's health in a corner.", group: "Players", two_d: true, files: &[("prefabs/hud.jblueprint", HUD_BP), ("prefabs/hud.jlb", HUD)], actions: &[] },
    Prefab { name: "Coin", help: "Bobs up and down; touching it adds to the score.", group: "Pickups", two_d: true, files: &[("prefabs/coin.jblueprint", COIN_BP), ("prefabs/coin.jlb", COIN)], actions: &[] },
    Prefab { name: "Heart", help: "Gives the player back some health.", group: "Pickups", two_d: true, files: &[("prefabs/heart.jblueprint", HEART_BP), ("prefabs/heart.jlb", HEART)], actions: &[] },
    Prefab { name: "Key", help: "Taking it opens every Door.", group: "Pickups", two_d: true, files: &[("prefabs/key.jblueprint", KEY_BP), ("prefabs/key.jlb", KEY)], actions: &[] },
    Prefab {
        name: "Chest",
        help: "Opens when the player stands at it and presses interact (E), giving coins.",
        group: "Pickups",
        two_d: true,
        files: &[("prefabs/chest.jblueprint", CHEST_BP), ("prefabs/chest.jlb", CHEST)],
        actions: &[("interact", &["e", "enter", "pad_x"])],
    },
    Prefab { name: "Platform", help: "A solid block to stand on.", group: "World", two_d: true, files: &[("prefabs/platform.jblueprint", PLATFORM_BP)], actions: &[] },
    Prefab { name: "Moving platform", help: "Slides back and forth (set how far and how fast).", group: "World", two_d: true, files: &[("prefabs/moving_platform.jblueprint", MOVING_BP), ("prefabs/moving_platform.jlb", MOVING)], actions: &[] },
    Prefab { name: "Door", help: "A wall that opens when a Key is taken.", group: "World", two_d: true, files: &[("prefabs/door.jblueprint", DOOR_BP), ("prefabs/door.jlb", DOOR)], actions: &[] },
    Prefab { name: "Jump pad", help: "Throws the player high up.", group: "World", two_d: true, files: &[("prefabs/jump_pad.jblueprint", PAD_BP), ("prefabs/jump_pad.jlb", PAD)], actions: &[] },
    Prefab { name: "Checkpoint", help: "Touching it makes it the place the player comes back to.", group: "World", two_d: true, files: &[("prefabs/checkpoint.jblueprint", CHECK_BP), ("prefabs/checkpoint.jlb", CHECK)], actions: &[] },
    Prefab { name: "Goal", help: "Touching it finishes the level (EMITs level_done; goes to another blueprint if you set one).", group: "World", two_d: true, files: &[("prefabs/goal.jblueprint", GOAL_BP), ("prefabs/goal.jlb", GOAL)], actions: &[] },
    Prefab { name: "Spikes", help: "Hurts the player.", group: "Dangers", two_d: true, files: &[("prefabs/spikes.jblueprint", SPIKES_BP), ("prefabs/hazard.jlb", HAZARD)], actions: &[] },
    Prefab { name: "Walker enemy", help: "Walks back and forth, turning at walls and ledges; hurts the player.", group: "Dangers", two_d: true, files: &[("prefabs/walker.jblueprint", WALKER_BP), ("prefabs/walker.jlb", WALKER)], actions: &[] },
    Prefab { name: "Spawner", help: "Makes an instance of a blueprint every few seconds (set which and how often).", group: "World", two_d: true, files: &[("prefabs/spawner.jblueprint", SPAWNER_BP), ("prefabs/spawner.jlb", SPAWNER)], actions: &[] },
    Prefab { name: "Coin (3D)", help: "Spins; touching it adds to the score.", group: "Pickups", two_d: false, files: &[("prefabs/coin3d.jblueprint", COIN3D_BP), ("prefabs/coin3d.jlb", COIN3D)], actions: &[] },
    Prefab { name: "Crate (3D)", help: "A box that falls, tumbles and can be pushed.", group: "World", two_d: false, files: &[("prefabs/crate3d.jblueprint", CRATE3D_BP)], actions: &[] },
    Prefab { name: "Jump pad (3D)", help: "Throws the player high up.", group: "World", two_d: false, files: &[("prefabs/jump_pad3d.jblueprint", PAD3D_BP), ("prefabs/jump_pad.jlb", PAD)], actions: &[] },
];

/// The prefabs offered for a blueprint (2D or 3D), with or without the generic ones.
pub fn offered(two_d: bool, more: bool) -> impl Iterator<Item = &'static Prefab> {
    ALL.iter().filter(move |p| p.two_d == two_d && (more || p.group == "Players"))
}

/// Puts a prefab's files in the project (keeping ones already there) and its input actions;
/// gives the blueprint to place.
pub fn install(project: &mut gex_core::project::Project, p: &Prefab) -> Result<String, String> {
    for (path, text) in p.files {
        let f = project.dir.join(path);
        if !f.fs_exists() {
            if let Some(d) = f.parent() {
                gex_core::disk::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            gex_core::disk::write(&f, text).map_err(|e| format!("couldn't write {}: {}", path, e))?;
        }
    }
    let mut changed = false;
    for (name, keys) in p.actions {
        if !project.config.actions.contains_key(*name) {
            project.config.actions.insert(name.to_string(), keys.iter().map(|k| k.to_string()).collect());
            changed = true;
        }
    }
    if changed {
        project.save().map_err(|e| e.to_string())?;
    }
    Ok(format!("res://{}", p.files[0].0))
}

// ---------------------------------------------------------------- players

const PLATFORMER_BP: &str = r##"(
  format: 1,
  root: (
    name: "Player",
    kind: Some(Body2D),
    props: {"body": Text("kinematic"), "width": Num(28.0), "height": Num(44.0)},
    scripts: ["res://prefabs/platformer_player.jlb"],
    groups: ["player"],
    children: [
      (name: "Look", kind: Some(Sprite2D), props: {"width": Num(28.0), "height": Num(44.0), "color": Color((0.4, 0.75, 0.96, 1.0))}),
      (name: "Camera", kind: Some(Camera2D), props: {"smoothing": Num(6.0)}),
    ],
  ),
)
"##;

const PLATFORMER: &str = r##">> A platformer player (a GEX prefab): runs, jumps, takes hits and comes back to the last
>> checkpoint. Change the numbers below to change how it feels. Its keys are the input actions
>> move_left, move_right and jump (Project settings → Input).

speed = 260         >> top running speed (pixels a second)
accel = 2200        >> how quickly it gets up to speed
friction = 2600     >> how quickly it stops on the ground
air_control = 0.6   >> how much it can steer in the air (0 to 1)
gravity = 1500
fall_limit = 900    >> the fastest it falls
jump = 560          >> how hard it jumps
jump_cut = 0.45     >> letting go of jump early cuts the jump to this much
coyote = 0.1        >> seconds after running off a ledge that jumping still works
buffer = 0.12       >> seconds a jump pressed just before landing is remembered
max_hp = 3
fall_y = 3000       >> falling below this counts as falling off the world

vx = 0
vy = 0
on_floor = FALSE
since_floor = 1
since_jump = 1
cut = FALSE
hp = 3
hurt_time = 0

DEF on_create() {
	GLOBAL.player = self.id
	GLOBAL.checkpoint_x = self.x
	GLOBAL.checkpoint_y = self.y
	GLOBAL hp = max_hp
	EMIT("health_changed", hp, max_hp)
}

DEF approach(v, to, step) {
	IF v < to { RETURN MIN(v + step, to) }
	RETURN MAX(v - step, to)
}

DEF on_physics(dt) {
	dir = AXIS("left_x")
	IF ABS(dir) < 0.2 { dir = 0 }
	IF KEY_DOWN("move_left") { dir = -1 }
	IF KEY_DOWN("move_right") { dir = 1 }
	control = 1
	IF on_floor == FALSE { control = air_control }
	IF dir == 0 {
		GLOBAL vx = approach(vx, 0, friction * control * dt)
	} ELSE {
		GLOBAL vx = approach(vx, dir * speed, accel * control * dt)
	}
	GLOBAL since_floor += dt
	GLOBAL since_jump += dt
	IF KEY_PRESSED("jump") { GLOBAL since_jump = 0 }
	IF since_jump <= buffer AND since_floor <= coyote {
		GLOBAL vy = 0 - jump
		GLOBAL since_jump = buffer + 1
		GLOBAL since_floor = coyote + 1
		GLOBAL cut = FALSE
	}
	>> Letting go of jump on the way up: a shorter hop.
	IF vy < 0 AND cut == FALSE AND KEY_DOWN("jump") == FALSE {
		GLOBAL vy = vy * jump_cut
		GLOBAL cut = TRUE
	}
	GLOBAL vy = MIN(vy + gravity * dt, fall_limit)
	GLOBAL on_floor = MOVE(NULL, vx * dt, vy * dt)
	IF on_floor {
		GLOBAL since_floor = 0
		IF vy > 0 { GLOBAL vy = 0 }
	}
	>> Bumping a ceiling ends the jump.
	half = GET(self.id, "height") / 2
	above = RAYCAST(self.x, self.y - half - 1, 0, -1, 3, self.id)
	IF above !== NULL AND vy < 0 { GLOBAL vy = 0 }
	IF self.y > fall_y { respawn() }
	GLOBAL hurt_time = MAX(0, hurt_time - dt)
}

DEF respawn() {
	self.x = GLOBAL.checkpoint_x
	self.y = GLOBAL.checkpoint_y
	GLOBAL vx = 0
	GLOBAL vy = 0
	GLOBAL hp = max_hp
	EMIT("health_changed", hp, max_hp)
	EMIT("player_respawned")
}

DEF on_player_hurt(amount) {
	IF hurt_time > 0 { RETURN }
	GLOBAL hp -= amount
	GLOBAL hurt_time = 1
	EMIT("health_changed", hp, max_hp)
	SHAKE(6, 0.25)
	IF hp <= 0 {
		respawn()
		RETURN
	}
	GLOBAL vy = 0 - jump * 0.5
}

DEF on_heal(amount) {
	GLOBAL hp = MIN(max_hp, hp + amount)
	EMIT("health_changed", hp, max_hp)
}

DEF on_bounce(strength) {
	GLOBAL vy = 0 - strength
	GLOBAL since_floor = coyote + 1
	GLOBAL cut = TRUE
}

DEF on_checkpoint(x, y) {
	GLOBAL.checkpoint_x = x
	GLOBAL.checkpoint_y = y
}
"##;

const TOPDOWN_BP: &str = r##"(
  format: 1,
  root: (
    name: "Player",
    kind: Some(Body2D),
    props: {"body": Text("kinematic"), "width": Num(28.0), "height": Num(28.0)},
    scripts: ["res://prefabs/topdown_player.jlb"],
    groups: ["player"],
    children: [
      (name: "Look", kind: Some(Sprite2D), props: {"width": Num(28.0), "height": Num(28.0), "color": Color((0.4, 0.75, 0.96, 1.0))}),
      (name: "Camera", kind: Some(Camera2D), props: {"smoothing": Num(6.0)}),
    ],
  ),
)
"##;

const TOPDOWN: &str = r##">> A top-down player (a GEX prefab): walks in eight directions with the input actions
>> move_left, move_right, move_up and move_down, or a gamepad stick.

speed = 220
accel = 1800
max_hp = 3

vx = 0
vy = 0
hp = 3
hurt_time = 0

DEF on_create() {
	GLOBAL.player = self.id
	GLOBAL.checkpoint_x = self.x
	GLOBAL.checkpoint_y = self.y
	GLOBAL hp = max_hp
	EMIT("health_changed", hp, max_hp)
}

DEF approach(v, to, step) {
	IF v < to { RETURN MIN(v + step, to) }
	RETURN MAX(v - step, to)
}

DEF on_physics(dt) {
	mx = AXIS("left_x")
	my = AXIS("left_y")
	IF ABS(mx) < 0.2 { mx = 0 }
	IF ABS(my) < 0.2 { my = 0 }
	IF KEY_DOWN("move_left") { mx = -1 }
	IF KEY_DOWN("move_right") { mx = 1 }
	IF KEY_DOWN("move_up") { my = -1 }
	IF KEY_DOWN("move_down") { my = 1 }
	>> Diagonals aren't faster.
	IF ABS(mx) == 1 AND ABS(my) == 1 {
		mx = mx * 0.7071
		my = my * 0.7071
	}
	GLOBAL vx = approach(vx, mx * speed, accel * dt)
	GLOBAL vy = approach(vy, my * speed, accel * dt)
	MOVE(NULL, vx * dt, vy * dt)
	GLOBAL hurt_time = MAX(0, hurt_time - dt)
}

DEF on_player_hurt(amount) {
	IF hurt_time > 0 { RETURN }
	GLOBAL hp -= amount
	GLOBAL hurt_time = 1
	SHAKE(6, 0.25)
	IF hp <= 0 {
		self.x = GLOBAL.checkpoint_x
		self.y = GLOBAL.checkpoint_y
		GLOBAL hp = max_hp
		EMIT("player_respawned")
	}
	EMIT("health_changed", hp, max_hp)
}

DEF on_heal(amount) {
	GLOBAL hp = MIN(max_hp, hp + amount)
	EMIT("health_changed", hp, max_hp)
}

DEF on_checkpoint(x, y) {
	GLOBAL.checkpoint_x = x
	GLOBAL.checkpoint_y = y
}
"##;

const FPS_BP: &str = r##"(
  format: 1,
  root: (
    name: "Player",
    kind: Some(Body3D),
    props: {"body": Text("kinematic"), "shape": Text("capsule"), "width": Num(0.6), "height": Num(1.8), "depth": Num(0.6), "radius": Num(0.3)},
    scripts: ["res://prefabs/fps_player.jlb"],
    groups: ["player"],
    children: [
      (name: "Head", kind: Some(Camera3D), transform: Some((position: (0.0, 0.7, 0.0))), props: {"fov": Num(80.0)}),
    ],
  ),
)
"##;

const FPS: &str = r##">> A first-person player (a GEX prefab): mouse look, walking, sprinting and jumping.
>> Keys: the input actions move_forward, move_back, move_left, move_right, jump and sprint.
>> Esc lets go of the mouse; clicking takes it again. Angles are in degrees.

speed = 6
sprint_speed = 10
gravity = 20
jump = 7
sensitivity = 0.15
max_hp = 3

vy = 0
on_floor = FALSE
yaw = 0
pitch = 0
hp = 3

DEF on_create() {
	GLOBAL.player = self.id
	GLOBAL.checkpoint_x = self.x
	GLOBAL.checkpoint_y = self.y
	GLOBAL.checkpoint_z = self.z
	GLOBAL yaw = self.rotation_y
	GLOBAL hp = max_hp
	MOUSE_LOCK(TRUE)
	EMIT("health_changed", hp, max_hp)
}

DEF on_destroy() {
	MOUSE_LOCK(FALSE)
}

DEF on_step(dt) {
	IF KEY_PRESSED("escape") { MOUSE_LOCK(FALSE) }
	GLOBAL yaw -= MOUSE_DX() * sensitivity + AXIS("right_x") * 150 * dt
	GLOBAL pitch -= MOUSE_DY() * sensitivity + AXIS("right_y") * 150 * dt
	GLOBAL pitch = MAX(-85, MIN(85, pitch))
	self.rotation_y = yaw
	SET("Head", "rotation_x", pitch)
}

DEF on_mouse_pressed(button, x, y) {
	MOUSE_LOCK(TRUE)
}

DEF on_physics(dt) {
	fx = AXIS("left_x")
	fz = AXIS("left_y")
	IF ABS(fx) < 0.2 { fx = 0 }
	IF ABS(fz) < 0.2 { fz = 0 }
	IF KEY_DOWN("move_left") { fx = -1 }
	IF KEY_DOWN("move_right") { fx = 1 }
	IF KEY_DOWN("move_forward") { fz = -1 }
	IF KEY_DOWN("move_back") { fz = 1 }
	IF ABS(fx) == 1 AND ABS(fz) == 1 {
		fx = fx * 0.7071
		fz = fz * 0.7071
	}
	s = speed
	IF KEY_DOWN("sprint") { s = sprint_speed }
	mx = fx * COS(yaw) + fz * SIN(yaw)
	mz = fz * COS(yaw) - fx * SIN(yaw)
	IF KEY_PRESSED("jump") AND on_floor { GLOBAL vy = jump }
	GLOBAL vy -= gravity * dt
	GLOBAL on_floor = MOVE(NULL, mx * s * dt, vy * dt, mz * s * dt)
	IF on_floor AND vy < 0 { GLOBAL vy = 0 }
	IF self.y < -50 { respawn() }
}

DEF respawn() {
	self.x = GLOBAL.checkpoint_x
	self.y = GLOBAL.checkpoint_y
	self.z = GLOBAL_OR("checkpoint_z", 0)
	GLOBAL vy = 0
	GLOBAL hp = max_hp
	EMIT("health_changed", hp, max_hp)
}

DEF on_player_hurt(amount) {
	GLOBAL hp -= amount
	IF hp <= 0 { respawn() }
	EMIT("health_changed", hp, max_hp)
}

DEF on_bounce(strength) {
	GLOBAL vy = strength / 60
}
"##;

const HUD_BP: &str = r##"(
  format: 1,
  root: (
    name: "Hud",
    kind: Some(Label),
    transform: Some((position: (16.0, 12.0, 0.0))),
    props: {"text": Text("Score 0"), "size": Num(20.0)},
    scripts: ["res://prefabs/hud.jlb"],
  ),
)
"##;

const HUD: &str = r##">> Shows the score and health (a GEX prefab), from the score_changed and health_changed events.

score = 0
hp = -1
max_hp = 0

DEF show() {
	t = "Score " + STR(score)
	IF hp >= 0 { t = t + "    Health " + STR(hp) + " / " + STR(max_hp) }
	SET(self.id, "text", t)
}

DEF on_create() { show() }

DEF on_score_changed(value) {
	GLOBAL score = value
	show()
}

DEF on_health_changed(value, most) {
	GLOBAL hp = value
	GLOBAL max_hp = most
	show()
}
"##;

// ---------------------------------------------------------------- pickups

const COIN_BP: &str = r##"(
  format: 1,
  root: (
    name: "Coin",
    kind: Some(Collider2D),
    props: {"width": Num(22.0), "height": Num(22.0)},
    scripts: ["res://prefabs/coin.jlb"],
    groups: ["coins"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(22.0), "height": Num(22.0), "color": Color((0.95, 0.78, 0.2, 1.0))})],
  ),
)
"##;

const COIN: &str = r##">> A coin (a GEX prefab): bobs up and down; the player touching it adds `value` to
>> GLOBAL.score and EMITs score_changed.

value = 1
start_y = self.y
t = RANDOM(0, 100) / 10

DEF on_step(dt) {
	GLOBAL t += dt
	self.y = start_y + SIN(t * 180) * 5
}

DEF on_collide_start(other) {
	IF other !== GLOBAL_OR("player", NULL) { RETURN }
	GLOBAL.score = GLOBAL_OR("score", 0) + value
	EMIT("score_changed", GLOBAL.score)
	DESTROY(self.id)
}
"##;

const HEART_BP: &str = r##"(
  format: 1,
  root: (
    name: "Heart",
    kind: Some(Collider2D),
    props: {"width": Num(22.0), "height": Num(22.0)},
    scripts: ["res://prefabs/heart.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(22.0), "height": Num(20.0), "color": Color((0.95, 0.3, 0.45, 1.0))})],
  ),
)
"##;

const HEART: &str = r##">> A heart (a GEX prefab): the player touching it gets `amount` health back (EMIT heal).

amount = 1

DEF on_collide_start(other) {
	IF other !== GLOBAL_OR("player", NULL) { RETURN }
	EMIT("heal", amount)
	DESTROY(self.id)
}
"##;

const KEY_BP: &str = r##"(
  format: 1,
  root: (
    name: "Key",
    kind: Some(Collider2D),
    props: {"width": Num(18.0), "height": Num(26.0)},
    scripts: ["res://prefabs/key.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(14.0), "height": Num(26.0), "color": Color((1.0, 0.85, 0.3, 1.0))})],
  ),
)
"##;

const KEY: &str = r##">> A key (a GEX prefab): the player taking it EMITs key_taken, which opens Doors with the
>> same `lock` name ("" opens every door).

lock = ""

DEF on_collide_start(other) {
	IF other !== GLOBAL_OR("player", NULL) { RETURN }
	EMIT("key_taken", lock)
	DESTROY(self.id)
}
"##;

const CHEST_BP: &str = r##"(
  format: 1,
  root: (
    name: "Chest",
    kind: Some(Collider2D),
    props: {"width": Num(44.0), "height": Num(32.0)},
    scripts: ["res://prefabs/chest.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(40.0), "height": Num(28.0), "color": Color((0.6, 0.38, 0.18, 1.0))})],
  ),
)
"##;

const CHEST: &str = r##">> A chest (a GEX prefab): when the player stands at it and presses interact, it opens
>> and gives `coins` to the score (EMITs chest_opened and score_changed).

coins = 5
player_here = FALSE
opened = FALSE

DEF on_collide_start(other) {
	IF other == GLOBAL_OR("player", NULL) { GLOBAL player_here = TRUE }
}

DEF on_collide_end(other) {
	IF other == GLOBAL_OR("player", NULL) { GLOBAL player_here = FALSE }
}

DEF on_step(dt) {
	IF opened OR player_here == FALSE { RETURN }
	IF KEY_PRESSED("interact") {
		GLOBAL opened = TRUE
		SET("Look", "color", "#e0b040")
		GLOBAL.score = GLOBAL_OR("score", 0) + coins
		EMIT("score_changed", GLOBAL.score)
		EMIT("chest_opened", self.id)
	}
}
"##;

// ---------------------------------------------------------------- world

const PLATFORM_BP: &str = r##"(
  format: 1,
  root: (
    name: "Platform",
    kind: Some(Body2D),
    props: {"body": Text("static"), "width": Num(160.0), "height": Num(24.0)},
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(160.0), "height": Num(24.0), "color": Color((0.35, 0.42, 0.5, 1.0))})],
  ),
)
"##;

const MOVING_BP: &str = r##"(
  format: 1,
  root: (
    name: "MovingPlatform",
    kind: Some(Body2D),
    props: {"body": Text("kinematic"), "width": Num(120.0), "height": Num(20.0)},
    scripts: ["res://prefabs/moving_platform.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(120.0), "height": Num(20.0), "color": Color((0.45, 0.55, 0.65, 1.0))})],
  ),
)
"##;

const MOVING: &str = r##">> A moving platform (a GEX prefab): slides `distance_x`, `distance_y` pixels away and back,
>> taking `seconds` each way.

distance_x = 200
distance_y = 0
seconds = 2
start_x = self.x
start_y = self.y
t = 0

DEF on_physics(dt) {
	GLOBAL t += dt
	>> 0 to 1 and back, easing at the ends.
	k = 0.5 - COS(t / seconds * 180) / 2
	self.x = start_x + distance_x * k
	self.y = start_y + distance_y * k
}
"##;

const DOOR_BP: &str = r##"(
  format: 1,
  root: (
    name: "Door",
    kind: Some(Body2D),
    props: {"body": Text("static"), "width": Num(24.0), "height": Num(96.0)},
    scripts: ["res://prefabs/door.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(24.0), "height": Num(96.0), "color": Color((0.55, 0.35, 0.2, 1.0))})],
  ),
)
"##;

const DOOR: &str = r##">> A door (a GEX prefab): opens (goes away) when a Key with the same `lock` is taken
>> ("" opens for any key).

lock = ""

DEF on_key_taken(which) {
	IF lock == "" OR which == "" OR which == lock { DESTROY(self.id) }
}
"##;

const PAD_BP: &str = r##"(
  format: 1,
  root: (
    name: "JumpPad",
    kind: Some(Collider2D),
    props: {"width": Num(48.0), "height": Num(12.0)},
    scripts: ["res://prefabs/jump_pad.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(48.0), "height": Num(12.0), "color": Color((0.45, 0.9, 0.5, 1.0))})],
  ),
)
"##;

const PAD: &str = r##">> A jump pad (a GEX prefab): throws the player up (EMITs bounce with `strength`).

strength = 900

DEF on_collide_start(other) {
	IF other == GLOBAL_OR("player", NULL) { EMIT("bounce", strength) }
}
"##;

const CHECK_BP: &str = r##"(
  format: 1,
  root: (
    name: "Checkpoint",
    kind: Some(Collider2D),
    props: {"width": Num(24.0), "height": Num(64.0)},
    scripts: ["res://prefabs/checkpoint.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(6.0), "height": Num(64.0), "color": Color((0.7, 0.7, 0.75, 1.0))})],
  ),
)
"##;

const CHECK: &str = r##">> A checkpoint (a GEX prefab): touching it makes it where the player comes back to
>> (EMITs checkpoint with its place).

DEF on_collide_start(other) {
	IF other !== GLOBAL_OR("player", NULL) { RETURN }
	EMIT("checkpoint", self.x, self.y)
	SET("Look", "color", "#60e080")
}
"##;

const GOAL_BP: &str = r##"(
  format: 1,
  root: (
    name: "Goal",
    kind: Some(Collider2D),
    props: {"width": Num(32.0), "height": Num(64.0)},
    scripts: ["res://prefabs/goal.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(32.0), "height": Num(64.0), "color": Color((0.98, 0.85, 0.3, 1.0))})],
  ),
)
"##;

const GOAL: &str = r##">> A goal (a GEX prefab): the player touching it EMITs level_done, then goes to `next`
>> (a blueprint, like "res://blueprints/level2.jblueprint"), if it's set.

next = ""
done = FALSE

DEF on_collide_start(other) {
	IF done OR other !== GLOBAL_OR("player", NULL) { RETURN }
	GLOBAL done = TRUE
	EMIT("level_done")
	IF next !== "" { CHANGE_BLUEPRINT(next) }
}
"##;

// ---------------------------------------------------------------- dangers

const SPIKES_BP: &str = r##"(
  format: 1,
  root: (
    name: "Spikes",
    kind: Some(Collider2D),
    props: {"width": Num(64.0), "height": Num(16.0)},
    scripts: ["res://prefabs/hazard.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(64.0), "height": Num(16.0), "color": Color((0.85, 0.85, 0.9, 1.0))})],
  ),
)
"##;

const HAZARD: &str = r##">> Something that hurts (a GEX prefab): the player touching it takes `damage`
>> (EMITs player_hurt).

damage = 1

DEF on_collide_start(other) {
	IF other == GLOBAL_OR("player", NULL) { EMIT("player_hurt", damage) }
}
"##;

const WALKER_BP: &str = r##"(
  format: 1,
  root: (
    name: "Walker",
    kind: Some(Body2D),
    props: {"body": Text("kinematic"), "width": Num(30.0), "height": Num(28.0)},
    scripts: ["res://prefabs/walker.jlb"],
    groups: ["enemies"],
    children: [
      (name: "Look", kind: Some(Sprite2D), props: {"width": Num(30.0), "height": Num(28.0), "color": Color((0.9, 0.35, 0.35, 1.0))}),
      (name: "Hitbox", kind: Some(Collider2D), props: {"width": Num(34.0), "height": Num(30.0)}),
    ],
  ),
)
"##;

const WALKER: &str = r##">> A walking enemy (a GEX prefab): walks, turning at walls and ledges (with `careful`),
>> and hurts the player it touches.

speed = 80
gravity = 1500
damage = 1
careful = TRUE      >> turns around at ledges instead of walking off
dir = -1
vy = 0

DEF on_physics(dt) {
	GLOBAL vy = MIN(vy + gravity * dt, 900)
	half_w = GET(self.id, "width") / 2
	half_h = GET(self.id, "height") / 2
	>> A wall just ahead, or (careful) no floor ahead: turn around.
	wall = RAYCAST(self.x + dir * (half_w + 1), self.y, dir, 0, 4, self.id)
	ground = RAYCAST(self.x + dir * (half_w + 2), self.y + half_h, 0, 1, 8, self.id)
	IF wall !== NULL OR (careful AND ground == NULL AND vy == 0) { GLOBAL dir = 0 - dir }
	on_floor = MOVE(NULL, dir * speed * dt, vy * dt)
	IF on_floor { GLOBAL vy = 0 }
}

DEF on_collide_start(other) {
	IF other == GLOBAL_OR("player", NULL) { EMIT("player_hurt", damage) }
}
"##;

const SPAWNER_BP: &str = r##"(
  format: 1,
  root: (
    name: "Spawner",
    kind: Some(Object2D),
    scripts: ["res://prefabs/spawner.jlb"],
    children: [(name: "Look", kind: Some(Sprite2D), props: {"width": Num(20.0), "height": Num(20.0), "color": Color((0.6, 0.5, 0.9, 0.5))})],
  ),
)
"##;

const SPAWNER: &str = r##">> A spawner (a GEX prefab): makes an instance of `what` (a blueprint) at its place every
>> `every` seconds, `limit` times in all (0: forever).

what = "res://prefabs/coin.jblueprint"
every = 3
limit = 0
made = 0

DEF on_create() {
	TIMER("spawn", every, TRUE)
}

DEF on_timer_spawn() {
	IF what == "" OR (limit > 0 AND made >= limit) { RETURN }
	SPAWN(what, self.x, self.y, 0, NULL)
	GLOBAL made += 1
}
"##;

// ---------------------------------------------------------------- 3D

const COIN3D_BP: &str = r##"(
  format: 1,
  root: (
    name: "Coin",
    kind: Some(Collider3D),
    props: {"shape": Text("sphere"), "radius": Num(0.5)},
    scripts: ["res://prefabs/coin3d.jlb"],
    groups: ["coins"],
    children: [(name: "Look", kind: Some(Mesh3D), transform: Some((scale: (0.6, 0.6, 0.12))), props: {"mesh": Text("sphere"), "color": Color((0.95, 0.78, 0.2, 1.0)), "emissive": Num(0.3)})],
  ),
)
"##;

const COIN3D: &str = r##">> A 3D coin (a GEX prefab): spins; the player touching it adds `value` to GLOBAL.score and
>> EMITs score_changed.

value = 1
spin = 120

DEF on_step(dt) {
	self.rotation_y += spin * dt
}

DEF on_collide_start(other) {
	IF other !== GLOBAL_OR("player", NULL) { RETURN }
	GLOBAL.score = GLOBAL_OR("score", 0) + value
	EMIT("score_changed", GLOBAL.score)
	DESTROY(self.id)
}
"##;

const CRATE3D_BP: &str = r##"(
  format: 1,
  root: (
    name: "Crate",
    kind: Some(Body3D),
    props: {"bounce": Num(0.2)},
    groups: ["crates"],
    children: [(name: "Look", kind: Some(Mesh3D), props: {"color": Color((0.75, 0.55, 0.3, 1.0))})],
  ),
)
"##;

const PAD3D_BP: &str = r##"(
  format: 1,
  root: (
    name: "JumpPad",
    kind: Some(Collider3D),
    props: {"width": Num(1.5), "height": Num(0.4), "depth": Num(1.5)},
    scripts: ["res://prefabs/jump_pad.jlb"],
    children: [(name: "Look", kind: Some(Mesh3D), transform: Some((scale: (1.5, 0.2, 1.5))), props: {"color": Color((0.45, 0.9, 0.5, 1.0)), "emissive": Num(0.4)})],
  ),
)
"##;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every prefab loads and runs with the players for a few seconds without a script error.
    #[test]
    fn prefabs_run() {
        use gex_core::project::Project;
        for two_d in [true, false] {
            let dir = std::env::temp_dir().join(format!("gex-prefabs-{}-{}", gex_core::disk::pid(), two_d));
            let _ = gex_core::disk::remove_dir_all(&dir);
            gex_core::disk::create_dir_all(dir.join("blueprints")).unwrap();
            gex_core::disk::write(dir.join("project.jproj"), "(name: \"Prefabs\")").unwrap();
            let mut p = Project::open(&dir).unwrap();
            let mut children = String::new();
            for (i, pf) in offered(two_d, true).enumerate() {
                let res = install(&mut p, pf).unwrap();
                let (x, y) = if two_d { (40.0 + i as f32 * 60.0, 300.0) } else { (i as f32 * 2.0 - 6.0, 1.0) };
                children.push_str(&format!("(name: \"P{}\", instance: Some(\"{}\"), transform: Some((position: ({}, {}, 0.0)))),\n", i, res, x, y));
            }
            let ground = if two_d {
                r#"(name: "Ground", kind: Some(Body2D), transform: Some((position: (640.0, 340.0, 0.0))), props: {"body": Text("static"), "width": Num(1400.0), "height": Num(20.0)}),"#
            } else {
                r#"(name: "Ground", kind: Some(Mesh3D), transform: Some((scale: (40.0, 1.0, 40.0))), props: {"mesh": Text("plane"), "collision": Bool(true)}),"#
            };
            let kind = if two_d { "Object2D" } else { "Object3D" };
            let bp = format!("(format: 1, root: (name: \"Level\", kind: Some({}), children: [{}\n{}]))", kind, ground, children);
            gex_core::disk::write(dir.join("blueprints/level.jblueprint"), bp).unwrap();
            let p = Project::open(&dir).unwrap();
            let mut g = gex_script::world::Game::from_blueprint(p, "res://blueprints/level.jblueprint", None).unwrap();
            let keys = ["move_right", "right", "d", "jump", "space", "interact", "e", "w"];
            for f in 0..240 {
                let held: std::collections::HashSet<String> = if f % 40 < 20 { keys.iter().map(|k| k.to_string()).collect() } else { Default::default() };
                g.frame(1.0 / 60.0, held, [0.0, 0.0], std::collections::HashSet::new());
            }
            let errors: Vec<String> = g.take_logs().into_iter().filter(|l| l.kind == gex_script::world::LogKind::Error).map(|l| l.text).collect();
            assert!(errors.is_empty(), "{}: {:#?}", if two_d { "2D" } else { "3D" }, errors);
            // The first player really ran (scripts loaded and moved it).
            let t = g.tree();
            let p0 = t.find_path(None, "Level/P0").expect("the player");
            let moved = (t.objects[p0].transform.position.x - if two_d { 40.0 } else { -6.0 }).abs();
            assert!(moved > 1.0, "{}: the player didn't move ({})", if two_d { "2D" } else { "3D" }, moved);
            let _ = gex_core::disk::remove_dir_all(&dir);
        }
    }
}
