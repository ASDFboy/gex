use gex_core::disk::PathExt as _;
use std::collections::HashSet;
use std::path::PathBuf;

use gex_core::project::Project;
use gex_core::Variant;

use crate::world::{Game, LogKind};

fn project(name: &str, files: &[(&str, &str)]) -> Project {
    let dir = std::env::temp_dir().join(format!("gex-script-test-{}-{}", name, gex_core::disk::pid()));
    let _ = gex_core::disk::remove_dir_all(&dir);
    for (p, text) in files {
        let path: PathBuf = dir.join(p);
        gex_core::disk::create_dir_all(path.parent().unwrap()).unwrap();
        gex_core::disk::write(path, text).unwrap();
    }
    gex_core::disk::write(dir.join("project.jproj"), "(name: \"test\")").unwrap();
    Project::open(&dir).unwrap()
}

const MAIN: &str = r#"(root: (name: "Root", kind: Some(Object2D), children: [
    (name: "Player", kind: Some(Sprite2D), scripts: ["res://player.jlb"], children: [(name: "Box", kind: Some(Collider2D))]),
    (name: "Wall", kind: Some(Sprite2D), transform: Some((position: (100.0, 0.0, 0.0))), scripts: ["res://wall.jlb"],
        children: [(name: "Box", kind: Some(Collider2D))]),
]))"#;

const PLAYER: &str = r#"
speed = 100
hits = 0
DEF on_create() {
    self.ticks = 0
    TIMER("tick", 0.1, TRUE)
}
DEF on_step(dt) {
    IF KEY_DOWN("right") { self.x += speed * dt }
}
DEF on_collide_start(other) {
    GLOBAL hits += 1
    PRINT("hit " + NAME_OF(other))
    SEND(other, "bumped", 5)
}
DEF on_timer_tick() {
    self.ticks += 1
}
DEF when_far() {
    RETURN self.x > 50
}
DEF on_far() {
    PRINT("far!")
    EMIT("player_far")
}
"#;

const WALL: &str = r#"
DEF on_bumped(n) {
    self.bumps = n
}
DEF on_player_far() {
    SPAWN("res://bullet.jblueprint", 1, 2)
}
"#;

const BULLET_BLUEPRINT: &str = r#"(root: (name: "Bullet", kind: Some(Sprite2D), scripts: ["res://bullet.jlb"]))"#;
const BULLET: &str = "DEF on_create() {\n    PRINT(\"bullet at \" + self.x + \",\" + self.y)\n    DESTROY()\n}\nDEF on_destroy() {\n    PRINT(\"bullet gone\")\n}\n";

#[test]
fn a_small_game_runs() {
    let p = project(
        "game",
        &[("blueprints/main.jblueprint", MAIN), ("player.jlb", PLAYER), ("wall.jlb", WALL), ("bullet.jblueprint", BULLET_BLUEPRINT), ("bullet.jlb", BULLET)],
    );
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    let right: HashSet<String> = ["right".to_string()].into();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, right.clone(), [0.0, 0.0], HashSet::new());
    }
    let logs = g.take_logs();
    let errors: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    let printed: Vec<_> = logs.iter().map(|l| l.text.as_str()).collect();
    assert!(printed.contains(&"hit Wall"), "{:?}", printed);
    assert_eq!(printed.iter().filter(|t| **t == "far!").count(), 1, "conditions fire once on the way up: {:?}", printed);
    assert!(printed.contains(&"bullet at 1,2") && printed.contains(&"bullet gone"), "{:?}", printed);

    let t = g.tree();
    let player = t.find_path(None, "Root/Player").unwrap();
    let wall = t.find_path(None, "Root/Wall").unwrap();
    assert!((t.objects[player].transform.position.x - 100.0).abs() < 0.01);
    assert_eq!(t.objects[wall].props.get("bumps"), Some(&Variant::Num(5.0)));
    let ticks = t.objects[player].num("ticks", 0.0);
    assert!((9.0..=10.0).contains(&ticks), "ticks {}", ticks);
    assert!(t.find_named("Bullet").is_none(), "destroyed");
}

#[test]
fn script_errors_are_reported_with_a_location() {
    let p = project(
        "err",
        &[
            ("main.jblueprint", r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://bad.jlb"]))"#),
            ("bad.jlb", "DEF on_step(dt) {\n    a = 1\n    y = GET(\"Nope\", \"x\")\n}\n"),
        ],
    );
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).collect();
    assert_eq!(errs.len(), 1, "a repeating error is shown once: {:#?}", logs);
    assert_eq!(errs[0].line, 3);
    assert!(errs[0].file.as_deref().unwrap_or("").ends_with("bad.jlb"));
}

/// An error only stops the event it's in: the script's next events still run (the player
/// doesn't freeze over a typo in a rarely used branch), and the same error shows once.
#[test]
fn a_script_error_skips_only_that_call() {
    let p = project(
        "err-skip",
        &[
            ("main.jblueprint", r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#),
            ("s.jlb", "n = 0\nDEF on_step(dt) {\n    GLOBAL n += 1\n    self.n = n\n    IF n % 2 == 0 { y = nothing_here + 1 }\n}\n"),
        ],
    );
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..6 {
        g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let root = g.tree().root.unwrap();
    assert_eq!(g.tree().objects[root].props.get("n"), Some(&Variant::Num(6.0)), "on_step ran every frame");
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).collect();
    assert_eq!(errs.len(), 1, "shown once: {:#?}", logs);
    assert!(errs[0].text.contains("skipped"), "{}", errs[0].text);
}

#[test]
fn handlers_are_found() {
    let h = crate::world::scan_handlers_text("DEF on_step(dt) {}\n  FUNC when_x() {}\nDEF helper() {}\nGLOBAL DEF on_y() {}\n");
    let mut v: Vec<_> = h.into_iter().collect();
    v.sort();
    assert_eq!(v, ["on_step", "on_y", "when_x"]);
    // `def` in small letters (what GEX writes) counts too: a reloaded script keeps its events.
    let h = crate::world::scan_handlers_text("def on_step(dt) {}\n\tfunc when_x() {}\nglobal def on_y() {}\nDefine = 1\n");
    let mut v: Vec<_> = h.into_iter().collect();
    v.sort();
    assert_eq!(v, ["on_step", "on_y", "when_x"]);
}

/// In GEX a script's own names may have capitals (JLB alone wants them lowercase); keywords
/// and built-ins in capitals stay keywords, and small-letter built-ins still work.
#[test]
fn names_can_have_capitals() {
    let script = "$Speed\nScore = 0\nMAX_SPEED = 300\nplayerName = \"Ann\"\nMove = 2\ndef addPoints(Amount) {\n\tGLOBAL Score += Amount\n\tRETURN Score\n}\ndef on_create() {\n\tTotal = addPoints(5) + addPoints(Move)\n\tself.Best = Total\n\tT = [Hp: 3]\n\tIF Total == 12 AND T.Hp == 3 { print(\"total \" + Total + \" \" + MAX_SPEED + \" \" + playerName + \" \" + Speed) }\n\tFOR Item IN [1, 2] { PRINT(Item) }\n\tx = Print(1)\n}\n";
    let p = project(
        "caps",
        &[("main.jblueprint", r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"], props: {"Speed": Num(7.0)}))"#), ("s.jlb", script)],
    );
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    let printed: Vec<_> = logs.iter().filter(|l| l.kind != LogKind::Error).map(|l| l.text.as_str()).collect();
    assert!(printed.contains(&"total 12 300 Ann 7"), "{:#?}", logs);
    assert!(printed.contains(&"1") && printed.contains(&"2"), "{:#?}", logs);
    let root = g.tree().root.unwrap();
    assert_eq!(g.tree().objects[root].props.get("Best"), Some(&Variant::Num(12.0)));
    // A built-in in mixed case is a name of its own, with a hint.
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.as_str()).collect();
    assert!(errs.len() == 1 && errs[0].contains("did you mean PRINT?"), "{:#?}", errs);
    assert_eq!(gex_core::object::script_vars(script), ["Speed"]);
}

#[test]
fn physics_bodies_fall_collide_and_move() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), children: [
        (name: "Floor", kind: Some(Body2D), transform: Some((position: (400.0, 500.0, 0.0))),
            props: {"body": Text("static"), "width": Num(800.0), "height": Num(40.0)}),
        (name: "Wall", kind: Some(Body2D), transform: Some((position: (600.0, 400.0, 0.0))),
            props: {"body": Text("static"), "width": Num(40.0), "height": Num(160.0)}),
        (name: "Crate", kind: Some(Body2D), transform: Some((position: (200.0, 100.0, 0.0))), scripts: ["res://crate.jlb"]),
        (name: "Hero", kind: Some(Body2D), transform: Some((position: (500.0, 464.0, 0.0))),
            props: {"body": Text("kinematic")}, scripts: ["res://hero.jlb"]),
    ]))"#;
    let crate_jlb = "landed = 0\nDEF on_collide_start(other) {\n    IF NAME_OF(other) == \"Floor\" { GLOBAL landed += 1 }\n}\nDEF on_step(dt) {\n    self.landed = landed\n}\n";
    let hero_jlb = "DEF on_step(dt) {\n    self.floor = MOVE(NULL, 300 * dt, 50 * dt)\n    hit = RAYCAST(self.x, self.y, 0, 1, 500, self.id)\n    IF hit !== NULL { self.below = NAME_OF(hit.object) }\n}\n";
    let p = project("phys", &[("main.jblueprint", blueprint), ("crate.jlb", crate_jlb), ("hero.jlb", hero_jlb)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..180 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let c = t.find_path(None, "R/Crate").unwrap();
    let y = t.objects[c].transform.position.y;
    // The crate (32 tall) rests on the floor's top at y = 480.
    assert!((y - 464.0).abs() < 2.0, "crate y {}", y);
    assert_eq!(t.objects[c].props.get("on_floor"), Some(&Variant::Bool(true)));
    assert_eq!(t.objects[c].props.get("landed"), Some(&Variant::Num(1.0)), "collide_start once");
    let h = t.find_path(None, "R/Hero").unwrap();
    let hx = t.objects[h].transform.position.x;
    // Walking right is stopped by the wall (its left side is at 580; hero half width 16).
    assert!(hx < 566.0 && hx > 540.0, "hero x {}", hx);
    assert_eq!(t.objects[h].props.get("floor"), Some(&Variant::Bool(true)));
    assert_eq!(t.objects[h].props.get("below"), Some(&Variant::Text("Floor".into())));
}

#[test]
fn solid_sprites_key_pair_axis_and_bare_object_names() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), children: [
        (name: "Floor", kind: Some(Sprite2D), transform: Some((position: (400.0, 500.0, 0.0))),
            props: {"solid": Bool(true), "width": Num(800.0), "height": Num(40.0)}),
        (name: "Deco", kind: Some(Sprite2D), transform: Some((position: (520.0, 464.0, 0.0)))),
        (name: "Box", kind: Some(Object2D), children: [
            (name: "Wall", kind: Some(Sprite2D), transform: Some((position: (600.0, 400.0, 0.0))),
                props: {"solid": Bool(true), "width": Num(40.0), "height": Num(160.0)}),
        ]),
        (name: "Hero", kind: Some(Body2D), transform: Some((position: (500.0, 464.0, 0.0))),
            props: {"body": Text("kinematic")}, scripts: ["res://hero.jlb"]),
    ]))"#;
    let hero = "DEF on_step(dt) {\n    self.floor = MOVE(NULL, AXIS(\"a\", \"d\") * 300 * dt, 50 * dt)\n    self.wall_x = GET(\"Wall\", \"x\")\n    self.found = OBJECT(\"Wall\") !== NULL\n    self.both = AXIS(\"a\", \"a\")\n}\n";
    let p = project("solid", &[("main.jblueprint", blueprint), ("hero.jlb", hero)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let d: HashSet<String> = ["d".to_string()].into();
    for _ in 0..120 {
        g.frame(1.0 / 60.0, d.clone(), [0.0; 2], HashSet::new());
    }
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let h = t.find_path(None, "R/Hero").unwrap();
    let hx = t.objects[h].transform.position.x;
    // Walked right through the plain sprite, stopped by the solid one (left side 580, half width 16).
    assert!(hx < 566.0 && hx > 540.0, "hero x {}", hx);
    assert_eq!(t.objects[h].props.get("floor"), Some(&Variant::Bool(true)), "stands on the solid floor sprite");
    assert_eq!(t.objects[h].props.get("wall_x"), Some(&Variant::Num(600.0)), "GET finds Wall by its bare name");
    assert_eq!(t.objects[h].props.get("found"), Some(&Variant::Bool(true)));
    assert_eq!(t.objects[h].props.get("both"), Some(&Variant::Num(0.0)));
}

#[test]
fn solid_sprites_turn_and_can_be_circles() {
    // A ray going right at a height beside the shape's corner: a turned square (a diamond)
    // and a circle are hit later than their bounding box would be.
    let run = |wall: &str, y: f32| -> f64 {
        let blueprint = format!(r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://ray.jlb"], children: [{}]))"#, wall);
        let ray = format!("DEF on_step(dt) {{\n    hit = RAYCAST(400, {}, 1, 0, 500)\n    IF hit !== NULL {{ self.hit_x = hit.x }}\n}}\n", y);
        let p = project("solid_turn", &[("main.jblueprint", &blueprint), ("ray.jlb", &ray)]);
        let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
        for _ in 0..3 {
            g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        }
        let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
        assert!(errs.is_empty(), "{:#?}", errs);
        let t = g.tree();
        t.objects[t.root.unwrap()].props.get("hit_x").and_then(|v| v.as_f64()).unwrap_or(-1.0)
    };
    let diamond = r#"(name: "W", kind: Some(Sprite2D), transform: Some((position: (600.0, 400.0, 0.0), rotation: (0.0, 0.0, 45.0))), props: {"solid": Bool(true), "width": Num(40.0), "height": Num(40.0)})"#;
    let x = run(diamond, 380.0);
    assert!((x - 591.7).abs() < 1.0, "diamond hit at {}", x);
    let circle = r#"(name: "W", kind: Some(Sprite2D), transform: Some((position: (600.0, 400.0, 0.0))), props: {"solid": Bool(true), "solid_shape": Text("circle"), "width": Num(40.0), "height": Num(40.0)})"#;
    let x = run(circle, 386.0);
    assert!((x - 585.7).abs() < 1.0, "circle hit at {}", x);
}

#[test]
fn self_stays_in_step_with_the_object_between_events() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Sprite2D), scripts: ["res://a.jlb"]),
        (name: "B", kind: Some(Sprite2D), scripts: ["res://b.jlb"]),
    ]))"#;
    // A changes itself in different ways each frame and checks what it sees next frame;
    // B changes A from outside.
    let a = "t = 0\nme = 0\nDEF on_create() {\n    GLOBAL me = self\n}\nDEF on_step(dt) {\n    GLOBAL t += 1\n    IF t == 1 {\n        self.color.r = 0.5\n        self.hp = 3\n        name = \"Ann\"\n        visible = FALSE\n    }\n    IF t == 2 {\n        self.seen_r = self.color.r\n        self.seen_hp = hp\n        self.seen_name = name\n        self.seen_vis = visible\n        self.color = \"#0000ff\"\n    }\n    IF t == 3 {\n        self.seen_b = self.color.b\n        self.seen_from_b = self.label\n        self.me_x = me.x\n    }\n}\n";
    let b = "t = 0\nDEF on_step(dt) {\n    GLOBAL t += 1\n    IF t == 2 {\n        SET(\"Ann\", \"label\", \"from B\")\n        SET(\"Ann\", \"x\", 77)\n    }\n}\n";
    let p = project("selfsync", &[("main.jblueprint", blueprint), ("a.jlb", a), ("b.jlb", b)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..4 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let o = &t.objects[t.find_path(None, "R/Ann").expect("renamed")];
    let get = |k: &str| o.props.get(k).cloned();
    assert_eq!(get("seen_r"), Some(Variant::Num(0.5)));
    assert_eq!(get("seen_hp"), Some(Variant::Num(3.0)));
    assert_eq!(get("seen_name"), Some(Variant::Text("Ann".into())));
    assert_eq!(get("seen_vis"), Some(Variant::Bool(false)));
    assert_eq!(get("seen_b"), Some(Variant::Num(1.0)), "a color set as text reads back as a color");
    assert_eq!(get("seen_from_b"), Some(Variant::Text("from B".into())));
    assert_eq!(get("me_x"), Some(Variant::Num(0.0)), "a copy of self kept in a variable doesn't change");
    assert_eq!(o.transform.position.x, 77.0);
    assert!(!o.visible);
}

#[test]
fn import_and_load_work_on_every_object() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Sprite2D), scripts: ["res://user.jlb"]),
        (name: "B", kind: Some(Sprite2D), scripts: ["res://user.jlb"]),
    ]))"#;
    let helpers = "DEF double(n) { RETURN n * 2 }\n";
    let user = "IMPORT \"helpers.jlb\"\nLOAD \"helpers.jlb\"\nDEF on_create() {\n    self.a = double(21)\n    self.b = helpers.double(5)\n}\n";
    let p = project("import", &[("main.jblueprint", blueprint), ("helpers.jlb", helpers), ("user.jlb", user)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    for name in ["R/A", "R/B"] {
        let o = &t.objects[t.find_path(None, name).unwrap()];
        assert_eq!(o.props.get("a"), Some(&Variant::Num(42.0)), "{}", name);
        assert_eq!(o.props.get("b"), Some(&Variant::Num(10.0)), "{}", name);
    }
}

#[test]
fn physics_3d_ball_rests_on_ground() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object3D), children: [
        (name: "Ground", kind: Some(Body3D), props: {"body": Text("static"), "width": Num(20.0), "height": Num(1.0), "depth": Num(20.0)}),
        (name: "Ball", kind: Some(Body3D), transform: Some((position: (0.0, 5.0, 0.0))), props: {"shape": Text("sphere")}),
    ]))"#;
    let p = project("phys3", &[("main.jblueprint", blueprint)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..240 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let t = g.tree();
    let b = t.find_path(None, "R/Ball").unwrap();
    let y = t.objects[b].transform.position.y;
    assert!((y - 1.0).abs() < 0.05, "ball y {}", y);
    assert_eq!(t.objects[b].props.get("on_floor"), Some(&Variant::Bool(true)));
}

/// A tiny 8-bit mono WAV file.
fn wav() -> String {
    let data: Vec<u8> = (0..800).map(|i| (128.0 + 60.0 * ((i as f32) * 0.3).sin()) as u8).collect();
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&8000u32.to_le_bytes());
    b.extend_from_slice(&8000u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&8u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&data);
    // Stored as Latin-1 text so the helper can write it; every byte maps to one char.
    b.iter().map(|c| *c as char).collect()
}

#[test]
fn sounds_play_or_report_problems() {
    let w = wav();
    let blueprint = r#"(root: (name: "R", kind: Some(Object), scripts: ["res://s.jlb"], children: [
        (name: "Beep", kind: Some(Sound), props: {"stream": Res("res://beep.wav"), "autoplay": Bool(true)}),
    ]))"#;
    let s = "DEF on_create() {\n    PLAY_SOUND(\"res://beep.wav\", 0.5)\n    PLAY(\"Beep\")\n    MUSIC(\"res://beep.wav\")\n    MUSIC(\"\")\n    TRY { PLAY_SOUND(\"res://bad.wav\") } FAIL e { PRINT(\"bad sound\") }\n}\n";
    let p = project("audio", &[("main.jblueprint", blueprint), ("s.jlb", s), ("bad.wav", "not a sound")]);
    // The WAV has bytes >= 0x80, so write it as raw bytes.
    gex_core::disk::write(p.dir.join("beep.wav"), w.chars().map(|c| c as u8).collect::<Vec<u8>>()).unwrap();
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    assert!(logs.iter().any(|l| l.text == "bad sound"), "{:?}", logs.iter().map(|l| &l.text).collect::<Vec<_>>());
}

#[test]
fn tiles_animation_drawing_and_ui() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://r.jlb"], children: [
        (name: "Map", kind: Some(TileMap2D), transform: Some((position: (0.0, 200.0, 0.0))),
            props: {"tiles": Text("1,1,1,1,1,1,1,1,1,1")}),
        (name: "Ball", kind: Some(Body2D), transform: Some((position: (100.0, 0.0, 0.0))), props: {"shape": Text("circle")}),
        (name: "Hero", kind: Some(Sprite2D), props: {"hframes": Num(4.0), "animations": Text("idle=0; walk=1-3"), "animation": Text("walk"), "anim_fps": Num(10.0)}),
        (name: "Go", kind: Some(Button), scripts: ["res://go.jlb"]),
    ]))"#;
    let r = "pressed = 0\nDEF on_step(dt) {\n    DRAW_RECT(0, 0, 10, 10, \"#ff0000\")\n    DRAW_CIRCLE(5, 5, 3, [r: 0, g: 1, b: 0, a: 1], FALSE)\n    DRAW_TEXT(1, 2, \"hi\", 12)\n}\nDEF on_pressed_go() {\n    GLOBAL pressed += 1\n    self.pressed = pressed\n    SET_TILE(\"Map\", 0, 0, -1)\n}\n";
    let go = "DEF on_pressed() {\n    self.text = \"pressed!\"\n}\n";
    let p = project("twod", &[("main.jblueprint", blueprint), ("r.jlb", r), ("go.jlb", go)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..90 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let go_id = g.tree().find_path(None, "R/Go").unwrap();
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ui: vec![crate::UiEvent::Pressed(go_id)], ..Default::default() });
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let list = g.render_list();
    let t = g.tree();
    let ball = t.find_path(None, "R/Ball").unwrap();
    // The ball (radius 16) rests on the tile row whose top is at y = 200.
    assert!((t.objects[ball].transform.position.y - 184.0).abs() < 2.0, "ball y {}", t.objects[ball].transform.position.y);
    let hero = t.find_path(None, "R/Hero").unwrap();
    let f = t.objects[hero].num("frame", -1.0);
    assert!((1.0..=3.0).contains(&f), "frame {}", f);
    assert_eq!(t.objects[go_id].text("text"), "pressed!");
    let root = t.root.unwrap();
    assert_eq!(t.objects[root].props.get("pressed"), Some(&Variant::Num(1.0)));
    let map = t.find_path(None, "R/Map").unwrap();
    assert!(t.objects[map].text("tiles").starts_with("-1,1"));
    // 9 tiles + hero + the drawn rect and filled... and the outline circle as lines.
    assert!(list.sprites.iter().any(|s| s.layer == 1000.0));
    assert!(list.lines_2d.len() >= 32);
    assert!(list.labels.iter().any(|l| l.text == "hi"));
    assert_eq!(list.ui.len(), 1);
}

#[test]
fn model_animation_and_mesh_collision() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object3D), scripts: ["res://r.jlb"], children: [
        (name: "Guy", kind: Some(Mesh3D), props: {"mesh": Text("res://guy.glb"), "anim_loop": Bool(false)}),
        (name: "Floor", kind: Some(Mesh3D), props: {"mesh": Text("plane"), "collision": Bool(true)}, transform: Some((scale: (10.0, 1.0, 10.0)))),
        (name: "Ball", kind: Some(Body3D), transform: Some((position: (0.0, 3.0, 0.0))), props: {"shape": Text("sphere")}),
    ]))"#;
    let r = "ended = \"\"\nDEF on_create() {\n    names = ANIMATIONS(\"Guy\")\n    self.count = LEN(names)\n    ANIMATE(\"Guy\", names[1])\n}\n";
    let guy = "";
    let p = project("model", &[("main.jblueprint", blueprint), ("r.jlb", r), ("guy.jlb", guy)]);
    gex_core::disk::write(p.dir.join("guy.glb"), gex_assets::model::tiny_skinned_glb()).unwrap();
    gex_core::disk::write(p.dir.join("end.jlb"), "DEF on_animation_end(name) {\n    self.done = name\n}\n").unwrap();
    // Attach the end-of-animation handler to Guy.
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    {
        let mut st = g.st.borrow_mut();
        let id = st.tree.find_path(None, "R/Guy").unwrap();
        st.tree.objects[id].scripts.push("res://end.jlb".into());
    }
    for _ in 0..150 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let root = t.root.unwrap();
    assert_eq!(t.objects[root].props.get("count"), Some(&Variant::Num(1.0)));
    let guy = t.find_path(None, "R/Guy").unwrap();
    assert_eq!(t.objects[guy].props.get("anim_time"), Some(&Variant::Num(1.0)), "stopped at the end");
    assert_eq!(t.objects[guy].props.get("done"), Some(&Variant::Text("lift".into())));
    let ball = t.find_path(None, "R/Ball").unwrap();
    let y = t.objects[ball].transform.position.y;
    assert!((y - 0.5).abs() < 0.05, "the ball rests on the collision plane: {}", y);
}

