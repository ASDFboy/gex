//! Opening and saving pictures (PNG, GIF, Aseprite) and exporting a GIF.

use gex_core::disk::PathExt as _;
use super::*;

/// A picture read into the Sprite editor (as the text it's kept in while open): frames from
/// its sprite settings (or a GIF's animation, or an Aseprite file's layers, frames and tags).
pub fn load_text(st: &EditorState, res: &str) -> Result<String, String> {
    let path = st.project.res_to_path(res).ok_or("not in the project")?;
    let mut doc = if is_aseprite(res) {
        Doc::from_aseprite(&gex_core::disk::read(&path).map_err(|e| e.to_string())?)?
    } else {
        let settings = st.picture_meta(res).map(|(m, _)| (*m).clone());
        let bytes = gex_core::disk::read(&path).map_err(|e| e.to_string())?;
        let animated = if ext_of(res) == "gif" && settings.as_ref().is_none_or(|s| s.hframes * s.vframes <= 1) { gif_frames(&bytes) } else { None };
        match animated {
            Some(d) => d,
            None => {
                let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
                if img.width() > MAX_SIDE * 8 || img.height() > MAX_SIDE * 8 {
                    return Err("too big for the Sprite editor".into());
                }
                let s = settings.clone().unwrap_or_default();
                let mut d = Doc::from_picture(&img, s.hframes, s.vframes, s.count());
                d.fps = if s.fps > 0.0 {
                    s.fps
                } else if s.anim_fps > 0.0 {
                    s.anim_fps
                } else {
                    8.0
                };
                d.tags = tags_of(&s.animations, d.frames());
                d.slices = s.parts.clone();
                d
            }
        }
    };
    if let Some(p) = LAST_PALETTE.with(|p| p.borrow().clone()) {
        if !is_aseprite(res) {
            doc.palette = p;
        }
    }
    Ok(doc.to_text())
}

/// A GIF's frames (None for one that isn't animated).
pub(super) fn gif_frames(bytes: &[u8]) -> Option<Doc> {
    use image::AnimationDecoder as _;
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let frames = dec.into_frames().collect_frames().ok()?;
    if frames.len() < 2 {
        return None;
    }
    let (w, h) = frames[0].buffer().dimensions();
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let mut d = Doc::new(w, h);
    let ms: u32 = frames.iter().map(|f| { let (n, dn) = f.delay().numer_denom_ms(); n / dn.max(1) }).sum::<u32>() / frames.len() as u32;
    d.fps = if ms > 0 { (1000.0 / ms as f32).clamp(0.5, 60.0) } else { 8.0 };
    d.cels = frames.into_iter().map(|f| vec![f.into_buffer().into_raw()]).collect();
    Some(d)
}

/// Tags from a picture's animations ("idle=0-3; run=4-9").
pub(super) fn tags_of(animations: &str, frames: usize) -> Vec<Tag> {
    crate::sprites::parse(animations)
        .into_iter()
        .filter_map(|(name, f)| {
            let (a, b) = (*f.iter().min()?, *f.iter().max()?);
            // (A frame past the picture's last: what there is of it.)
            let plain = f.iter().copied().eq(a..=b) || b as usize >= frames;
            let order = if plain { Vec::new() } else { f.iter().map(|x| x - a).collect() };
            ((a as usize) < frames).then(|| Tag { name, from: a as usize, to: (b as usize).min(frames - 1), order })
        })
        .collect()
}

