use std::collections::HashMap;

use crate::object::{Object, ObjectKind};
use crate::blueprint;
use crate::tree::BlueprintTree;
use crate::variant::Variant;

fn files() -> HashMap<&'static str, String> {
    let mut f = HashMap::new();
    f.insert(
        "res://enemy.jblueprint",
        r#"(format: 1, root: (name: "Enemy", kind: Some(Sprite2D), props: {"color": Color((1.0, 0.0, 0.0, 1.0))},
            scripts: ["res://enemy.jlb"], groups: ["enemies"],
            children: [(name: "Hitbox", kind: Some(Collider2D))]))"#
            .to_string(),
    );
    f.insert(
        "res://goblin.jblueprint",
        r#"(root: (name: "Goblin", instance: Some("res://enemy.jblueprint"), props: {"width": Num(16.0)}, scripts: ["res://goblin.jlb"]))"#.to_string(),
    );
    f.insert("res://loop.jblueprint", r#"(root: (name: "L", instance: Some("res://loop.jblueprint")))"#.to_string());
    f
}

#[test]
fn tree_basics() {
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("Root", ObjectKind::Object2D));
    let a = t.add(Some(root), Object::new("A", ObjectKind::Sprite2D));
    let a2 = t.add(Some(root), Object::new("A", ObjectKind::Sprite2D));
    assert_eq!(t.objects[a2].name, "A2", "sibling names stay unique");
    let b = t.add(Some(a), Object::new("B", ObjectKind::Object2D));
    assert_eq!(t.path_of(b), "Root/A/B");
    assert_eq!(t.find_path(None, "Root/A/B"), Some(b));
    assert_eq!(t.find_path(None, "/A/B"), Some(b));
    assert_eq!(t.find_path(Some(b), "../../A2"), Some(a2));
    assert!(!t.reparent(a, b, None), "can't move an object into itself");
    assert!(t.reparent(b, a2, None));
    assert_eq!(t.path_of(b), "Root/A2/B");
    t.objects[root].transform.position = glam::Vec3::new(10.0, 0.0, 0.0);
    t.objects[a2].transform.position = glam::Vec3::new(5.0, 2.0, 0.0);
    assert_eq!(t.global_matrix(b).w_axis.truncate(), glam::Vec3::new(15.0, 2.0, 0.0));
    assert_eq!(t.remove(a2).len(), 2);
    assert_eq!(t.walk(), vec![root, a]);
}

