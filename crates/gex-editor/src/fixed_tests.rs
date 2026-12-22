//! Tests for fixed editor bugs that shouldn't come back.

use crate::state::EditorState;
use eframe::egui;
use gex_core::disk::PathExt as _;
use gex_core::glam::Vec3;
use gex_core::{ObjectId, ObjectKind as K, Variant};
use std::path::PathBuf;

/// The demo project with a new, empty blueprint open.
fn blank(name: &str) -> (EditorState, PathBuf) {
    let dir = std::env::temp_dir().join(format!("gex-fixed-{}-{}", name, gex_core::disk::pid()));
    let _ = gex_core::disk::remove_dir_all(&dir);
    crate::templates::create_demo(&dir).unwrap();
    let mut st = EditorState::new(gex_core::project::Project::open(&dir).unwrap());
    st.new_blueprint_file("res://blueprints", K::Object2D).unwrap();
    (st, dir)
}

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, f: impl FnMut(&mut egui::Ui)) {
    let _ = ctx.run_ui(egui::RawInput { events, focused: true, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() }, f);
}

fn click(at: egui::Pos2, button: egui::PointerButton) -> [Vec<egui::Event>; 3] {
    let b = |pressed| vec![egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() }];
    [vec![egui::Event::PointerMoved(at)], b(true), b(false)]
}

const MENU: &str = "res://blueprints/menu.jblueprint";

#[test]
fn placed_blueprints_are_selected_alone_and_side_by_side() {
    let (mut st, _dir) = blank("place");
    let sprite = st.add_object(K::Sprite2D);
    let on_sprite = st.instance_blueprint(MENU).unwrap();
    assert_eq!(st.tree.objects[on_sprite].parent, Some(sprite), "in the selected object");
    let beside = st.instance_blueprint(MENU).unwrap();
    assert_eq!(st.tree.objects[beside].parent, Some(sprite), "not in the one placed before");
    assert_eq!(st.selected_roots(), [beside]);
    st.delete_selected();
    assert!(st.tree.contains(sprite) && st.tree.contains(on_sprite) && !st.tree.contains(beside), "only what was placed last");
}

#[test]
fn blueprints_cant_go_round_in_a_circle() {
    let (mut st, _dir) = blank("circle");
    let a = st.blueprint_res.clone().unwrap();
    st.new_blueprint_file("res://blueprints", K::Object2D).unwrap();
    let b = st.blueprint_res.clone().unwrap();
    assert!(st.instance_blueprint(&a).is_some());
    st.save_blueprint();
    st.new_blueprint_file("res://blueprints", K::Object2D).unwrap();
    let c = st.blueprint_res.clone().unwrap();
    assert!(st.instance_blueprint(&b).is_some(), "(c holds b holds a, c not saved yet)");
    let text = st.copy_text().unwrap();
    st.open_blueprint(&a);
    let (n, steps) = (st.tree.objects.len(), st.undo.len());
    for r in [&a, &b, &c] {
        assert!(st.instance_blueprint(r).is_none(), "{}", r);
    }
    assert!(!st.paste_text(&text));
    assert_eq!((st.tree.objects.len(), st.undo.len()), (n, steps));
    assert!(st.instance_blueprint(MENU).is_some());
}

#[test]
fn the_root_cant_be_saved_as_a_branch_and_make_local_stops_at_nested_ones() {
    let (mut st, _dir) = blank("branch");
    let root = st.tree.root.unwrap();
    assert!(st.save_branch_as_blueprint(root).is_none());
    // `mid` holds the menu; `mid` placed, then made local.
    let mid = st.blueprint_res.clone().unwrap();
    st.instance_blueprint(MENU).unwrap();
    st.save_blueprint();
    st.new_blueprint_file("res://blueprints", K::Object2D).unwrap();
    let placed = st.instance_blueprint(&mid).unwrap();
    st.make_local(placed);
    let menu = st.tree.objects[placed].children[0];
    assert_eq!((st.tree.objects[placed].instance_of.clone(), st.tree.objects[menu].instance_of.as_deref()), (None, Some(MENU)));
    let paths = |t: &gex_core::BlueprintTree| t.walk().into_iter().map(|i| (t.path_of(i), t.objects[i].from_instance, t.objects[i].instance_of.clone())).collect::<Vec<_>>();
    let before = paths(&st.tree);
    let text = st.blueprint_text().unwrap();
    let again = gex_core::blueprint::load(&text, &|r: &str| st.project.read_text(r)).unwrap();
    assert_eq!(paths(&again), before, "saved and opened the same");
}