/// Saving: the sprite into its picture (layers merged, frames as a sheet in the picture's own
/// format), and the picture's sprite settings (frames, speed, tags as animations).
pub fn save_picture(st: &mut EditorState, res: &str) -> Result<(), String> {
    let text = st.scripts.get(res).map(|s| s.text.clone()).ok_or("not open")?;
    let doc = Doc::parse(&text)?;
    LAST_PALETTE.with(|p| *p.borrow_mut() = Some(doc.palette.clone()));
    let sheet = sheet_of(res);
    let path = st.project.res_to_path(&sheet).ok_or("not in the project")?;
    // An Aseprite file stays one, with its layers; its frames and tags are in it already (the
    // engine reads them from it), so no sprite settings are written.
    if is_aseprite(res) {
        let bytes = doc.to_aseprite()?;
        gex_core::project::write_if_changed(&path, &bytes).map_err(|e| e.to_string())?;
        st.forget_picture_meta(&sheet);
        if let Some(r) = &mut st.renderer {
            r.reload_textures();
        }
        st.status = format!("saved {}", sheet);
        return Ok(());
    }
    let img = image::DynamicImage::ImageRgba8(doc.sheet());
    let fmt = image::ImageFormat::from_path(&path).map_err(|e| e.to_string())?;
    // Formats without see-through pixels get colors only (or grays).
    let img = match ext_of(&sheet).as_str() {
        "jpg" | "jpeg" | "ppm" | "pnm" => image::DynamicImage::ImageRgb8(img.to_rgb8()),
        "pgm" | "pbm" => image::DynamicImage::ImageLuma8(img.to_luma8()),
        _ => img,
    };
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, fmt).map_err(|e| format!("couldn't write {}: {}", sheet, e))?;
    gex_core::project::write_if_changed(&path, bytes.get_ref()).map_err(|e| e.to_string())?;
    let settings_res = gex_core::render::PictureSettings::file_for(&sheet);
    let had = st.project.res_to_path(&settings_res).is_some_and(|p| p.fs_is_file());
    let mut s = st.project.read_text(&settings_res).ok().and_then(|t| gex_core::render::PictureSettings::parse(&t)).unwrap_or_default();
    let (across, down) = doc.sheet_grid();
    s.hframes = across;
    s.vframes = down;
    s.frames = if across * down == doc.frames() as u32 { 0 } else { doc.frames() as u32 };
    // Frames play by themselves only when there are no tags (animations played with ANIMATE).
    s.fps = if doc.frames() > 1 && doc.tags.is_empty() { doc.fps } else { 0.0 };
    // (The speed is kept with tags too, so the editor opens at it.)
    s.anim_fps = if doc.frames() > 1 && !doc.tags.is_empty() { doc.fps } else { 0.0 };
    s.animations = doc.animations();
    s.parts = doc.slices.clone();
    // A single picture with nothing to say needs no settings file.
    if had || doc.frames() > 1 || !doc.tags.is_empty() || !doc.slices.is_empty() {
        if let Some(p) = st.project.res_to_path(&settings_res) {
            let _ = gex_core::project::write_if_changed(&p, s.to_text().as_bytes());
        }
    }
    // (The settings file too: it may be the project's first, which picture_meta looks for.)
    st.forget_picture_meta(&settings_res);
    st.forget_picture_meta(&sheet);
    if let Some(r) = &mut st.renderer {
        r.reload_textures();
    }
    st.status = format!("saved {}", sheet);
    Ok(())
}

/// A picture (or Aseprite file) opened in the Sprite editor, as a tab.
pub fn edit_picture(st: &mut EditorState, picture: &str) {
    if !is_pixel(picture) {
        st.status = format!("the Sprite editor can't save {} files (it opens PNG, JPEG, GIF, BMP, TGA, WebP, TIFF, ICO, QOI and PNM pictures)", ext_of(picture));
        return;
    }
    st.open_in_tab(picture, None);
}

/// A new, empty picture's bytes (a see-through PNG).
pub fn new_png(w: u32, h: u32) -> Vec<u8> {
    png(w, h, &vec![0; (w * h * 4) as usize])
}

pub(super) fn export_gif(st: &EditorState, res: &str, doc: &Doc) -> String {
    let out = if ext_of(res) == "gif" { format!("{}_animated.gif", stem_of(res)) } else { format!("{}.gif", stem_of(res)) };
    let Some(path) = st.project.res_to_path(&out) else { return "couldn't export".into() };
    let r = gif(doc).and_then(|b| gex_core::disk::write(&path, b).map_err(|e| e.to_string()));
    match r {
        Ok(()) => format!("saved {}", out),
        Err(e) => format!("couldn't save {}: {}", out, e),
    }
}

/// The frames as an animated GIF that loops.
pub(super) fn gif(doc: &Doc) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
        enc.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        let ms = (1000.0 / doc.fps.max(0.5)).round() as u32;
        let frames = (0..doc.frames()).filter_map(|i| {
            let img = image::RgbaImage::from_raw(doc.w, doc.h, doc.composite(i))?;
            Some(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(ms, 1)))
        });
        enc.encode_frames(frames).map_err(|e| e.to_string())?;
    }
    Ok(out)
}