#[test]
fn instancing_inheritance_and_round_trip() {
    let f = files();
    let read = |p: &str| f.get(p).cloned().ok_or_else(|| "missing".to_string());
    let text = r#"(root: (name: "Level", kind: Some(Object2D), children: [
        (name: "G1", instance: Some("res://goblin.jblueprint"), transform: Some((position: (100.0, 50.0, 0.0)))),
        (name: "Plain", kind: Some(Sprite2D)),
    ]))"#;
    let tree = blueprint::load(text, &read).unwrap();
    let g = tree.find_path(None, "Level/G1").unwrap();
    let gn = &tree.objects[g];
    assert_eq!(gn.instance_of.as_deref(), Some("res://goblin.jblueprint"));
    // Inherited from enemy.jblueprint through goblin.jblueprint, with goblin's overrides.
    assert_eq!(gn.props["color"], Variant::Color([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(gn.props["width"], Variant::Num(16.0));
    assert_eq!(gn.scripts, vec!["res://enemy.jlb", "res://goblin.jlb"]);
    assert_eq!(gn.groups, vec!["enemies"]);
    let hit = tree.find_path(Some(g), "Hitbox").unwrap();
    assert!(tree.objects[hit].from_instance);
    assert_eq!(tree.in_group("enemies"), vec![g]);

    // Saving writes the instance by reference, with only the overrides.
    let saved = blueprint::save(&tree, &read).unwrap();
    assert!(saved.contains("goblin.jblueprint") && !saved.contains("Hitbox") && !saved.contains("enemy.jlb"), "{}", saved);
    let again = blueprint::load(&saved, &read).unwrap();
    assert_eq!(blueprint::save(&again, &read).unwrap(), saved, "save/load/save is stable");
    let g2 = again.find_path(None, "Level/G1").unwrap();
    assert_eq!(again.objects[g2].transform.position.x, 100.0);
}

#[test]
fn instance_cycles_are_errors() {
    let f = files();
    let read = |p: &str| f.get(p).cloned().ok_or_else(|| "missing".to_string());
    let e = blueprint::load(r#"(root: (instance: Some("res://loop.jblueprint")))"#, &read).err().unwrap();
    assert!(e.0.contains("containing itself"), "{}", e);
}

#[test]
fn render_extraction() {
    let mut t = BlueprintTree::new();
    let r = t.add(None, Object::new("R", ObjectKind::Object));
    let mut s = Object::new("S", ObjectKind::Sprite2D);
    s.props.insert("layer".into(), Variant::Num(2.0));
    t.add(Some(r), s);
    t.add(Some(r), Object::new("Under", ObjectKind::Sprite2D));
    let mut hidden = Object::new("H", ObjectKind::Mesh3D);
    hidden.visible = false;
    t.add(Some(r), hidden);
    t.add(Some(r), Object::new("Cam", ObjectKind::Camera3D));
    let l = crate::render::extract(&t);
    assert_eq!(l.sprites.len(), 2);
    assert_eq!(t.objects[l.sprites[0].object].name, "Under", "sorted by layer");
    assert!(l.meshes.is_empty());
    assert!(l.camera3d.is_some());
}

#[test]
fn editing_inside_an_instance_is_saved_as_overrides() {
    let f = files();
    let read = |p: &str| f.get(p).cloned().ok_or_else(|| "missing".to_string());
    let text = r#"(root: (name: "Level", kind: Some(Object2D), children: [(name: "E", instance: Some("res://enemy.jblueprint"))]))"#;
    let mut tree = blueprint::load(text, &read).unwrap();
    let hit = tree.find_path(None, "Level/E/Hitbox").unwrap();
    tree.objects[hit].props.insert("width".into(), Variant::Num(99.0));
    tree.objects[hit].transform.position.x = 5.0;
    tree.add(Some(hit), Object::new("Spark", ObjectKind::Sprite2D));
    let saved = blueprint::save(&tree, &read).unwrap();
    assert!(saved.contains("overrides") && saved.contains("Spark"), "{}", saved);
    let again = blueprint::load(&saved, &read).unwrap();
    let hit2 = again.find_path(None, "Level/E/Hitbox").unwrap();
    assert_eq!(again.objects[hit2].props["width"], Variant::Num(99.0));
    assert_eq!(again.objects[hit2].transform.position.x, 5.0);
    let spark = again.find_path(None, "Level/E/Hitbox/Spark").unwrap();
    assert!(!again.objects[spark].from_instance);
    assert_eq!(blueprint::save(&again, &read).unwrap(), saved);
}

/// The one-pass Sprite2D reading gives what reading each property by itself gives.
#[test]
fn sprites_read_in_one_pass() {
    use crate::render::{extract, pivot_of, Region, Sprite};
    let mut tree = BlueprintTree::new();
    let root = tree.add(None, Object::new("R", ObjectKind::Object2D));
    let mut a = Object::new("A", ObjectKind::Sprite2D);
    for (k, v) in [
        ("width", Variant::Num(40.0)),
        ("height", Variant::Num(20.0)),
        ("color", Variant::Color([0.5, 0.25, 1.0, 0.8])),
        ("texture", Variant::Res("res://a.png".into())),
        ("layer", Variant::Num(3.0)),
        ("hframes", Variant::Num(4.0)),
        ("frame", Variant::Num(2.0)),
        ("flip_h", Variant::Bool(true)),
        ("hue", Variant::Num(90.0)),
        ("saturation", Variant::Num(0.5)),
        ("invert", Variant::Bool(true)),
        ("value_2", Variant::Num(7.0)),
        ("opacity", Variant::Num(0.5)),
        ("shader", Variant::Res("res://s.wgsl".into())),
    ] {
        a.props.insert(k.to_string(), v);
    }
    let mut parent = Object::new("P", ObjectKind::Object2D);
    parent.props.insert("modulate".into(), Variant::Color([1.0, 0.5, 1.0, 1.0]));
    let p = tree.add(Some(root), parent);
    let id = tree.add(Some(p), a);
    let list = extract(&tree);
    let s = &list.sprites[0];
    let n = &tree.objects[id];
    assert_eq!(s.size, glam::Vec2::new(40.0, 20.0));
    assert_eq!(s.pivot, pivot_of(n));
    assert_eq!(s.color, crate::render::tinted(&tree, id, n.color("color")));
    assert_eq!(s.texture, "res://a.png");
    assert_eq!(s.layer, 3.0);
    assert_eq!(s.region, Region::Frame { h: 4, v: 1, frame: 2 });
    assert_eq!(s.flip, [true, false]);
    assert_eq!(s.effects, Sprite::effects_of(n));
    assert_eq!(s.values, Sprite::values_of(n));
    assert_eq!(s.shader, "res://s.wgsl");
}

#[test]
fn write_if_changed_leaves_the_same_contents_alone() {
    use crate::project::write_if_changed;
    let dir = std::env::temp_dir().join(format!("gex-wic-{}", crate::disk::pid()));
    let _ = crate::disk::remove_dir_all(&dir);
    let f = dir.join("sub/a.txt");
    assert!(write_if_changed(&f, b"one").unwrap(), "new file (and its folder) made");
    let m = crate::disk::metadata(&f).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(!write_if_changed(&f, b"one").unwrap());
    assert_eq!(crate::disk::metadata(&f).unwrap().modified().unwrap(), m, "not touched");
    assert!(write_if_changed(&f, b"two").unwrap());
    assert_eq!(crate::disk::read(&f).unwrap(), b"two");
    assert_eq!(crate::disk::read_dir(dir.join("sub")).unwrap().count(), 1, "no .part file left behind");
    let _ = crate::disk::remove_dir_all(&dir);
}

#[test]
fn label_boxes_skip_tags_and_wrap() {
    use crate::render::label_box;
    let plain = label_box("hello", 20.0, 0.0);
    assert_eq!(label_box("[color=#ff0000]hello[/color]", 20.0, 0.0), plain);
    assert_eq!(label_box("a [x] c", 10.0, 0.0).x, 7.0 * 5.5, "brackets that aren't tags take room");
    let wrapped = label_box(&"word ".repeat(20), 10.0, 100.0);
    assert_eq!(wrapped.x, 100.0);
    assert!(wrapped.y > 10.0 * 1.2 * 4.0);
}

#[test]
fn mounts_stay_on_each_computer() {
    use crate::project::*;
    let dir = std::env::temp_dir().join(format!("gex-mounts-{}", crate::disk::pid()));
    let _ = crate::disk::remove_dir_all(&dir);
    crate::disk::create_dir_all(dir.join("art")).unwrap();
    let mut p = Project { dir: dir.clone(), config: ProjectConfig::default() };
    p.save().unwrap();
    // From an older GEX: mounts in the project file, one of them another computer's folder.
    let mut old = p.config.clone();
    old.mounts = vec![
        MountConfig { scheme: "art".into(), kind: MountKind::Folder(dir.join("art")) },
        MountConfig { scheme: "far".into(), kind: MountKind::Folder(dir.join("elsewhere")) },
    ];
    crate::disk::write(dir.join(PROJECT_FILE), ron::to_string(&old).unwrap()).unwrap();
    p = Project::open(&dir).unwrap();
    assert_eq!(p.config.mounts.iter().map(|m| m.scheme.as_str()).collect::<Vec<_>>(), vec!["art"], "only what's on this computer");
    p.save().unwrap();
    let shared: ProjectConfig = ron::from_str(&crate::disk::read_to_string(dir.join(PROJECT_FILE)).unwrap()).unwrap();
    assert!(shared.mounts.is_empty(), "the shared file no longer names them");
    assert_eq!(Project::open(&dir).unwrap().config.mounts.len(), 1, "kept for this computer");
    let _ = crate::disk::remove_dir_all(&dir);
}

#[test]
fn z_alone_orders_2d_drawing() {
    // A tile map at z 0 and a sprite at z -3 beside it in a group at z 2: the sprite is under the
    // tile map, whatever kinds they are, and a parent's scale doesn't stretch its children's z.
    let text = r#"(root: (name: "R", kind: Some(Object2D), children: [
        (name: "Map", kind: Some(TileMap2D), props: {"tileset": Res("res://t.png"), "tiles": Text("0")}),
        (name: "G", kind: Some(Object2D), transform: Some((position: (0.0, 0.0, 2.0), scale: (3.0, 3.0, 3.0))), children: [
            (name: "Under", kind: Some(Sprite2D), transform: Some((position: (0.0, 0.0, -5.0)))),
            (name: "Over", kind: Some(Label2D), transform: Some((position: (0.0, 0.0, -1.0)))),
        ]),
        (name: "Empty", kind: Some(TileMap2D), props: {"tiles": Text("0,0")}),
    ]))"#;
    let t = blueprint::load(text, &|_: &str| Err("none".to_string())).unwrap();
    let l = crate::render::extract(&t);
    let names: Vec<&str> = l.sprites.iter().map(|s| t.objects[s.object].name.as_str()).collect();
    assert_eq!(names, ["Under", "Map"], "z -3 under z 0; a tile map with no tileset draws nothing");
    assert_eq!(l.sprites[0].layer, -3.0);
    assert_eq!(l.labels[0].layer, 1.0, "the label's z: 2 - 1");
    let id = |n: &str| t.find_path(None, n).unwrap();
    assert_eq!(crate::render::draw_order(&t, id("G/Under")), -3.0);
    assert_eq!(crate::render::draw_order(&t, id("Map")), 0.0);
}

