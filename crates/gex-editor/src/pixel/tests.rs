//! Sprite editor tests.

use gex_core::disk::PathExt as _;
use super::*;

#[test]
fn files_keep_everything() {
    let mut d = Doc::new(4, 3);
    d.cels[0][0][0..4].copy_from_slice(&[255, 0, 0, 255]);
    d.layers.push(Layer { name: "top".into(), visible: false, opacity: 128, blend: 0, tiles: None });
    for row in &mut d.cels {
        row.push(vec![7; 48]);
    }
    d.cels.push(d.cels[0].clone());
    d.tags.push(Tag { name: "walk".into(), from: 0, to: 1, order: Vec::new() });
    d.fps = 12.0;
    let back = Doc::parse(&d.to_text()).unwrap();
    assert_eq!(back, d);
    assert_eq!(back.animations(), "walk=0,1");
}

#[test]
fn layers_stack_and_sheets_lay_out() {
    let mut d = Doc::new(2, 1);
    d.layers.push(Layer::new("b"));
    d.cels[0].push(vec![0; 8]);
    d.cels[0][0][0..4].copy_from_slice(&[0, 0, 255, 255]);
    d.cels[0][1][0..4].copy_from_slice(&[255, 0, 0, 255]);
    d.cels[0][1][4..8].copy_from_slice(&[0, 255, 0, 0]);
    let c = d.composite(0);
    assert_eq!(&c[0..4], &[255, 0, 0, 255], "the top layer covers the bottom");
    assert_eq!(c[7], 0, "nothing under a clear pixel");
    d.cels.push(d.cels[0].clone());
    d.cels.push(d.cels[0].clone());
    assert_eq!(d.sheet_grid(), (3, 1));
    let s = d.sheet();
    assert_eq!((s.width(), s.height()), (6, 1));
    let wide = Doc { w: 4000, ..d.clone() };
    assert_eq!(wide.sheet_grid(), (2, 2));
    let back = Doc::from_picture(&s, 3, 1, 0);
    assert_eq!((back.w, back.frames()), (2, 3));
    assert_eq!(&back.cels[2][0][0..4], &[255, 0, 0, 255]);
}

#[test]
fn shapes_and_fills() {
    assert_eq!(line((0, 0), (3, 1)).len(), 4);
    assert_eq!(rect_points((0, 0), (2, 2), false).len(), 8);
    assert_eq!(rect_points((0, 0), (2, 2), true).len(), 9);
    let e = ellipse_points((0, 0), (6, 6), false);
    assert!(e.contains(&(3, 0)) && e.contains(&(0, 3)) && !e.contains(&(3, 3)));
    // A 4×4 canvas split by a wall down x = 2.
    let mut px = vec![0u8; 64];
    for y in 0..4 {
        px[(y * 4 + 2) * 4 + 3] = 255;
    }
    assert_eq!(fill_points(&px, 4, 4, (0, 0), false).len(), 8);
    assert_eq!(fill_points(&px, 4, 4, (0, 0), true).len(), 12);
    assert!(is_corner((0, 0), (1, 0), (1, 1)) && !is_corner((0, 0), (1, 0), (2, 0)));
}

#[test]
fn resize_and_scale() {
    let mut d = Doc::new(2, 2);
    d.cels[0][0][0..4].copy_from_slice(&[1, 2, 3, 255]);
    d.scale(2);
    assert_eq!((d.w, d.h), (4, 4));
    assert_eq!(&d.cels[0][0][4..8], &[1, 2, 3, 255]);
    d.resize(6, 6, true);
    assert_eq!(&d.cels[0][0][((6 + 1) * 4) as usize..((6 + 1) * 4 + 4) as usize], &[1, 2, 3, 255]);
    d.scale(-2);
    assert_eq!((d.w, d.h), (3, 3));
}

#[test]
fn gifs_have_every_frame() {
    let mut d = Doc::new(3, 3);
    d.cels[0][0][0..4].copy_from_slice(&[9, 9, 9, 255]);
    d.cels.push(d.cels[0].clone());
    let bytes = gif(&d).unwrap();
    use image::AnimationDecoder as _;
    let frames = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap().into_frames().collect_frames().unwrap();
    assert_eq!(frames.len(), 2);
}