#[test]
fn moving_in_the_hierarchy_keeps_an_origins_turn_and_names_stay_their_own() {
    let (mut st, _dir) = blank("move");
    let root = st.tree.root.unwrap();
    let a = st.add_child(Some(root), K::Sprite2D);
    let b = st.add_child(Some(root), K::Object2D);
    st.tree.objects[a].transform.origin_rotation = Vec3::new(0.0, 0.0, 90.0);
    st.tree.objects[a].transform.rotation = Vec3::new(0.0, 0.0, 30.0);
    let was = st.tree.global_matrix(a);
    st.move_objects(&[a], b, None);
    assert!((st.tree.objects[a].transform.rotation.z - 30.0).abs() < 0.01, "{:?}", st.tree.objects[a].transform);
    assert!(st.tree.global_matrix(a).abs_diff_eq(was, 1e-4));
    let c = st.add_child(Some(b), K::Sprite2D);
    st.rename_object(a, "Hero");
    st.rename_object(c, "Hero");
    assert_eq!((st.tree.objects[a].name.as_str(), st.tree.objects[c].name.as_str()), ("Hero", "Hero2"));
    // Typed in Properties: only once it's typed, so names that pass a taken one on the way are fine.
    let ctx = egui::Context::default();
    let show = |st: &mut EditorState, ev| frame(&ctx, ev, |ui| crate::panels::inspector(ui, st));
    st.select(Some(c));
    show(&mut st, vec![]);
    let boxed = (10..90).step_by(6).map(|y| egui::pos2(100.0, y as f32)).find(|p| {
        for e in click(*p, egui::PointerButton::Primary) {
            show(&mut st, e);
        }
        show(&mut st, vec![egui::Event::Text("x".into())]);
        st.tree.objects[c].name.contains('x')
    });
    assert!(boxed.is_some(), "the name's box");
    let all = egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
    show(&mut st, vec![all]);
    show(&mut st, vec![egui::Event::Text("Hero".into())]);
    assert_eq!(st.tree.objects[c].name, "Hero", "still typing");
    for e in click(egui::pos2(880.0, 690.0), egui::PointerButton::Primary) {
        show(&mut st, e);
    }
    show(&mut st, vec![]);
    assert_eq!(st.tree.objects[c].name, "Hero2");
}

#[test]
fn undo_leaves_the_blueprint_alone_while_playing() {
    let (mut st, _dir) = blank("undo-play");
    let a = st.add_object(K::Sprite2D);
    st.play();
    st.undo();
    assert!(st.tree.contains(a));
    st.stop();
    st.undo();
    assert!(!st.tree.contains(a));
}

#[test]
fn renaming_reaches_clips_single_quotes_and_the_settings() {
    let (mut st, dir) = blank("rename");
    gex_core::disk::write(dir.join("pic.png"), crate::pixel::new_png(4, 4)).unwrap();
    gex_core::disk::write(dir.join("a.anim"), "(clips: [(name: \"c\", length: 1.0, tracks: [(target: \"\", prop: \"texture\", keys: [(t: 0.0, value: Res(\"res://pic.png\"))])])])").unwrap();
    gex_core::disk::write(dir.join("s.jlb"), "a = 'res://pic.png'\nb = \"res://pic.png\"\nc = 'res://pic.png.old'\n").unwrap();
    st.rename_asset("res://pic.png", "new.png").unwrap();
    assert!(st.project.read_text("res://a.anim").unwrap().contains("Res(\"res://new.png\")"));
    assert_eq!(st.project.read_text("res://s.jlb").unwrap(), "a = 'res://new.png'\nb = \"res://new.png\"\nc = 'res://pic.png.old'\n");
    let main = st.project.config.main_blueprint.clone();
    let new = st.rename_asset(&main, "start.jblueprint").unwrap();
    st.project.save().unwrap();
    let again = gex_core::project::Project::open(&dir).unwrap();
    assert_eq!(again.config.main_blueprint, new);
}

#[test]
fn undoing_a_conversion_puts_the_sheet_back() {
    let (mut st, dir) = blank("convert");
    let sheet = "(format: 1, variables: [(\"hp\", \"3\")], events: [])";
    gex_core::disk::write(dir.join("n.neo"), sheet).unwrap();
    st.convert_neo("res://n.neo").unwrap();
    assert!(st.project.read_text("res://n.jlb").unwrap().contains("hp = 3"));
    st.undo_file_op();
    assert_eq!(st.project.read_text("res://n.neo").unwrap(), sheet);
    assert!(!dir.join("n.jlb").fs_exists());
}