/// The origin is a point of the object's own picture or box (pixels from its top-left corner)
/// that sits at its position: it turns and scales around it, and its children are placed from
/// it. Blueprints keep it (and leave it out when it's what a new object starts with).
#[test]
fn origin_is_the_point_at_the_position() {
    use crate::{BlueprintTree, Object, ObjectKind};
    use glam::{Vec2, Vec3};
    let none = |_: &str| Err("none".to_string());
    // Jeffrey's example: a parent at 0, 0 (origin 0, 0) and a 10 × 10 sprite at 0, 0 with
    // origin 5, 5 under it: the sprite's middle is on the parent's origin.
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("R", ObjectKind::Object2D));
    let mut p = Object::new("P", ObjectKind::Object2D);
    p.transform.position = Vec3::new(100.0, 50.0, 0.0);
    let pid = t.add(Some(root), p);
    let mut s = Object::new("S", ObjectKind::Sprite2D);
    s.props.insert("width".into(), Variant::Num(10.0));
    s.props.insert("height".into(), Variant::Num(10.0));
    s.transform.origin = Vec3::new(5.0, 5.0, 0.0);
    let sid = t.add(Some(pid), s);
    let corners = |t: &BlueprintTree, id| {
        let m = t.content_matrix(id);
        (m.transform_point3(Vec3::ZERO).truncate(), m.transform_point3(Vec3::new(10.0, 10.0, 0.0)).truncate())
    };
    assert_eq!(corners(&t, sid), (Vec2::new(95.0, 45.0), Vec2::new(105.0, 55.0)), "centered on the parent's origin point");
    assert_eq!(t.pivot(sid), Vec3::new(100.0, 50.0, 0.0), "handles on the origin");
    // The drawing goes where the content matrix says.
    let list = crate::render::extract(&t);
    let drawn = list.sprites.iter().find(|x| x.object == sid).unwrap();
    assert_eq!((drawn.model.w_axis.truncate().truncate(), drawn.pivot), (Vec2::new(95.0, 45.0), Vec2::ZERO));
    // A parent's origin doesn't move its children: they're placed from its origin point.
    t.objects[pid].transform.origin = Vec3::new(5.0, 5.0, 0.0);
    assert_eq!(corners(&t, sid).0, Vec2::new(95.0, 45.0));
    // Turned 90° and scaled 2×: around the origin, which stays put.
    t.objects[sid].transform.rotation.z = 90.0;
    t.objects[sid].transform.scale = Vec3::new(2.0, 2.0, 1.0);
    let mid = t.content_matrix(sid).transform_point3(Vec3::new(5.0, 5.0, 0.0));
    assert!((mid - Vec3::new(100.0, 50.0, 0.0)).length() < 1e-4, "{:?}", mid);
    // Resizing keeps the origin's place: the middle stays the middle.
    let n = &mut t.objects[sid];
    n.keep_origin_on_resize("width", 30.0);
    n.props.insert("width".into(), Variant::Num(30.0));
    assert_eq!(n.transform.origin, Vec3::new(15.0, 5.0, 0.0));
    // New sprites and 2D shapes start centered (32 × 32, origin 16, 16).
    assert_eq!(Object::new("N", ObjectKind::Sprite2D).transform.origin, Vec3::new(16.0, 16.0, 0.0));
    assert_eq!(Object::new("N", ObjectKind::Collider2D).transform.origin, Vec3::new(16.0, 16.0, 0.0));
    assert_eq!(Object::new("N", ObjectKind::Object2D).transform.origin, Vec3::ZERO);
    // Saved and loaded: the same; a new sprite's origin isn't written.
    let fresh = t.add(Some(root), Object::new("Fresh", ObjectKind::Sprite2D));
    let text = crate::blueprint::save(&t, &none).unwrap();
    assert!(text.contains("format: 3"), "{}", text);
    let back = crate::blueprint::load(&text, &none).unwrap();
    let b = back.find_path(None, "R/P/S").unwrap();
    assert_eq!(back.objects[b].transform, t.objects[sid].transform);
    assert_eq!(back.objects[back.find_path(None, "R/Fresh").unwrap()].transform.origin, t.objects[fresh].transform.origin);
    let fresh_text = text.split("\"Fresh\"").nth(1).unwrap().split(')').next().unwrap();
    assert!(!fresh_text.contains("transform"), "{}", fresh_text);
}