#[test]
fn aseprite_files_come_in() {
    // A small file made to Aseprite's published format: 2×2, two layers, two frames, a tag.
    let d = Doc::from_aseprite(include_bytes!("../../testdata/tiny.aseprite")).unwrap();
    assert_eq!((d.w, d.h, d.frames(), d.layers.len()), (2, 2, 2, 2));
    assert_eq!(d.layers[1].opacity, 128);
    assert_eq!(&d.cels[0][0][0..4], &[255, 0, 0, 255]);
    assert_eq!(&d.cels[1][0][12..16], &[0, 0, 255, 255]);
    assert_eq!(d.tags, vec![Tag { name: "walk".into(), from: 0, to: 1, order: Vec::new() }]);
    assert_eq!(d.fps, 10.0);
}

/// An Aseprite file is opened and saved as one: layers, tags and frame times kept, and
/// the engine sees the new pixels (as a sheet, with its tags as animations).
#[test]
fn aseprite_files_stay_aseprite_files() {
    let dir = std::env::temp_dir().join(format!("gex-sprite-ase-{}", gex_core::disk::pid()));
    let _ = gex_core::disk::remove_dir_all(&dir);
    let p = crate::templates::create_demo(&dir).unwrap();
    let mut st = crate::state::EditorState::new(p);
    gex_core::disk::write(dir.join("hero.aseprite"), include_bytes!("../../testdata/tiny.aseprite")).unwrap();
    st.open_script("res://hero.aseprite", None);
    let mut d = Doc::parse(&st.scripts["res://hero.aseprite"].text).unwrap();
    d.cels[1][1][0..4].copy_from_slice(&[0, 200, 0, 255]);
    d.durations = vec![100, 300];
    st.scripts.get_mut("res://hero.aseprite").unwrap().text = d.to_text();
    st.save_script("res://hero.aseprite");
    assert!(!st.scripts["res://hero.aseprite"].dirty());
    let bytes = gex_core::disk::read(dir.join("hero.aseprite")).unwrap();
    assert_eq!(&bytes[4..6], &[0xE0, 0xA5], "still an Aseprite file");
    assert!(!dir.join("hero.png").fs_exists() && !dir.join("hero.aseprite.sprite").fs_exists(), "nothing beside it");
    let back = Doc::from_aseprite(&bytes).unwrap();
    assert_eq!(back.layers, d.layers);
    assert_eq!(back.cels, d.cels);
    assert_eq!(back.tags, d.tags);
    assert_eq!(back.durations, vec![100, 300]);
    // The engine: a sheet of the two frames, with the tag as an animation.
    let img = gex_assets::load_image(&st.vfs, "res://hero.aseprite").unwrap();
    assert_eq!((img.width, img.height), (4, 2));
    let s = gex_assets::picture_settings(&st.vfs, "res://hero.aseprite").unwrap();
    assert_eq!((s.hframes, s.vframes), (2, 1));
    assert_eq!(gex_core::tiles::animation_frames(&s.animations, "walk"), Some(vec![0, 1]));
    assert!(gex_assets::formats::is_image("res://hero.aseprite"));
    let _ = gex_core::disk::remove_dir_all(&dir);
}

#[test]
fn turns_outlines_and_colors() {
    let mut d = Doc::new(3, 2);
    d.cels[0][0][0..4].copy_from_slice(&[1, 2, 3, 255]);
    d.rotate(true);
    assert_eq!((d.w, d.h), (2, 3));
    assert_eq!(&d.cels[0][0][4..8], &[1, 2, 3, 255], "top-left goes to top-right");
    d.rotate(false);
    assert_eq!(&d.cels[0][0][0..4], &[1, 2, 3, 255]);
    let mut o = Doc::new(3, 3);
    o.cels[0][0][16..20].copy_from_slice(&[9, 9, 9, 255]);
    o.outline(0, [0, 0, 0, 255], false);
    let solid = o.cels[0][0].chunks(4).filter(|p| p[3] > 0).count();
    assert_eq!(solid, 5, "the middle and its four sides");
    assert_eq!(o.replace(0, [0, 0, 0, 255], [5, 5, 5, 255]), 4);
    assert_eq!(adjust_color([255, 0, 0, 255], 120.0, 0.0, 0.0), [0, 255, 0, 255]);
    assert_eq!(adjust_color([100, 100, 100, 200], 0.0, 0.0, -1.0), [0, 0, 0, 200]);
    assert!(bayer(0, 0) < bayer(1, 1) && (0..4).all(|x| bayer(x, 0) > 0.0 && bayer(x, 0) < 1.0));
    let mut seed = 7;
    assert!((0..100).map(|_| rand01(&mut seed)).all(|v| (0.0..1.0).contains(&v)));
}