/// A Step shows what PRINT wrote before it (it waited for Continue), and the debugger's
/// Calls list has no "line 0" entry for the engine's own base frame.
#[test]
fn stepping_shows_prints_and_real_call_lines() {
    use crate::thread::{FromGame, GameHandle, Paused};
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#;
    let p = project("debug-step", &[("main.jblueprint", blueprint), ("s.jlb", "DEF on_step(dt) {\n    PRINT(\"first\")\n    PRINT(\"second\")\n    LOCAL x = 1\n}\n")]);
    let text = p.read_text("res://main.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|q: &str| p.read_text(q)).unwrap();
    let mut h = GameHandle::start(p.clone(), tree, "");
    let file = p.res_to_path("res://s.jlb").unwrap().canonicalize().unwrap();
    h.breakpoints.set(file.clone(), [3].into());
    h.request_frame(crate::FrameInput { dt: 0.016, ..Default::default() });
    let wait = |h: &mut GameHandle| -> Paused {
        for _ in 0..300 {
            for m in h.poll() {
                if let FromGame::Paused(p) = m {
                    return p;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("didn't pause");
    };
    let at = wait(&mut h);
    assert_eq!(at.line, 3);
    assert!(at.logs.iter().any(|l| l.text == "first"), "{:?}", at.logs.iter().map(|l| &l.text).collect::<Vec<_>>());
    assert!(!at.stack.is_empty() && at.stack.iter().all(|(_, l)| *l > 0), "{:?}", at.stack);
    h.breakpoints.set(file, Default::default());
    h.step();
    let at = wait(&mut h);
    assert_eq!(at.line, 4);
    assert!(at.logs.iter().any(|l| l.text == "second"), "the stepped-over PRINT shows at once: {:?}", at.logs.iter().map(|l| &l.text).collect::<Vec<_>>());
    assert!(h.paused.as_ref().is_some_and(|p| p.logs.is_empty()), "the kept copy doesn't hold the logs twice");
    h.stop();
}

#[test]
fn breakpoints_pause_and_scripts_reload() {
    use crate::thread::{FromGame, GameHandle};
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#;
    let p = project("debug", &[("main.jblueprint", blueprint), ("s.jlb", "count = 0\nDEF on_step(dt) {\n    LOCAL x = 41\n    GLOBAL count += 1\n}\n")]);
    let text = p.read_text("res://main.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|q: &str| p.read_text(q)).unwrap();
    let mut h = GameHandle::start(p.clone(), tree.clone(), "");
    let file = p.res_to_path("res://s.jlb").unwrap().canonicalize().unwrap();
    h.breakpoints.set(file.clone(), [3, 4].into());
    h.breakpoints.set_condition(file, 3, "count > 5");
    h.breakpoints.set_watches(vec!["x * 2".into(), "count +".into()]);
    h.request_frame(crate::FrameInput { dt: 0.016, ..Default::default() });
    let mut paused = None;
    for _ in 0..200 {
        for m in h.poll() {
            if let FromGame::Paused(p) = m {
                paused = Some(p);
            }
        }
        if paused.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let p2 = paused.expect("paused at the breakpoint");
    assert_eq!(p2.line, 4);
    assert!(p2.locals.iter().any(|(k, v)| k == "x" && v == "41"), "{:?}", p2.locals);
    assert!(p2.outside.iter().any(|(k, v)| k == "count" && v == "0"), "{:?}", p2.outside);
    assert_eq!(p2.stack.first().map(|s| s.0.as_str()), Some("on_step"));
    assert_eq!(p2.watches[0], ("x * 2".to_string(), "82".to_string()), "{:?}", p2.watches);
    assert!(p2.watches[1].1.starts_with('⚠'), "a watch that can't be worked out says why: {:?}", p2.watches);
    h.breakpoints.set(p.res_to_path("res://s.jlb").unwrap().canonicalize().unwrap(), Default::default());
    h.resume();
    let mut got_frame = false;
    for _ in 0..200 {
        if h.poll().iter().any(|m| matches!(m, FromGame::Frame { .. })) {
            got_frame = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(got_frame);
    h.stop();

    // Reloading keeps outside variables that still exist.
    let mut g = Game::new(p.clone(), tree, None);
    for _ in 0..3 {
        g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    }
    gex_core::disk::write(p.dir.join("s.jlb"), "count = 0\nDEF on_step(dt) {\n    GLOBAL count += 10\n    self.seen = count\n}\n").unwrap();
    assert_eq!(g.reload_script("res://s.jlb"), 1);
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let t = g.tree();
    assert_eq!(t.objects[t.root.unwrap()].props.get("seen"), Some(&Variant::Num(13.0)));
}

#[test]
fn paths_and_saves() {
    // A wall with one gap: the path must go through it.
    let tiles = "-1,-1,-1,-1,-1\n-1,-1,1,-1,-1\n-1,-1,1,-1,-1\n-1,-1,-1,-1,-1";
    let blueprint = format!(
        r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://r.jlb"], children: [
        (name: "Map", kind: Some(TileMap2D), props: {{"tiles": Text("{}")}}),
    ]))"#,
        tiles.replace('\n', "\\n")
    );
    let r = "DEF on_create() {\n    p = FIND_PATH(\"Map\", 16, 48, 144, 48)\n    self.steps = LEN(p)\n    self.blocked = FIND_PATH(\"Map\", 16, 48, 80, 48)\n    SAVE_DATA(\"slot_1\", [score: 7, names: [\"a\", \"b\"], done: TRUE])\n    back = LOAD_DATA(\"slot_1\")\n    self.score = back.score\n    self.second = back.names[2]\n    self.missing = LOAD_DATA(\"nothing_here\")\n    DELETE_DATA(\"slot_1\")\n}\n";
    let p = project("paths", &[("main.jblueprint", &blueprint), ("r.jlb", r)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let root = &t.objects[t.root.unwrap()];
    let steps = root.num("steps", 0.0);
    // (0,1) → (4,1) around the wall at column 2 (rows 1-2): through row 0 or row 3.
    assert!((5.0..=7.0).contains(&steps), "steps {}", steps);
    assert_eq!(root.props.get("blocked"), Some(&Variant::Null), "the goal is inside the wall");
    assert_eq!(root.props.get("score"), Some(&Variant::Num(7.0)));
    assert_eq!(root.props.get("second"), Some(&Variant::Text("b".into())));
    assert_eq!(root.props.get("missing"), Some(&Variant::Null));
}

#[test]
fn particles_emit_burst_fade_and_draw() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://boom.jlb"], children: [
        (name: "Smoke", kind: Some(Particles2D), transform: Some((position: (100.0, 100.0, 0.0))),
            props: {"rate": Num(60.0), "lifetime": Num(0.5), "gravity": Num(200.0)}),
        (name: "Boom", kind: Some(Particles2D), props: {"emitting": Bool(false), "speed": Num(0.0)}),
    ]))"#;
    let script = "DEF on_press_space() {\n    BURST(\"Boom\", 50)\n}\n";
    let p = project("particles", &[("main.jblueprint", blueprint), ("boom.jlb", script)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..30 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let smoke = g.tree().find_path(None, "Root/Smoke").unwrap();
    let boom = g.tree().find_path(None, "Root/Boom").unwrap();
    let count = |g: &Game, id| g.st.borrow().particles.get(&id).map(|e| e.count()).unwrap_or(0);
    let n = count(&g, smoke);
    assert!((20..=32).contains(&n), "about rate * min(time, lifetime): {}", n);
    assert_eq!(count(&g, boom), 0, "not emitting");
    g.frame(1.0 / 60.0, ["space".to_string()].into(), [0.0; 2], HashSet::new());
    assert_eq!(count(&g, boom), 50);
    let list = g.render_list();
    assert!(list.sprites.iter().filter(|s| s.object == boom).count() == 50);
    // Smoke fades towards color_end as it ages.
    assert!(list.sprites.iter().filter(|s| s.object == smoke).any(|s| s.color[3] < 0.7));
    // Everything is gone a lifetime after the burst.
    for _ in 0..80 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(count(&g, boom), 0);
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:?}", errs);
}

#[test]
fn camera_follow_limits_shake_and_fades() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://go.jlb"], children: [
        (name: "Hero", kind: Some(Object2D), transform: Some((position: (100.0, 100.0, 0.0))), children: [
            (name: "Cam", kind: Some(Camera2D), props: {"smoothing": Num(5.0), "limits": Bool(true), "limit_right": Num(2000.0)}),
        ]),
    ]))"#;
    let other = r#"(root: (name: "Other", kind: Some(Object2D), scripts: ["res://other.jlb"]))"#;
    let go = "DEF on_create() {\n    REMEMBER(\"lives\", 3)\n}\nDEF on_press_space() {\n    CHANGE_BLUEPRINT(\"res://other.jblueprint\", 1)\n}\nDEF on_press_s() {\n    SHAKE(10, 0.5)\n}\n";
    let oth = "DEF on_create() {\n    PRINT(\"lives \" + RECALL(\"lives\"))\n}\n";
    let p = project("camera", &[("main.jblueprint", blueprint), ("other.jblueprint", other), ("go.jlb", go), ("other.jlb", oth)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    // The hero is near the top-left corner: the limits keep the view inside (0,0)-(2000,720).
    let c = g.render_list().camera2d.unwrap().center;
    assert_eq!(c, gex_core::glam::Vec2::new(640.0, 360.0));
    // Smoothing: after a jump right, the camera eases over.
    g.st.borrow_mut().tree.objects.iter_mut().find(|(_, n)| n.name == "Hero").unwrap().1.transform.position.x = 1200.0;
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let c1 = g.render_list().camera2d.unwrap().center.x;
    assert!(c1 > 640.0 && c1 < 700.0, "eases: {}", c1);
    for _ in 0..120 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert!((g.render_list().camera2d.unwrap().center.x - 1200.0).abs() < 1.0);
    g.frame(1.0 / 60.0, ["s".to_string()].into(), [0.0; 2], HashSet::new());
    assert!((g.render_list().camera2d.unwrap().center.x - 1200.0).abs() > 0.01, "shaking");
    for _ in 0..40 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert!((g.render_list().camera2d.unwrap().center.x - 1200.0).abs() < 1.0, "the shake died away");
    // A fading blueprint change: half the time fading out, then the change.
    g.frame(1.0 / 60.0, ["space".to_string()].into(), [0.0; 2], HashSet::new());
    for _ in 0..10 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let f = g.render_list().fade;
    assert!(f[3] > 0.1 && f[3] < 0.9, "{:?}", f);
    assert!(g.st.borrow().change_blueprint.is_none());
    for _ in 0..25 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        if g.st.borrow().change_blueprint.is_some() {
            break;
        }
    }
    assert_eq!(g.st.borrow().change_blueprint.as_deref(), Some("res://other.jblueprint"));
}

#[test]
fn blueprint_changes_keep_remembered_values_and_fade_in() {
    let a = r#"(root: (name: "A", kind: Some(Object2D), scripts: ["res://a.jlb"]))"#;
    let b = r#"(root: (name: "B", kind: Some(Object2D), scripts: ["res://b.jlb"]))"#;
    let sa = "DEF on_create() {\n    REMEMBER(\"inv\", [\"sword\", gold: 5])\n    CHANGE_BLUEPRINT(\"res://b.jblueprint\", 0.2)\n}\n";
    let sb = "DEF on_create() {\n    inv = RECALL(\"inv\")\n    PRINT(inv[1] + \" \" + inv.gold)\n}\n";
    let p = project("remember", &[("a.jblueprint", a), ("b.jblueprint", b), ("a.jlb", sa), ("b.jlb", sb)]);
    let text = p.read_text("res://a.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|r: &str| p.read_text(r)).unwrap();
    let mut h = crate::thread::GameHandle::start(p, tree, "");
    let mut seen = String::new();
    let mut faded_in = false;
    for _ in 0..200 {
        h.request_frame(crate::FrameInput { dt: 1.0 / 60.0, ..Default::default() });
        std::thread::sleep(std::time::Duration::from_millis(2));
        for m in h.poll() {
            if let crate::thread::FromGame::Frame { logs, list, .. } = m {
                for l in logs {
                    seen.push_str(&l.text);
                }
                if seen.contains("sword") && list.fade[3] > 0.0 && list.fade[3] < 1.0 {
                    faded_in = true;
                }
            }
        }
        if faded_in {
            break;
        }
    }
    assert!(seen.contains("sword 5"), "{}", seen);
    assert!(faded_in);
}

/// Every engine command is in the scripting guide.
#[test]
fn every_command_is_documented() {
    let doc = include_str!("../../../docs/SCRIPTING.md");
    let missing: Vec<&str> = crate::commands::COMMANDS.iter().map(|c| c.0).filter(|n| !doc.contains(&format!("`{}(", n))).collect();
    assert!(missing.is_empty(), "add these to docs/SCRIPTING.md: {:?}", missing);
}

#[test]
fn tweens_move_props_and_report_the_end() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://t.jlb"], children: [
        (name: "Box", kind: Some(Sprite2D)),
    ]))"#;
    let script = "DEF on_create() {\n    TWEEN(\"Box\", \"x\", 100, 1, \"linear\")\n    TWEEN(\"Box\", \"color\", \"#ff0000\", 0.5)\n    TWEEN(NULL, \"x\", 50, 0.25)\n}\nDEF on_tween_end(p) {\n    PRINT(\"done \" + p)\n}\n";
    let p = project("tween", &[("main.jblueprint", blueprint), ("t.jlb", script)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..30 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let bx = g.tree().find_path(None, "Root/Box").unwrap();
    let x = g.tree().objects[bx].transform.position.x;
    assert!((x - 50.0).abs() < 2.5, "halfway along a linear tween: {}", x);
    for _ in 0..40 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let t = g.tree();
    assert_eq!(t.objects[bx].transform.position.x, 100.0);
    assert_eq!(t.objects[bx].color("color"), [1.0, 0.0, 0.0, 1.0]);
    drop(t);
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "done x"), "the root's own tween ended: {:?}", logs);
    assert_eq!(logs.iter().filter(|l| l.starts_with("done")).count(), 1, "on_tween_end runs on the tweened object only");
}

/// The scripts from the first written tutorial (a coin game with a menu).
#[test]
fn tutorial_one_works() {
    let blueprint = r#"(root: (name: "Main", kind: Some(Object2D), scripts: ["res://scripts/main.jlb"], children: [
        (name: "Player", kind: Some(Sprite2D), transform: Some((position: (640.0, 360.0, 0.0))), props: {"width": Num(40.0), "height": Num(40.0)},
            scripts: ["res://scripts/player.jlb"], children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(40.0), "height": Num(40.0)})]),
        (name: "Coin", kind: Some(Sprite2D), transform: Some((position: (640.0, 250.0, 0.0))), props: {"width": Num(20.0), "height": Num(20.0)},
            children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(20.0), "height": Num(20.0)})]),
        (name: "Score", kind: Some(Label), transform: Some((position: (20.0, 16.0, 0.0))), props: {"text": Text("Score: 0")}),
    ]))"#;
    let coin = r#"(root: (name: "Coin", kind: Some(Sprite2D), children: [(name: "Collider2D", kind: Some(Collider2D))]))"#;
    let player = "speed = 300\n\nDEF on_step(dt) {\n\tIF KEY_DOWN(\"left\") OR KEY_DOWN(\"a\") { self.x -= speed * dt }\n\tIF KEY_DOWN(\"right\") OR KEY_DOWN(\"d\") { self.x += speed * dt }\n\tIF KEY_DOWN(\"up\") OR KEY_DOWN(\"w\") { self.y -= speed * dt }\n\tIF KEY_DOWN(\"down\") OR KEY_DOWN(\"s\") { self.y += speed * dt }\n}\n\nDEF on_collide_start(other) {\n\tDESTROY(other)\n\tEMIT(\"coin_taken\")\n}\n";
    let main = "score = 0\n\nDEF on_coin_taken() {\n\tGLOBAL score += 1\n\tSET(\"Score\", \"text\", \"Score: \" + score)\n}\n\nDEF on_create() {\n\tTIMER(\"spawn\", 2, TRUE)\n}\n\nDEF on_timer_spawn() {\n\tSPAWN(\"res://blueprints/coin.jblueprint\", 1200, 650)\n}\n";
    let p = project("tutorial1", &[("blueprints/main.jblueprint", blueprint), ("blueprints/coin.jblueprint", coin), ("scripts/player.jlb", player), ("scripts/main.jlb", main)]);
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    for _ in 0..30 {
        g.frame(1.0 / 60.0, ["up".to_string()].into(), [0.0; 2], HashSet::new());
    }
    for _ in 0..100 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let t = g.tree();
    let score = t.find_path(None, "Main/Score").unwrap();
    // (The tutorial drops coins anywhere; here, far from the player, so the test can't be
    // decided by where one happens to land.)
    let text = t.objects[score].text("text").to_string();
    let coins: Vec<_> = t.walk().into_iter().filter(|i| t.objects[*i].name == "Coin").collect();
    assert_eq!(text, "Score: 1");
    assert_eq!(coins.len(), 1, "the first coin is gone and the timer spawned one");
    assert_eq!(t.objects[coins[0]].transform.position.y, 650.0);
    drop(t);
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:?}", errs);
}

/// A SPAWNed object's unscripted collider speaks for the object, as a loaded one's does.
#[test]
fn spawned_colliders_speak_for_their_object() {
    let blueprint = r#"(root: (name: "Main", kind: Some(Object2D), scripts: ["res://main.jlb"], children: [
        (name: "Player", kind: Some(Sprite2D), props: {"width": Num(40.0), "height": Num(40.0)},
            scripts: ["res://player.jlb"], children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(40.0), "height": Num(40.0)})]),
    ]))"#;
    let coin = r#"(root: (name: "Coin", kind: Some(Sprite2D), children: [(name: "Collider2D", kind: Some(Collider2D))]))"#;
    let player = "DEF on_collide_start(other) {\n\tPRINT(\"hit \" + NAME_OF(other))\n\tDESTROY(other)\n}\n";
    let main = "DEF on_create() {\n\tSPAWN(\"res://coin.jblueprint\", 5, 5)\n}\n";
    let p = project("spawned_collider", &[("main.jblueprint", blueprint), ("coin.jblueprint", coin), ("player.jlb", player), ("main.jlb", main)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..5 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let t = g.tree();
    assert!(t.walk().into_iter().all(|i| t.objects[i].name != "Coin"), "the whole coin is gone, not just its collider");
    drop(t);
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "hit Coin"), "{:?}", logs);
}

/// Scripts from the second written tutorial: a chasing enemy, sprite animation, a condition event.
#[test]
fn tutorial_two_snippets_work() {
    let row = |s: &str| s.to_string();
    let mut grid = vec![row("-1,-1,-1,-1,-1,-1,-1,-1,-1,-1"); 8];
    grid[3] = row("-1,-1,-1,-1,0,-1,-1,-1,-1,-1");
    grid[4] = row("-1,-1,-1,-1,0,-1,-1,-1,-1,-1");
    grid[5] = row("-1,-1,-1,-1,0,-1,-1,-1,-1,-1");
    let blueprint = format!(r#"(root: (name: "Level", kind: Some(Object2D), children: [
        (name: "Ground", kind: Some(TileMap2D), props: {{"tiles": Text("{}")}}),
        (name: "Player", kind: Some(Sprite2D), transform: Some((position: (272.0, 144.0, 0.0)))),
        (name: "Enemy", kind: Some(Sprite2D), transform: Some((position: (48.0, 144.0, 0.0))),
            props: {{"hframes": Num(9.0), "animations": Text("idle=0; run=1-6; jump=7,8"), "hp": Num(3.0)}},
            scripts: ["res://enemy.jlb", "res://anim.jlb", "res://dead.jlb"]),
    ]))"#, grid.join("\\n"));
    let enemy = "speed = 120\npath = NULL\nstep = 1\n\nDEF on_create() {\n\tTIMER(\"think\", 0.5, TRUE)\n}\n\nDEF on_timer_think() {\n\tGLOBAL path = FIND_PATH(\"../Ground\", self.x, self.y, GET(\"../Player\", \"x\"), GET(\"../Player\", \"y\"))\n\tGLOBAL step = 2\n}\n\nDEF on_step(dt) {\n\tIF path == NULL OR step > LEN(path) { RETURN }\n\ttarget = path[step]\n\tdx = target.x - self.x\n\tdy = target.y - self.y\n\td = (dx * dx + dy * dy) !^ 2\n\tIF d < 4 {\n\t\tGLOBAL step += 1\n\t} ELSE {\n\t\tself.x += dx / d * speed * dt\n\t\tself.y += dy / d * speed * dt\n\t}\n}\n";
    let anim = "last_x = self.x\n\nDEF on_step(dt) {\n\tdx = self.x - last_x\n\tGLOBAL last_x = self.x\n\tIF dx !== 0 {\n\t\tANIMATE(NULL, \"run\")\n\t\tself.flip_h = dx < 0\n\t} ELSE {\n\t\tANIMATE(NULL, \"idle\")\n\t}\n}\n";
    let dead = "DEF when_dead() {\n\tRETURN self.hp <= 0\n}\n\nDEF on_dead() {\n\tPRINT(\"down\")\n}\n";
    let p = project("tutorial2", &[("main.jblueprint", &blueprint), ("enemy.jlb", enemy), ("anim.jlb", anim), ("dead.jlb", dead)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let mut frames_seen = HashSet::new();
    for _ in 0..240 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        let t = g.tree();
        let e = t.find_path(None, "Level/Enemy").unwrap();
        frames_seen.insert(t.objects[e].num("frame", 0.0) as i64);
    }
    let t = g.tree();
    let e = t.find_path(None, "Level/Enemy").unwrap();
    let pos = t.objects[e].transform.position;
    assert!((pos.x - 272.0).abs() < 20.0 && (pos.y - 144.0).abs() < 20.0, "went around the wall to the player: {}", pos);
    assert!(frames_seen.len() >= 4, "the run animation cycled: {:?}", frames_seen);
    drop(t);
    g.st.borrow_mut().tree.objects.iter_mut().find(|(_, n)| n.name == "Enemy").unwrap().1.props.insert("hp".into(), Variant::Num(0.0));
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let logs: Vec<_> = g.take_logs();
    assert!(logs.iter().all(|l| l.kind != LogKind::Error), "{:?}", logs);
    assert!(logs.iter().any(|l| l.text == "down"));
}

#[test]
fn pause_and_time_scale() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Mover", kind: Some(Sprite2D), scripts: ["res://mover.jlb"]),
        (name: "Menu", kind: Some(Object), groups: ["while_paused"], scripts: ["res://menu.jlb"]),
    ]))"#;
    let mover = "ticks = 0\nDEF on_create() {\n\tTIMER(\"t\", 0.5, TRUE)\n\tTWEEN(NULL, \"y\", 100, 1, \"linear\")\n}\nDEF on_step(dt) {\n\tself.x += 60 * dt\n}\nDEF on_timer_t() {\n\tGLOBAL ticks += 1\n\tself.ticks = ticks\n}\n";
    let menu = "DEF on_press_p() {\n\tPAUSE(!PAUSED())\n}\nDEF on_press_s() {\n\tTIME_SCALE(0.5)\n}\nDEF on_step(dt) {\n\tself.alive = GAME_TIME()\n}\n";
    let p = project("pause", &[("main.jblueprint", blueprint), ("mover.jlb", mover), ("menu.jlb", menu)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let f = |g: &mut Game, k: &[&str]| g.frame(0.1, k.iter().map(|x| x.to_string()).collect(), [0.0; 2], HashSet::new());
    for _ in 0..6 {
        f(&mut g, &[]);
    }
    let x_of = |g: &Game| {
        let t = g.tree();
        let m = t.find_path(None, "Root/Mover").unwrap();
        (t.objects[m].transform.position.x, t.objects[m].transform.position.y, t.objects[m].num("ticks", 0.0))
    };
    let (x0, y0, t0) = x_of(&g);
    assert!((x0 - 36.0).abs() < 0.01 && t0 == 1.0, "{} {}", x0, t0);
    f(&mut g, &["p"]);
    for _ in 0..10 {
        f(&mut g, &[]);
    }
    let (x1, y1, t1) = x_of(&g);
    assert_eq!((x1, y1, t1), (x0, y0, t0), "frozen while paused");
    let menu_object = g.tree().find_path(None, "Root/Menu").unwrap();
    assert!(g.tree().objects[menu_object].prop("alive").is_some(), "the menu still runs");
    f(&mut g, &["p"]);
    f(&mut g, &[]);
    let (x2, _, _) = x_of(&g);
    assert!((x2 - x0 - 12.0).abs() < 0.01, "moving again (the unpause frame and the next): {}", x2);
    f(&mut g, &["s"]);
    let (x3, _, _) = x_of(&g);
    f(&mut g, &[]);
    let (x4, _, _) = x_of(&g);
    assert!((x4 - x3 - 3.0).abs() < 0.01, "half speed: {}", x4 - x3);
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:?}", errs);
}