/// Blueprints from before the origin replaced Centered and the pivots load with nothing moved.
#[test]
fn old_blueprints_keep_their_places() {
    use glam::{Vec2, Vec3};
    let old = r#"(format: 1, root: (name: "R", kind: Some(Object2D), children: [
        (name: "Centered", kind: Some(Sprite2D), transform: Some((position: (100.0, 50.0, 0.0))), props: {"width": Num(40.0), "height": Num(20.0)}),
        (name: "Corner", kind: Some(Sprite2D), transform: Some((position: (10.0, 10.0, 0.0))), props: {"centered": Bool(false)}),
        (name: "Pivot", kind: Some(Sprite2D), props: {"pivot_x": Num(0.5), "pivot_y": Num(1.0)}),
        (name: "Wall", kind: Some(Collider2D), transform: Some((position: (200.0, 0.0, 0.0))), props: {"width": Num(20.0), "height": Num(60.0)}),
        (name: "Ball", kind: Some(Body2D), props: {"shape": Text("circle"), "radius": Num(8.0)}),
        (name: "Canvas", kind: Some(Canvas2D), props: {"pivot_x": Num(0.5)}),
    ]))"#;
    let none = |_: &str| Err("none".to_string());
    let t = crate::blueprint::load(old, &none).unwrap();
    let get = |n: &str| t.find_path(None, &format!("R/{}", n)).unwrap();
    let o = |n: &str| t.objects[get(n)].transform.origin.truncate();
    assert_eq!(o("Centered"), Vec2::new(20.0, 10.0));
    assert_eq!(t.content_matrix(get("Centered")).w_axis.truncate().truncate(), Vec2::new(80.0, 40.0), "top-left where it was");
    assert_eq!(o("Corner"), Vec2::ZERO, "not centered: its corner at its position");
    assert_eq!(o("Pivot"), Vec2::new(16.0, 32.0), "pivot 0.5, 1 of 32 × 32: bottom middle");
    assert_eq!(o("Wall"), Vec2::new(10.0, 30.0));
    assert_eq!(t.shape_matrix(get("Wall")).w_axis.truncate(), Vec3::new(200.0, 0.0, 0.0), "the shape's middle where it was");
    assert_eq!(o("Ball"), Vec2::new(8.0, 8.0));
    assert_eq!(o("Canvas"), Vec2::new(128.0, 0.0));
    for n in ["Centered", "Corner", "Pivot"] {
        let p = &t.objects[get(n)].props;
        assert!(!p.contains_key("centered") && !p.contains_key("pivot_x"), "{}: {:?}", n, p.keys());
    }
    // A sprite whose picture has sprite settings was placed by the picture's origin.
    let with_pic = r#"(root: (name: "R", kind: Some(Object2D), children: [(name: "Hero", kind: Some(Sprite2D), props: {"texture": Res("res://hero.png")})]))"#;
    let read = |p: &str| if p == "res://hero.png.sprite" { Ok("(hframes: 4, origin: (3.0, 30.0))".to_string()) } else { Err("none".to_string()) };
    let t2 = crate::blueprint::load(with_pic, &read).unwrap();
    assert_eq!(t2.objects[t2.find_path(None, "R/Hero").unwrap()].transform.origin, Vec3::new(3.0, 30.0, 0.0));
}