#[test]
fn a_saved_picture_keeps_its_animations_as_they_were() {
    let (mut st, dir) = blank("frames");
    gex_core::disk::write(dir.join("p.png"), crate::pixel::new_png(64, 16)).unwrap();
    let file = gex_core::render::PictureSettings::file_for("res://p.png");
    let was = "bob=0,2,0,3; hop=3,1; run=1-3; one=2";
    let s = gex_core::render::PictureSettings { hframes: 4, vframes: 1, animations: was.into(), ..Default::default() };
    gex_core::disk::write(st.project.res_to_path(&file).unwrap(), s.to_text()).unwrap();
    crate::pixel::edit_picture(&mut st, "res://p.png");
    crate::pixel::save_picture(&mut st, "res://p.png").unwrap();
    let after = gex_core::render::PictureSettings::parse(&st.project.read_text(&file).unwrap()).unwrap().animations;
    assert_eq!(after.replace(' ', ""), was.replace(' ', ""));
}

#[test]
fn breakpoints_follow_their_lines() {
    let (mut st, _dir) = blank("breakpoints");
    let r = "res://s.jlb";
    st.breakpoints.insert(r.into(), [2, 4].into());
    st.bp_conditions.insert((r.into(), 4), "x > 1".into());
    let at = |st: &EditorState| st.breakpoints[r].iter().copied().collect::<Vec<_>>();
    let mut step = |old: &str, new: &str, want: &[usize]| {
        st.move_breakpoints(r, old, new);
        assert_eq!(at(&st), want, "{:?} -> {:?}", old, new);
    };
    step("a\nb\nc\nd\n", "a\nb\nnew\nc\nd\n", &[2, 5]);
    step("a\nb\nnew\nc\nd\n", "top\na\nb\nnew\nc\nd\n", &[3, 6]);
    step("top\na\nb\nnew\nc\nd\n", "a\nb\nnew\nc\nd\n", &[2, 5]);
    step("a\nb\nnew\nc\nd\n", "a\nb changed\nnew\nc\nd\n", &[2, 5]);
    assert_eq!(st.bp_conditions.get(&(r.to_string(), 5)).map(String::as_str), Some("x > 1"));
}

#[test]
fn a_second_group_can_be_typed() {
    let (mut st, _dir) = blank("groups");
    let a = st.add_object(K::Sprite2D);
    let ctx = egui::Context::default();
    let show = |st: &mut EditorState, ev| frame(&ctx, ev, |ui| crate::panels::groups_box(ui, st, a));
    show(&mut st, vec![]);
    for e in click(egui::pos2(60.0, 18.0), egui::PointerButton::Primary) {
        show(&mut st, e);
    }
    for k in ["a", "b", ",", " ", "c", "d"] {
        show(&mut st, vec![egui::Event::Text(k.into())]);
    }
    assert_eq!(st.tree.objects[a].groups, ["ab", "cd"]);
}

/// A sprite with an Animator that has two clips, the first moving it from 0 to 100.
fn animated(name: &str) -> (EditorState, ObjectId, ObjectId) {
    let (mut st, dir) = blank(name);
    let a = st.add_object(K::Sprite2D);
    let an = st.add_child(Some(a), K::Animator);
    let key = |t: f32| format!("(t: {:?}, value: Num({:?}))", t, t * 100.0);
    let clip = |n: &str, keys: &[f32]| format!("(name: \"{}\", length: 1.0, tracks: [(target: \"\", prop: \"x\", keys: [{}])])", n, keys.iter().map(|t| key(*t)).collect::<Vec<_>>().join(", "));
    gex_core::disk::write(dir.join("a.anim"), format!("(clips: [{}, {}])", clip("one", &[0.0, 0.5, 1.0]), clip("two", &[0.5]))).unwrap();
    st.tree.objects[an].props.insert("clips".into(), Variant::Res("res://a.anim".into()));
    st.tree.objects[an].props.insert("autoplay".into(), Variant::Text("one".into()));
    st.tree.objects[a].transform.position.x = 7.0;
    st.select(Some(an));
    st.save_blueprint();
    (st, a, an)
}

#[test]
fn a_clips_preview_puts_the_blueprint_back() {
    let (mut st, a, _) = animated("preview");
    let ctx = egui::Context::default();
    let show = |st: &mut EditorState| frame(&ctx, vec![], |ui| crate::timeline::timeline(ui, st));
    let x = |st: &EditorState| st.tree.objects[a].transform.position.x;
    show(&mut st);
    let steps = st.undo.len();
    st.timeline.playing = true;
    st.timeline.time = 0.4;
    show(&mut st);
    assert!(x(&st) > 30.0, "it shows: {}", x(&st));
    for _ in 0..80 {
        show(&mut st);
    }
    assert_eq!((x(&st), st.timeline.playing, st.blueprint_dirty(), st.undo.len()), (7.0, false, false, steps), "played to its end");
    // Saved in the middle of it: what's saved is the blueprint, not the pose.
    st.timeline.playing = true;
    st.timeline.time = 0.4;
    show(&mut st);
    st.save_blueprint();
    assert_eq!((x(&st), st.timeline.playing), (7.0, false));
    assert!(!st.blueprint_dirty());
}