#[test]
fn tasks_wait_in_game_time() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Actor", kind: Some(Sprite2D), scripts: ["res://actor.jlb"]),
        (name: "Doomed", kind: Some(Object), scripts: ["res://doomed.jlb"]),
    ]))"#;
    let actor = "DEF on_create() {\n\tSTART intro()\n}\n\nDEF intro() {\n\tself.x = 10\n\tWAIT(1)\n\tself.x = 20\n\tSET(NULL, \"step\", 2)\n\tWAIT(1)\n\tTWEEN(NULL, \"x\", 100, 0.5)\n\tPRINT(\"intro done\")\n}\n\nDEF on_press_w() {\n\tWAIT(1)\n}\n";
    let doomed = "DEF on_create() {\n\tSTART forever()\n}\nDEF forever() {\n\tn = 0\n\tWHILE TRUE {\n\t\tn += 1\n\t\tWAIT(0.1)\n\t}\n}\n";
    let p = project("tasks", &[("main.jblueprint", blueprint), ("actor.jlb", actor), ("doomed.jlb", doomed)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let x = |g: &Game| {
        let t = g.tree();
        let a = t.find_path(None, "Root/Actor").unwrap();
        (t.objects[a].transform.position.x, t.objects[a].num("step", 0.0))
    };
    g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    assert_eq!(x(&g), (10.0, 0.0));
    for _ in 0..11 {
        g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(x(&g), (20.0, 2.0), "a second of game time later: {:?}", g.take_logs());
    // A paused game holds the task.
    g.st.borrow_mut().paused = true;
    for _ in 0..20 {
        g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(x(&g).0, 20.0);
    g.st.borrow_mut().paused = false;
    for _ in 0..20 {
        g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(x(&g).0, 100.0);
    // Destroying an object stops its tasks.
    let d = g.tree().find_path(None, "Root/Doomed").unwrap();
    g.st.borrow_mut().queue.push_back(crate::world::Pending::Destroy(d));
    g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    g.frame(0.1, HashSet::new(), [0.0; 2], HashSet::new());
    assert!(g.it.live_task_tags().is_empty(), "{:?}", g.it.live_task_tags());
    // WAIT straight in an event explains what to do.
    g.frame(0.1, ["w".to_string()].into(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    assert!(logs.iter().any(|l| l.text == "intro done"));
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert_eq!(errs.len(), 1, "{:?}", errs);
    assert!(errs[0].contains("START"), "{}", errs[0]);
}

#[test]
fn collision_layers_and_3d_areas() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object3D), children: [
        (name: "Floor", kind: Some(Body3D), props: {"body": Text("static"), "width": Num(20.0), "height": Num(1.0), "depth": Num(20.0)}),
        (name: "Ghost", kind: Some(Body3D), transform: Some((position: (0.0, 3.0, 0.0))), props: {"layer": Text("ghosts"), "mask": Text("ghosts")}),
        (name: "Crate", kind: Some(Body3D), transform: Some((position: (3.0, 3.0, 0.0)))),
        (name: "Zone", kind: Some(Collider3D), transform: Some((position: (3.0, 0.9, 0.0))), props: {"width": Num(2.0), "height": Num(0.5), "depth": Num(2.0)}, scripts: ["res://zone.jlb"]),
        (name: "Picky", kind: Some(Collider3D), transform: Some((position: (3.0, 0.9, 0.0))), props: {"shape": Text("sphere"), "radius": Num(1.0), "mask": Text("ghosts")}, scripts: ["res://picky.jlb"]),
    ]))"#;
    let zone = "DEF on_collide_start(other) {\n\tPRINT(\"zone \" + NAME_OF(other))\n}\n";
    let picky = "DEF on_collide_start(other) {\n\tPRINT(\"picky \" + NAME_OF(other))\n}\n";
    let p = project("layers", &[("main.jblueprint", blueprint), ("zone.jlb", zone), ("picky.jlb", picky)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..180 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let t = g.tree();
    let y = |n: &str| t.objects[t.find_path(None, &format!("Root/{}", n)).unwrap()].transform.position.y;
    assert!(y("Ghost") < -5.0, "the ghost falls through the floor: {}", y("Ghost"));
    assert!((y("Crate") - 1.0).abs() < 0.1, "the crate lands: {}", y("Crate"));
    drop(t);
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.contains(&"zone Crate".to_string()), "{:?}", logs);
    assert!(!logs.iter().any(|l| l.starts_with("picky")), "Picky only notices ghosts: {:?}", logs);
    // Raycasts can be limited to layers.
    let st = g.st.borrow();
    let all = st.physics.raycast_3d(glam::Vec3::new(3.0, 10.0, 0.0), glam::Vec3::NEG_Y, 100.0, None, u32::MAX).unwrap();
    assert_eq!(st.tree.objects[all.object].name, "Crate");
    let ghosts = st.physics.layers.bits("ghosts", 0);
    assert!(st.physics.raycast_3d(glam::Vec3::new(3.0, 10.0, 0.0), glam::Vec3::NEG_Y, 100.0, None, ghosts).is_none());
}

/// With a real map: `GEX_TEST_BSP=/folder/with/map.bsp cargo test -p gex-script real_map -- --ignored`.
#[test]
#[ignore]
fn real_map_entities_and_props() {
    let Ok(file) = std::env::var("GEX_TEST_BSP") else { return };
    let path = std::path::Path::new(&file);
    let dir = path.parent().unwrap();
    let name = path.file_name().unwrap().to_string_lossy();
    let blueprint = format!(r#"(root: (name: "Root", kind: Some(Object3D), scripts: ["res://probe.jlb"], children: [
        (name: "Map", kind: Some(Mesh3D), props: {{"mesh": Text("res://{}"), "collision": Bool(true)}}),
    ]))"#, name);
    gex_core::disk::write(dir.join("main.jblueprint"), blueprint).unwrap();
    gex_core::disk::write(dir.join("probe.jlb"), "DEF on_create() {\n\tall = MAP_ENTITIES(\"Map\")\n\tspawns = MAP_ENTITIES(\"Map\", \"info_player*\")\n\tPRINT(LEN(all) + \" entities, \" + LEN(spawns) + \" spawns\")\n\ts = spawns[1]\n\tPRINT(s.classname + \" at \" + ROUND(s.x, 2) + \" \" + ROUND(s.y, 2) + \" \" + ROUND(s.z, 2) + \" facing \" + ROUND(s.rotation_y))\n}\n").unwrap();
    gex_core::disk::write(dir.join("project.jproj"), "(name: \"maptest\")").unwrap();
    let p = gex_core::project::Project::open(dir).unwrap();
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    for l in g.take_logs() {
        println!("{:?}: {}", l.kind, l.text);
    }
    let props = g.tree().in_group("map_props").len();
    println!("{} physics props", props);
    let doors = g.tree().in_group("map_doors");
    println!("{} doors", doors.len());
    if let Some(d) = doors.first().copied() {
        let before = g.tree().objects[d].transform;
        let root = g.tree().root.unwrap();
        gex_core::disk::write(dir.join("probe.jlb"), "DEF on_press_o() {\n\tUSE_DOOR(OBJECTS(\"map_doors\")[1])\n}\n").unwrap();
        g.reload_script("res://probe.jlb");
        let _ = root;
        g.frame(1.0 / 60.0, ["o".to_string()].into(), [0.0; 2], HashSet::new());
        for _ in 0..240 {
            g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        }
        let after = g.tree().objects[d].transform;
        println!("door {} moved {:?} -> {:?}", g.tree().objects[d].name, before.position, after.position);
        for l in g.take_logs() {
            println!("{:?}: {}", l.kind, l.text);
        }
    }
    let map = g.tree().find_path(None, "Root/Map").unwrap();
    println!("map mesh while playing: {}", g.tree().objects[map].text("mesh"));
}

/// With a skinned model: `GEX_TEST_SKINNED=/folder/Fox.glb cargo test -p gex-script ragdoll -- --ignored`.
#[test]
#[ignore]
fn ragdoll_falls() {
    let Ok(file) = std::env::var("GEX_TEST_SKINNED") else { return };
    let path = std::path::Path::new(&file);
    let dir = path.parent().unwrap();
    let name = path.file_name().unwrap().to_string_lossy();
    let blueprint = format!(r#"(root: (name: "Root", kind: Some(Object3D), children: [
        (name: "Floor", kind: Some(Mesh3D), props: {{"mesh": Text("plane"), "collision": Bool(true)}}, transform: Some((scale: (40.0, 1.0, 40.0)))),
        (name: "Guy", kind: Some(Mesh3D), transform: Some((position: (0.0, 1.0, 0.0), scale: (0.02, 0.02, 0.02))), props: {{"mesh": Text("res://{}")}}, scripts: ["res://drop.jlb"]),
    ]))"#, name);
    gex_core::disk::write(dir.join("main.jblueprint"), blueprint).unwrap();
    gex_core::disk::write(dir.join("drop.jlb"), "DEF on_create() {\n\tRAGDOLL(NULL, 0, 0, 2)\n}\n").unwrap();
    gex_core::disk::write(dir.join("project.jproj"), "(name: \"ragdolltest\")").unwrap();
    let p = gex_core::project::Project::open(dir).unwrap();
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let first = g.render_list().meshes.iter().find_map(|m| m.pose.clone()).expect("posed by the ragdoll");
    for _ in 0..180 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let last = g.render_list().meshes.iter().find_map(|m| m.pose.clone()).unwrap();
    assert!(last.iter().all(|m| m.is_finite()));
    let moved = first.iter().zip(last.iter()).map(|(a, b)| a.w_axis.distance(b.w_axis)).fold(0.0f32, f32::max);
    println!("bones: {}, most moved: {}", last.len(), moved);
    assert!(moved > 0.1);
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:?}", errs);
}

#[test]
fn animator_clips_play_and_end() {
    use gex_core::anim::{AnimFile, Clip, Key, Track};
    let k = |t: f32, v: f64| Key { t, value: Variant::Num(v), ease: "linear".into() };
    let file = AnimFile {
        clips: vec![
            Clip { name: "slide".into(), length: 1.0, looped: false, tracks: vec![Track { target: "Box".into(), prop: "x".into(), keys: vec![k(0.0, 0.0), k(1.0, 100.0)] }] },
            Clip { name: "spin".into(), length: 0.5, looped: true, tracks: vec![Track { target: String::new(), prop: "rotation".into(), keys: vec![k(0.0, 0.0), k(0.5, 90.0)] }] },
        ],
    };
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://a.jlb", "res://b.jlb"], children: [
        (name: "Box", kind: Some(Sprite2D)),
        (name: "Anim", kind: Some(Animator), props: {"clips": Res("res://a.anim"), "autoplay": Text("slide")}),
    ]))"#;
    let script = "DEF on_clip_end(c) {\n    PRINT(\"ended \" + c)\n    PLAY_CLIP(\"Anim\", \"spin\")\n}\n";
    // A second input names the Animator that finished.
    let named = "DEF on_clip_end(c, animator) {\n    PRINT(c + \" from \" + animator)\n}\n";
    let text = file.to_text();
    let p = project("animator", &[("main.jblueprint", blueprint), ("a.jlb", script), ("b.jlb", named), ("a.anim", &text)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..30 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let bx = g.tree().find_path(None, "Root/Box").unwrap();
    let x = g.tree().objects[bx].transform.position.x;
    assert!((x - 50.0).abs() < 3.0, "autoplayed halfway: {}", x);
    for _ in 0..45 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(g.tree().objects[bx].transform.position.x, 100.0);
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "ended slide"), "{:?}", logs);
    assert!(logs.iter().any(|l| l == "slide from Anim"), "{:?}", logs);
    assert!(!logs.iter().any(|l| l == "ended spin"), "looping clips don't end");
    let root = g.tree().find_path(None, "Root").unwrap();
    let r = g.tree().objects[root].transform.rotation;
    assert!(r.z.abs() > 1.0, "the spin clip turns the Animator's parent");
}

/// An event track's keys run on_<name>() on their object as the clip passes them, each time
/// round a looping clip.
#[test]
fn animation_event_keys_run_events() {
    use gex_core::anim::{AnimFile, Clip, Key, Track, CALL};
    let k = |t: f32, n: &str| Key { t, value: Variant::Text(n.into()), ease: "step".into() };
    let file = AnimFile { clips: vec![Clip { name: "walk".into(), length: 0.5, looped: true, tracks: vec![Track { target: String::new(), prop: CALL.into(), keys: vec![k(0.25, "footstep")] }] }] };
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://a.jlb"], children: [
        (name: "Anim", kind: Some(Animator), props: {"clips": Res("res://a.anim"), "autoplay": Text("walk")}),
    ]))"#;
    let script = "steps = 0\nDEF on_footstep() {\n    GLOBAL steps += 1\n    self.steps = steps\n}\n";
    let text = file.to_text();
    let p = project("anim-events", &[("main.jblueprint", blueprint), ("a.jlb", script), ("a.anim", &text)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let root = g.tree().root.unwrap();
    let steps = g.tree().objects[root].props.get("steps").cloned();
    assert_eq!(steps, Some(Variant::Num(2.0)), "one step each half second: {:?}", g.take_logs());
}

#[test]
fn colors_from_text_and_lists() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://a.jlb"], children: [
        (name: "A", kind: Some(Sprite2D)), (name: "B", kind: Some(Sprite2D)), (name: "C", kind: Some(Sprite2D)),
    ]))"#;
    let script = "DEF on_create() {\n    SET(\"A\", \"color\", \"#ff0000\")\n    SET(\"B\", \"color\", [0, 1, 0, 0.5])\n    SET(\"C\", \"color\", \"blue\")\n}\n";
    let p = project("colors", &[("main.jblueprint", blueprint), ("a.jlb", script)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let t = g.tree();
    let c = |n: &str| t.objects[t.find_path(None, &format!("Root/{}", n)).unwrap()].color("color");
    assert_eq!(c("A"), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(c("B"), [0.0, 1.0, 0.0, 0.5]);
    assert!(c("C")[2] > 0.9 && c("C")[0] < 0.3);
}

#[test]
fn settings_change_live_from_scripts() {
    // Five crates side by side, each with a different body setting; gravity turned up from a script.
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://main.jlb"], children: [
        (name: "Plain", kind: Some(Body2D), transform: Some((position: (0.0, 0.0, 0.0)))),
        (name: "Off", kind: Some(Body2D), transform: Some((position: (100.0, 0.0, 0.0))), props: {"enabled": Bool(false)}),
        (name: "Rail", kind: Some(Body2D), transform: Some((position: (200.0, 0.0, 0.0))), props: {"lock_y": Bool(true), "vx": Num(60.0)}),
        (name: "Thick", kind: Some(Body2D), transform: Some((position: (300.0, 0.0, 0.0))), props: {"linear_damping": Num(8.0)}),
        (name: "Spinner", kind: Some(Body2D), transform: Some((position: (400.0, 0.0, 0.0))), props: {"gravity_scale": Num(0.0), "spin": Num(90.0)}),
    ]))"#;
    let main = r#"
DEF on_create() {
    SET_PHYSICS("gravity_2d", [0, 2000])
    SET_PHYSICS("tick_rate", 120)
    SET_GRAPHICS("bloom", FALSE)
    SET_GRAPHICS("tonemap", "aces")
    self.gy = PHYSICS("gravity_2d").y
    self.shadows = GRAPHICS().shadows
}
DEF on_step(dt) {
    self.tm = GRAPHICS("tonemap")
}
"#;
    let p = project("settings", &[("main.jblueprint", blueprint), ("main.jlb", main)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    let list = g.render_list();
    assert!(!list.graphics.bloom);
    assert_eq!(list.graphics.tonemap, "aces");
    let t = g.tree();
    let y = |n: &str| t.objects[t.find_path(None, n).unwrap()].transform.position.y;
    let x = |n: &str| t.objects[t.find_path(None, n).unwrap()].transform.position.x;
    // One second at 2000 px/s²: about 1000 px down (much more than the default 980 gives).
    assert!(y("R/Plain") > 900.0, "plain fell {}", y("R/Plain"));
    assert_eq!(y("R/Off"), 0.0, "disabled bodies stay put");
    assert!(y("R/Rail").abs() < 0.5 && x("R/Rail") > 230.0, "rail body slides but doesn't fall: {}, {}", x("R/Rail"), y("R/Rail"));
    assert!(y("R/Thick") > 10.0 && y("R/Thick") < y("R/Plain") * 0.5, "damping slows the fall: {}", y("R/Thick"));
    let spun = t.objects[t.find_path(None, "R/Spinner").unwrap()].transform.rotation.z;
    assert!((spun - 90.0).abs() < 5.0, "spinner turned {}", spun);
    let root = t.find_path(None, "R").unwrap();
    assert_eq!(t.objects[root].props.get("tm"), Some(&Variant::Text("aces".into())));
    assert_eq!(t.objects[root].props.get("gy"), Some(&Variant::Num(2000.0)));
    assert_eq!(t.objects[root].props.get("shadows"), Some(&Variant::Bool(true)));
}

#[test]
fn dollar_variables_are_set_per_instance() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Sprite2D), scripts: ["res://mover.jlb"], props: {"speed": Num(60.0)}),
        (name: "B", kind: Some(Sprite2D), scripts: ["res://mover.jlb"]),
    ]))"#;
    let script = "$speed >> how fast\n$label\nDEF on_step(dt) {\n    self.x += $speed * dt\n    $label = \"moved\"\n}\n";
    assert_eq!(gex_core::object::script_vars(script), vec!["speed".to_string(), "label".to_string()]);
    let p = project("dollar", &[("blueprints/main.jblueprint", blueprint), ("mover.jlb", script)]);
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    let t = g.tree();
    let (a, b) = (t.find_path(None, "Root/A").unwrap(), t.find_path(None, "Root/B").unwrap());
    assert!((t.objects[a].transform.position.x - 60.0).abs() < 0.01, "A uses its own speed");
    assert_eq!(t.objects[b].transform.position.x, 0.0, "B was given none: 0");
    assert_eq!(t.objects[a].props.get("label"), Some(&Variant::Text("moved".into())));
}

#[test]
fn global_variables_are_shared_by_every_script() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://a.jlb"], children: [
        (name: "B", kind: Some(Sprite2D), scripts: ["res://b.jlb"]),
        (name: "C", kind: Some(Sprite2D), scripts: ["res://b.jlb"]),
    ]))"#;
    let a = "GLOBAL score = 10\nDEF on_step(dt) {\n    x = GLOBAL.score + GLOBAL.bonus\n}\n";
    let b = "DEF on_create() {\n    GLOBAL.score += 1\n    GLOBAL.bonus = 100\n}\n";
    let p = project("globals", &[("blueprints/main.jblueprint", blueprint), ("a.jlb", a), ("b.jlb", b)]);
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    let t = g.tree();
    assert_eq!(t.objects[t.root.unwrap()].transform.position.x, 112.0);
}

#[test]
fn properties_can_be_named_without_self() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Sprite2D), scripts: ["res://mover.jlb"], props: {"speed": Num(60.0), "hits": Num(0.0)}),
    ]))"#;
    // x, speed and hits are the object's; count is the script's own and stays so; a LOCAL or
    // an input with a property's name is the function's own.
    let script = "count = 0\nDEF on_step(dt) {\n    x += speed * dt\n    hits = hits + 1\n    GLOBAL count += 1\n    LOCAL y = 500\n    nudge(3)\n}\nDEF nudge(rotation) {\n    rotation = 9\n}\n";
    let p = project("bare", &[("blueprints/main.jblueprint", blueprint), ("mover.jlb", script)]);
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    let t = g.tree();
    let a = t.find_path(None, "Root/A").unwrap();
    assert!((t.objects[a].transform.position.x - 60.0).abs() < 0.01);
    assert_eq!(t.objects[a].transform.position.y, 0.0, "LOCAL y is the function's own");
    assert_eq!(t.objects[a].transform.rotation.z, 0.0, "an input is the function's own");
    assert_eq!(t.objects[a].props.get("hits"), Some(&Variant::Num(60.0)));
    assert_eq!(t.objects[a].props.get("count"), None);
}