/// Blueprint files of every format still load, and mean what they meant: the demo's blueprints
/// as GEX 0.6 wrote them (format 1), as GEX 0.8.17 did (format 2) and as they are now (format 3).
#[test]
fn every_blueprint_format_still_loads() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/blueprints");
    for dir in ["format1", "format2", "format3"] {
        let d = base.join(dir);
        let read = |p: &str| -> Result<String, String> {
            let name = p.trim_start_matches("res://").rsplit('/').next().unwrap_or(p).to_string();
            crate::disk::read_to_string(d.join(&name)).map_err(|e| format!("{}: {}", p, e))
        };
        let mut names: Vec<_> = crate::disk::read_dir(&d).unwrap().flatten().map(|e| e.path()).collect();
        names.sort();
        assert!(names.len() >= 7, "{}", dir);
        for path in names {
            let text = crate::disk::read_to_string(&path).unwrap();
            let tree = blueprint::load(&text, &read).unwrap_or_else(|e| panic!("{}/{}: {}", dir, path.display(), e));
            assert!(tree.root.is_some(), "{}", path.display());
            // Saved again and read back, it's the same (nothing lost on the way).
            let again = blueprint::save(&tree, &read).unwrap();
            let tree2 = blueprint::load(&again, &read).unwrap();
            assert_eq!(blueprint::save(&tree2, &read).unwrap(), again, "{}", path.display());
            assert_eq!(tree.walk().len(), tree2.walk().len(), "{}", path.display());
            if dir == "format1" {
                // Before format 2 a sprite was centered on its position: it still is.
                for id in tree.walk() {
                    let n = &tree.objects[id];
                    if n.kind != ObjectKind::Sprite2D || n.instance_of.is_some() || n.from_instance {
                        continue;
                    }
                    let (w, h) = (n.num("width", 32.0) as f32, n.num("height", 32.0) as f32);
                    let mid = tree.content_matrix(id).transform_point3(glam::Vec3::new(w / 2.0, h / 2.0, 0.0));
                    let pos = tree.global_matrix(id).w_axis.truncate();
                    assert!((mid.truncate() - pos.truncate()).length() < 0.01, "{} {}: middle {:?} position {:?}", path.display(), n.name, mid, pos);
                }
            }
        }
    }
    // A file from a newer GEX is refused (not opened and saved over, losing what it added).
    let newer = "(format: 999, root: (name: \"x\", kind: Some(Object2D)))";
    match blueprint::load(newer, &|_: &str| Err("none".to_string())) {
        Err(e) => assert!(e.0.contains("newer version of GEX"), "{}", e.0),
        Ok(_) => panic!("a file from a newer GEX was opened"),
    }
}

