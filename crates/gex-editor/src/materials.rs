//! Setting up a Mesh3D's look from pictures: one picture into one slot (texture, normal,
//! roughness, metal, height, occlusion or a terrain's heightmap), or a whole material folder at
//! once, its pictures sorted by their names (Poly Haven's _diff/_nor_gl/_rough/_disp/_ao/_metal,
//! ambientCG's _Color/_NormalGL/_Roughness/_Displacement/_AmbientOcclusion/_Metalness, and the
//! usual albedo/basecolor/normal/height words).

use gex_core::{ObjectKind, Variant};

use crate::state::EditorState;

/// Each slot: the Mesh3D property and what the menus call it.
pub const SLOTS: [(&str, &str); 7] = [
    ("texture", "Texture (color)"),
    ("normal_map", "Normal map"),
    ("roughness_map", "Roughness map"),
    ("metallic_map", "Metal map"),
    ("height_map", "Height map (parallax depth)"),
    ("ao_map", "Occlusion map"),
    ("heightmap", "Terrain heightmap"),
];

/// Which slot a picture's name says it's for (None: not a material picture), and how sure:
/// a DirectX-style normal map is only used when there's no OpenGL one.
pub fn slot_of(file_name: &str) -> Option<(&'static str, u8)> {
    let stem = file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name).to_ascii_lowercase();
    let words: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |w: &str| words.contains(&w);
    // Two-word names (Poly Haven's nor_gl / nor_dx).
    let pair = |a: &str, b: &str| words.windows(2).any(|p| p[0] == a && p[1] == b);
    if pair("nor", "gl") || has("normalgl") {
        return Some(("normal_map", 2));
    }
    if pair("nor", "dx") || has("normaldx") {
        return Some(("normal_map", 1));
    }
    if has("normal") || has("nor") || has("nrm") || has("normals") {
        return Some(("normal_map", 2));
    }
    if has("rough") || has("roughness") {
        return Some(("roughness_map", 2));
    }
    if has("metal") || has("metalness") || has("metallic") {
        return Some(("metallic_map", 2));
    }
    if has("disp") || has("displacement") || has("height") || has("bump") {
        return Some(("height_map", 2));
    }
    if has("ao") || has("ambientocclusion") || has("occlusion") {
        return Some(("ao_map", 2));
    }
    if has("diff") || has("diffuse") || has("color") || has("col") || has("albedo") || has("basecolor") || has("base") {
        return Some(("texture", 2));
    }
    None
}

/// The material pictures in a folder (and the folders in it), by slot.
pub fn found(st: &EditorState, dir: &str) -> Vec<(&'static str, String)> {
    let mut best: Vec<(&'static str, u8, String)> = Vec::new();
    let mut stack = vec![dir.to_string()];
    while let Some(d) = stack.pop() {
        for e in st.vfs.list(&d) {
            if e.is_dir {
                stack.push(e.path);
                continue;
            }
            if !gex_assets::image_load::is_image(&e.name) {
                continue;
            }
            let Some((slot, rank)) = slot_of(&e.name) else { continue };
            match best.iter_mut().find(|b| b.0 == slot) {
                Some(b) if b.1 < rank => *b = (slot, rank, e.path),
                Some(_) => {}
                None => best.push((slot, rank, e.path)),
            }
        }
    }
    SLOTS.iter().filter_map(|(s, _)| best.iter().find(|b| b.0 == *s).map(|b| (*s, b.2.clone()))).collect()
}

/// The selected Mesh3Ds.
pub fn selected_meshes(st: &EditorState) -> Vec<gex_core::ObjectId> {
    let mut v: Vec<_> = st.selection.iter().copied().chain(st.selected).filter(|id| st.tree.objects.get(*id).is_some_and(|n| n.kind == ObjectKind::Mesh3D)).collect();
    v.dedup();
    v.sort();
    v.dedup();
    v
}

/// Puts pictures into slots of the selected Mesh3Ds (one undo step). Gives what it did.
pub fn apply(st: &mut EditorState, maps: &[(&str, String)]) -> String {
    let ids = selected_meshes(st);
    if ids.is_empty() {
        return "Select a Mesh3D first".into();
    }
    if maps.is_empty() {
        return "No material pictures there (names like _Color, _NormalGL, _Roughness...)".into();
    }
    st.will_change("material maps");
    for id in &ids {
        let n = &mut st.tree.objects[*id];
        for (slot, path) in maps {
            n.props.insert((*slot).into(), Variant::Res(path.clone()));
        }
    }
    let names: Vec<&str> = maps.iter().map(|(s, _)| SLOTS.iter().find(|x| x.0 == *s).map(|x| x.1).unwrap_or(s)).collect();
    format!("Set {} on {} Mesh3D{}", names.join(", "), ids.len(), if ids.len() == 1 { "" } else { "s" })
}

/// The asset browser's menu for a picture or a folder.
pub fn asset_menu(ui: &mut eframe::egui::Ui, st: &mut EditorState, path: &str, is_dir: bool) {
    use crate::docs::Tip as _;
    let any = !selected_meshes(st).is_empty();
    if is_dir {
        let maps = found(st, path);
        if !maps.is_empty() {
            let r = ui.add_enabled(any, eframe::egui::Button::new("Use as material on the selected Mesh3D")).tip(&format!(
                "Sets the selected Mesh3D's pictures from this folder, by their names: {}. Change or clear any of them in the inspector after.",
                maps.iter().map(|(s, p)| format!("{} ← {}", s, p.rsplit('/').next().unwrap_or(p))).collect::<Vec<_>>().join(", ")
            ));
            if r.clicked() {
                st.status = apply(st, &maps);
                ui.close();
            }
        }
        return;
    }
    if !gex_assets::image_load::is_image(path) {
        return;
    }
    ui.add_enabled_ui(any, |ui| {
        ui.menu_button("Use on the selected Mesh3D as", |ui| {
            for (slot, label) in SLOTS {
                if ui.button(label).clicked() {
                    st.status = apply(st, &[(slot, path.to_string())]);
                    ui.close();
                }
            }
        })
        .response
        .tip("Puts this picture into one of the selected Mesh3D's material slots (select a Mesh3D in the blueprint first).");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_the_slot() {
        assert_eq!(slot_of("rock_wall_diff_1k.jpg"), Some(("texture", 2)));
        assert_eq!(slot_of("rock_wall_nor_gl_1k.jpg"), Some(("normal_map", 2)));
        assert_eq!(slot_of("rock_wall_nor_dx_1k.jpg"), Some(("normal_map", 1)));
        assert_eq!(slot_of("rock_wall_rough_1k.jpg"), Some(("roughness_map", 2)));
        assert_eq!(slot_of("rock_wall_disp_1k.png"), Some(("height_map", 2)));
        assert_eq!(slot_of("Rock030_1K-JPG_Color.jpg"), Some(("texture", 2)));
        assert_eq!(slot_of("Rock030_1K-JPG_NormalGL.jpg"), Some(("normal_map", 2)));
        assert_eq!(slot_of("Rock030_1K-JPG_NormalDX.jpg"), Some(("normal_map", 1)));
        assert_eq!(slot_of("Rock030_1K-JPG_AmbientOcclusion.jpg"), Some(("ao_map", 2)));
        assert_eq!(slot_of("Metal012_2K-JPG_Metalness.jpg"), Some(("metallic_map", 2)));
        assert_eq!(slot_of("Rock030_1K-JPG_Displacement.jpg"), Some(("height_map", 2)));
        assert_eq!(slot_of("player.png"), None);
    }
}