#[test]
fn tags_follow_frames() {
    let mut t = vec![Tag { name: "a".into(), from: 2, to: 4, order: Vec::new() }];
    shift_tags(&mut t, 1, 1);
    assert_eq!((t[0].from, t[0].to), (3, 5));
    let mut d = Doc::new(2, 2);
    d.tags = t;
    for _ in 0..6 {
        d.cels.push(d.cels[0].clone());
    }
    // Frame 3 (in the tag) goes: the tag closes up.
    d.remove_frame(3);
    assert_eq!((d.tags[0].from, d.tags[0].to), (3, 4));
    // The last frame of a tag goes: it ends one sooner; a tag only on a frame goes with it.
    d.remove_frame(4);
    assert_eq!((d.tags[0].from, d.tags[0].to), (3, 3));
    d.remove_frame(3);
    assert!(d.tags.is_empty());
}

/// Pictures are opened and saved as themselves: frames as a sheet with its sprite settings
/// (tags as animations), layers merged, other formats written in their own format.
/// Tilemap layers: placed tiles, drawing in Auto and Manual mode, and kept through the text
/// and Aseprite files.
#[test]
fn tilemap_layers_keep_their_tiles() {
    let mut d = Doc::new(4, 2);
    let mut l = Layer::new("map");
    l.tiles = Some(Tiles { w: 2, h: 2, set: vec![vec![255; 16]] });
    d.layers[0] = l;
    d.put_tile(0, 0, 0, 0, 1);
    d.put_tile(0, 0, 1, 0, 1);
    assert_eq!((d.tile_at(0, 0, 0, 0), d.tile_at(0, 0, 1, 0)), (Some(1), Some(1)));
    let back = Doc::parse(&d.to_text()).unwrap();
    assert_eq!(back, d, "kept as text");
    assert_eq!(Doc::from_aseprite(&d.to_aseprite().unwrap()).unwrap().layers[0].tiles, d.layers[0].tiles, "and in Aseprite files");
    // Auto: a pixel drawn on a tile used twice gives that cell a new tile.
    let before = d.clone();
    d.cels[0][0][0..4].copy_from_slice(&[0, 0, 0, 255]);
    d.retile(Some(&before), false);
    assert_eq!(d.layers[0].tiles.as_ref().unwrap().set.len(), 2);
    assert_eq!((d.tile_at(0, 0, 0, 0), d.tile_at(0, 0, 1, 0)), (Some(2), Some(1)));
    // Auto: drawn again, on the tile now used once: it changes itself.
    let before = d.clone();
    d.cels[0][0][4..8].copy_from_slice(&[0, 0, 0, 255]);
    d.retile(Some(&before), false);
    assert_eq!(d.layers[0].tiles.as_ref().unwrap().set.len(), 2);
    // Manual: drawing on cell 1 changes tile 1, wherever it is.
    d.put_tile(0, 0, 0, 0, 1);
    let before = d.clone();
    let i = 2 * 4;
    d.cels[0][0][i..i + 4].copy_from_slice(&[9, 9, 9, 255]);
    d.retile(Some(&before), true);
    assert_eq!((d.tile_at(0, 0, 0, 0), d.tile_at(0, 0, 1, 0)), (Some(1), Some(1)));
    assert_eq!(&d.cels[0][0][0..4], &[9, 9, 9, 255], "the other cell showing it changed too");
    assert_eq!(d.drop_unused_tiles(0), 1, "tile 2 isn't used any more");
}

/// Slices are kept in the sprite, saved as the picture's parts (and as an Aseprite file's
/// slices), and move with the canvas.
#[test]
fn slices_are_parts() {
    let dir = std::env::temp_dir().join(format!("gex-sprite-slices-{}", gex_core::disk::pid()));
    let _ = gex_core::disk::remove_dir_all(&dir);
    let p = crate::templates::create_demo(&dir).unwrap();
    let mut st = crate::state::EditorState::new(p);
    image::RgbaImage::new(8, 4).save(dir.join("ui.png")).unwrap();
    st.open_script("res://ui.png", None);
    let mut d = Doc::parse(&st.scripts["res://ui.png"].text).unwrap();
    let panel = Part { name: "panel".into(), rect: [1, 1, 6, 3], edges: [2, 1, 2, 1], origin: Some([3, 0]) };
    d.slices.push(panel.clone());
    assert_eq!(Doc::parse(&d.to_text()).unwrap().slices, vec![panel.clone()], "kept while open");
    st.scripts.get_mut("res://ui.png").unwrap().text = d.to_text();
    st.save_script("res://ui.png");
    let s = gex_core::render::PictureSettings::parse(&gex_core::disk::read_to_string(dir.join("ui.png.sprite")).unwrap()).unwrap();
    assert_eq!(s.parts, vec![panel.clone()], "saved as the picture's parts");
    st.scripts.remove("res://ui.png");
    st.forget_picture_meta("res://ui.png");
    st.open_script("res://ui.png", None);
    assert_eq!(Doc::parse(&st.scripts["res://ui.png"].text).unwrap().slices, vec![panel.clone()], "and opened again");
    // Aseprite files keep them as slices.
    let back = Doc::from_aseprite(&d.to_aseprite().unwrap()).unwrap();
    assert_eq!(back.slices, vec![panel.clone()]);
    // The canvas made bigger (kept in the middle) and doubled: slices go along.
    d.resize(10, 6, true);
    assert_eq!(d.slices[0].rect, [2, 2, 6, 3]);
    d.scale(2);
    assert_eq!((d.slices[0].rect, d.slices[0].edges, d.slices[0].origin), ([4, 4, 12, 6], [4, 2, 4, 2], Some([6, 0])));
    assert_eq!(d.slice_at(5, 5), Some(0));
    assert_eq!(d.slice_at(0, 0), None);
    let _ = gex_core::disk::remove_dir_all(&dir);
}