/// Runs a blueprint for some frames at a frame rate and gives the game back.
fn run_blueprint(name: &str, kind: &str, kids: &str, files: &[(&str, &str)], fps: f64, frames: usize) -> Game {
    let blueprint = format!(r#"(root: (name: "Root", kind: Some({}), children: [{}]))"#, kind, kids);
    let mut all = vec![("blueprints/main.jblueprint", blueprint.as_str())];
    all.extend_from_slice(files);
    let mut g = Game::from_blueprint(project(name, &all), "res://blueprints/main.jblueprint", None).unwrap();
    for _ in 0..frames {
        g.frame(1.0 / fps, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    g
}

#[test]
fn physics_2d_rests_blocks_and_moves_smoothly() {
    let mut kids = String::from(r#"(name: "Floor", kind: Some(Body2D), transform: Some((position: (400.0, 500.0, 0.0))), props: {"body": Text("static"), "width": Num(800.0), "height": Num(32.0)}),"#);
    for i in 0..5 {
        kids.push_str(&format!(r#"(name: "B{}", kind: Some(Body2D), transform: Some((position: (400.0, {}, 0.0)))),"#, i, 468.0 - 33.0 * i as f32));
    }
    kids.push_str(r#"(name: "Wall", kind: Some(Body2D), transform: Some((position: (700.0, 300.0, 0.0))), props: {"body": Text("static"), "width": Num(8.0), "height": Num(300.0)}),"#);
    kids.push_str(r#"(name: "Ball", kind: Some(Body2D), transform: Some((position: (100.0, 300.0, 0.0))), props: {"shape": Text("circle"), "radius": Num(8.0), "vx": Num(6000.0), "gravity_scale": Num(0.0)}),"#);
    kids.push_str(r#"(name: "Pusher", kind: Some(Body2D), transform: Some((position: (600.0, 200.0, 0.0))), props: {"gravity_scale": Num(0.0)}, scripts: ["res://push.jlb"]),"#);
    kids.push_str(r#"(name: "Faller", kind: Some(Body2D), transform: Some((position: (100.0, -4000.0, 0.0), rotation: (0.0, 0.0, 30.0))), props: {"spin": Num(90.0)}),"#);
    let files = [("push.jlb", "DEF on_step(dt) {\n self.x += 200 * dt\n}\n")];
    // A frame rate that isn't the physics rate: some frames have no step, and still move.
    let mut g = run_blueprint("p2d", "Object2D", &kids, &files, 144.0, 144);
    let y = |g: &Game| {
        let t = g.tree();
        t.objects[t.find_path(None, "Root/Faller").unwrap()].transform.position.y
    };
    let mut last = y(&g);
    for _ in 0..40 {
        g.frame(1.0 / 144.0, HashSet::new(), [0.0, 0.0], HashSet::new());
        let now = y(&g);
        assert!(now - last > 0.5, "a falling, turning body moves every frame (it moved {})", now - last);
        last = now;
    }
    for _ in 0..(144 * 3) {
        g.frame(1.0 / 144.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let t = g.tree();
    let at = |name: &str| t.objects[t.find_path(None, &format!("Root/{}", name)).unwrap()].clone();
    for i in 0..5 {
        let n = at(&format!("B{}", i));
        assert!((n.transform.position.y - (468.0 - 32.0 * i as f32)).abs() < 1.5 && n.transform.position.x == 400.0 && n.num("vy", 0.0).abs() < 0.5, "the stack rests: B{} at {:?}", i, n.transform.position);
    }
    assert!(at("Ball").transform.position.x < 700.0, "a fast ball doesn't pass through a thin wall");
    assert!(at("Pusher").transform.position.x < 700.0, "a body a script walks into a wall stays on its side");
}

#[test]
fn physics_3d_stack_rests_and_a_tumbling_body_lands() {
    let mut kids = String::from(r#"(name: "Floor", kind: Some(Body3D), transform: Some((position: (0.0, -0.5, 0.0))), props: {"body": Text("static"), "width": Num(40.0), "height": Num(1.0), "depth": Num(40.0)}),"#);
    for i in 0..5 {
        kids.push_str(&format!(r#"(name: "B{}", kind: Some(Body3D), transform: Some((position: (0.0, {}, 0.0)))),"#, i, 0.5 + 1.02 * i as f32));
    }
    kids.push_str(r#"(name: "Tumbler", kind: Some(Body3D), transform: Some((position: (-6.0, 3.0, 0.0), rotation: (30.0, 20.0, 40.0))), props: {"spin_x": Num(200.0), "spin_z": Num(140.0)}),"#);
    kids.push_str(r#"(name: "Crate", kind: Some(Body3D), transform: Some((position: (8.0, 0.5, 0.0)))),"#);
    kids.push_str(r#"(name: "Walker", kind: Some(Body3D), transform: Some((position: (6.0, 0.5, 0.0))), props: {"body": Text("kinematic")}, scripts: ["res://walk.jlb"]),"#);
    let files = [("walk.jlb", "DEF on_physics(dt) {\n MOVE(self.id, 1.5 * dt, 0, 0)\n}\n")];
    let g = run_blueprint("p3d", "Object3D", &kids, &files, 60.0, 300);
    let t = g.tree();
    let at = |name: &str| t.objects[t.find_path(None, &format!("Root/{}", name)).unwrap()].clone();
    for i in 0..5 {
        let n = at(&format!("B{}", i));
        let p = n.transform.position;
        let speed = (n.num("vx", 0.0).powi(2) + n.num("vy", 0.0).powi(2) + n.num("vz", 0.0).powi(2)).sqrt();
        assert!((p.y - (0.5 + i as f32)).abs() < 0.02 && p.x.abs() < 0.01 && p.z.abs() < 0.01 && speed < 0.01, "the stack rests without creeping: B{} at {:?}, speed {}", i, p, speed);
    }
    let tumbler = at("Tumbler").transform.position;
    assert!((tumbler.y - 0.5).abs() < 0.05, "a spinning body falls and lands (it's at {:?})", tumbler);
    assert!(at("Crate").transform.position.x > 9.0, "a body moved with MOVE pushes a crate along (it's at {:?})", at("Crate").transform.position);
}

#[test]
fn projects_from_before_the_renaming_still_run() {
    // Scenes are blueprints now and nodes objects: old files, kinds and commands carry over.
    let main = r#"(root: (name: "Root", kind: Some(Node2D), children: [(name: "A", kind: Some(Node), scripts: ["res://a.jlb"])]))"#;
    let script = "DEF on_create() {\n    PRINT(NAME_OF(NODE(\"..\")))\n    PRINT(\"res://scenes/other.jscene\")\n}\n";
    let p = project("old", &[("scenes/main.jscene", main), ("a.jlb", script)]);
    assert!(p.dir.join("scenes/main.jblueprint").fs_is_file() && !p.dir.join("scenes/main.jscene").fs_exists());
    let mut g = Game::from_blueprint(p, "res://scenes/main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!(logs, vec!["Root".to_string(), "res://scenes/other.jblueprint".to_string()], "{:?}", logs);
}

/// Timing, not a check: `cargo test --release -p gex-script bench_many -- --ignored --nocapture`.
#[test]
#[ignore]
fn bench_many_objects() {
    let mut kids = String::new();
    for i in 0..std::env::var("BENCH_N").ok().and_then(|v| v.parse().ok()).unwrap_or(3000) {
        kids += &format!("(name: \"S{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), scripts: [\"res://mover.jlb\"]),\n", i, i % 800, i / 4);
    }
    let blueprint = format!("(root: (name: \"R\", kind: Some(Object2D), children: [(name: \"G\", kind: Some(Object2D), children: [{}])]))", kids);
    let mover = "speed = 50\nDEF on_step(dt) {\n    x += speed * dt\n    IF x > 800 { x = 0 }\n}\n";
    let p = project("bench", &[("main.jblueprint", &blueprint), ("mover.jlb", mover)]);
    let t0 = std::time::Instant::now();
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    println!("load {:?}", t0.elapsed());
    let t0 = std::time::Instant::now();
    let frames: u32 = std::env::var("BENCH_F").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    for _ in 0..frames {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    println!("60 frames {:?} ({:?}/frame)", t0.elapsed(), t0.elapsed() / 60);
    let t0 = std::time::Instant::now();
    for _ in 0..60 {
        std::hint::black_box(gex_core::render::extract(&g.tree()));
    }
    println!("60 extracts {:?}", t0.elapsed());
    let errs: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errs.is_empty(), "{:?}", &errs[..errs.len().min(3)]);
}

/// Runs every blueprint of a project for a few seconds and lists the errors:
/// `GEX_SWEEP=/path/to/project cargo test --release -p gex-script sweep -- --ignored --nocapture`.
#[test]
#[ignore]
fn sweep_project_blueprints() {
    let Ok(dir) = std::env::var("GEX_SWEEP") else { return };
    let p = Project::open(std::path::Path::new(&dir)).unwrap();
    let mut stack = vec![p.dir.clone()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for e in gex_core::disk::read_dir(&d).unwrap().flatten() {
            let path = e.path();
            if path.fs_is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "jblueprint") {
                files.push(path);
            }
        }
    }
    files.sort();
    let keys: Vec<HashSet<String>> = vec![HashSet::new(), ["right".to_string(), "space".to_string(), "d".to_string()].into(), ["left".to_string(), "up".to_string(), "w".to_string(), "mouse_left".to_string()].into()];
    for f in files {
        let res = format!("res://{}", f.strip_prefix(&p.dir).unwrap().to_string_lossy().replace('\\', "/"));
        let t0 = std::time::Instant::now();
        let mut g = match Game::from_blueprint(p.clone(), &res, None) {
            Ok(g) => g,
            Err(e) => {
                println!("{}: LOAD {}", res, e);
                continue;
            }
        };
        let mut errs = Vec::new();
        for i in 0..240 {
            g.frame(1.0 / 60.0, keys[(i / 40) % 3].clone(), [400.0, 300.0], if i % 50 < 3 { ["mouse_left".to_string()].into() } else { HashSet::new() });
            errs.extend(g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.lines().next().unwrap_or("").to_string()));
        }
        errs.dedup();
        println!("{}: {:?} {}", res, t0.elapsed() / 240, if errs.is_empty() { "ok".to_string() } else { format!("{:?}", errs) });
    }
}


#[test]
fn display_settings_and_actions_from_scripts() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://main.jlb"]))"#;
    let main = r#"
DEF on_create() {
    SET_DISPLAY("width", 320)
    SET_DISPLAY("height", 180)
    SET_DISPLAY("scale_mode", "pixel")
    FULLSCREEN(TRUE)
    self.res = DISPLAY("width") + "x" + DISPLAY().height
    self.full = DISPLAY("fullscreen")
    SET_ACTION("jump", ["space", "W"])
    SET_ACTION("fire", "x, mouse_left")
    SET_ACTION("old", NULL)
    self.keys = ACTION("jump")[2]
    self.fire = ACTION().fire[1]
    SAVE_DISPLAY()
}
DEF on_step(dt) {
    IF KEY_DOWN("jump") { self.jumped = TRUE }
}
"#;
    let p = project("display", &[("main.jblueprint", blueprint), ("main.jlb", main)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    g.frame(1.0 / 60.0, ["w".to_string()].into_iter().collect(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    assert!(logs.iter().any(|l| l.text.contains("only kept by the built game")), "SAVE_DISPLAY does nothing in the editor");
    // The player switching full screen (F11) reaches the game.
    g.step(crate::FrameInput { dt: 1.0 / 60.0, fullscreen: Some(false), ..Default::default() });
    assert!(!g.render_list().display.fullscreen);
    g.step(crate::FrameInput { dt: 1.0 / 60.0, fullscreen: Some(true), ..Default::default() });
    let list = g.render_list();
    assert_eq!(list.display.size(), [320, 180]);
    assert_eq!(list.display.scale_mode, "pixel");
    assert!(list.display.fullscreen);
    let t = g.tree();
    let r = &t.objects[t.find_path(None, "R").unwrap()].props;
    assert_eq!(r.get("res"), Some(&Variant::Text("320x180".into())));
    assert_eq!(r.get("full"), Some(&Variant::Bool(true)));
    assert_eq!(r.get("keys"), Some(&Variant::Text("w".into())));
    assert_eq!(r.get("fire"), Some(&Variant::Text("x".into())));
    assert_eq!(r.get("jumped"), Some(&Variant::Bool(true)), "the new key works at once");
}

/// Two games on this computer: one hosts, one joins; shared objects and events cross over.
#[test]
fn multiplayer_host_and_join() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let ball = r#"(name: "Ball", kind: Some(Sprite2D), scripts: ["res://ball.jlb"])"#;
    let host_bp = format!(r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://host.jlb"], children: [{}]))"#, ball);
    let client_bp = format!(r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://client.jlb"], children: [{}]))"#, ball);
    let host = format!("DEF on_create() {{\n    HOST_GAME({})\n    NET_SPAWN(\"res://p.jblueprint\", 10, 20)\n}}\nDEF on_player_joined(id) {{\n    PRINT(\"joined \" + id)\n}}\nDEF on_player_left(id) {{\n    PRINT(\"left \" + id)\n}}\nDEF on_hello(t, tb) {{\n    PRINT(\"hello \" + t + \" \" + tb.a + \" from \" + SENDER())\n    NET_SEND(SENDER(), \"reply\", MY_ID())\n}}\n", port);
    let client = format!("DEF on_create() {{\n    JOIN_GAME(\"localhost:{}\")\n}}\nDEF on_connected(id) {{\n    PRINT(\"connected \" + id + \" \" + LEN(PLAYERS()))\n    NET_SPAWN(\"res://p.jblueprint\", 50, 60)\n    NET_EMIT(\"hello\", \"hi\", [a: 1])\n}}\nDEF on_reply(n) {{\n    PRINT(\"reply \" + n + \" \" + IS_HOST())\n}}\n", port);
    let p_script = "DEF on_step(dt) {\n    IF IS_MINE() {\n        x += 60 * dt\n        self.hp = MY_ID() * 10\n    }\n}\n";
    let ball_script = "DEF on_create() {\n    NET_SYNC()\n}\nDEF on_step(dt) {\n    IF IS_MINE() { rotation += 90 * dt }\n}\n";
    let files = [
        ("host.jblueprint", host_bp.as_str()), ("client.jblueprint", client_bp.as_str()), ("host.jlb", host.as_str()), ("client.jlb", client.as_str()),
        ("p.jblueprint", r#"(root: (name: "P", kind: Some(Sprite2D), scripts: ["res://p.jlb"], children: [(name: "Cam", kind: Some(Camera2D))]))"#),
        ("p.jlb", p_script), ("ball.jlb", ball_script),
    ];
    let pr = project("net", &files);
    let mut h = Game::from_blueprint(pr.clone(), "res://host.jblueprint", None).unwrap();
    let mut c = Game::from_blueprint(pr, "res://client.jblueprint", None).unwrap();
    // The same level as far as the network is concerned.
    h.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    c.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    let mut hl = Vec::new();
    let mut cl = Vec::new();
    for _ in 0..240 {
        h.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        c.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        hl.extend(h.take_logs());
        cl.extend(c.take_logs());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let text = |l: &Vec<crate::LogLine>| l.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    let (ht, ct) = (text(&hl), text(&cl));
    assert!(!hl.iter().chain(&cl).any(|l| l.kind == LogKind::Error), "{:?} {:?}", ht, ct);
    assert!(ht.contains(&"joined 2".to_string()), "{:?}", ht);
    assert!(ht.contains(&"hello hi 1 from 2".to_string()), "{:?}", ht);
    assert!(ct.contains(&"connected 2 2".to_string()), "{:?}", ct);
    assert!(ct.contains(&"reply 1 FALSE".to_string()), "{:?}", ct);
    let ps = |g: &Game| {
        let t = g.tree();
        let mut v: Vec<(f32, f64, bool)> = t.walk().into_iter().filter(|i| t.objects[*i].name.starts_with('P'))
            .map(|i| { let cam = t.objects[i].children[0]; (t.objects[i].transform.position.y, t.objects[i].num("hp", 0.0), t.objects[cam].prop("current").is_none_or(|v| v.as_bool())) }).collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        v
    };
    let (hp, cp) = (ps(&h), ps(&c));
    assert_eq!(hp.len(), 2, "both players in the host's game: {:?}", hp);
    assert_eq!(cp.len(), 2, "both players in the client's game: {:?}", cp);
    // Host's own player (y 20, hp 10, its camera on); the client's copy of it has the host's hp, camera off.
    assert_eq!((hp[0].1, hp[0].2), (10.0, true));
    assert_eq!((cp[0].1, cp[0].2), (10.0, false));
    assert_eq!((hp[1].1, hp[1].2), (20.0, false));
    assert_eq!((cp[1].1, cp[1].2), (20.0, true));
    let x_of = |g: &Game, y: f32| { let t = g.tree(); t.walk().into_iter().find(|i| t.objects[*i].name.starts_with('P') && t.objects[*i].transform.position.y == y).map(|i| t.objects[i].transform.position.x).unwrap() };
    let (a, b) = (x_of(&h, 20.0), x_of(&c, 20.0));
    assert!(a > 100.0 && (a - b).abs() < 15.0, "the client's copy follows the host's player: {} {}", a, b);
    let rot = |g: &Game| { let t = g.tree(); let b = t.find_path(None, "Root/Ball").unwrap(); t.objects[b].transform.rotation.z };
    assert!(rot(&h) > 200.0 && (rot(&h) - rot(&c)).abs() < 20.0, "the host moves the shared ball: {} {}", rot(&h), rot(&c));
    // The client leaves: its player goes from the host's game.
    drop(c);
    for _ in 0..30 {
        h.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        hl.extend(h.take_logs());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(text(&hl).contains(&"left 2".to_string()));
    assert_eq!(ps(&h).len(), 1);
}

/// Playing together from the editor: the games talk through pipes the editor carries (here
/// passed straight across, as the editors would over Work together).
#[test]
fn multiplayer_through_pipes() {
    let host = "DEF on_player_joined(id) {\n    PRINT(\"joined \" + id)\n}\nDEF on_player_left(id) {\n    PRINT(\"left \" + id)\n}\nDEF on_hello(t) {\n    PRINT(\"hello \" + t + \" from \" + SENDER())\n    NET_SEND(SENDER(), \"reply\", MY_ID())\n}\n";
    let client = "DEF on_connected(id) {\n    PRINT(\"connected \" + id)\n    NET_EMIT(\"hello\", \"hi\")\n}\nDEF on_reply(n) {\n    PRINT(\"reply \" + n)\n}\n";
    let files = [
        (
            "host.jblueprint",
            r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://host.jlb"]))"#,
        ),
        (
            "client.jblueprint",
            r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://client.jlb"]))"#,
        ),
        ("host.jlb", host),
        ("client.jlb", client),
    ];
    let pr = project("pipes", &files);
    let mut h = Game::from_blueprint(pr.clone(), "res://host.jblueprint", None).unwrap();
    let mut c = Game::from_blueprint(pr, "res://client.jblueprint", None).unwrap();
    h.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    c.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    // The host editor's end of the host game's pipe, and the joined editor's end of its game's.
    let (tx, rx) = std::sync::mpsc::channel();
    crate::net::host_pipes(&mut h.st.borrow_mut(), rx).unwrap();
    let (theirs, mut host_end) = crate::wire::Conn::pipe(("player", "host"));
    tx.send(theirs).unwrap();
    let (game, mut join_end) = crate::wire::Conn::pipe(("host", "me"));
    crate::net::join_pipe(&mut c.st.borrow_mut(), game).unwrap();
    let (mut hl, mut cl) = (Vec::new(), Vec::new());
    for _ in 0..30 {
        h.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        c.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        for f in host_end.recv() {
            join_end.send_frame(&f);
        }
        for f in join_end.recv() {
            host_end.send_frame(&f);
        }
        hl.extend(h.take_logs());
        cl.extend(c.take_logs());
    }
    let text = |l: &Vec<crate::LogLine>| l.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    let (ht, ct) = (text(&hl), text(&cl));
    assert!(
        !hl.iter().chain(&cl).any(|l| l.kind == LogKind::Error),
        "{:?} {:?}",
        ht,
        ct
    );
    assert!(ht.contains(&"joined 2".to_string()), "{:?}", ht);
    assert!(ht.contains(&"hello hi from 2".to_string()), "{:?}", ht);
    assert!(
        ct.contains(&"connected 2".to_string()) && ct.contains(&"reply 1".to_string()),
        "{:?}",
        ct
    );
    // The joined editor's end goes (its game left): the player leaves the host's game.
    drop(host_end);
    for _ in 0..5 {
        h.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        hl.extend(h.take_logs());
    }
    assert!(text(&hl).contains(&"left 2".to_string()), "{:?}", text(&hl));
}

#[test]
fn timers_checkboxes_sliders_and_layout() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object), scripts: ["res://r.jlb"], children: [
        (name: "Spawn", kind: Some(Timer), props: {"wait_time": Num(0.5)}),
        (name: "Once", kind: Some(Timer), props: {"wait_time": Num(0.25), "repeat": Bool(false)}),
        (name: "Later", kind: Some(Timer), props: {"running": Bool(false)}),
        (name: "Menu", kind: Some(Column), transform: Some((position: (640.0, 360.0, 0.0))), props: {"anchor": Text("center"), "spacing": Num(10.0), "align": Text("center")}, children: [
            (name: "Sound", kind: Some(Checkbox)),
            (name: "Volume", kind: Some(Slider), props: {"step": Num(0.1)}),
            (name: "Buttons", kind: Some(Row), children: [
                (name: "A", kind: Some(Button), props: {"width": Num(100.0)}),
                (name: "B", kind: Some(Button), props: {"width": Num(60.0)}, children: [
                    (name: "Badge", kind: Some(Label), transform: Some((position: (5.0, 5.0, 0.0)))),
                ]),
            ]),
        ]),
        (name: "List", kind: Some(ScrollBox), props: {"height": Num(100.0), "spacing": Num(0.0)}, children: [
            (name: "L1", kind: Some(Button), props: {"height": Num(40.0)}),
            (name: "L2", kind: Some(Button), props: {"height": Num(40.0)}),
            (name: "L3", kind: Some(Button), props: {"height": Num(40.0)}),
        ]),
    ]))"#;
    let r = "ticks = 0\nonce = 0\nlater = 0\nsound = NULL\nvol = NULL\nDEF on_timeout(name) {\n    IF name == \"Spawn\" { GLOBAL ticks += 1 }\n    IF name == \"Once\" { GLOBAL once += 1 }\n}\nDEF on_timeout_later() {\n    GLOBAL later += 1\n}\nDEF on_toggled_sound(on) {\n    GLOBAL sound = on\n}\nDEF on_value_changed_volume(v) {\n    GLOBAL vol = v\n}\nDEF on_press_p() {\n    PLAY(\"Later\")\n    STOP(\"Spawn\")\n}\nDEF on_step(dt) {\n    self.ticks = ticks\n    self.once = once\n    self.later = later\n    self.sound = sound\n    self.vol = vol\n}\n";
    let p = project("ui_more", &[("main.jblueprint", blueprint), ("r.jlb", r)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..66 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let id = |g: &Game, p: &str| g.tree().find_path(None, p).unwrap();
    let num = |g: &Game, k: &str| g.tree().objects[id(g, "R")].num(k, -1.0);
    assert_eq!(num(&g, "ticks"), 2.0, "every half second, for 1.1 s");
    assert_eq!(num(&g, "once"), 1.0, "a one-shot timer runs out once");
    assert_eq!(num(&g, "later"), 0.0, "a timer that isn't running");
    assert!(!g.tree().objects[id(&g, "R/Once")].prop("running").unwrap().as_bool());
    // PLAY starts a timer, STOP stops one.
    g.frame(1.0 / 60.0, HashSet::from(["p".to_string()]), [0.0; 2], HashSet::new());
    for _ in 0..70 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert_eq!(num(&g, "later"), 1.0);
    assert_eq!(num(&g, "ticks"), 2.0, "stopped");
    // A checkbox and a slider used.
    let (sound, volume) = (id(&g, "R/Menu/Sound"), id(&g, "R/Menu/Volume"));
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ui: vec![crate::UiEvent::Toggled(sound, true), crate::UiEvent::Slid(volume, 0.7)], ..Default::default() });
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    assert!(g.tree().objects[sound].prop("checked").unwrap().as_bool());
    assert_eq!(g.tree().objects[volume].num("value", 0.0), 0.7);
    assert!(g.tree().objects[id(&g, "R")].prop("sound").unwrap().as_bool());
    assert_eq!(num(&g, "vol"), 0.7);
    let logs = g.take_logs();
    let errs: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errs.is_empty(), "{:#?}", errs);
    // Layout: the menu is a centered column; the row's buttons sit side by side and the badge
    // moves with its button.
    let list = g.render_list();
    let item = |p: &str| list.ui.iter().find(|u| u.object == id(&g, p)).unwrap().clone();
    let tl = |p: &str| item(p).top_left(gex_core::glam::Vec2::ZERO);
    let menu = item("R/Menu");
    assert_eq!(menu.size.x, 200.0, "as wide as its widest (the slider)");
    assert_eq!(menu.size.y, 28.0 + 10.0 + 20.0 + 10.0 + 36.0);
    assert_eq!(tl("R/Menu"), gex_core::glam::Vec2::new(540.0, 360.0 - menu.size.y / 2.0));
    assert_eq!(tl("R/Menu/Sound").y, tl("R/Menu").y);
    assert_eq!(tl("R/Menu/Volume").y, tl("R/Menu").y + 38.0);
    let row = tl("R/Menu/Buttons");
    assert_eq!(item("R/Menu/Buttons").size.x, 100.0 + 8.0 + 60.0);
    assert_eq!(row.x, 540.0 + (200.0 - 168.0) / 2.0, "centered in the column");
    assert_eq!(tl("R/Menu/Buttons/A"), row);
    assert_eq!(tl("R/Menu/Buttons/B").x, row.x + 108.0);
    assert_eq!(item("R/Menu/Buttons/B/Badge").pos, tl("R/Menu/Buttons/B") + gex_core::glam::Vec2::new(5.0, 5.0));
    // The scroll box: 120 high inside 100, scrolled 15 (and no further than 20), clipped to the box.
    let list_id = id(&g, "R/List");
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ui: vec![crate::UiEvent::Scrolled(list_id, 15.0)], ..Default::default() });
    let list = g.render_list();
    let item = |p: &str| list.ui.iter().find(|u| u.object == id(&g, p)).unwrap().clone();
    assert_eq!(item("R/List").num("content_height", 0.0), 120.0);
    assert_eq!(item("R/List/L2").top_left(gex_core::glam::Vec2::ZERO).y, 40.0 - 15.0);
    assert_eq!(item("R/List/L3").clip, Some((gex_core::glam::Vec2::ZERO, gex_core::glam::Vec2::new(240.0, 100.0))));
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ui: vec![crate::UiEvent::Scrolled(list_id, 500.0)], ..Default::default() });
    let list = g.render_list();
    assert_eq!(list.ui.iter().find(|u| u.object == id(&g, "R/List/L1")).unwrap().top_left(gex_core::glam::Vec2::ZERO).y, -20.0, "no further than the end");
}

/// An error whose text changes every frame (it holds a value) is still shown once.
#[test]
fn a_changing_error_shows_once() {
    let bp = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://e.jlb"]))"#;
    let e = "GLOBAL n = 0\nDEF on_step(dt) {\n    GLOBAL.n += 1\n    LOCAL x = NUM(\"x\" + STR(GLOBAL.n))\n}\n";
    let p = project("errs_once", &[("main.jblueprint", bp), ("e.jlb", e)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..5 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors = errors_of(&mut g);
    assert_eq!(errors.len(), 1, "{:#?}", errors);
}

fn errors_of(g: &mut Game) -> Vec<String> {
    g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect()
}

fn prop_of(g: &Game, name: &str, k: &str) -> Option<Variant> {
    let t = g.tree();
    let id = t.find_named(name)?;
    t.objects[id].props.get(k).cloned()
}

/// GLOBALs last across CHANGE_BLUEPRINT (functions don't), events can come from an IMPORTed
/// file, SPAWN hands starting values over before on_create, and LOCAL x @= GLOBAL.y.
#[test]
fn globals_imports_and_spawn_values() {
    let a = r#"(root: (name: "A", kind: Some(Object2D), scripts: ["res://a.jlb"]))"#;
    let b = r#"(root: (name: "B", kind: Some(Object2D), scripts: ["res://b.jlb"]))"#;
    let kid = r#"(root: (name: "Kid", kind: Some(Sprite2D), scripts: ["res://kid.jlb"]))"#;
    let a_jlb = "GLOBAL data = [n: 0, list: [[1, 2], [3, 4]]]\nGLOBAL steps = 0\nGLOBAL DEF helper() { RETURN 1 }\nDEF on_create() {\n    LOCAL d @= GLOBAL.data\n    d.n = 5\n    GLOBAL.data.list[2][1] = 9\n    SPAWN(\"res://kid.jblueprint\", 3, 4, [hp: 7, label: \"hi\"])\n}\n";
    let events = "DEF on_step(dt) {\n    GLOBAL.steps += 1\n}\n";
    let kid_jlb = "IMPORT \"events.jlb\"\nhp = 1\nseen = 0\nDEF on_create() {\n    self.seen_hp = hp\n}\n";
    let b_jlb = "DEF on_create() {\n    self.n = GLOBAL.data.n\n    self.nine = GLOBAL.data.list[2][1]\n    self.steps = GLOBAL.steps\n}\n";
    let p = project("carry", &[("a.jblueprint", a), ("b.jblueprint", b), ("kid.jblueprint", kid), ("a.jlb", a_jlb), ("events.jlb", events), ("kid.jlb", kid_jlb), ("b.jlb", b_jlb)]);
    let mut g = Game::from_blueprint(p.clone(), "res://a.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    assert!(errors_of(&mut g).is_empty());
    assert_eq!(prop_of(&g, "Kid", "seen_hp"), Some(Variant::Num(7.0)));
    assert_eq!(prop_of(&g, "Kid", "label"), Some(Variant::Text("hi".into())));
    let tree = gex_core::blueprint::load(&p.read_text("res://b.jblueprint").unwrap(), &|x: &str| p.read_text(x)).unwrap();
    let mut next = Game::new(p, tree, None);
    next.carry_over(&mut g);
    next.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let errors = errors_of(&mut next);
    assert!(errors.is_empty(), "{:#?}", errors);
    assert_eq!(prop_of(&next, "B", "n"), Some(Variant::Num(5.0)));
    assert_eq!(prop_of(&next, "B", "nine"), Some(Variant::Num(9.0)));
    assert_eq!(prop_of(&next, "B", "steps"), Some(Variant::Num(3.0)));
}

/// The mouse on 2D objects: enter, click, leave; precise hits skip see-through pixels.
#[test]
fn mouse_events_on_objects() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Card", kind: Some(Sprite2D), transform: Some((position: (100.0, 100.0, 0.0))), scripts: ["res://card.jlb"], props: {"width": Num(40.0), "height": Num(20.0), "pivot_x": Num(0.0), "pivot_y": Num(0.0)}),
    ]))"#;
    let card = "DEF on_mouse_enter() {\n    self.entered = TRUE\n}\nDEF on_mouse_leave() {\n    self.left = TRUE\n}\nDEF on_clicked(b) {\n    self.clicked = b\n}\nDEF on_step(dt) {\n    self.on = POINT_ON(NULL, 139, 119, FALSE)\n    self.off = POINT_ON(NULL, 99, 99, FALSE)\n}\n";
    let p = project("mouse", &[("main.jblueprint", blueprint), ("card.jlb", card)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let left: HashSet<String> = ["left".to_string()].into();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    // Its pivot is its top-left corner: (100, 100) to (140, 120).
    g.frame(1.0 / 60.0, HashSet::new(), [130.0, 115.0], HashSet::new());
    assert_eq!(prop_of(&g, "Card", "entered"), Some(Variant::Bool(true)));
    g.frame(1.0 / 60.0, HashSet::new(), [130.0, 115.0], left);
    assert_eq!(prop_of(&g, "Card", "clicked"), Some(Variant::Text("left".into())));
    assert_eq!(prop_of(&g, "Card", "left"), None);
    g.frame(1.0 / 60.0, HashSet::new(), [90.0, 115.0], HashSet::new());
    assert_eq!(prop_of(&g, "Card", "left"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g, "Card", "on"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g, "Card", "off"), Some(Variant::Bool(false)));
    assert!(errors_of(&mut g).is_empty());
}

/// DRAW_SPRITE goes in among the blueprint's sprites by layer, with its options.
#[test]
fn drawn_sprites_take_layers_and_options() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://d.jlb"], children: [
        (name: "Low", kind: Some(Sprite2D), props: {"layer": Num(1.0)}),
        (name: "High", kind: Some(Sprite2D), props: {"layer": Num(10.0)}),
    ]))"#;
    let d = "DEF on_draw() {\n    DRAW_SPRITE(\"res://none.png\", 5, 6, [w: 10, h: 20, layer: 5, hframes: 4, frame: 2, hue: 90, pivot_x: 0.5, shader: \"res://s.wgsl\", values: [1, 2]])\n    DRAW_TEXT(0, 0, \"hi\", 16, \"#ffffff\", [layer: 2, align: \"center\"])\n}\n";
    let p = project("draws", &[("main.jblueprint", blueprint), ("d.jlb", d)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    assert!(errors_of(&mut g).is_empty());
    let list = g.render_list();
    let layers: Vec<f32> = list.sprites.iter().map(|s| s.layer).collect();
    assert_eq!(layers, vec![1.0, 5.0, 10.0]);
    let s = &list.sprites[1];
    assert_eq!(s.size, glam::Vec2::new(10.0, 20.0));
    assert_eq!(s.region, gex_core::render::Region::Frame { h: 4, v: 1, frame: 2 });
    assert_eq!(s.effects[1], 0.25);
    assert_eq!(s.shader, "res://s.wgsl");
    assert_eq!(s.values, [1.0, 2.0, 0.0, 0.0]);
    assert_eq!(s.pivot, glam::Vec2::new(0.5, 0.0));
    assert!(list.labels.iter().any(|l| l.layer == 2.0 && l.anchor.x == 0.5));
}

/// The things kept from frame to frame (which objects have which events, objects by kind,
/// `self` tables, pictures, saves) follow objects being made, removed and changed, scripts
/// reloading, and the move to another blueprint.
#[test]
fn kept_lookups_follow_changes() {
    let main = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://r.jlb"], children: [
        (name: "Old", kind: Some(Sprite2D), scripts: ["res://t.jlb"]),
    ]))"#;
    let thing = r#"(root: (name: "Thing", kind: Some(Sprite2D), scripts: ["res://t.jlb"], props: {"width": Num(20.0), "height": Num(20.0)}))"#;
    let fx = r#"(root: (name: "Fx", kind: Some(Particles2D)))"#;
    let next = r#"(root: (name: "Next", kind: Some(Object2D), scripts: ["res://n.jlb"]))"#;
    let r = "frame = 0\nDEF on_step(dt) {\n    GLOBAL frame += 1\n    IF frame == 2 {\n        DESTROY(\"Old\")\n        SPAWN(\"res://thing.jblueprint\", 100, 100, [hp: 1/3])\n        SPAWN(\"res://fx.jblueprint\", 0, 0)\n    }\n    IF frame == 4 { SET(\"Thing\", \"mark\", 0.3) }\n    IF frame == 5 { SET(\"Thing\", \"mark\", 1.3) }\n    IF frame == 6 { EMIT(\"ping\") }\n    IF frame == 7 {\n        SAVE_DATA(\"k\", [v: 0.1 + 0.2])\n        GLOBAL carried = 3/4\n        CHANGE_BLUEPRINT(\"res://next.jblueprint\")\n    }\n}\n";
    let t = "hp = 0\npings = 0\nDEF on_create() {\n    self.third = hp * 3\n}\nDEF on_step(dt) {\n    self.seen_mark = GET(NULL, \"mark\")\n    self.exact = GET(NULL, \"mark\") == 1.3 | self.mark == 0.3\n}\nDEF on_ping() {\n    GLOBAL pings += 1\n    self.pings = pings\n}\nDEF on_mouse_enter() {\n    self.entered = TRUE\n}\n";
    let n = "DEF on_create() {\n    self.v = LOAD_DATA(\"k\").v == 0.3\n    self.carried = GLOBAL.carried\n}\n";
    let p = project("kept", &[("main.jblueprint", main), ("thing.jblueprint", thing), ("fx.jblueprint", fx), ("next.jblueprint", next), ("r.jlb", r), ("t.jlb", t), ("n.jlb", n)]);
    let mut g = Game::from_blueprint(p.clone(), "res://main.jblueprint", None).unwrap();
    let step = |g: &mut Game, mouse: [f32; 2]| {
        g.frame(1.0 / 60.0, HashSet::new(), mouse, HashSet::new());
        let e = errors_of(g);
        assert!(e.is_empty(), "{:#?}", e);
    };
    for _ in 0..3 {
        step(&mut g, [0.0, 0.0]);
    }
    assert!(g.tree().find_named("Old").is_none());
    assert_eq!(prop_of(&g, "Thing", "third"), Some(Variant::Num(1.0)), "1/3 handed over exactly");
    // Made this frame: drawn, its particles too, and the mouse finds it.
    let list = g.render_list();
    assert!(list.sprites.iter().any(|s| s.size.x == 20.0), "the new sprite is drawn");
    step(&mut g, [100.0, 100.0]);
    assert_eq!(prop_of(&g, "Thing", "entered"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g, "Thing", "seen_mark"), Some(Variant::Num(0.3)));
    assert_eq!(prop_of(&g, "Thing", "exact"), Some(Variant::Bool(true)));
    step(&mut g, [100.0, 100.0]);
    assert_eq!(prop_of(&g, "Thing", "seen_mark"), Some(Variant::Num(1.3)), "a changed value reaches self");
    // A script reloaded with an event it didn't have.
    gex_core::disk::write(p.dir.join("t.jlb"), format!("{}DEF on_draw() {{\n    self.drew = TRUE\n}}\n", t)).unwrap();
    assert_eq!(g.reload_script("res://t.jlb"), 1);
    step(&mut g, [0.0, 0.0]);
    assert_eq!(prop_of(&g, "Thing", "pings"), Some(Variant::Num(1.0)), "only the living Thing got it");
    assert_eq!(prop_of(&g, "Thing", "drew"), Some(Variant::Bool(true)), "an event added by reloading runs");
    step(&mut g, [0.0, 0.0]);
    let to = g.st.borrow_mut().change_blueprint.take().expect("asked to change blueprint");
    let tree = gex_core::blueprint::load(&p.read_text(&to).unwrap(), &|x: &str| p.read_text(x)).unwrap();
    let mut g2 = Game::new(p, tree, None);
    g2.carry_over(&mut g);
    step(&mut g2, [0.0, 0.0]);
    assert_eq!(prop_of(&g2, "Next", "v"), Some(Variant::Bool(true)), "a save made just before is there, and 0.3 is still 0.3");
    assert_eq!(prop_of(&g2, "Next", "carried"), Some(Variant::Num(0.75)));
}

/// What 0.5 added: SPAWN running on_create at once, persistent objects, finding objects by
/// place, measuring text, GLOBAL checks, data files, screen-space and canvas drawing, a
/// picture's own sprite settings.
#[test]
fn new_drawing_and_queries_work() {
    let main = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://m.jlb"], children: [
        (name: "Cam", kind: Some(Camera2D), transform: Some((position: (500.0, 300.0, 0.0))), props: {"zoom": Num(2.0)}),
        (name: "Paper", kind: Some(Canvas2D), props: {"width": Num(64.0), "height": Num(32.0)}),
        (name: "Box", kind: Some(Sprite2D), transform: Some((position: (100.0, 100.0, 0.0))), props: {"width": Num(40.0), "height": Num(40.0), "layer": Num(2.0)}),
        (name: "Under", kind: Some(Sprite2D), transform: Some((position: (100.0, 100.0, 0.0))), props: {"width": Num(80.0), "height": Num(80.0)}),
        (name: "Hud", kind: Some(Object2D), scripts: ["res://hud.jlb"], props: {"persistent": Bool(true)}),
        (name: "Sheet", kind: Some(Sprite2D), props: {"texture": Res("res://sheet.png"), "width": Num(16.0), "height": Num(16.0)}),
    ]))"#;
    let thing = r#"(root: (name: "Thing", kind: Some(Object2D), scripts: ["res://t.jlb"]))"#;
    let next = r#"(root: (name: "Next", kind: Some(Object2D), scripts: ["res://n.jlb"]))"#;
    let m = "DEF on_create() {\n    LOCAL id = SPAWN(\"res://thing.jblueprint\", 0, 0)\n    self.made = GET(id, \"ready\")\n    self.at = NAME_OF(OBJECTS_AT(100, 100)[1])\n    self.in_count = LEN(OBJECTS_IN(0, 0, 200, 200))\n    self.wide = TEXT_SIZE(\"Hello there\", 20).w > TEXT_SIZE(\"Hi\", 20).w\n    self.has = HAS_GLOBAL(\"nope\")\n    self.fallback = GLOBAL_OR(\"nope\", 7)\n    GLOBAL data = READ_JSON(\"res://d.json\")\n    self.speed_ok = GLOBAL.data.speed == 0.3\n    self.text = READ_FILE(\"res://note.txt\")\n    SET_PICTURE(\"Under\", \"res://sheet.png\")\n}\nDEF on_draw() {\n    DRAW_RECT(0, 0, 10, 10, \"red\", TRUE, [target: \"Paper\"])\n}\nframes = 0\nDEF on_step(dt) {\n    GLOBAL frames += 1\n    IF frames == 3 { CHANGE_BLUEPRINT(\"res://next.jblueprint\") }\n}\n";
    let t = "DEF on_create() {\n    self.ready = TRUE\n}\n";
    let hud = "ticks = 0\nDEF on_create() {\n    GLOBAL ticks += 100\n}\nDEF on_step(dt) {\n    GLOBAL ticks += 1\n    self.ticks = ticks\n}\nDEF on_draw_gui() {\n    DRAW_RECT(0, 0, 50, 10, \"white\")\n}\n";
    let n = "DEF on_create() {\n    self.hud_here = OBJECT(\"Hud\") !== NULL\n}\n";
    let p = project("drawing", &[("main.jblueprint", main), ("thing.jblueprint", thing), ("next.jblueprint", next), ("m.jlb", m), ("t.jlb", t), ("hud.jlb", hud), ("n.jlb", n), ("d.json", r#"{"speed": 0.3}"#), ("note.txt", "hi")]);
    // A 32×16 sheet of two frames, its origin at the middle of the bottom.
    gex_assets::image_load::save_png(&p.dir.join("sheet.png"), 32, 16, &vec![255u8; 32 * 16 * 4]).unwrap();
    gex_core::disk::write(p.dir.join("sheet.png.sprite"), gex_core::render::PictureSettings { hframes: 2, origin: [8.0, 16.0], fps: 10.0, ..Default::default() }.to_text()).unwrap();
    let mut g = Game::from_blueprint(p.clone(), "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let e = errors_of(&mut g);
    assert!(e.is_empty(), "{:#?}", e);
    assert_eq!(prop_of(&g, "Root", "made"), Some(Variant::Bool(true)), "on_create ran inside SPAWN");
    assert_eq!(prop_of(&g, "Root", "at"), Some(Variant::Text("Box".into())), "the one on top first");
    // (Box, Under, Sheet, and the canvas Paper.)
    assert_eq!(prop_of(&g, "Root", "in_count"), Some(Variant::Num(4.0)));
    assert_eq!(prop_of(&g, "Root", "wide"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g, "Root", "has"), Some(Variant::Bool(false)));
    assert_eq!(prop_of(&g, "Root", "fallback"), Some(Variant::Num(7.0)));
    assert_eq!(prop_of(&g, "Root", "speed_ok"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g, "Root", "text"), Some(Variant::Text("hi".into())));
    // SET_PICTURE: one frame's size and the picture's own origin come with it.
    assert_eq!(prop_of(&g, "Under", "width"), Some(Variant::Num(16.0)));
    assert_eq!(prop_of(&g, "Under", "height"), Some(Variant::Num(16.0)));
    let under = g.tree().find_named("Under").unwrap();
    assert_eq!(g.tree().objects[under].transform.origin.truncate(), gex_core::glam::Vec2::new(8.0, 16.0));
    let list = g.render_list();
    let paper = list.canvases.iter().find(|c| c.size == [64, 32]).expect("the canvas");
    assert_eq!(paper.sprites.len(), 1, "drawn into the canvas, not the world");
    // Screen space: (0, 0) is the window's top-left whatever the camera does (the design is
    // 1280×720 here, the camera at 500, 300 zoomed in 2×): the world point under it.
    let hud = list.sprites.iter().find(|s| s.size == gex_core::glam::Vec2::new(50.0, 10.0)).expect("the HUD rect");
    let corner = hud.model.transform_point3(gex_core::glam::Vec3::ZERO);
    assert!((corner.x - (500.0 - 640.0 / 2.0)).abs() < 0.01 && (corner.y - (300.0 - 360.0 / 2.0)).abs() < 0.01, "{:?}", corner);
    let sheet = list.sprites.iter().find(|s| s.texture == "res://sheet.png").unwrap();
    assert_eq!(sheet.region, gex_core::render::Region::Frame { h: 2, v: 1, frame: 0 }, "the picture's own frames");
    // (The picture's origin is where a sprite's own origin starts when the editor gives it the
    // picture; the sprite's origin places it.)
    assert_eq!(sheet.pivot, gex_core::glam::Vec2::ZERO, "drawn from its top-left");
    // Persistent: the Hud comes along, its variables kept and on_create not run again.
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let to = g.st.borrow_mut().change_blueprint.take().expect("asked to change");
    let tree = gex_core::blueprint::load(&p.read_text(&to).unwrap(), &|x: &str| p.read_text(x)).unwrap();
    let mut g2 = Game::new(p, tree, None);
    g2.carry_over(&mut g);
    g2.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let e = errors_of(&mut g2);
    assert!(e.is_empty(), "{:#?}", e);
    assert_eq!(prop_of(&g2, "Next", "hud_here"), Some(Variant::Bool(true)));
    assert_eq!(prop_of(&g2, "Hud", "ticks"), Some(Variant::Num(105.0)), "kept counting, on_create once");
}

/// A Sprite2D's video plays (on its own clock), shows as its picture, can be paused, seeked
/// and looped, and says when it ends.
#[test]
fn sprite_videos_play_pause_and_end() {
    let name = if cfg!(windows) { "test_b.mp4" } else { "test.mp4" };
    let video = gex_core::disk::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)).unwrap();
    let p = project(
        "video",
        &[
            ("main.jblueprint", r#"(root: (name: "Root", kind: Some(Object2D), children: [(name: "Screen", kind: Some(Sprite2D), props: {"video": Res("res://clip.mp4"), "video_volume": Num(0.0)}, scripts: ["res://screen.jlb"])]))"#),
            ("screen.jlb", "DEF on_video_end() {\n\tPRINT(\"ended at \" + STR(ROUND(VIDEO_TIME(NULL) * 10)))\n}\n"),
        ],
    );
    gex_core::disk::write(p.dir.join("clip.mp4"), video).unwrap();
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let step = |g: &mut Game, n: usize| {
        for _ in 0..n {
            g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    step(&mut g, 2);
    let errors: Vec<_> = g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).collect();
    assert!(errors.is_empty(), "{:?}", errors);
    let list = g.render_list();
    let key = list.sprites.iter().find(|s| s.texture.starts_with(gex_core::video::PREFIX)).map(|s| s.texture.clone()).expect("the sprite shows the video");
    // (The first picture can take a moment: Windows' decoders start up.)
    let mut frame = None;
    for _ in 0..300 {
        frame = gex_core::video::get(&key).unwrap().frame.lock().unwrap().take();
        if frame.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(frame.is_some_and(|f| (f.w, f.h) == (160, 96)), "a frame came out");
    let screen = g.tree().find_named("Screen").unwrap();
    // Paused: time stands still.
    g.st.borrow_mut().tree.get_mut(screen).unwrap().props.insert("video_playing".into(), Variant::Bool(false));
    step(&mut g, 3);
    let t0 = g.st.borrow().videos[&screen].player.as_ref().unwrap().time();
    step(&mut g, 10);
    let t1 = g.st.borrow().videos[&screen].player.as_ref().unwrap().time();
    assert!((t1 - t0).abs() < 0.02, "paused: {} → {}", t0, t1);
    // Played again, it ends about a second in, and says so once.
    g.st.borrow_mut().tree.get_mut(screen).unwrap().props.insert("video_playing".into(), Variant::Bool(true));
    step(&mut g, 130);
    let printed: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!(printed.iter().filter(|t| t.starts_with("ended")).count(), 1, "{:?}", printed);
    assert!(printed.iter().any(|t| t == "ended at 10"), "{:?}", printed);
    assert_eq!(g.tree().objects[screen].props.get("video_playing"), Some(&Variant::Bool(false)));
}

#[test]
fn neo_scripts_run_like_typed_ones() {
    use gex_core::neo::{self, Act, Cond, CondKind, Event, Sheet};
    let sheet = Sheet {
        format: neo::FORMAT,
        variables: vec![("speed".into(), "100".into())],
        events: vec![
            Event { trigger: "on_create".into(), actions: vec![Act::Set { target: "self.ticks".into(), op: "=".into(), value: "0".into() }], ..Default::default() },
            Event {
                trigger: "on_step".into(),
                conditions: vec![Cond { kind: CondKind::Check { command: "KEY_DOWN".into(), args: vec!["\"right\"".into()] }, not: false }],
                actions: vec![Act::Set { target: "self.x".into(), op: "+=".into(), value: "speed * dt".into() }],
                children: vec![Event {
                    conditions: vec![Cond { kind: CondKind::Compare { left: "self.x".into(), op: ">".into(), right: "50".into() }, not: true }],
                    actions: vec![Act::Code("self.ticks += 1".into())],
                    ..Default::default()
                }],
                ..Default::default()
            },
            Event { trigger: "on_collide_start".into(), actions: vec![Act::Call { command: "PRINT".into(), args: vec!["\"hit \" + NAME_OF(other)".into()] }], ..Default::default() },
        ],
    };
    let main = MAIN.replace("res://player.jlb", "res://player.neo").replace(", scripts: [\"res://wall.jlb\"]", "");
    let p = project("neo", &[("blueprints/main.jblueprint", &main), ("player.neo", &neo::to_text(&sheet))]);
    let mut g = Game::from_blueprint(p, "res://blueprints/main.jblueprint", None).unwrap();
    let right: HashSet<String> = ["right".to_string()].into();
    for _ in 0..60 {
        g.frame(1.0 / 60.0, right.clone(), [0.0, 0.0], HashSet::new());
    }
    let logs = g.take_logs();
    let errors: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    assert!(logs.iter().any(|l| l.text == "hit Wall"), "{:?}", logs.iter().map(|l| &l.text).collect::<Vec<_>>());
    let t = g.tree();
    let player = t.find_path(None, "Root/Player").unwrap();
    assert!((t.objects[player].transform.position.x - 100.0).abs() < 0.01);
    // The sub-event ran while x was 50 or less (NOT turned the comparison around).
    let ticks = t.objects[player].num("ticks", 0.0);
    assert!((29.0..=31.0).contains(&ticks), "ticks {}", ticks);
}

/// SFX makes sounds by kind and from .sfx files, and they play like sound files.
#[test]
fn sfx_makes_and_plays_sounds() {
    let sound = gex_core::sfx::to_text(&gex_core::sfx::make("laser", 4).unwrap());
    let script = "DEF on_create() {\n\tSFX(\"coin\")\n\tSFX(\"jump\", 7, 0.5, 1.2)\n\tSFX(\"res://zap.sfx\")\n\tPLAY_SOUND(\"res://zap.sfx\")\n\tPRINT(\"made\")\n}\n";
    let main = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#;
    let p = project("sfx", &[("main.jblueprint", main), ("s.jlb", script), ("zap.sfx", &sound)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let logs = g.take_logs();
    let errors: Vec<_> = logs.iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text.clone()).collect();
    assert!(errors.is_empty(), "{:#?}", errors);
    assert!(logs.iter().any(|l| l.text == "made"));
}

#[test]
fn shared_inputs_change_properties() {
    // A function with @ inputs changes the object's own properties, named bare or with self.
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://a.jlb", "res://b.jlb"]))"#;
    let a = "DEF bump(@axis, amount, @flag) {\n    axis += amount\n    flag = TRUE\n}\nhit = FALSE\nDEF on_create() {\n    self.hp = 1\n    self.done = FALSE\n}\nDEF on_step(dt) {\n    bump(y, 5, hit)\n    bump(self.x, 3, self.done)\n    bump(hp, 2, done)\n    PRINT(\"hit \" + hit + \" \" + done)\n}\n";
    let b = "DEF on_step(dt) {\n    PRINT(\"seen \" + x + \" \" + y + \" \" + self.hp)\n}\n";
    let p = project("shared_props", &[("main.jblueprint", blueprint), ("a.jlb", a), ("b.jlb", b)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let root = g.tree().find_path(None, "Root").unwrap();
    let t = g.tree().objects[root].transform.position;
    let errors: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!((t.x, t.y), (3.0, 5.0), "log: {:?}", errors);
    assert!(errors.iter().any(|e| e.contains("seen 3 5 3")), "log: {:?}", errors);
    assert!(errors.iter().any(|e| e.contains("hit TRUE TRUE")), "log: {:?}", errors);
}

#[test]
fn colliders_touch_solid_things_at_once() {
    // A player (a Collider2D, and tiles of its own for a picture) steps into a solid tile map:
    // COLLIDING sees the walls straight after the move, in the same frame, and not its own tiles.
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "walls", kind: Some(TileMap2D), props: {"tiles": Text("-1,0"), "tile_width": Num(16.0), "tile_height": Num(16.0)}),
        (name: "player", kind: Some(Object2D), scripts: ["res://p.jlb"], children: [
            (name: "look", kind: Some(TileMap2D), props: {"tiles": Text("0"), "tile_width": Num(16.0), "tile_height": Num(16.0)}),
            (name: "Collider2D", kind: Some(Collider2D), transform: Some((position: (8.0, 8.0, 0.0))), props: {"width": Num(14.0), "height": Num(14.0)}),
        ]),
    ]))"#;
    let p = "DEF names() {\n    LOCAL out = \"\"\n    FOR o IN COLLIDING() { out += NAME_OF(o) + \" \" }\n    RETURN out\n}\nDEF on_step(dt) {\n    IF x == 0 {\n        PRINT(\"before [\" + names() + \"]\")\n        x += 16\n        PRINT(\"after [\" + names() + \"]\")\n    }\n}\nDEF on_collide_start(o) { PRINT(\"started \" + NAME_OF(o)) }\n";
    let pr = project("solid_touch", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "before []"), "{:?}", logs);
    assert!(logs.iter().any(|l| l == "after [walls ]"), "{:?}", logs);
    assert!(logs.iter().any(|l| l == "started walls"), "{:?}", logs);
}

/// The project's data (Assets → Data) are GLOBAL variables from the start, tables too, and
/// a named table set on a property stays a table.
#[test]
fn project_data_are_globals_from_the_start() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#;
    let script = "DEF on_create() {\n    self.seen = GLOBAL.score + 1\n    self.name_of = GLOBAL.hero.name\n    self.second = GLOBAL.hero[2]\n    GLOBAL.score += 5\n    self.again = GLOBAL.score\n    self.copy = GLOBAL.hero\n}\n";
    let mut p = project("data", &[("main.jblueprint", blueprint), ("s.jlb", script)]);
    p.config.data = vec![
        ("score".into(), Variant::Num(10.0)),
        ("hero".into(), Variant::Table(vec![(String::new(), Variant::Num(7.0)), (String::new(), Variant::Num(8.0)), ("name".into(), Variant::Text("Ann".into()))])),
    ];
    let text = p.read_text("res://main.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|q: &str| p.read_text(q)).unwrap();
    let mut g = Game::new(p, tree, None);
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let t = g.tree();
    let r = t.root.unwrap();
    let props = &t.objects[r].props;
    assert_eq!(props.get("seen"), Some(&Variant::Num(11.0)));
    assert_eq!(props.get("name_of"), Some(&Variant::Text("Ann".into())));
    assert_eq!(props.get("second"), Some(&Variant::Num(8.0)));
    assert_eq!(props.get("again"), Some(&Variant::Num(15.0)));
    assert!(matches!(props.get("copy"), Some(Variant::Table(e)) if e.len() == 3 && e[2].0 == "name"), "{:?}", props.get("copy"));
}

/// IMPORT takes res:// paths (from the project's folder), and errors read plainly: where,
/// what, the line of code and a hint, with the call chain and variables apart.
#[test]
fn import_takes_res_paths_and_errors_read_plainly() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://scripts/game/s.jlb"]))"#;
    let helpers = "DEF dist(a, b) {\n    RETURN ABS(a - b)\n}\n";
    let script = "IMPORT \"res://lib/helpers.jlb\"\n\nDEF on_create() {\n    self.d = dist(3, 10)\n    IF dist(1, 5) {\n        self.never = 1\n    }\n}\n";
    let p = project("res-import", &[("main.jblueprint", blueprint), ("lib/helpers.jlb", helpers), ("scripts/game/s.jlb", script)]);
    let text = p.read_text("res://main.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|q: &str| p.read_text(q)).unwrap();
    let mut g = Game::new(p, tree, None);
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let logs = g.take_logs();
    let t = g.tree();
    let r = t.root.unwrap();
    assert_eq!(t.objects[r].props.get("d"), Some(&Variant::Num(7.0)), "the res:// import worked: {:?}", logs);
    let e = logs.iter().find(|l| l.kind == LogKind::Error).expect("the IF on a number fails");
    assert!(e.text.starts_with("s.jlb, line 5: "), "{}", e.text);
    assert!(e.text.contains("IF dist(1, 5) {"), "shows the line: {}", e.text);
    assert!(e.text.contains("compare it"), "with a hint: {}", e.text);
    assert!(e.details.contains("Called from:") && e.details.contains("on_create()"), "{}", e.details);
    assert_eq!(e.line, 5);
}

/// Hidden things still collide: a hidden solid sprite and a hidden collider are touched the same.
#[test]
fn hidden_things_still_collide() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "box", kind: Some(Object2D), scripts: ["res://m.jlb"], children: [
            (name: "Collider2D", kind: Some(Collider2D), visible: Some(false), props: {"width": Num(32.0), "height": Num(32.0)}),
        ]),
        (name: "wall", kind: Some(Sprite2D), visible: Some(false), transform: Some((position: (20.0, 0.0, 0.0))), props: {"solid": Bool(true)}),
    ]))"#;
    let m = "def on_step(dt) {\n\tLOCAL out = \"\"\n\tfor o in colliding() { out += name_of(o) + \" \" }\n\tprint(\"[\" + out + \"]\")\n}\n";
    let pr = project("hidden_collide", &[("main.jblueprint", blueprint), ("m.jlb", m)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "[wall ]"), "{:?}", logs);
}

/// TILE_AT counts cells from where the tiles are drawn: the map's origin point.
#[test]
fn tile_at_follows_the_origin() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://m.jlb"], children: [
        (name: "map", kind: Some(TileMap2D), transform: Some((origin: (4.0, 4.0, 0.0))), props: {"tiles": Text("1,2"), "tile_width": Num(8.0), "tile_height": Num(8.0)}),
    ]))"#;
    let m = "def on_create() {\n\tc = tile_at(object(\"map\"), 5, 0)\n\tprint(c.col + \",\" + c.row)\n}\n";
    let pr = project("tile_origin", &[("main.jblueprint", blueprint), ("m.jlb", m)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    // The map's top-left is at -4,-4, so x 5 is in the second column (8 to 16 from it).
    assert!(logs.iter().any(|l| l == "1,0"), "{:?}", logs);
}

/// SET_TERRAIN picks the tiles there and around, and solid_tiles by a type's name follow.
#[test]
fn autotile_types_change_while_playing() {
    let cases = (0..16).map(|m| format!("{}:{}", m, m + 20)).collect::<Vec<_>>().join(",");
    let blueprint = format!(
        r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://m.jlb"], children: [
        (name: "map", kind: Some(TileMap2D), props: {{"tiles": Text("22,30,28,5"), "autotile": Text("simple"), "terrains": Text("terrain=wall\ntiles={}"), "solid_tiles": Text("Wall")}}),
        (name: "plain", kind: Some(TileMap2D), props: {{"tiles": Text("1")}}),
    ]))"#,
        cases
    );
    let m = "def on_create() {\n\tprint(terrain(\"map\", 1, 0))\n\tprint(terrain(\"map\", 3, 0) == null)\n\tset_terrain(\"map\", 1, 0, null)\n\tset_terrain(\"map\", 0, 1, \"wall\")\n\tout = \"\"\n\tfor c in [0, 1, 2, 3] { out += tile(\"map\", c, 0) + \" \" }\n\tprint(out + tile(\"map\", 0, 1))\n}\ndef on_step(dt) {\n\tset_terrain(\"map\", 0, 0, \"lava\")\n}\n";
    let pr = project("autotile", &[("main.jblueprint", &blueprint), ("m.jlb", m)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "wall") && logs.iter().any(|l| l == "TRUE"), "{:?}", logs);
    assert!(logs.iter().any(|l| l == "24 -1 20 5 21"), "{:?}", logs);
    assert!(logs.iter().any(|l| l.contains("no autotile type called \"lava\" (it has wall)")), "{:?}", logs);
}

/// Mouse events: clickable decides, and nothing else. A hidden sprite still gets them; one with
/// clickable off doesn't (even shown).
#[test]
fn clickable_alone_decides_mouse_events() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Hidden", kind: Some(Sprite2D), visible: Some(false), transform: Some((position: (100.0, 100.0, 0.0))), scripts: ["res://card.jlb"], props: {"width": Num(40.0), "height": Num(20.0)}),
        (name: "Off", kind: Some(Sprite2D), transform: Some((position: (100.0, 100.0, 0.0))), scripts: ["res://card.jlb"], props: {"width": Num(40.0), "height": Num(20.0), "clickable": Bool(false)}),
    ]))"#;
    let card = "def on_clicked(b) {\n\tself.clicked = b\n}\n";
    let p = project("clickable", &[("main.jblueprint", blueprint), ("card.jlb", card)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let left: HashSet<String> = ["left".to_string()].into();
    g.frame(1.0 / 60.0, HashSet::new(), [110.0, 105.0], HashSet::new());
    g.frame(1.0 / 60.0, HashSet::new(), [110.0, 105.0], left);
    assert_eq!(prop_of(&g, "Hidden", "clicked"), Some(Variant::Text("left".into())));
    assert_eq!(prop_of(&g, "Off", "clicked"), None);
}

/// A turned tile map's walls turn with it.
#[test]
fn turned_tile_maps_have_turned_walls() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "walls", kind: Some(TileMap2D), transform: Some((rotation: (0.0, 0.0, 90.0))), props: {"tiles": Text("0,0,0"), "tile_width": Num(16.0), "tile_height": Num(16.0)}),
        (name: "slant", kind: Some(TileMap2D), transform: Some((position: (200.0, 0.0, 0.0), rotation: (0.0, 0.0, 45.0))), props: {"tiles": Text("0,0,0"), "tile_width": Num(16.0), "tile_height": Num(16.0)}),
        (name: "a", kind: Some(Collider2D), transform: Some((position: (30.0, 8.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "d", kind: Some(Collider2D), transform: Some((position: (225.0, 5.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "b", kind: Some(Collider2D), transform: Some((position: (-8.0, 30.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "c", kind: Some(Collider2D), transform: Some((position: (8.0, -30.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
    ]))"#;
    let p = "def on_step(dt) {\n\tself.hits = len(colliding())\n}\n";
    let pr = project("turned_tiles", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let hits = |n: &str| match prop_of(&g, n, "hits") { Some(Variant::Num(v)) => v, other => panic!("{:?}", other) };
    // Where the tiles would be unturned: nothing there now.
    assert_eq!(hits("a"), 0.0);
    // Where they are turned (one side or the other, whichever way +90 turns).
    assert_eq!(hits("b") + hits("c"), 1.0);
    // Inside the box around a slanted row, but not on the row itself (either way it turns).
    assert_eq!(hits("d"), 0.0);
}

/// Tiles can sit left of or above a map's origin (an "@col,row" first line), and ramp tiles
/// are solid only below their slant: touching and bodies both go by it.
#[test]
fn tiles_left_of_the_origin_and_ramps() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "map", kind: Some(TileMap2D), props: {"tiles": Text("@-1,0\n0,3"), "ramps_up": Text("3"), "tile_width": Num(64.0), "tile_height": Num(64.0)}),
        (name: "w", kind: Some(Collider2D), transform: Some((position: (-32.0, 32.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "lo", kind: Some(Collider2D), transform: Some((position: (50.0, 50.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "hi", kind: Some(Collider2D), transform: Some((position: (10.0, 10.0, 0.0))), scripts: ["res://p.jlb"], props: {"width": Num(4.0), "height": Num(4.0)}),
        (name: "ball", kind: Some(Body2D), transform: Some((position: (40.0, -200.0, 0.0))), props: {"width": Num(16.0), "height": Num(16.0)}),
    ]))"#;
    let p = "def on_step(dt) {\n\tself.hits = len(colliding())\n}\n";
    let pr = project("ramps", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..240 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let hits = |n: &str| match prop_of(&g, n, "hits") { Some(Variant::Num(v)) => v, other => panic!("{:?}", other) };
    assert_eq!(hits("w"), 1.0, "the tile left of the origin is a wall");
    assert_eq!(hits("lo"), 1.0, "below the slant is solid");
    assert_eq!(hits("hi"), 0.0, "above the slant is open");
    // The box lands on the slant, slides down it and stops against the wall.
    let t = g.tree();
    let b = t.objects[t.find_named("ball").unwrap()].transform.position;
    assert!(b.x > 4.0 && b.x < 20.0 && b.y > 30.0 && b.y < 50.0, "box at {:?}", b);
}

/// Properties changed in the editor while the game runs reach the game and its scripts.
#[test]
fn live_edits_reach_the_running_game() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "a", kind: Some(Object2D), scripts: ["res://p.jlb"], props: {"speed": Num(1.0)}),
    ]))"#;
    let p = "def on_step(dt) {\n\tself.seen = self.speed\n}\n";
    let pr = project("live_edit", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let id = g.tree().find_named("a").unwrap();
    g.live_edit(id, crate::thread::LiveEdit::Prop("speed".into(), Variant::Num(5.0)));
    let mut t = g.tree().objects[id].transform;
    t.position.x = 42.0;
    g.live_edit(id, crate::thread::LiveEdit::Transform(t));
    // A property the object doesn't have isn't made.
    g.live_edit(id, crate::thread::LiveEdit::Prop("nope".into(), Variant::Num(1.0)));
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    assert_eq!(prop_of(&g, "a", "seen"), Some(Variant::Num(5.0)));
    assert_eq!(prop_of(&g, "a", "nope"), None);
    assert_eq!(g.tree().objects[id].transform.position.x, 42.0);
}

/// TOUCHES() gives every finger on the screen.
#[test]
fn touches_give_every_finger() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://p.jlb"]))"#;
    let p = "def on_step(dt) {\n\tt = TOUCHES()\n\tself.n = LEN(t)\n\tIF LEN(t) > 1 { self.second = t[2].x + t[2].id }\n}\n";
    let pr = project("touches", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.step(crate::FrameInput { dt: 1.0 / 60.0, touches: vec![(3, [10.0, 20.0]), (7, [100.0, 5.0])], ..Default::default() });
    assert_eq!(prop_of(&g, "Root", "n"), Some(Variant::Num(2.0)));
    assert_eq!(prop_of(&g, "Root", "second"), Some(Variant::Num(107.0)));
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ..Default::default() });
    assert_eq!(prop_of(&g, "Root", "n"), Some(Variant::Num(0.0)));
}

/// VIEW_SIZE() gives how much of the game the window shows, its resolution when nothing said.
#[test]
fn view_size_is_what_the_window_shows() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://p.jlb"]))"#;
    let p = "def on_step(dt) {\n\tself.w = VIEW_SIZE().w\n\tself.full = DISPLAY(\"width\")\n}\n";
    let pr = project("view_size", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ..Default::default() });
    assert_eq!(prop_of(&g, "Root", "w"), prop_of(&g, "Root", "full"));
    g.step(crate::FrameInput { dt: 1.0 / 60.0, view: [711.0, 320.0], ..Default::default() });
    assert_eq!(prop_of(&g, "Root", "w"), Some(Variant::Num(711.0)));
}

/// Every key reaches scripts: punctuation by character or name (and its on_press_ event), "any",
/// KEYS_PRESSED, the side mouse buttons and the sideways wheel.
#[test]
fn every_key_and_input_reaches_scripts() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://p.jlb"]))"#;
    let p = "self.waits = 0\ndef on_press_period() {\n\tself.waits += 1\n}\ndef on_step(dt) {\n\tself.dot = KEY_PRESSED(\".\")\n\tself.help = KEY_DOWN(\"?\") AND KEY_DOWN(\"question\")\n\tself.any = KEY_DOWN(\"any\")\n\tself.list = LEN(KEYS_PRESSED())\n\tself.back = KEY_DOWN(\"mouse_back\")\n\tself.side = MOUSE_WHEEL_X()\n}\n";
    let pr = project("every_key", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    let keys: HashSet<String> = ["period".to_string(), "question".to_string()].into();
    g.step(crate::FrameInput { dt: 1.0 / 60.0, keys, buttons: ["back".to_string()].into(), wheel_x: 1.5, ..Default::default() });
    for (k, v) in [("dot", Variant::Bool(true)), ("help", Variant::Bool(true)), ("any", Variant::Bool(true)), ("list", Variant::Num(3.0)), ("back", Variant::Bool(true)), ("side", Variant::Num(1.5)), ("waits", Variant::Num(1.0))] {
        assert_eq!(prop_of(&g, "Root", k), Some(v), "{k}");
    }
    g.step(crate::FrameInput { dt: 1.0 / 60.0, ..Default::default() });
    for (k, v) in [("dot", Variant::Bool(false)), ("any", Variant::Bool(false)), ("list", Variant::Num(0.0)), ("side", Variant::Num(0.0)), ("waits", Variant::Num(1.0))] {
        assert_eq!(prop_of(&g, "Root", k), Some(v), "{k}");
    }
}

/// Keys move the UI focus between buttons and press the focused one; FOCUSED() tells which.
#[test]
fn keys_move_the_ui_focus_and_press() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://p.jlb"], children: [
        (name: "Play", kind: Some(Button), transform: Some((position: (100.0, 100.0, 0.0))), props: {"width": Num(120.0), "height": Num(40.0)}),
        (name: "Quit", kind: Some(Button), transform: Some((position: (100.0, 200.0, 0.0))), props: {"width": Num(120.0), "height": Num(40.0)}),
    ]))"#;
    let p = "def on_create() {\n\tFOCUS(\"Play\")\n}\ndef on_step(dt) {\n\tself.at = NAME_OF(FOCUSED())\n}\ndef on_pressed_quit() {\n\tself.quit = TRUE\n}\n";
    let pr = project("ui_focus", &[("main.jblueprint", blueprint), ("p.jlb", p)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    let key = |g: &mut Game, k: &[&str]| g.frame(1.0 / 60.0, k.iter().map(|s| s.to_string()).collect(), [0.0; 2], HashSet::new());
    key(&mut g, &[]);
    assert_eq!(prop_of(&g, "Root", "at"), Some(Variant::Text("Play".into())));
    assert_eq!(g.render_list().ui_focus, g.tree().find_named("Play"));
    key(&mut g, &["down"]);
    key(&mut g, &[]);
    assert_eq!(prop_of(&g, "Root", "at"), Some(Variant::Text("Quit".into())));
    assert_eq!(prop_of(&g, "Root", "quit"), None);
    key(&mut g, &["enter"]);
    assert_eq!(prop_of(&g, "Root", "quit"), Some(Variant::Bool(true)));
    assert!(errors_of(&mut g).is_empty(), "{:?}", errors_of(&mut g));
}

/// One-way platforms (a tile, a body): a body jumps up through them and lands on top; MOVE
/// does the same.
#[test]
fn one_way_platforms_let_things_up_through() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "map", kind: Some(TileMap2D), props: {"tiles": Text("\n\n\n0,0,0,0,0"), "one_way_tiles": Text("0")}),
        (name: "ledge", kind: Some(Body2D), transform: Some((position: (300.0, 96.0, 0.0))), props: {"body": Text("static"), "width": Num(160.0), "height": Num(32.0), "one_way": Bool(true)}),
        (name: "jumper", kind: Some(Body2D), transform: Some((position: (48.0, 200.0, 0.0))), props: {"vy": Num(-700.0)}),
        (name: "walker", kind: Some(Body2D), transform: Some((position: (330.0, 200.0, 0.0))), scripts: ["res://w.jlb"], props: {"body": Text("kinematic")}),
    ]))"#;
    // Up for a while, then down.
    let w = "t = 0\ndef on_step(dt) {\n\tGLOBAL t += dt\n\tIF t < 0.4 { MOVE(NULL, 0, -500 * dt) } ELSE { MOVE(NULL, 0, 300 * dt) }\n}\n";
    let pr = project("one_way", &[("main.jblueprint", blueprint), ("w.jlb", w)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..180 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let errs = errors_of(&mut g);
    assert!(errs.is_empty(), "{:?}", errs);
    let y = |n: &str| { let t = g.tree(); t.objects[t.find_named(n).unwrap()].transform.position.y };
    // Both stand on top (the tiles' top is y 96, the ledge's 80; a body's middle is 16 above).
    assert!((y("jumper") - 80.0).abs() < 3.0, "jumper at {}", y("jumper"));
    assert!((y("walker") - 64.0).abs() < 3.0, "walker at {}", y("walker"));
}

/// A turned body landing on a one-way platform stays on it (the allowed direction is the
/// world's up, whichever of the two rapier puts first; a turned body once fell through).
#[test]
fn turned_bodies_land_on_one_way_platforms() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "turned", kind: Some(Body2D), transform: Some((position: (300.0, 0.0, 0.0), rotation: (0.0, 0.0, 180.0)))),
        (name: "ledge", kind: Some(Body2D), transform: Some((position: (300.0, 96.0, 0.0))), props: {"body": Text("static"), "width": Num(160.0), "height": Num(32.0), "one_way": Bool(true)}),
        (name: "tilted", kind: Some(Body2D), transform: Some((position: (600.0, 0.0, 0.0), rotation: (0.0, 0.0, 90.0)))),
        (name: "ledge2", kind: Some(Body2D), transform: Some((position: (600.0, 96.0, 0.0))), props: {"body": Text("static"), "width": Num(160.0), "height": Num(32.0), "one_way": Bool(true)}),
    ]))"#;
    let pr = project("one_way_turned", &[("main.jblueprint", blueprint)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..120 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let y = |n: &str| { let t = g.tree(); t.objects[t.find_named(n).unwrap()].transform.position.y };
    assert!((y("turned") - 64.0).abs() < 3.0, "turned at {}", y("turned"));
    assert!((y("tilted") - 64.0).abs() < 3.0, "tilted at {}", y("tilted"));
}

/// Joints: a rope holds a body under a point in the world, a hinge keeps a body's point on
/// another body, a spring settles at its length.
#[test]
fn joints_hold_bodies() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "hanging", kind: Some(Body2D), transform: Some((position: (100.0, 300.0, 0.0))), props: {"joint": Text("rope"), "joint_y": Num(-100.0)}),
        (name: "base", kind: Some(Body2D), transform: Some((position: (400.0, 300.0, 0.0))), props: {"body": Text("static"), "width": Num(20.0), "height": Num(20.0)}),
        (name: "arm", kind: Some(Body2D), transform: Some((position: (460.0, 300.0, 0.0))), props: {"width": Num(120.0), "height": Num(10.0), "joint": Text("hinge"), "joint_to": Text("base"), "joint_x": Num(-60.0)}),
        (name: "bob", kind: Some(Body2D), transform: Some((position: (700.0, 300.0, 0.0))), props: {"joint": Text("spring"), "joint_y": Num(-80.0), "joint_damping": Num(4.0)}),
    ]))"#;
    let pr = project("joints", &[("main.jblueprint", blueprint)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..600 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert!(errors_of(&mut g).is_empty());
    let at = |n: &str| { let t = g.tree(); t.objects[t.find_named(n).unwrap()].transform.position };
    // The rope's point is (100, 200): the body hangs at most 100 below it, not fallen away.
    let h = at("hanging");
    assert!((h.truncate() - glam::Vec2::new(100.0, 200.0)).length() < 102.0 && h.y > 250.0, "hanging at {:?}", h);
    // The arm swings down around its left end, which stays at (400, 300).
    let a = at("arm");
    assert!((a.truncate() - glam::Vec2::new(400.0, 300.0)).length() > 50.0 && (a.truncate() - glam::Vec2::new(400.0, 300.0)).length() < 70.0 && a.y > 340.0, "arm at {:?}", a);
    // The spring stretches under the weight but holds it (not fallen away).
    let b = at("bob");
    assert!(b.y > 300.0 && b.y < 600.0, "bob at {:?}", b);
}

/// 3D joints: a rope holds a body under a point, a hinge swings an arm around its end on its
/// own z axis only, a ball joint holds a lamp, a weld keeps a box where it was.
#[test]
fn joints_hold_bodies_in_3d() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object3D), children: [
        (name: "hanging", kind: Some(Body3D), transform: Some((position: (0.0, 3.0, 0.0))), props: {"joint": Text("rope"), "joint_y": Num(1.0)}),
        (name: "base", kind: Some(Body3D), transform: Some((position: (4.0, 3.0, 0.0))), props: {"body": Text("static"), "width": Num(0.2), "height": Num(0.2), "depth": Num(0.2)}),
        (name: "arm", kind: Some(Body3D), transform: Some((position: (5.0, 3.0, 0.0))), props: {"width": Num(2.0), "height": Num(0.1), "depth": Num(0.1), "joint": Text("hinge"), "joint_to": Text("base"), "joint_x": Num(-1.0), "joint_axis": Text("z")}),
        (name: "lamp", kind: Some(Body3D), transform: Some((position: (10.0, 3.0, 0.0))), props: {"shape": Text("sphere"), "vx": Num(2.0), "joint": Text("ball"), "joint_y": Num(1.5)}),
        (name: "shelf", kind: Some(Body3D), transform: Some((position: (-5.0, 3.0, 0.0))), props: {"joint": Text("weld")}),
    ]))"#;
    let pr = project("joints3", &[("main.jblueprint", blueprint)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    for _ in 0..600 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    assert!(errors_of(&mut g).is_empty());
    let at = |n: &str| { let t = g.tree(); t.objects[t.find_named(n).unwrap()].transform.position };
    let h = at("hanging");
    assert!(h.distance(glam::Vec3::new(0.0, 4.0, 0.0)) < 1.02 && h.y < 3.5, "hanging at {h:?}");
    // The arm swings down around (4, 3, 0) and stays in its plane (z 0).
    let a = at("arm");
    assert!((a.distance(glam::Vec3::new(4.0, 3.0, 0.0)) - 1.0).abs() < 0.1 && a.y < 2.3 && a.z.abs() < 0.05, "arm at {a:?}");
    let l = at("lamp");
    assert!((l.distance(glam::Vec3::new(10.0, 4.5, 0.0)) - 1.5).abs() < 0.1, "lamp at {l:?}");
    let w = at("shelf");
    assert!(w.distance(glam::Vec3::new(-5.0, 3.0, 0.0)) < 0.05, "shelf at {w:?}");
}

/// A heavy 2D scene, timed (run with --ignored --nocapture): big tile maps, many sprites with
/// scripts, colliders. Not a pass/fail test: it prints where the time goes.
#[test]
#[ignore]
fn heavy_scene_timing() {
    let row = |n: usize| (0..n).map(|i| ((i * 7) % 5).to_string()).collect::<Vec<_>>().join(",");
    let map = (0..200).map(|_| row(200)).collect::<Vec<_>>().join("\n");
    let mut kids = String::new();
    for m in 0..3 {
        kids += &format!("(name: \"map{}\", kind: Some(TileMap2D), props: {{\"tiles\": Text({:?}), \"tile_width\": Num(16.0), \"tile_height\": Num(16.0), \"tileset\": Res(\"res://t.png\")}}),\n", m, map);
    }
    for i in 0..1500 {
        kids += &format!("(name: \"s{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), scripts: [\"res://s.jlb\"], children: [(name: \"Collider2D\", kind: Some(Collider2D), props: {{\"width\": Num(8.0), \"height\": Num(8.0)}})]),\n", i, (i % 60) * 50, (i / 60) * 50);
    }
    let blueprint = format!("(root: (name: \"Root\", kind: Some(Object2D), children: [{}]))", kids);
    let s = if std::env::var_os("NO_COLLIDING").is_some() { "def on_step(dt) {\n\tx += 1 * dt\n}\n" } else { "def on_step(dt) {\n\tx += 1 * dt\n\tif len(colliding()) > 5 { y += 1 }\n}\n" };
    let pr = project("heavy", &[("main.jblueprint", &blueprint), ("s.jlb", s)]);
    gex_assets::image_load::save_png(&pr.dir.join("t.png"), 80, 16, &vec![200u8; 80 * 16 * 4]).unwrap();
    let t0 = std::time::Instant::now();
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    eprintln!("load: {:?}", t0.elapsed());
    let mut frames = Vec::new();
    let mut lists = Vec::new();
    for _ in 0..60 {
        let t = std::time::Instant::now();
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        frames.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = std::time::Instant::now();
        let l = g.render_list();
        lists.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(l);
    }
    let avg = |v: &[f64]| v[10..].iter().sum::<f64>() / (v.len() - 10) as f64;
    eprintln!("frame (scripts, physics, collisions): {:.2} ms avg, render list: {:.2} ms avg", avg(&frames), avg(&lists));
    eprintln!("errors: {:?}", g.take_logs().into_iter().filter(|l| l.kind == LogKind::Error).map(|l| l.text).take(3).collect::<Vec<_>>());
}

/// COLLIDING keeps areas through one event, but what scripts move in it counts straight away:
/// "mover" steps onto "stay" in its on_step, and "stay" (running after it) sees it there; then
/// "mover" steps away again and asks, and sees nothing.
#[test]
fn colliding_sees_moves_made_in_the_same_event() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "mover", kind: Some(Collider2D), transform: Some((position: (100.0, 0.0, 0.0))), scripts: ["res://m.jlb"], props: {"width": Num(8.0), "height": Num(8.0)}),
        (name: "stay", kind: Some(Collider2D), scripts: ["res://s.jlb"], props: {"width": Num(8.0), "height": Num(8.0)}),
        (name: "far", kind: Some(Collider2D), transform: Some((position: (5000.0, 0.0, 0.0))), scripts: ["res://s.jlb"], props: {"width": Num(8.0), "height": Num(8.0)}),
    ]))"#;
    let m = "def on_step(dt) {\n\tif self.n == 0 {\n\t\tx = 2\n\t} else {\n\t\tx = 300\n\t\tself.after = len(colliding())\n\t}\n\tself.n = 1\n}\n";
    let s = "def on_step(dt) {\n\tLOCAL out = \"\"\n\tfor o in colliding() { out += name_of(o) + \" \" }\n\tprint(name + \" [\" + out + \"]\")\n}\n";
    let pr = project("collide_same_event", &[("main.jblueprint", blueprint), ("m.jlb", m), ("s.jlb", s)]);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "stay [mover ]"), "{:?}", logs);
    assert!(logs.iter().any(|l| l == "far []"), "{:?}", logs);
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    assert_eq!(prop_of(&g, "mover", "after"), Some(Variant::Num(0.0)));
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert!(logs.iter().any(|l| l == "stay []"), "{:?}", logs);
}

