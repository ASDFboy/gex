//! Stress benchmark: extreme scenes run without a window, timed frame by frame.
//!
//!   cargo run --release -p gex-script --example stress                 every scene
//!   cargo run --release -p gex-script --example stress -- sprites      one scene (or several)
//!   cargo run --release -p gex-script --example stress -- write <dir>  writes the scenes as projects
//!                                                                      (open or play them in GEX)
//!
//! Each scene is loaded, run 20 frames to settle, then 100 frames timed (the frame, then the render
//! list the player draws). It prints load time, the average and median frame, and a fingerprint of
//! what the game did (its PRINTs and every object's place), which must not change when only speed
//! changes. FRAMES=n times n frames instead of 100.

use std::collections::HashSet;
use std::fmt::Write as _;

struct Scene {
    name: &'static str,
    about: &'static str,
    files: Vec<(String, String)>,
}

fn bp(children: &[String]) -> String {
    format!("(root: (name: \"Root\", kind: Some(Object2D), children: [\n{}\n]))", children.join(",\n"))
}

fn bp3(children: &[String]) -> String {
    format!("(root: (name: \"Root\", kind: Some(Object3D), children: [\n{}\n]))", children.join(",\n"))
}

fn scenes() -> Vec<Scene> {
    let mut v = Vec::new();

    // 1. Many scripted sprites: per-object script cost (events, self in and out) and drawing.
    {
        let mut k = vec!["(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (1000.0, 1000.0, 0.0))))".to_string()];
        for i in 0..10000 {
            k.push(format!("(name: \"s{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), scripts: [\"res://spin.jlb\"])", i, (i % 100) * 20, (i / 100) * 20));
        }
        let s = "t = 0\nspeed = 30\n\nDEF on_step(dt) {\n\tGLOBAL t = t + dt\n\tself.x += COS(t * 90) * speed * dt\n\tself.y += SIN(t * 90) * speed * dt\n\tself.rotation += 45 * dt\n}\n";
        v.push(Scene { name: "sprites", about: "10,000 sprites, each with a script moving it every frame", files: vec![("main.jblueprint".into(), bp(&k)), ("spin.jlb".into(), s.into())] });
    }

    // 2. One very heavy script: the interpreter itself (loops, maths, tables, text, calls).
    {
        let s = r#"total = 0
n = 0

DEF fib(a) {
	IF a < 2 { RETURN a }
	RETURN fib(a - 1) + fib(a - 2)
}

DEF on_step(dt) {
	LOCAL s = 0
	FOR i IN 1 TO 20000 { s += i * 2 % 7 }
	LOCAL t = []
	FOR i IN 1 TO 3000 { INSERT(t, i * 3, -1) }
	LOCAL u = 0
	FOR w IN t { u += w }
	LOCAL p = [x: 1, y: 2]
	FOR i IN 1 TO 3000 {
		p.x = p.x + p.y
		p.y = p.x % 97
	}
	LOCAL txt = ""
	FOR i IN 1 TO 300 { txt += STR(i) }
	LOCAL j = 0
	WHILE j < 5000 {
		IF j % 3 == 0 { s += 1 } ELIF j % 3 == 1 { s -= 1 } ELSE { s += 2 }
		j += 1
	}
	GLOBAL total = total + s + u + LEN(txt) + fib(15) + p.y
	GLOBAL n = n + 1
	IF n % 50 == 0 { PRINT(total) }
}
"#;
        let k = vec!["(name: \"brain\", kind: Some(Object2D), scripts: [\"res://brain.jlb\"])".to_string()];
        v.push(Scene { name: "script", about: "one script doing ~40,000 loop turns, 3,000 table inserts, text and recursion every frame", files: vec![("main.jblueprint".into(), bp(&k)), ("brain.jlb".into(), s.into())] });
    }

    // 3. Physics: a pile of dynamic boxes, some counting their hits.
    {
        let mut k = vec![
            "(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (640.0, 360.0, 0.0))))".to_string(),
            "(name: \"floor\", kind: Some(Body2D), transform: Some((position: (640.0, 1000.0, 0.0))), props: {\"body\": Text(\"static\"), \"width\": Num(1400.0), \"height\": Num(40.0)})".to_string(),
            "(name: \"wall_l\", kind: Some(Body2D), transform: Some((position: (-40.0, 500.0, 0.0))), props: {\"body\": Text(\"static\"), \"width\": Num(40.0), \"height\": Num(1200.0)})".to_string(),
            "(name: \"wall_r\", kind: Some(Body2D), transform: Some((position: (1320.0, 500.0, 0.0))), props: {\"body\": Text(\"static\"), \"width\": Num(40.0), \"height\": Num(1200.0)})".to_string(),
        ];
        for i in 0..2000 {
            let script = if i % 4 == 0 { ", scripts: [\"res://hit.jlb\"]" } else { "" };
            k.push(format!("(name: \"b{}\", kind: Some(Body2D), transform: Some((position: ({}.0, {}.0, 0.0))){}, props: {{\"width\": Num(12.0), \"height\": Num(12.0)}})", i, 20 + (i % 80) * 15 + (i / 80) % 3, 960 - (i / 80) * 15 - 20, script));
        }
        let s = "hits = 0\n\nDEF on_collide_start(other) {\n\tGLOBAL hits = hits + 1\n}\n";
        v.push(Scene { name: "physics2d", about: "2,000 dynamic 2D bodies falling into a pile, 500 with collision scripts", files: vec![("main.jblueprint".into(), bp(&k)), ("hit.jlb".into(), s.into())] });
    }

    // 4. Colliders asking COLLIDING every frame.
    {
        let mut k = vec!["(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (1000.0, 1000.0, 0.0))))".to_string()];
        for i in 0..5000 {
            k.push(format!("(name: \"c{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), scripts: [\"res://touch.jlb\"], children: [(name: \"Collider2D\", kind: Some(Collider2D), props: {{\"width\": Num(24.0), \"height\": Num(24.0)}})])", i, (i % 100) * 20, (i / 100) * 20));
        }
        let s = "dir = 1\ncount = 0\n\nDEF on_step(dt) {\n\tself.x += dir * 40 * dt\n\tIF LEN(COLLIDING()) > 3 { GLOBAL dir = -dir }\n\tGLOBAL count = count + 1\n}\n";
        v.push(Scene { name: "colliders", about: "5,000 overlapping colliders, each moving and asking COLLIDING every frame", files: vec![("main.jblueprint".into(), bp(&k)), ("touch.jlb".into(), s.into())] });
    }

    // 5. Particles.
    {
        let mut k = vec!["(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (640.0, 360.0, 0.0))))".to_string()];
        for i in 0..300 {
            k.push(format!("(name: \"p{}\", kind: Some(Particles2D), transform: Some((position: ({}.0, {}.0, 0.0))), props: {{\"rate\": Num(200.0), \"lifetime\": Num(2.0), \"gravity\": Num(100.0), \"spin\": Num(90.0)}})", i, (i % 20) * 64, (i / 20) * 48));
        }
        v.push(Scene { name: "particles", about: "300 emitters at 200 a second for 2 s (~120,000 live particles)", files: vec![("main.jblueprint".into(), bp(&k))] });
    }

    // 6. 3D: spinning meshes and falling bodies.
    {
        let mut k = vec![
            "(name: \"Camera3D\", kind: Some(Camera3D), transform: Some((position: (0.0, 30.0, 80.0), rotation: (-20.0, 0.0, 0.0))))".to_string(),
            "(name: \"Light3D\", kind: Some(Light3D), transform: Some((position: (0.0, 50.0, 0.0))))".to_string(),
            "(name: \"ground\", kind: Some(Body3D), transform: Some((position: (0.0, -1.0, 0.0))), props: {\"body\": Text(\"static\"), \"width\": Num(200.0), \"height\": Num(2.0), \"depth\": Num(200.0)})".to_string(),
        ];
        for i in 0..4000 {
            k.push(format!("(name: \"m{}\", kind: Some(Mesh3D), transform: Some((position: ({}.0, {}.0, {}.0))), scripts: [\"res://turn.jlb\"])", i, (i % 40) * 3 - 60, 10 + (i / 1600) * 3, ((i / 40) % 40) * 3 - 60));
        }
        for i in 0..800 {
            k.push(format!("(name: \"d{}\", kind: Some(Body3D), transform: Some((position: ({}.0, {}.0, {}.0))), children: [(name: \"look\", kind: Some(Mesh3D))])", i, (i % 20) * 2 - 20, 5 + (i / 400) * 2, ((i / 20) % 20) * 2 - 20));
        }
        let s = "DEF on_step(dt) {\n\tself.rotation_y += 60 * dt\n\tself.rotation_x += 20 * dt\n}\n";
        v.push(Scene { name: "world3d", about: "4,000 scripted spinning 3D meshes and 800 falling 3D bodies", files: vec![("main.jblueprint".into(), bp3(&k)), ("turn.jlb".into(), s.into())] });
    }

    // 7. Spawning and destroying: bullets.
    {
        let k = vec![
            "(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (640.0, 360.0, 0.0))))".to_string(),
            "(name: \"gun\", kind: Some(Object2D), transform: Some((position: (640.0, 360.0, 0.0))), scripts: [\"res://gun.jlb\"])".to_string(),
        ];
        let gun = "a = 0\n\nDEF on_step(dt) {\n\tFOR i IN 1 TO 200 {\n\t\tGLOBAL a = a + 1.7\n\t\tSPAWN(\"res://bullet.jblueprint\", 640, 360, 0, NULL, [vx: COS(a) * 400, vy: SIN(a) * 400])\n\t}\n}\n";
        let bullet = "vx = 0\nvy = 0\nlife = 0\n\nDEF on_step(dt) {\n\tself.x += vx * dt\n\tself.y += vy * dt\n\tGLOBAL life = life + dt\n\tIF life > 1 { DESTROY() }\n}\n";
        let b = "(root: (name: \"bullet\", kind: Some(Sprite2D), scripts: [\"res://bullet.jlb\"], props: {\"width\": Num(4.0), \"height\": Num(4.0)}))";
        v.push(Scene {
            name: "spawn",
            about: "200 bullets spawned and 200 destroyed every frame (~12,000 alive), each scripted",
            files: vec![("main.jblueprint".into(), bp(&k)), ("bullet.jblueprint".into(), b.into()), ("gun.jlb".into(), gun.into()), ("bullet.jlb".into(), bullet.into())],
        });
    }

    // 8. A huge still world: tree, transforms and the render list with no scripts at all.
    {
        let mut k = vec!["(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (2000.0, 2000.0, 0.0))), scripts: [\"res://pan.jlb\"])".to_string()];
        for g in 0..500 {
            let mut kids = Vec::new();
            for i in 0..100 {
                kids.push(format!("(name: \"t{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), props: {{\"width\": Num(6.0), \"height\": Num(6.0)}})", i, (i % 10) * 8, (i / 10) * 8));
            }
            k.push(format!("(name: \"g{}\", kind: Some(Object2D), transform: Some((position: ({}.0, {}.0, 0.0))), children: [{}])", g, (g % 25) * 160, (g / 25) * 160, kids.join(",")));
        }
        let s = "DEF on_step(dt) {\n\tself.x += 50 * dt\n}\n";
        v.push(Scene { name: "still", about: "50,000 sprites in 500 groups, no scripts, a camera panning", files: vec![("main.jblueprint".into(), bp(&k)), ("pan.jlb".into(), s.into())] });
    }

    // 9. Timers, tweens and events between objects.
    {
        let mut k = vec!["(name: \"Camera2D\", kind: Some(Camera2D), transform: Some((position: (1000.0, 1000.0, 0.0))))".to_string()];
        for i in 0..4000 {
            k.push(format!("(name: \"e{}\", kind: Some(Sprite2D), transform: Some((position: ({}.0, {}.0, 0.0))), scripts: [\"res://busy.jlb\"])", i, (i % 80) * 25, (i / 80) * 25));
        }
        let s = "pings = 0\n\nDEF on_create() {\n\tTIMER(\"tick\", 0.05, TRUE)\n}\n\nDEF on_timer_tick() {\n\tTWEEN(self.id, \"rotation\", self.rotation + 30, 0.2, \"in_out\")\n\tIF self.x < 50 { EMIT(\"ping\", 1) }\n}\n\nDEF on_ping(v) {\n\tGLOBAL pings = pings + v\n}\n";
        v.push(Scene { name: "events", about: "4,000 objects with repeating timers, tweens and EMIT to everyone", files: vec![("main.jblueprint".into(), bp(&k)), ("busy.jlb".into(), s.into())] });
    }
    v
}