#[test]
fn right_clicking_keys_picks_them_and_never_crashes() {
    let (mut st, _, an) = animated("keys");
    let ctx = egui::Context::default();
    let show = |st: &mut EditorState, ev| frame(&ctx, ev, |ui| crate::timeline::timeline(ui, st));
    show(&mut st, vec![]);
    // The key at 1 s sits at the strip's right end; the row is found by trying.
    let mut found = None;
    for (x, y) in [897.0, 888.0, 880.0].into_iter().flat_map(|x| (40..200).step_by(6).map(move |y| (x, y as f32))) {
        for e in click(egui::pos2(x, y), egui::PointerButton::Secondary) {
            show(&mut st, e);
        }
        if st.timeline.selected.is_some() {
            found = Some((x, y));
            break;
        }
    }
    let (right, y) = found.expect("a right click picks the key");
    assert_eq!(st.timeline.selected, Some((0, 2)));
    // The other clip has one key: the picked third one is forgotten, not looked up.
    st.timeline.clip = "two".into();
    for x in [right, 500.0] {
        for e in click(egui::pos2(x, y), egui::PointerButton::Secondary) {
            show(&mut st, e);
        }
    }
    assert!(st.timeline.selected.is_none_or(|s| s.1 == 0));
    let _ = an;
}

#[test]
fn unsaved_work_is_known_before_closing() {
    let (mut st, _dir) = blank("unsaved");
    st.save_all();
    assert!(st.unsaved().is_empty(), "{:?}", st.unsaved());
    let first = st.blueprint_res.clone().unwrap();
    st.add_object(K::Sprite2D);
    st.open_blueprint(MENU);
    let ids: Vec<String> = st.unsaved();
    assert_eq!(ids, [crate::files::blueprint_name(&first).to_string()], "the other tab's changes count");
    st.save_all();
    assert!(st.unsaved().is_empty());
}

/// Ctrl+W closes the tab like its cross: what was changed is saved, not thrown away.
#[test]
fn closing_a_tab_with_the_keyboard_saves_it() {
    let (mut st, dir) = blank("ctrl-w");
    st.open_blueprint(MENU);
    let id = st.add_object(K::Sprite2D);
    st.rename_object(id, "KeptWork");
    let mut ws = crate::workspace::Layout::load(&dir);
    ws.tabs = vec![MENU.to_string()];
    ws.active = 0;
    st.close_tab = true;
    let ctx = egui::Context::default();
    frame(&ctx, vec![], |ui| crate::workspace::tab_strip(ui, &mut ws, &mut st));
    assert!(ws.tabs.is_empty() && !st.close_tab);
    assert!(st.project.read_text(MENU).unwrap().contains("KeptWork"));
}

/// Renaming a clip is one change, once it's typed, and the Animator still starts with it.
#[test]
fn a_renamed_clip_is_still_the_one_it_starts_with() {
    let (mut st, _, an) = animated("clip-name");
    let ctx = egui::Context::default();
    let show = |st: &mut EditorState, ev| frame(&ctx, ev, |ui| crate::timeline::timeline(ui, st));
    show(&mut st, vec![]);
    let names = |st: &EditorState| st.project.read_text("res://a.anim").unwrap();
    // The name's box: the pointer turns into a text one over it (and over labels), and a click
    // there starts typing.
    let mut at = None;
    for (x, y) in (6..60).step_by(8).flat_map(|y| (10..890).step_by(20).map(move |x| (x as f32, y as f32))) {
        let mut icon = egui::CursorIcon::Default;
        for _ in 0..2 {
            let _ = ctx.run_ui(egui::RawInput { events: vec![egui::Event::PointerMoved(egui::pos2(x, y))], focused: true, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() }, |ui| {
                crate::timeline::timeline(ui, &mut st);
                icon = ui.output(|o| o.cursor_icon);
            });
        }
        if icon == egui::CursorIcon::Text {
            for e in click(egui::pos2(x, y), egui::PointerButton::Primary) {
                show(&mut st, e);
            }
            show(&mut st, vec![]);
            if ctx.text_edit_focused() {
                at = Some((x, y));
                break;
            }
        }
    }
    assert!(at.is_some(), "the name's box");
    show(&mut st, vec![egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
    show(&mut st, vec![egui::Event::Text("walk".into())]);
    assert!(!names(&st).contains("walk"), "not while typing");
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    show(&mut st, vec![enter]);
    show(&mut st, vec![]);
    assert!(names(&st).contains("walk") && !names(&st).contains("\"one\""), "{:?} {}", at, names(&st));
    assert_eq!(st.tree.objects[an].text("autoplay"), "walk");
}