/// The Data page's live GLOBAL values while playing: written as scripts write them, shortened,
/// and a big table costs only what shows (it used to be written whole a few times a second).
#[test]
fn live_globals_are_short_and_cheap() {
    let blueprint = r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://s.jlb"]))"#;
    let script = "DEF on_create() {\n    GLOBAL small = [1, 2, name: \"a b\", \"x y\": [TRUE, NULL]]\n    GLOBAL big = []\n    FOR i IN 1 TO 400000 {\n        INSERT(big, [i, i], -1)\n    }\n}\nDEF helper() {\n}\n";
    let p = project("live-globals", &[("main.jblueprint", blueprint), ("s.jlb", script)]);
    let text = p.read_text("res://main.jblueprint").unwrap();
    let tree = gex_core::blueprint::load(&text, &|q: &str| p.read_text(q)).unwrap();
    let mut g = Game::new(p, tree, None);
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let full = |n: &str| jlb::value::repr(&g.it.shared.iter().find(|(k, _)| &***k == n).unwrap().1.borrow());
    let t = std::time::Instant::now();
    let gl = g.globals(300);
    let took = t.elapsed();
    let get = |n: &str| gl.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    assert_eq!(get("small").as_deref(), Some(full("small").as_str()));
    assert_eq!(get("small").as_deref(), Some("[1, 2, name: \"a b\", \"x y\": [TRUE, NULL]]"));
    let big = get("big").unwrap();
    assert_eq!(big.chars().count(), 300);
    assert!(big.ends_with('…'));
    assert!(full("big").starts_with(big.trim_end_matches('…')));
    assert_eq!(get("helper"), None, "functions aren't values to show");
    assert!(took < std::time::Duration::from_millis(20), "took {:?}", took);
}