fn write(dir: &std::path::Path, s: &Scene) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for (p, text) in &s.files {
        std::fs::write(dir.join(p), text).unwrap();
    }
    std::fs::write(
        dir.join("project.jproj"),
        format!("(\n    name: \"Stress {}\",\n    main_blueprint: \"res://main.jblueprint\",\n    window_size: (1280, 720),\n    mounts: [],\n)\n", s.name),
    )
    .unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = scenes();
    if args.first().map(|s| s.as_str()) == Some("write") {
        let out = std::path::PathBuf::from(args.get(1).expect("write <dir>"));
        for s in &all {
            write(&out.join(s.name), s);
        }
        println!("wrote {} projects to {}", all.len(), out.display());
        return;
    }
    let frames: usize = std::env::var("FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(100);
    println!("{:<10} {:>9} {:>10} {:>10} {:>10} {:>9}  {:<16} {:<16} {:<16} {}", "scene", "load ms", "frame avg", "frame med", "list avg", "objects", "fingerprint", "look", "look (any order)", "");
    for s in all.iter().filter(|s| args.is_empty() || args.iter().any(|a| a == s.name)) {
        let dir = std::env::temp_dir().join(format!("gex-stress-{}-{}", s.name, std::process::id()));
        write(&dir, s);
        let project = gex_core::project::Project::open(&dir).expect("project");
        let t0 = std::time::Instant::now();
        let mut g = gex_script::world::Game::from_blueprint(project, "res://main.jblueprint", None).expect("blueprint");
        g.frame(1.0 / 60.0, HashSet::new(), [640.0, 360.0], HashSet::new());
        let load = t0.elapsed().as_secs_f64() * 1000.0;
        let mut logs = String::new();
        let take = |g: &mut gex_script::world::Game, logs: &mut String| {
            for l in g.take_logs() {
                let _ = writeln!(logs, "{:?} {}", l.kind, l.text);
            }
        };
        for _ in 0..19 {
            g.frame(1.0 / 60.0, HashSet::new(), [640.0, 360.0], HashSet::new());
            std::hint::black_box(g.render_list());
            take(&mut g, &mut logs);
        }
        let (mut fr, mut li) = (Vec::new(), Vec::new());
        for _ in 0..frames {
            let t = std::time::Instant::now();
            g.frame(1.0 / 60.0, HashSet::new(), [640.0, 360.0], HashSet::new());
            fr.push(t.elapsed().as_secs_f64() * 1000.0);
            let t = std::time::Instant::now();
            std::hint::black_box(g.render_list());
            li.push(t.elapsed().as_secs_f64() * 1000.0);
            take(&mut g, &mut logs);
        }
        // What the game did: its logs and where everything ended up (to 0.01), and what the
        // last frame draws (all of the render list).
        let mut h = Fnv(0xcbf29ce484222325);
        h.add(logs.as_bytes());
        // (Also in any order: particles' emitters come in no fixed order, before and after.)
        let list = format!("{:#?}", g.render_list());
        let mut look = Fnv(0xcbf29ce484222325);
        look.add(list.as_bytes());
        let mut lines: Vec<&str> = list.lines().collect();
        lines.sort_unstable();
        let mut look_set = Fnv(0xcbf29ce484222325);
        for l in lines {
            look_set.add(l.as_bytes());
        }
        let objects;
        {
            let tree = g.tree();
            let ids = tree.walk();
            objects = ids.len();
            for id in ids {
                let n = &tree.objects[id];
                let t = &n.transform;
                h.add(n.name.as_bytes());
                for f in [t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y, t.rotation.z] {
                    h.add(&((f * 100.0).round() as i64).to_le_bytes());
                }
            }
        }
        let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let med = |v: &[f64]| {
            let mut v = v.to_vec();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        let errors = logs.lines().filter(|l| l.starts_with("Error")).count();
        println!(
            "{:<10} {:>9.1} {:>10.3} {:>10.3} {:>10.3} {:>9}  {:016x} {:016x} {:016x}{}",
            s.name,
            load,
            avg(&fr),
            med(&fr),
            avg(&li),
            objects,
            h.0,
            look.0,
            look_set.0,
            if errors > 0 { format!("  {} errors, first: {}", errors, logs.lines().find(|l| l.starts_with("Error")).unwrap_or("")) } else { String::new() }
        );
        if std::env::var_os("STRESS_ABOUT").is_some() {
            println!("           {}", s.about);
        }
        drop(g);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

struct Fnv(u64);
impl Fnv {
    fn add(&mut self, b: &[u8]) {
        for x in b {
            self.0 ^= *x as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
}