/// A Sprite2D's Part shows that box of its picture: of the frame it's on, in a sheet, and
/// nine-sliced by the part's edges unless the sprite has its own Slice.
#[test]
fn sprites_show_parts() {
    use crate::render::{apply_picture_settings, Part, PictureSettings, Region, Sprite};
    let set = std::rc::Rc::new(PictureSettings {
        hframes: 2,
        parts: vec![Part { name: "head".into(), rect: [2, 1, 4, 3], edges: [1, 2, 1, 1], origin: None }],
        ..Default::default()
    });
    let mut sprites = vec![
        Sprite { texture: "res://hero.png".into(), part: "head".into(), ..Default::default() },
        Sprite { texture: "res://hero.png".into(), part: "head".into(), slice: 5.0, ..Default::default() },
        Sprite { texture: "res://hero.png".into(), part: "nope".into(), ..Default::default() },
    ];
    apply_picture_settings(&mut sprites, &|_| 1.0, &mut |_| Some((set.clone(), [32, 16])));
    assert_eq!(sprites[0].region, Region::Rect { x: 18.0, y: 1.0, w: 4.0, h: 3.0 }, "the part of frame 1 (16 pixels across)");
    assert_eq!(sprites[0].slice, 2.0);
    assert_eq!(sprites[1].slice, 5.0, "its own Slice wins");
    assert_eq!(sprites[2].region, Region::Frame { h: 2, v: 1, frame: 1 }, "a part that isn't there: the frame");
}

/// What's not set on an instance follows its blueprint: changing the player's scale changes
/// the player in the arena, unless the arena's player had a scale set on it (which stays until
/// it's reset). The user's case: an arena saved by format 2 wrote its player's whole transform.
#[test]
fn instances_follow_their_blueprint_except_what_was_set_on_them() {
    use std::cell::RefCell;
    let files: RefCell<HashMap<&str, String>> = RefCell::new(HashMap::new());
    let player = |scale: f32| format!("(format: 3, root: (name: \"player\", kind: Some(Object2D), transform: Some((position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0), scale: ({s}, {s}, 1.0))), props: {{\"movement_speed\": Num(0.9)}}, children: [(name: \"Sprite2D\", kind: Some(Sprite2D))]))", s = scale);
    files.borrow_mut().insert("res://player.jblueprint", player(0.5));
    let read = |p: &str| files.borrow().get(p).cloned().ok_or_else(|| "missing".to_string());
    let arena = r#"(format: 3, root: (name: "arena", kind: Some(Object2D), children: [(name: "player", instance: Some("res://player.jblueprint"))]))"#;
    let mut tree = blueprint::load(arena, &read).unwrap();
    let p = tree.find_path(None, "arena/player").unwrap();
    tree.objects[p].transform.position = glam::Vec3::new(320.0, 180.0, 0.0);
    let saved = blueprint::save(&tree, &read).unwrap();
    assert!(saved.contains("320") && !saved.contains("scale"), "{}", saved);
    // The player's blueprint changes: the arena's player follows.
    files.borrow_mut().insert("res://player.jblueprint", player(0.25));
    let again = blueprint::load(&saved, &read).unwrap();
    let p2 = again.find_path(None, "arena/player").unwrap();
    assert_eq!(again.objects[p2].transform.scale.x, 0.25);
    assert_eq!(again.objects[p2].transform.position.x, 320.0);
    // A scale set on the instance stays when the blueprint changes...
    let mut t = again.clone();
    t.objects[p2].transform.scale = glam::Vec3::new(0.25, 0.25, 1.0);
    t.objects[p2].overridden.insert(blueprint::SCALE.into());
    let kept = blueprint::save(&t, &read).unwrap();
    files.borrow_mut().insert("res://player.jblueprint", player(2.0));
    let t2 = blueprint::load(&kept, &read).unwrap();
    let p3 = t2.find_path(None, "arena/player").unwrap();
    assert_eq!(t2.objects[p3].transform.scale.x, 0.25);
    // ...and so does a property.
    files.borrow_mut().insert("res://player.jblueprint", player(0.25));
    // A format 2 file wrote the whole transform: the parts that differ from the blueprint now
    // are kept as set (with a reset), the rest follow it.
    let old = r#"(format: 2, root: (name: "arena", kind: Some(Object2D), children: [(name: "player", instance: Some("res://player.jblueprint"), transform: Some((position: (320.0, 180.0, 0.0), rotation: (0.0, 0.0, 0.0), scale: (0.5, 0.5, 1.0))))]))"#;
    let o = blueprint::load(old, &read).unwrap();
    let op = o.find_path(None, "arena/player").unwrap();
    assert_eq!(o.objects[op].transform.scale.x, 0.5);
    assert!(o.objects[op].overridden.contains(blueprint::SCALE) && o.objects[op].overridden.contains(blueprint::POSITION));
    assert!(!o.objects[op].overridden.contains(blueprint::ROTATION));
    let same = r#"(format: 2, root: (name: "arena", kind: Some(Object2D), children: [(name: "player", instance: Some("res://player.jblueprint"), transform: Some((position: (320.0, 180.0, 0.0), rotation: (0.0, 0.0, 0.0), scale: (0.25, 0.25, 1.0))))]))"#;
    let s = blueprint::load(same, &read).unwrap();
    let sp = s.find_path(None, "arena/player").unwrap();
    assert!(!s.objects[sp].overridden.contains(blueprint::SCALE));
    let resaved = blueprint::save(&s, &read).unwrap();
    assert!(!resaved.contains("scale"), "{}", resaved);
    // Inside an instance too: the sprite's scale changed in the arena is kept, its position follows.
    let mut i = blueprint::load(arena, &read).unwrap();
    let spr = i.find_path(None, "arena/player/Sprite2D").unwrap();
    i.objects[spr].transform.scale.x = 3.0;
    let inside = blueprint::save(&i, &read).unwrap();
    assert!(inside.contains("placed") && !inside.contains("position"), "{}", inside);
    let i2 = blueprint::load(&inside, &read).unwrap();
    let spr2 = i2.find_path(None, "arena/player/Sprite2D").unwrap();
    assert_eq!(i2.objects[spr2].transform.scale.x, 3.0);
    assert!(i2.objects[spr2].overridden.contains(blueprint::SCALE));
}