/// A parent with two child colliders: on_collide_*(other, part) says which child touched
/// (once per child), on_collide_*(other) stays once per object touched, and
/// COLLIDING(child) gives what that one child touches.
#[test]
fn collide_part_names_the_child() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Player", kind: Some(Object2D), scripts: ["res://old.jlb", "res://new.jlb"], children: [
            (name: "Hitbox", kind: Some(Collider2D), props: {"width": Num(32.0), "height": Num(32.0)}),
            (name: "Feet", kind: Some(Collider2D), transform: Some((position: (0.0, 100.0, 0.0))), props: {"width": Num(32.0), "height": Num(32.0)}),
        ]),
        (name: "Enemy", kind: Some(Collider2D), transform: Some((position: (0.0, 50.0, 0.0))), props: {"width": Num(32.0), "height": Num(200.0)}, scripts: ["res://quiet.jlb"]),
        (name: "Spike", kind: Some(Collider2D), transform: Some((position: (0.0, 110.0, 0.0))), props: {"width": Num(8.0), "height": Num(8.0)}, scripts: ["res://quiet.jlb"]),
    ]))"#;
    let old = "DEF on_collide_start(other) { PRINT(\"old \" + NAME_OF(other)) }\nDEF on_collide_end(other) { PRINT(\"old end \" + NAME_OF(other)) }\n";
    let new = "n = 0\nDEF names(list) {\n    LOCAL out = \"\"\n    FOR o IN list { out += NAME_OF(o) + \" \" }\n    RETURN out\n}\n\
DEF on_collide_start(other, part) { PRINT(\"start \" + part + \" \" + NAME_OF(other)) }\n\
DEF on_collide_end(other, part) { PRINT(\"end \" + part + \" \" + NAME_OF(other)) }\n\
DEF on_step(dt) {\n    GLOBAL n += 1\n    IF n == 2 {\n        PRINT(\"hitbox [\" + names(COLLIDING(OBJECT(\"Hitbox\"))) + \"]\")\n        PRINT(\"feet [\" + names(COLLIDING(OBJECT(\"Feet\"))) + \"]\")\n        PRINT(\"all [\" + names(COLLIDING()) + \"]\")\n        DESTROY(OBJECT(\"Hitbox\"))\n    }\n}\n";
    let p = project("collide_part", &[("main.jblueprint", blueprint), ("old.jlb", old), ("new.jlb", new), ("quiet.jlb", "DEF on_collide_start(o) {}\n")]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..5 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    let count = |t: &str| logs.iter().filter(|l| *l == t).count();
    assert_eq!(count("old Enemy"), 1, "one call per object touched: {:?}", logs);
    assert_eq!(count("old Spike"), 1, "{:?}", logs);
    assert_eq!(count("start Hitbox Enemy"), 1, "{:?}", logs);
    assert_eq!(count("start Feet Enemy"), 1, "{:?}", logs);
    assert_eq!(count("start Feet Spike"), 1, "{:?}", logs);
    assert_eq!(count("start Hitbox Spike"), 0, "{:?}", logs);
    assert_eq!(count("hitbox [Enemy ]"), 1, "{:?}", logs);
    assert_eq!(count("feet [Enemy Spike ]"), 1, "{:?}", logs);
    assert_eq!(count("all [Enemy Spike ]"), 1, "COLLIDING() lists each object once: {:?}", logs);
    // The destroyed Hitbox's touch ends by name; Feet still touches, so (other) hears nothing.
    assert_eq!(count("end Hitbox Enemy"), 1, "{:?}", logs);
    assert_eq!(count("end Feet Enemy"), 0, "{:?}", logs);
    assert_eq!(count("old end Enemy"), 0, "{:?}", logs);
}