#[test]
fn pictures_open_and_save_as_themselves() {
    let dir = std::env::temp_dir().join(format!("gex-sprite-pictures-{}", gex_core::disk::pid()));
    let _ = gex_core::disk::remove_dir_all(&dir);
    let p = crate::templates::create_demo(&dir).unwrap();
    let mut st = crate::state::EditorState::new(p);
    // A 4×2 picture cut into two 2×2 frames, with a tag.
    let mut img = image::RgbaImage::new(4, 2);
    img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
    img.put_pixel(3, 1, image::Rgba([0, 0, 255, 255]));
    img.save(dir.join("hero.png")).unwrap();
    let s = gex_core::render::PictureSettings { hframes: 2, animations: "walk=0-1".into(), ..Default::default() };
    gex_core::disk::write(dir.join("hero.png.sprite"), s.to_text()).unwrap();
    st.open_script("res://hero.png", None);
    let doc = Doc::parse(&st.scripts["res://hero.png"].text).unwrap();
    assert_eq!((doc.w, doc.h, doc.frames()), (2, 2, 2));
    assert_eq!(doc.tags, vec![Tag { name: "walk".into(), from: 0, to: 1, order: Vec::new() }]);
    // A second layer and a third frame, then saved: the picture and its settings.
    let mut d = doc.clone();
    d.layers.push(Layer::new("top"));
    for row in &mut d.cels {
        let mut px = vec![0; 16];
        px[4..8].copy_from_slice(&[0, 255, 0, 255]);
        row.push(px);
    }
    d.cels.push(vec![vec![255; 16], vec![0; 16]]);
    st.scripts.get_mut("res://hero.png").unwrap().text = d.to_text();
    st.save_script("res://hero.png");
    assert!(!st.scripts["res://hero.png"].dirty());
    let back = image::open(dir.join("hero.png")).unwrap().to_rgba8();
    assert_eq!(back.dimensions(), (6, 2), "three frames across");
    assert_eq!(back.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(back.get_pixel(1, 0).0, [0, 255, 0, 255], "layers merged");
    assert_eq!(back.get_pixel(5, 1).0, [255; 4]);
    let s = gex_core::render::PictureSettings::parse(&gex_core::disk::read_to_string(dir.join("hero.png.sprite")).unwrap()).unwrap();
    assert_eq!((s.hframes, s.vframes), (3, 1));
    assert_eq!(gex_core::tiles::animation_frames(&s.animations, "walk"), Some(vec![0, 1]));
    // Another format stays that format; no sprite file of its own appears beside it.
    image::RgbaImage::from_pixel(3, 3, image::Rgba([10, 20, 30, 255])).save(dir.join("tile.bmp")).unwrap();
    st.open_script("res://tile.bmp", None);
    let mut d = Doc::parse(&st.scripts["res://tile.bmp"].text).unwrap();
    d.cels[0][0][0..4].copy_from_slice(&[200, 100, 50, 255]);
    st.scripts.get_mut("res://tile.bmp").unwrap().text = d.to_text();
    st.save_script("res://tile.bmp");
    let back = image::open(dir.join("tile.bmp")).unwrap().to_rgba8();
    assert_eq!(back.get_pixel(0, 0).0, [200, 100, 50, 255]);
    assert!(!dir.join("tile.bmp.sprite").fs_exists());
    // A new sprite is a .png.
    let r = st.new_pixel_file("res://").unwrap();
    assert!(r.ends_with(".png") && image::open(dir.join(r.trim_start_matches("res://"))).is_ok());
    let _ = gex_core::disk::remove_dir_all(&dir);
}