#[test]
fn anchored_ui_sticks_to_the_window_edges() {
    use crate::render::{extract, pin_to_window};
    use glam::Vec2;
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("Root", ObjectKind::Object2D));
    let mut hp = Object::new("Health", ObjectKind::Panel);
    hp.transform.position = glam::Vec3::new(16.0, 16.0, 0.0);
    hp.props.insert("anchored".into(), Variant::Bool(true));
    let hp = t.add(Some(root), hp);
    let label = t.add(Some(hp), Object::new("Text", ObjectKind::Label));
    let mut map = Object::new("Map", ObjectKind::Panel);
    map.transform.position = glam::Vec3::new(1264.0, 704.0, 0.0);
    map.props.insert("anchor".into(), Variant::Text("bottom_right".into()));
    map.props.insert("anchored".into(), Variant::Bool(true));
    let map = t.add(Some(root), map);
    let mut free = Object::new("Free", ObjectKind::Panel);
    free.transform.position = glam::Vec3::new(16.0, 16.0, 0.0);
    let free = t.add(Some(root), free);
    let list = extract(&t);
    let design = Vec2::new(1280.0, 720.0);
    let pos = |items: &[crate::render::UiItem], id| items.iter().find(|u| u.object == id).unwrap().pos;
    // The game's own shape: nothing moves.
    assert!(pin_to_window(&list.ui, design, design).is_none());
    // 320 more on each side (a wide window), 100 more above and below (a tall one).
    let wide = pin_to_window(&list.ui, design, Vec2::new(1920.0, 920.0)).unwrap();
    assert_eq!(pos(&wide, hp), Vec2::new(16.0 - 320.0, 16.0 - 100.0));
    assert_eq!(pos(&wide, label), pos(&list.ui, label) - Vec2::new(320.0, 100.0), "what's under it comes along");
    assert_eq!(pos(&wide, map), Vec2::new(1264.0 + 320.0, 704.0 + 100.0));
    assert_eq!(pos(&wide, free), Vec2::new(16.0, 16.0), "anchored off stays in the game's box");
}

#[test]
fn a_labels_width_is_a_normal_property_and_0_keeps_the_old_look() {
    use crate::render::extract;
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("Root", ObjectKind::Object2D));
    let plain = t.add(Some(root), Object::new("Plain", ObjectKind::Label));
    assert_eq!(t.objects[plain].props.get("width"), Some(&Variant::Num(0.0)), "every Label has a width");
    let mut w = Object::new("Wide", ObjectKind::Label);
    w.props.insert("width".into(), Variant::Num(300.0));
    let wide = t.add(Some(root), w);
    let list = extract(&t);
    let item = |id| list.ui.iter().find(|u| u.object == id).unwrap();
    // Width 0 draws as a Label without a width always did: no wrapping, its old box.
    assert!(!item(plain).props.contains_key("width"));
    assert_eq!(item(plain).size.x, 100.0);
    assert_eq!(item(wide).size.x, 300.0);
    assert!(item(wide).props.contains_key("width"));
}