/// Assets → Sequence: by default a frame runs physics, step, draw, draw GUI, then when_ checks,
/// each in the tree's order; a project can move the stages and put some scripts' objects first.
#[test]
fn frame_sequence_default_and_custom() {
    use gex_core::sequence::Stage;
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Object2D), scripts: ["res://a.jlb"]),
        (name: "B", kind: Some(Object2D), scripts: ["res://b.jlb"]),
    ]))"#;
    let script = |n: &str| format!("DEF on_physics(dt) {{ PRINT(\"{n} physics\") }}\nDEF on_step(dt) {{ PRINT(\"{n} step\") }}\nDEF on_draw() {{ PRINT(\"{n} draw\") }}\nDEF on_draw_gui() {{ PRINT(\"{n} gui\") }}\nDEF when_on() {{ RETURN TRUE }}\nDEF on_on() {{ PRINT(\"{n} when\") }}\n");
    let (a, b) = (script("A"), script("B"));
    let run = |seq: gex_core::sequence::Sequence| {
        let mut p = project("sequence", &[("main.jblueprint", blueprint), ("a.jlb", &a), ("b.jlb", &b)]);
        p.config.sequence = seq;
        let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
        g.frame(0.05, HashSet::new(), [0.0; 2], HashSet::new());
        let mut seen: Vec<String> = Vec::new();
        for l in g.take_logs() {
            if l.kind == LogKind::Print && !seen.contains(&l.text) {
                seen.push(l.text);
            }
        }
        seen.join(", ")
    };
    assert_eq!(run(Default::default()), "A physics, B physics, A step, B step, A draw, B draw, A gui, B gui, A when, B when");
    let custom = gex_core::sequence::Sequence { stages: vec![Stage::Conditions, Stage::DrawGui, Stage::Step], first: vec!["res://b.jlb".into()] };
    assert_eq!(run(custom), "B when, A when, B gui, A gui, B step, A step, B physics, A physics, B draw, A draw");
}

/// Mouse events with the optional part input: a parent hears about its children (without
/// scripts of their own), named; handlers without it are untouched (the shapeless parent hears
/// nothing, as before).
#[test]
fn mouse_part_names_the_child() {
    let blueprint = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Panel", kind: Some(Object2D), scripts: ["res://old.jlb", "res://new.jlb"], children: [
            (name: "Yes", kind: Some(Collider2D), props: {"width": Num(32.0), "height": Num(32.0)}),
            (name: "No", kind: Some(Collider2D), transform: Some((position: (100.0, 0.0, 0.0))), props: {"width": Num(32.0), "height": Num(32.0)}),
            (name: "Own", kind: Some(Collider2D), transform: Some((position: (200.0, 0.0, 0.0))), props: {"width": Num(32.0), "height": Num(32.0)}, scripts: ["res://own.jlb"]),
        ]),
    ]))"#;
    let old = "DEF on_mouse_enter() { PRINT(\"old enter\") }\nDEF on_clicked(b) { PRINT(\"old click\") }\n";
    let new = "DEF on_mouse_enter(part) { PRINT(\"enter \" + part) }\nDEF on_mouse_leave(part) { PRINT(\"leave \" + part) }\nDEF on_clicked(b, part) { PRINT(b + \" \" + part) }\n";
    let own = "DEF on_mouse_enter() { PRINT(\"own enter\") }\n";
    let p = project("mouse_part", &[("main.jblueprint", blueprint), ("old.jlb", old), ("new.jlb", new), ("own.jlb", own)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    let left: HashSet<String> = ["left".to_string()].into();
    for (at, b) in [([-500.0, -500.0], HashSet::new()), ([2.0, 2.0], HashSet::new()), ([2.0, 2.0], left), ([102.0, 2.0], HashSet::new()), ([202.0, 2.0], HashSet::new())] {
        g.frame(1.0 / 60.0, HashSet::new(), at, b);
    }
    let logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    assert_eq!(logs, vec!["enter Yes", "left Yes", "leave Yes", "enter No", "own enter", "leave No"], "{:?}", logs);
}

#[test]
fn collider_shapes_touch_by_their_outline() {
    // Each checker sits inside the shape's box: only the ones on the shape itself touch it.
    let c2 = |name: &str, x: f32, y: f32| format!(r#"(name: "{}", kind: Some(Collider2D), transform: Some((position: ({}, {}, 0.0), origin: (2.0, 2.0, 0.0))), props: {{"width": Num(4.0), "height": Num(4.0)}}, scripts: ["res://quiet.jlb"]),"#, name, x, y);
    let s3 = |name: &str, x: f32, y: f32, z: f32| format!(r#"(name: "{}", kind: Some(Collider3D), transform: Some((position: ({}, {}, {}))), props: {{"shape": Text("sphere"), "radius": Num(0.1)}}, scripts: ["res://quiet.jlb"]),"#, name, x, y, z);
    let blueprint = format!(
        r#"(format: 3, root: (name: "Root", kind: Some(Object2D), children: [
        (name: "Ring", kind: Some(Collider2D), transform: Some((position: (100.0, 100.0, 0.0), origin: (20.0, 20.0, 0.0))), props: {{"shape": Text("circle"), "radius": Num(20.0)}}, scripts: ["res://ring.jlb"]),
        {}{}
        (name: "Ell", kind: Some(Collider2D), transform: Some((position: (300.0, 100.0, 0.0), origin: (0.0, 0.0, 0.0))), props: {{"shape": Text("polygon"), "width": Num(40.0), "height": Num(40.0), "points": Text("0,0 40,0 40,20 20,20 20,40 0,40")}}, scripts: ["res://ell.jlb"]),
        {}{}
        (name: "Pill", kind: Some(Collider2D), transform: Some((position: (500.0, 100.0, 0.0), origin: (10.0, 30.0, 0.0))), props: {{"shape": Text("capsule"), "height": Num(60.0), "radius": Num(10.0)}}, scripts: ["res://pill.jlb"]),
        {}{}
        (name: "Tall", kind: Some(Collider3D), props: {{"shape": Text("capsule"), "height": Num(4.0), "radius": Num(0.5)}}, scripts: ["res://tall.jlb"]),
        {}{}
        (name: "Can", kind: Some(Collider3D), transform: Some((position: (10.0, 0.0, 0.0))), props: {{"shape": Text("cylinder"), "height": Num(2.0), "radius": Num(0.5)}}, scripts: ["res://can.jlb"]),
        {}{}
    ]))"#,
        c2("RingSide", 121.0, 100.0),
        c2("RingCorner", 120.0, 120.0),
        c2("EllArm", 330.0, 110.0),
        c2("EllNotch", 330.0, 130.0),
        c2("PillSide", 511.0, 100.0),
        c2("PillEnd", 510.0, 71.0),
        s3("TallTop", 0.0, 1.9, 0.0),
        s3("TallCorner", 0.45, 1.95, 0.0),
        s3("CanCorner", 10.45, 0.95, 0.0),
        s3("CanOut", 10.45, 0.0, 0.45),
    );
    let rep = |who: &str| format!("DEF on_collide_start(other) {{\n\tPRINT(\"{} \" + NAME_OF(other))\n}}\n", who);
    let ring = rep("Ring") + "DEF on_create() {\n\tPRINT(\"on \" + POINT_ON(\"Ring\", 110, 110) + \" \" + POINT_ON(\"Ring\", 117, 117) + \" \" + POINT_ON(\"Ring\", 100, 100) + \" \" + LEN(COLLIDING()))\n}\n";
    let (ell, pill, tall, can) = (rep("Ell"), rep("Pill"), rep("Tall"), rep("Can"));
    let p = project("shapes", &[("main.jblueprint", &blueprint), ("ring.jlb", &ring), ("ell.jlb", &ell), ("pill.jlb", &pill), ("tall.jlb", &tall), ("can.jlb", &can), ("quiet.jlb", "DEF on_create() {\n}\n")]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let mut logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    logs.sort();
    assert_eq!(logs, ["Can CanCorner", "Ell EllArm", "Pill PillSide", "Ring RingSide", "Tall TallTop", "on TRUE FALSE TRUE 1"], "{:?}", logs);
}

#[test]
fn polygon_colliders_touch_polygons_and_circles() {
    // Triangles whose boxes overlap: A and B meet, C and D (slants facing away) don't, and the
    // Ball sits in E's box but off its slant.
    let poly = |name: &str, x: f32, pts: &str| format!(r#"(name: "{}", kind: Some(Collider2D), transform: Some((position: ({}, 100.0, 0.0), origin: (0.0, 0.0, 0.0))), props: {{"shape": Text("polygon"), "width": Num(40.0), "height": Num(40.0), "points": Text("{}")}}, scripts: ["res://rep.jlb"]),"#, name, x, pts);
    let blueprint = format!(
        r#"(format: 3, root: (name: "Root", kind: Some(Object2D), children: [{}{}{}{}{}
        (name: "Ball", kind: Some(Collider2D), transform: Some((position: (528.0, 128.0, 0.0), origin: (10.0, 10.0, 0.0))), props: {{"shape": Text("circle"), "radius": Num(10.0)}}, scripts: ["res://rep.jlb"]),
        ]))"#,
        poly("A", 100.0, "0,0 40,0 0,40"),
        poly("B", 130.0, "0,0 40,0 40,40"),
        poly("C", 300.0, "0,0 40,40 0,40"),
        poly("D", 335.0, "0,0 40,0 40,40"),
        poly("E", 500.0, "0,0 40,0 0,40"),
    );
    let rep = "DEF on_collide_start(other) {\n\tPRINT(self.name + \" \" + NAME_OF(other))\n}\n";
    let p = project("polys", &[("main.jblueprint", &blueprint), ("rep.jlb", rep)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    for _ in 0..3 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    }
    let mut logs: Vec<String> = g.take_logs().into_iter().map(|l| l.text).collect();
    logs.sort();
    assert_eq!(logs, ["A B", "B A"], "{:?}", logs);
}

// ---- fixed bugs that shouldn't come back ----

/// Runs a small game: `frames` at `fps`, `each` before each frame; gives what it printed (and errors).
fn play(name: &str, files: &[(&str, &str)], fps: f64, frames: usize, mut each: impl FnMut(usize, &mut Game) -> (Vec<&'static str>, Vec<&'static str>)) -> (Game, Vec<String>) {
    let pr = project(name, files);
    let mut g = Game::from_blueprint(pr, "res://main.jblueprint", None).unwrap();
    let mut out = Vec::new();
    for i in 0..frames {
        let (keys, buttons) = each(i, &mut g);
        g.frame(1.0 / fps, keys.into_iter().map(String::from).collect(), [5.0; 2], buttons.into_iter().map(String::from).collect());
        out.extend(g.take_logs().into_iter().map(|l| l.text));
    }
    (g, out)
}

fn blueprint_of(kids: &str) -> String {
    format!("(format: 3, root: (name: \"Root\", kind: Some(Object2D), scripts: [\"res://main.jlb\"], children: [{}]))", kids)
}

fn idle(_: usize, _: &mut Game) -> (Vec<&'static str>, Vec<&'static str>) {
    Default::default()
}

/// MOVE in on_step goes as far at every frame rate, and two in one step add up, in 2D and 3D.
#[test]
fn moves_add_up_at_any_frame_rate() {
    for fps in [30.0, 60.0, 144.0, 240.0] {
        let n = fps as usize;
        let two_d = blueprint_of("(name: \"K\", kind: Some(Body2D), props: {\"body\": Text(\"kinematic\")}, scripts: [\"res://k.jlb\"])");
        let (g, log) = play("moves-2d", &[("main.jblueprint", &two_d), ("main.jlb", ""), ("k.jlb", "DEF on_step(dt) {\n MOVE(NULL, 60 * dt, 0)\n MOVE(NULL, 40 * dt, 50 * dt)\n}")], fps, n, idle);
        let p = g.tree().objects[g.tree().find_path(None, "Root/K").unwrap()].transform.position;
        assert!((p.x - 100.0).abs() < 4.0 && (p.y - 50.0).abs() < 2.0, "{} fps: {} {:?}", fps, p, log);
        let three_d = "(format: 3, root: (name: \"Root\", kind: Some(Object3D), children: [(name: \"K\", kind: Some(Body3D), props: {\"body\": Text(\"kinematic\")}, scripts: [\"res://k.jlb\"])]))";
        let (g, log) = play("moves-3d", &[("main.jblueprint", three_d), ("k.jlb", "DEF on_step(dt) {\n MOVE(NULL, 6 * dt, 0, 0)\n MOVE(NULL, 4 * dt, 0, 0)\n}")], fps, n, idle);
        let p = g.tree().objects[g.tree().find_path(None, "Root/K").unwrap()].transform.position;
        assert!((p.x - 10.0).abs() < 0.4, "{} fps in 3D: {} {:?}", fps, p, log);
    }
}

/// A START task has a thread of its own (except in browsers): the script of something it makes
/// was "TIMER isn't a command .jlb knows" there, and never ran.
#[test]
fn a_task_can_spawn_what_was_never_loaded() {
    let root = r#"(root: (name: "Root", kind: Some(Object2D), scripts: ["res://root.jlb"]))"#;
    let bit = r#"(root: (name: "Bit", kind: Some(TileMap2D), props: {"tiles": Text("0,1")}, scripts: ["res://bit.jlb"]))"#;
    let main = "DEF on_step(dt) { START job() }\nDEF job() {\n SPAWN(\"res://bit.jblueprint\", 1, 2)\n WAIT(0.05)\n SPAWN(\"res://bit.jblueprint\", 3, 4)\n}";
    let b = "DEF on_create() { TIMER(\"die\", 0.05); PRINT(\"made\") }\nDEF on_timer_die() { DESTROY() }";
    let (_, logs) = play("taskspawn", &[("main.jblueprint", root), ("bit.jblueprint", bit), ("root.jlb", main), ("bit.jlb", b)], 60.0, 60, |_, _| (vec![], vec![]));
    assert!(logs.iter().filter(|l| *l == "made").count() > 100 && logs.iter().all(|l| l == "made"), "{:?}", logs.iter().find(|l| *l != "made"));
}

/// Paused: clicks stop for what's paused; START tasks go on for what isn't.
#[test]
fn pausing_holds_clicks_but_not_the_menus_tasks() {
    let bp = blueprint_of("(name: \"S\", kind: Some(Sprite2D), props: {\"width\": Num(100.0), \"height\": Num(100.0)}, scripts: [\"res://s.jlb\"]), (name: \"M\", kind: Some(Object2D), groups: [\"while_paused\"], scripts: [\"res://m.jlb\"]), (name: \"W\", kind: Some(Object2D), scripts: [\"res://w.jlb\"])");
    let task = |w: &str| format!("DEF job() {{\n WAIT(0.1)\n PRINT(\"{} waited\")\n}}\nDEF on_create() {{ START job() }}", w);
    let files = [("main.jblueprint", bp.as_str()), ("main.jlb", "DEF on_create() { PAUSE(TRUE) }"), ("s.jlb", "DEF on_clicked(b) { PRINT(\"clicked\") }"), ("m.jlb", &task("menu")), ("w.jlb", &task("world"))];
    let (_, log) = play("paused-things", &files, 60.0, 40, |i, _| (vec![], if i == 5 { vec!["left"] } else { vec![] }));
    assert_eq!(log, ["menu waited"], "nothing paused ran");
    // Not paused: clicked, and both tasks.
    let mut files = files;
    files[1].1 = "";
    let (_, log) = play("paused-not", &files, 60.0, 40, |i, _| (vec![], if i == 5 { vec!["left"] } else { vec![] }));
    for want in ["clicked", "menu waited", "world waited"] {
        assert!(log.iter().any(|l| l == want), "{} {:?}", want, log);
    }
}

/// ANIMATE every frame leaves a finished animation at its end; a negative speed plays it
/// backwards and ends too.
#[test]
fn finished_animations_stay_finished_and_backwards_ones_end() {
    let bp = |fps: f32| blueprint_of(&format!("(name: \"S\", kind: Some(Sprite2D), props: {{\"animations\": Text(\"die=0-3\"), \"hframes\": Num(4.0), \"animation\": Text(\"die\"), \"anim_loop\": Bool(false), \"anim_fps\": Num({:?})}}, scripts: [\"res://s.jlb\"])", fps));
    let every = "DEF on_step(dt) { ANIMATE(NULL, \"die\") }\nDEF on_animation_end(a) { PRINT(\"end \" + frame) }";
    let (_, log) = play("anim-every-frame", &[("main.jblueprint", &bp(20.0)), ("main.jlb", ""), ("s.jlb", every)], 60.0, 90, idle);
    assert_eq!(log, ["end 3"]);
    let (_, log) = play("anim-backwards", &[("main.jblueprint", &bp(-20.0)), ("main.jlb", ""), ("s.jlb", "DEF on_animation_end(a) { PRINT(\"end \" + frame) }")], 60.0, 90, idle);
    assert_eq!(log, ["end 0"]);
    // Asked again a while later: it plays again.
    let twice = "t = 0\nDEF on_step(dt) {\n GLOBAL t += 1\n IF t == 1 OR t == 40 { ANIMATE(NULL, \"die\") }\n}\nDEF on_animation_end(a) { PRINT(\"end \" + frame) }";
    let (_, log) = play("anim-again", &[("main.jblueprint", &bp(20.0)), ("main.jlb", ""), ("s.jlb", twice)], 60.0, 90, idle);
    assert_eq!(log, ["end 3", "end 3"]);
}

/// RAYCAST finds bodies in on_create already, and stops at colliders only when asked to
/// (one without scripts speaks for its parent).
#[test]
fn rays_before_the_first_step_and_at_colliders() {
    let bp = blueprint_of("(name: \"Area\", kind: Some(Collider2D), transform: Some((position: (100.0, 0.0, 0.0)))), (name: \"Wall\", kind: Some(Body2D), transform: Some((position: (300.0, 0.0, 0.0))), props: {\"body\": Text(\"static\")})");
    let ray = "DEF look(w) {\n h = RAYCAST(0, 0, 1, 0, 1000)\n a = RAYCAST(0, 0, 1, 0, 1000, NULL, NULL, TRUE)\n PRINT(w + NAME_OF(h.object) + \" \" + NAME_OF(a.object))\n}\nDEF on_create() { look(\"create \") }\nn = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n == 5 { look(\"later \") }\n}";
    let (_, log) = play("rays-early", &[("main.jblueprint", &bp), ("main.jlb", ray)], 60.0, 8, idle);
    assert_eq!(log, ["create Wall Root", "later Wall Root"]);
}

/// A 3D area turned 45 degrees is its own box, not the bigger straight one around it.
#[test]
fn turned_3d_areas_are_their_own_size() {
    let bit = |n: &str, x: f32, z: f32| format!("(name: \"{}\", kind: Some(Object3D), transform: Some((position: ({:?}, 0.0, {:?}))), children: [(name: \"C\", kind: Some(Collider3D), props: {{\"width\": Num(0.2), \"height\": Num(0.2), \"depth\": Num(0.2)}})])", n, x, z);
    let bp = blueprint_of(&format!("(name: \"Wall\", kind: Some(Object3D), transform: Some((rotation: (0.0, 45.0, 0.0))), children: [(name: \"C\", kind: Some(Collider3D), props: {{\"width\": Num(10.0), \"height\": Num(1.0), \"depth\": Num(0.2)}})]), {}, {}", bit("Off", 3.0, 3.0), bit("On", 3.0, -3.0)));
    let (_, log) = play("areas-turned", &[("main.jblueprint", &bp), ("main.jlb", "n = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n == 3 { PRINT(LEN(COLLIDING(\"Off\")) + \" \" + LEN(COLLIDING(\"On\"))) }\n}")], 60.0, 5, idle);
    assert_eq!(log, ["0 1"]);
}

/// Reloading while playing: a script that failed to load comes to life once fixed, a new
/// $variable is 0, and scripts that IMPORT the changed one are loaded again.
#[test]
fn reloading_reaches_every_script_it_should() {
    let write = |g: &Game, f: &str, t: &str| gex_core::disk::write(g.st.borrow().project.dir.join(f), t).unwrap();
    let (_, log) = play("reload-broken", &[("main.jblueprint", &blueprint_of("")), ("main.jlb", "hp = nothing_here\nDEF on_step(dt) { }")], 60.0, 20, |i, g| {
        if i == 10 {
            write(g, "main.jlb", "$speed\nDEF on_create() { PRINT(\"made\") }\nn = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n == 3 { PRINT(\"runs \" + $speed) }\n}");
            g.reload_script("res://main.jlb");
        }
        Default::default()
    });
    assert!(log.contains(&"made".to_string()) && log.contains(&"runs 0".to_string()), "{:?}", log);
    let (_, log) = play("reload-import", &[("main.jblueprint", &blueprint_of("")), ("main.jlb", "IMPORT \"res://lib.jlb\"\nn = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n % 8 == 0 { PRINT(n + greet()) }\n}"), ("lib.jlb", "DEF greet() { RETURN \" old\" }")], 60.0, 17, |i, g| {
        if i == 10 {
            write(g, "lib.jlb", "DEF greet() { RETURN \" new\" }");
            g.reload_script("res://lib.jlb");
        }
        Default::default()
    });
    assert!(log.contains(&"8 old".to_string()) && log.contains(&"16 new".to_string()), "{:?}", log);
    let (_, log) = play("reload-dollar", &[("main.jblueprint", &blueprint_of("")), ("main.jlb", "n = 0\nDEF on_step(dt) { }")], 60.0, 12, |i, g| {
        if i == 5 {
            write(g, "main.jlb", "$jump\nn = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n == 3 { PRINT($jump + 1) }\n}");
            g.reload_script("res://main.jlb");
        }
        Default::default()
    });
    assert!(log.contains(&"1".to_string()), "{:?}", log);
}

/// What's drawn into a canvas in on_create is in the first frame, its opacity counts once, and
/// outlines take their options.
#[test]
fn canvases_and_outlines_draw_what_was_asked() {
    let bp = blueprint_of("(name: \"C\", kind: Some(Canvas2D), props: {\"opacity\": Num(0.5)}, scripts: [\"res://c.jlb\"])");
    let main = "DEF on_draw() {\n DRAW_CIRCLE(100, 100, 10, \"red\", FALSE, [scale: 3, alpha: 0.5])\n}";
    let (mut g, log) = play("canvas-create", &[("main.jblueprint", &bp), ("main.jlb", main), ("c.jlb", "DEF on_create() {\n DRAW_RECT(0, 0, 10, 10, \"red\", TRUE, [target: self.id])\n}")], 60.0, 0, idle);
    g.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
    let list = g.render_list();
    assert!(list.canvases.iter().any(|c| !c.sprites.is_empty()), "{:?} {:?}", log, g.take_logs().iter().map(|l| l.text.clone()).collect::<Vec<_>>());
    let c = list.sprites.iter().find(|s| s.texture.starts_with('@')).unwrap();
    assert!((c.color[3] - 0.5).abs() < 1e-6, "{:?}", c.color);
    let l = list.lines_2d.first().unwrap();
    assert!((l.0[0] - 130.0).abs() < 0.1 && (l.2[3] - 0.5).abs() < 1e-6, "{:?}", l);
}

/// neoScript rows change the sheet's own variables, and COLLIDING works as a condition.
#[test]
fn neo_rows_change_their_variables() {
    let neo = "(format: 1, variables: [(\"hp\", \"3\")], events: [(trigger: \"on_step\", conditions: [(kind: Check(command: \"COLLIDING\", args: [\"\"]))], actions: [Set(target: \"hp\", op: \"-=\", value: \"1\"), Call(command: \"PRINT\", args: [\"hp\"])])])";
    let bp = blueprint_of("(name: \"N\", kind: Some(Collider2D), scripts: [\"res://n.neo\"]), (name: \"B\", kind: Some(Collider2D), transform: Some((position: (5.0, 0.0, 0.0))))");
    let (_, log) = play("neo-vars", &[("main.jblueprint", &bp), ("main.jlb", ""), ("n.neo", neo)], 60.0, 3, idle);
    assert_eq!(log[..2], ["2", "1"], "{:?}", log);
}

/// NET_SPAWN before the join is through: everyone gets the object once it is.
#[test]
fn objects_spawned_while_joining_are_shared() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let root = |s: &str| format!("(root: (name: \"Root\", kind: Some(Object2D), scripts: [\"res://{}.jlb\"]))", s);
    let (hb, cb) = (root("host"), root("client"));
    let host = format!("DEF on_create() {{ HOST_GAME({}) }}", port);
    let client = format!("DEF on_create() {{\n JOIN_GAME(\"localhost:{}\")\n NET_SPAWN(\"res://p.jblueprint\", 50, 60)\n}}\nDEF on_connected(id) {{ NET_SPAWN(\"res://p.jblueprint\", 70, 80) }}", port);
    let pr = project("net-early", &[("h.jblueprint", &hb), ("c.jblueprint", &cb), ("host.jlb", &host), ("client.jlb", &client), ("p.jblueprint", "(root: (name: \"P\", kind: Some(Sprite2D), scripts: [\"res://p.jlb\"]))"), ("p.jlb", "DEF on_step(dt) {\n IF IS_MINE() { x += 60 * dt }\n}")]);
    let mut h = Game::from_blueprint(pr.clone(), "res://h.jblueprint", None).unwrap();
    let mut c = Game::from_blueprint(pr, "res://c.jblueprint", None).unwrap();
    h.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    c.st.borrow_mut().blueprint = "res://main.jblueprint".into();
    let ys = |g: &Game| {
        let t = g.tree();
        let mut v: Vec<(i32, bool)> = t.walk().into_iter().filter(|i| t.objects[*i].name.starts_with('P')).map(|i| (t.objects[i].transform.position.y as i32, t.objects[i].transform.position.x > 90.0)).collect();
        v.sort();
        v
    };
    for _ in 0..240 {
        h.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        c.frame(1.0 / 60.0, HashSet::new(), [0.0; 2], HashSet::new());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let errors: Vec<_> = h.take_logs().into_iter().chain(c.take_logs()).map(|l| l.text).collect();
    assert_eq!((ys(&h), ys(&c)), (vec![(60, true), (80, true)], vec![(60, true), (80, true)]), "{:?}", errors);
}

/// Runs a game the way the player and editor do (its own thread, changing blueprints): what it
/// printed, and the last frame's fade.
fn play_through(name: &str, files: &[(&str, &str)], frames: usize, keys: impl Fn(usize) -> Vec<&'static str>) -> (Vec<String>, f32) {
    use crate::thread::{FromGame, GameHandle};
    let p = project(name, files);
    let tree = gex_core::blueprint::load(&p.read_text("res://main.jblueprint").unwrap(), &|q: &str| p.read_text(q)).unwrap();
    let mut h = GameHandle::start(p.clone(), tree, "res://main.jblueprint");
    let (mut out, mut fade) = (Vec::new(), 0.0);
    for i in 0..frames {
        h.request_frame(crate::FrameInput { dt: 1.0 / 60.0, keys: keys(i).into_iter().map(String::from).collect(), ..Default::default() });
        let mut got = false;
        for _ in 0..20_000 {
            for m in h.poll() {
                if let FromGame::Frame { list, logs, .. } = m {
                    out.extend(logs.into_iter().map(|l| l.text));
                    fade = list.fade[3];
                    got = true;
                }
            }
            if got {
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(500));
        }
        assert!(got, "no frame {} came: {:?}", i, out);
    }
    h.stop();
    (out, fade)
}

/// CHANGE_BLUEPRINT: a held key isn't pressed again, VOLUME stays, TIME_SCALE is normal again;
/// it arrives with time stopped; and one that isn't there says so once, with no black screen.
#[test]
fn changing_blueprint_carries_on() {
    let two = "(format: 3, root: (name: \"Two\", kind: Some(Object2D), scripts: [\"res://two.jlb\"]))";
    let bp = blueprint_of("");
    let go = |what: &str| format!("n = 0\nDEF on_step(dt) {{\n GLOBAL n += 1\n IF n == 10 {{ {} }}\n}}\nDEF on_press_space() {{ PRINT(\"one space\") }}", what);
    let in_two = "n = 0\nDEF on_step(dt) {\n GLOBAL n += 1\n IF n == 3 { PRINT(\"two \" + ROUND(VOLUME() * 10) + \" \" + TIME_SCALE()) }\n}\nDEF on_press_space() { PRINT(\"two space\") }";
    let (log, _) = play_through("change-held", &[("main.jblueprint", &bp), ("two.jblueprint", two), ("two.jlb", in_two), ("main.jlb", &go("VOLUME(0.3)\nTIME_SCALE(0.5)\nCHANGE_BLUEPRINT(\"res://two.jblueprint\")"))], 40, |i| if (4..30).contains(&i) || i > 34 { vec!["space"] } else { vec![] });
    assert_eq!(log, ["one space", "two 3 1", "two space"]);
    let (log, fade) = play_through("change-stopped", &[("main.jblueprint", &bp), ("two.jblueprint", two), ("two.jlb", in_two), ("main.jlb", &go("TIME_SCALE(0)\nCHANGE_BLUEPRINT(\"res://two.jblueprint\", 0.1)"))], 60, |_| vec![]);
    assert_eq!((log, fade), (vec!["two 10 1".to_string()], 0.0));
    let (log, fade) = play_through("change-missing", &[("main.jblueprint", &bp), ("main.jlb", &go("CHANGE_BLUEPRINT(\"res://typo.jblueprint\", 0.1)"))], 60, |_| vec![]);
    assert_eq!((log.len(), fade), (1, 0.0), "{:?}", log);
    assert!(log[0].contains("typo"), "{:?}", log);
}

/// SHAKE moves a 3D camera across what it sees, whichever way it looks (not into it).
#[test]
fn shaking_a_3d_camera_goes_across_its_view() {
    let bp = "(format: 3, root: (name: \"Root\", kind: Some(Object3D), scripts: [\"res://main.jlb\"], children: [(name: \"Cam\", kind: Some(Camera3D), transform: Some((position: (3.0, 1.0, 2.0), rotation: (0.0, 90.0, 0.0))))]))";
    let (g, log) = play("shake-3d", &[("main.jblueprint", bp), ("main.jlb", "DEF on_create() { SHAKE(500, 10) }")], 60.0, 5, idle);
    let cam = g.render_list().camera3d.expect("the camera").world;
    let off = cam.w_axis.truncate() - gex_core::glam::Vec3::new(3.0, 1.0, 2.0);
    let ahead = cam.z_axis.truncate().normalize();
    assert!(off.length() > 0.01 && off.dot(ahead).abs() < 1e-3, "{:?} {:?} {:?}", off, ahead, log);
}

/// A destroyed object's script is freed, and so are all of a blueprint's once it's left.
#[test]
fn scripts_are_freed_with_their_objects() {
    let main = r#"(root: (name: "Root", kind: Some(Object2D), children: [
        (name: "A", kind: Some(Object2D), scripts: ["res://a.jlb"]), (name: "B", kind: Some(Object2D), scripts: ["res://a.jlb"]),
    ]))"#;
    let a = "speed = 1\nDEF count() { self.steps += speed }\nDEF on_create() { self.steps = 0 }\nDEF on_step(dt) {\n    count()\n    IF self.steps == 2 & self.name == \"A\" { DESTROY(self.id) }\n}\n";
    let p = project("freed", &[("main.jblueprint", main), ("a.jlb", a)]);
    let mut g = Game::from_blueprint(p.clone(), "res://main.jblueprint", None).unwrap();
    g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    let envs: Vec<_> = g.scripts.values().flatten().map(|s| std::rc::Rc::downgrade(&s.env)).collect();
    let live = || envs.iter().filter(|e| e.strong_count() > 0).count();
    assert_eq!(live(), 2);
    for _ in 0..4 {
        g.frame(1.0 / 60.0, HashSet::new(), [0.0, 0.0], HashSet::new());
    }
    let errors = errors_of(&mut g);
    assert!(errors.is_empty(), "{:#?}", errors);
    assert_eq!(live(), 1, "the destroyed object's");
    let tree = gex_core::blueprint::load(&p.read_text("res://main.jblueprint").unwrap(), &|x: &str| p.read_text(x)).unwrap();
    let mut next = Game::new(p, tree, None);
    next.carry_over(&mut g);
    drop(g);
    assert_eq!(live(), 0, "the left blueprint's");
}

/// GRID_STEPS: the shortest ways round walls, into negative cells, past what's blocked, up to `most`.
#[test]
fn grid_steps_finds_the_way_round() {
    // Row 0: floor from -2 to 2 with a wall at 1; row 1: floor under it; a door at 3,0.
    let r = "DEF on_create() {\n    t = []\n    FOR x IN -2 TO 2 { t[STR(x) + \",0\"] = \"floor\"; t[STR(x) + \",1\"] = \"floor\" }\n    t[\"1,0\"] = \"wall\"\n    t[\"3,0\"] = \"door\"\n    a = GRID_STEPS(t, \"0,0\", \"floor\")\n    self.round = a[\"2,0\"]\n    self.left = a[\"-2,0\"]\n    self.start = a[\"0,0\"]\n    self.none = a[\"3,0\"] === NULL & a[\"1,0\"] === NULL\n    self.door = GRID_STEPS(t, \"0,0\", [\"floor\", \"door\"])[\"3,0\"]\n    b = GRID_STEPS(t, \"0,0\", \"floor\", [\"1,1\": \"barrel\"])\n    self.cut = b[\"2,0\"] === NULL & b[\"1,1\"] === NULL\n    self.near = LEN(KEYS(GRID_STEPS(t, \"0,0\", \"floor\", NULL, 1)))\n}\n";
    let p = project("grid_steps", &[("main.jblueprint", r#"(root: (name: "R", kind: Some(Object2D), scripts: ["res://r.jlb"]))"#), ("r.jlb", r)]);
    let mut g = Game::from_blueprint(p, "res://main.jblueprint", None).unwrap();
    g.frame(0.016, HashSet::new(), [0.0; 2], HashSet::new());
    let errs = errors_of(&mut g);
    assert!(errs.is_empty(), "{:#?}", errs);
    let t = g.tree();
    let root = &t.objects[t.root.unwrap()];
    for (k, want) in [("round", 4.0), ("left", 2.0), ("start", 0.0), ("door", 5.0), ("near", 3.0)] {
        assert_eq!(root.num(k, -1.0), want, "{k}");
    }
    assert_eq!(root.props.get("none"), Some(&Variant::Bool(true)));
    assert_eq!(root.props.get("cut"), Some(&Variant::Bool(true)));
}