/// In an Object2D with y_sort on, what's lower on the screen draws on top (with what's under
/// it), z still first; outside one, the order stays as placed.
#[test]
fn y_sort_draws_lower_things_on_top() {
    use crate::render::{draw_order, extract};
    let sprite = |name: &str, y: f32, z: f32| {
        let mut o = Object::new(name, ObjectKind::Sprite2D);
        o.transform.position = glam::Vec3::new(0.0, y, z);
        o.props.insert("texture".into(), Variant::Res("res://a.png".into()));
        o
    };
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("Root", ObjectKind::Object2D));
    let mut group = Object::new("World", ObjectKind::Object2D);
    group.props.insert("y_sort".into(), Variant::Bool(true));
    let group = t.add(Some(root), group);
    let tree_ = t.add(Some(group), sprite("Tree", 300.0, 0.0));
    let hero = t.add(Some(group), sprite("Hero", 200.0, 0.0));
    let hat = t.add(Some(hero), sprite("Hat", -20.0, 0.0));
    let sky = t.add(Some(group), sprite("Bird", 900.0, -1.0));
    let names = |t: &BlueprintTree| extract(t).sprites.iter().map(|s| t.objects[s.object].name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&t), ["Bird", "Hero", "Hat", "Tree"]);
    assert!(draw_order(&t, hero) < draw_order(&t, tree_) && draw_order(&t, hat) < draw_order(&t, tree_) && draw_order(&t, sky) < draw_order(&t, hero));
    // The hero walks below the tree: now in front of it.
    t.objects[hero].transform.position.y = 400.0;
    assert_eq!(names(&t), ["Bird", "Tree", "Hero", "Hat"]);
    // Off: as placed (the hero, back above the tree, still draws after it).
    t.objects[hero].transform.position.y = 200.0;
    t.objects[group].props.insert("y_sort".into(), Variant::Bool(false));
    assert_eq!(names(&t), ["Bird", "Tree", "Hero", "Hat"]);
}

/// The frame order: default leaves the project file as it was; a custom order fills the
/// script places, keeps engine work where it is, and survives saving.
#[test]
fn sequence_order_and_saving() {
    use crate::sequence::{Engine, Sequence, Slot, Stage, FRAME, STAGES};
    let cfg = crate::project::ProjectConfig::default();
    assert!(!ron::to_string(&cfg).unwrap().contains("sequence"));
    assert_eq!(cfg.sequence.frame(), FRAME);
    let s = Sequence { stages: vec![Stage::Step, Stage::Step, Stage::Input], first: vec![] };
    assert_eq!(s.order()[..3], [Stage::Step, Stage::Input, Stage::Physics]);
    let f = s.frame();
    assert_eq!(f[0], Slot::Engine(Engine::Network));
    assert_eq!(f[1], Slot::Script(Stage::Step));
    assert_eq!(f.iter().filter(|x| matches!(x, Slot::Script(_))).count(), STAGES.len());
    assert_eq!(f.iter().position(|x| *x == Slot::Engine(Engine::Animation)), FRAME.iter().position(|x| *x == Slot::Engine(Engine::Animation)));
    let cfg = crate::project::ProjectConfig { sequence: Sequence { stages: vec![Stage::Draw], first: vec!["res://p.jlb".into()] }, ..Default::default() };
    let back: crate::project::ProjectConfig = ron::from_str(&ron::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(back.sequence, cfg.sequence);
    assert_eq!(back.sequence.rank(["res://x.jlb", "res://p.jlb"]), 0);
    assert_eq!(back.sequence.rank(["res://x.jlb"]), 1);
    assert!(Sequence { stages: STAGES.to_vec(), first: vec![] }.is_default());
}

/// Loading many children names them as adding them one by one does: a name a sibling already
/// has gets the next free number, unnamed ones get the kind's name.
#[test]
fn many_children_load_with_unique_names() {
    let mut kids: Vec<String> = (0..30).map(|i| format!("(name: \"s{}\", kind: Some(Sprite2D))", i)).collect();
    kids.push("(name: \"s3\", kind: Some(Sprite2D))".into());
    kids.push("(name: \"s3\", kind: Some(Sprite2D))".into());
    kids.push("(kind: Some(Sprite2D))".into());
    kids.push("(kind: Some(Sprite2D))".into());
    let text = format!("(root: (name: \"R\", kind: Some(Object2D), children: [{}]))", kids.join(","));
    let t = blueprint::load(&text, &|_: &str| Err("none".to_string())).unwrap();
    let root = t.root.unwrap();
    let names: Vec<&str> = t.objects[root].children.iter().map(|c| t.objects[*c].name.as_str()).collect();
    assert_eq!(&names[28..], ["s28", "s29", "s30", "s31", "Sprite2D", "Sprite2D2"]);
    let mut set = std::collections::HashSet::new();
    assert!(names.iter().all(|n| set.insert(*n)), "no two siblings share a name");
}

/// A name a sibling has gets the first free number (one freed by a removal is used again).
#[test]
fn added_objects_take_the_first_free_number() {
    use crate::{BlueprintTree, Object, ObjectKind};
    let mut t = BlueprintTree::new();
    let root = t.add(None, Object::new("R", ObjectKind::Object2D));
    let add = |t: &mut BlueprintTree, n: &str| {
        let id = t.add(Some(root), Object::new(n, ObjectKind::Sprite2D));
        (id, t.objects[id].name.clone())
    };
    assert_eq!(add(&mut t, "a").1, "a");
    let (two, n) = add(&mut t, "a");
    assert_eq!(n, "a2");
    assert_eq!(add(&mut t, "a").1, "a3");
    assert_eq!(add(&mut t, "a7").1, "a7");
    t.remove(two);
    assert_eq!(add(&mut t, "a").1, "a2");
    assert_eq!(add(&mut t, "a3").1, "a4");
    assert_eq!(add(&mut t, "b").1, "b");
}
