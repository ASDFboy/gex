//! Parts the settings windows share: the project settings form, undo rows, setting rows, and GEX settings → Editor.

use super::*;

#[derive(Default)]
pub(super) struct SettingsForm {
    pub(super) loaded: bool,
    pub(super) name: String,
    pub(super) version: String,
    pub(super) main_blueprint: String,
    pub(super) hl2_path: String,
    pub(super) hl2_games: String,
    pub(super) hl2_on: bool,
    pub(super) message: String,
    /// Which page: General, Graphics, Physics, Input, Half-Life 2.
    pub(super) tab: usize,
    /// (action name, keys as "space, w, pad_a").
    pub(super) actions: Vec<(String, String)>,
    pub(super) icon: String,
    /// What the form last put into the project's settings: when they say something else since
    /// (a file renamed, a sync, another main blueprint picked in Assets), the form reads them again.
    pub(super) applied: Option<gex_core::project::ProjectConfig>,
    /// The settings as they were when the window opened (Cancel puts them back).
    pub(super) before: Option<gex_core::project::ProjectConfig>,
}

impl SettingsForm {
    /// The form's fields from the project's settings.
    pub(super) fn load(&mut self, cfg: &gex_core::project::ProjectConfig) {
        self.name = cfg.name.clone();
        self.version = cfg.version.clone();
        self.main_blueprint = cfg.main_blueprint.clone();
        self.actions = cfg.actions.iter().map(|(k, v)| (k.clone(), v.join(", "))).collect();
        self.icon = cfg.icon.clone();
        self.hl2_on = false;
        self.hl2_games = "ep2, episodic, hl2".into();
        self.hl2_path.clear();
        for m in &cfg.mounts {
            if let (true, MountKind::SourceGame { install, games }) = (m.scheme == "hl2", &m.kind) {
                self.hl2_on = true;
                self.hl2_path = install.to_string_lossy().into_owned();
                if !games.is_empty() {
                    self.hl2_games = games.join(", ");
                }
            }
        }
    }

    /// Whether the settings the form has fields for were changed by something else since.
    pub(super) fn changed_elsewhere(&self, cfg: &gex_core::project::ProjectConfig) -> bool {
        self.applied.as_ref().is_some_and(|a| a.name != cfg.name || a.version != cfg.version || a.main_blueprint != cfg.main_blueprint || a.icon != cfg.icon || a.actions != cfg.actions || a.mounts != cfg.mounts)
    }

    /// The form's fields into the project's settings. `mounts`: Half-Life 2's mount too (not
    /// while its folder is being typed).
    pub(super) fn apply(&self, cfg: &mut gex_core::project::ProjectConfig, mounts: bool) {
        cfg.name = self.name.clone();
        cfg.version = self.version.trim().to_string();
        cfg.main_blueprint = self.main_blueprint.clone();
        cfg.icon = self.icon.trim().to_string();
        cfg.actions = self
            .actions
            .iter()
            .map(|(n, k)| (n.trim().to_lowercase().replace(' ', "_"), k.split([',', ' ']).map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect::<Vec<_>>()))
            .filter(|(n, k)| !n.is_empty() && !k.is_empty())
            .collect();
        if mounts {
            let hl2 = (self.hl2_on && !self.hl2_path.trim().is_empty()).then(|| {
                let games = self.hl2_games.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect();
                MountConfig { scheme: "hl2".into(), kind: MountKind::SourceGame { install: PathBuf::from(self.hl2_path.trim()), games } }
            });
            if cfg.mounts.iter().find(|m| m.scheme == "hl2") != hl2.as_ref() {
                cfg.mounts.retain(|m| m.scheme != "hl2");
                cfg.mounts.extend(hl2);
            }
        }
    }
}

/// Project settings' Undo all button (Edit → Undo, Ctrl+Z, takes back one change).
pub(super) fn undo_row(ui: &mut egui::Ui, steps_id: egui::Id, undo: &mut Option<crate::undo_steps::Ask>, undo_all: &mut bool) {
    if undo.is_none() {
        *undo = crate::undo_steps::asked::<String>(ui, steps_id);
    }
    let can = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<String>| s.can_undo());
    if ui.add_enabled(can, egui::Button::new("Undo all")).tip("Puts every setting back as it was when this window opened").clicked() {
        *undo_all = true;
    }
    ui.label(RichText::new("Kept as you change them (Ctrl+Z takes a change back)").small().color(theme::text_dim()));
}

/// GEX settings → Editor: the blueprint view's tools (snap, grid, colliders), how they're kept
/// and what they start as.
pub(super) fn editor_settings_page(ui: &mut egui::Ui) {
    use crate::view_tools::{prefs, set_prefs, Scope};
    let mut p = prefs();
    let before = p;
    let steps_id = egui::Id::new("editor prefs steps");
    let undo = crate::undo_steps::asked::<crate::view_tools::Prefs>(ui, steps_id);
    ui.label(RichText::new("Kept as you change them (Ctrl+Z takes a change back)").small().color(theme::text_dim()));
    theme::title(ui, "Autosave");
    ui.horizontal(|ui| {
        let label = |m: f32| if m <= 0.0 { "Off".to_string() } else if m < 1.0 { format!("Every {} seconds", (m * 60.0).round()) } else if m == 1.0 { "Every minute".to_string() } else { format!("Every {} minutes", m) };
        egui::ComboBox::from_id_salt("autosave every").selected_text(label(p.autosave_minutes)).show_ui(ui, |ui| {
            for m in [0.0, 0.5, 1.0, 2.0, 5.0, 10.0] {
                ui.selectable_value(&mut p.autosave_minutes, m, label(m));
            }
        }).response.tip("Saves changed blueprints and scripts on its own (not while the game is playing). Each time GEX saves over a file, the version that was there is kept: right-click it in Assets → Earlier versions.");
    });
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut p.backups_kept).range(1..=500)).tip("How many earlier versions of each file GEX keeps (right-click a file in Assets → Earlier versions). More takes more disk space.");
        ui.label("earlier versions kept of each file");
    });
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut p.undo_steps).range(10..=2000)).tip("How many changes Ctrl+Z can take back in each blueprint. Each step keeps a copy of the blueprint, so big blueprints with many steps take more memory.");
        ui.label("undo steps kept for each blueprint");
    });
    ui.add_space(6.0);
    theme::title(ui, "When GEX opens");
    ui.horizontal(|ui| {
        ui.radio_value(&mut p.open_last, false, "Show the start screen");
        ui.radio_value(&mut p.open_last, true, "Open the project used last").tip("Not after GEX closed by a crash: then the start screen shows");
    });
    ui.add_space(6.0);
    theme::title(ui, "Interface size");
    ui.horizontal(|ui| {
        // Taken up when the slider is let go (everything resizing under the mouse mid-drag
        // would move the slider away).
        let id = egui::Id::new("ui zoom pending");
        let mut pct: f32 = ui.data(|d| d.get_temp(id)).unwrap_or((p.ui_zoom * 100.0).round());
        let r = ui.add(egui::Slider::new(&mut pct, 50.0..=250.0).step_by(5.0).suffix("%")).tip("Makes all of GEX bigger or smaller (also Ctrl+plus and Ctrl+minus)");
        if r.dragged() {
            ui.data_mut(|d| d.insert_temp(id, pct));
        } else {
            ui.data_mut(|d| d.remove::<f32>(id));
            p.ui_zoom = pct / 100.0;
        }
        if p.ui_zoom != 1.0 && ui.button("Reset").tip("Back to 100%").clicked() {
            p.ui_zoom = 1.0;
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Script text: {}% (Ctrl+wheel over a script, Ctrl+0 resets)", (p.code_zoom * 100.0).round())).small().color(theme::text_dim()));
        if p.code_zoom != 1.0 && ui.button("Reset").tip("Back to 100%").clicked() {
            p.code_zoom = 1.0;
        }
    });
    ui.add_space(8.0);
    theme::title(ui, "New scripts");
    ui.radio_value(&mut p.neo_scripts, false, "JLB scripts (typed code)");
    ui.radio_value(&mut p.neo_scripts, true, "neoScripts (rows of conditions and actions)");
    ui.label(RichText::new("Both kinds are always offered; this one comes first. A neoScript can be turned into JLB later.").small().color(theme::text_dim()));
    ui.add_space(8.0);
    theme::title(ui, "Writing scripts");
    ui.horizontal(|ui| {
        ui.label("Indent with");
        let name = |n: u8| if n == 0 { "Tabs".to_string() } else { format!("{} spaces", n) };
        egui::ComboBox::from_id_salt("indent with").selected_text(name(p.indent_spaces)).show_ui(ui, |ui| {
            for n in [0u8, 2, 4] {
                ui.selectable_value(&mut p.indent_spaces, n, name(n));
            }
        }).response.tip("What Tab, Enter after a bracket and indenting selected lines put in. Lines already indented keep their own way.");
    });
    ui.checkbox(&mut p.auto_close, "Close brackets and quotes as I type").tip("Typing ( [ { or a quote puts the closing one after the cursor; typing the closing one yourself goes over it");
    ui.add_space(8.0);
    theme::title(ui, "Prefabs");
    ui.checkbox(&mut p.more_prefabs, "Offer more prefabs in + Instance").tip("Coins, hearts, keys, chests, platforms, moving platforms, doors, jump pads, checkpoints, goals, spikes, walking enemies and spawners (2D), and coins, crates and jump pads (3D). Player controllers are always there.");
    ui.add_space(8.0);
    theme::title(ui, "Blueprint view tools");
    ui.label(RichText::new("Snap steps, Grid and Colliders above the blueprint view are kept as you leave them (with the project, on this computer):").small().color(theme::text_dim()));
    ui.radio_value(&mut p.scope, Scope::Blueprint, "For each blueprint: every tab keeps its own");
    ui.radio_value(&mut p.scope, Scope::Project, "For the whole project: one set for every blueprint");
    ui.add_space(6.0);
    ui.label(RichText::new("What a blueprint (or project) starts with:").small().color(theme::text_dim()));
    egui::Grid::new("view tool defaults").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let d = &mut p.defaults;
        ui.label("Move snap in 2D");
        ui.add(egui::DragValue::new(&mut d.snap2).range(0.0..=1024.0).speed(1.0).suffix(" px")).tip("0 is off");
        ui.end_row();
        ui.label("Move snap in 3D");
        ui.add(egui::DragValue::new(&mut d.snap3).range(0.0..=100.0).speed(0.05).suffix(" m")).tip("0 is off");
        ui.end_row();
        ui.label("Turn snap");
        ui.add(egui::DragValue::new(&mut d.snap_angle).range(0.0..=180.0).speed(1.0).suffix("°")).tip("0 is off");
        ui.end_row();
        ui.label("Grid");
        ui.checkbox(&mut d.grid, "shown");
        ui.end_row();
        ui.label("Colliders");
        ui.checkbox(&mut d.colliders, "outlined");
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Box select takes");
        ui.radio_value(&mut p.box_inside, false, "what it touches");
        ui.radio_value(&mut p.box_inside, true, "only what's wholly inside").tip("Dragging a box on empty space in the blueprint view selects only objects that fit inside it");
    });
    ui.add_space(8.0);
    theme::title(ui, "Grid");
    ui.label(RichText::new("The grid in the blueprint view: how big its squares are and where they start, from the blueprint's origin. (Far out, squares are shown doubled so the grid stays readable.)").small().color(theme::text_dim()));
    egui::Grid::new("grid settings").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let g = &mut p.grid;
        ui.label("Square size in 2D");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut g.size[0]).range(1.0..=4096.0).speed(0.5).prefix("x ").suffix(" px"));
            ui.add(egui::DragValue::new(&mut g.size[1]).range(1.0..=4096.0).speed(0.5).prefix("y ").suffix(" px"));
        });
        ui.end_row();
        ui.label("Square size in 3D");
        ui.add(egui::DragValue::new(&mut g.size_3d).range(0.01..=1000.0).speed(0.05).suffix(" m"));
        ui.end_row();
        ui.label("Offset");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut g.offset[0]).speed(0.5).prefix("x "));
            ui.add(egui::DragValue::new(&mut g.offset[1]).speed(0.5).prefix("y "));
            ui.add(egui::DragValue::new(&mut g.offset[2]).speed(0.5).prefix("z ")).tip("3D only: the grid's z. In 3D, y is its height");
        })
        .response
        .tip("Pixels in 2D, meters in 3D");
        ui.end_row();
        ui.label("");
        if ui.small_button("Reset grid").clicked() {
            *g = Default::default();
        }
        ui.end_row();
    });
    // (Panel sizes are kept here too, but they're changed by dragging panels, not on this page.)
    let page = |mut x: crate::view_tools::Prefs| {
        x.panels = Default::default();
        x
    };
    if let Some(ask) = undo {
        if let Some(mut back) = crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<crate::view_tools::Prefs>| if ask == crate::undo_steps::Ask::Redo { s.redo() } else { s.undo() }) {
            back.panels = p.panels;
            p = back;
        }
    } else {
        let now = ui.input(|i| i.time);
        crate::undo_steps::with(ui, steps_id, |s: &mut crate::undo_steps::Steps<crate::view_tools::Prefs>| s.track(&page(p), now));
    }
    if p != before {
        set_prefs(p);
    }
}

/// Editors for a list of settings, in their sections. Gives back the ones changed.
pub(super) fn settings_rows(ui: &mut egui::Ui, fields: &[gex_core::settings::FieldInfo], get: &dyn Fn(&str) -> Option<gex_core::Variant>) -> Vec<(String, gex_core::Variant)> {
    use gex_core::Variant;
    let mut changes = Vec::new();
    let mut sections: Vec<&str> = Vec::new();
    for f in fields {
        if !sections.contains(&f.section) {
            sections.push(f.section);
        }
    }
    for sec in sections {
        egui::CollapsingHeader::new(sec).id_salt(("settings", sec, fields.len())).default_open(true).show(ui, |ui| {
            egui::Grid::new(("settings grid", sec, fields.len())).num_columns(2).spacing([12.0, 4.0]).striped(true).show(ui, |ui| {
                for f in fields.iter().filter(|f| f.section == sec) {
                    let Some(mut v) = get(f.name) else { continue };
                    ui.label(f.name).tip(f.doc);
                    let changed = match (&mut v, f.kind) {
                        (Variant::Text(cur), "choice") => {
                            let mut ch = false;
                            egui::ComboBox::from_id_salt(("setting", f.name)).selected_text(cur.as_str()).show_ui(ui, |ui| {
                                for c in f.choices {
                                    if ui.selectable_label(cur == c, *c).clicked() && cur != c {
                                        *cur = c.to_string();
                                        ch = true;
                                    }
                                }
                            });
                            ch
                        }
                        (Variant::Res(cur), "file") => {
                            let r = ui.add(egui::TextEdit::singleline(cur).hint_text("res://shaders/...wgsl").desired_width(220.0));
                            r.changed()
                        }
                        (Variant::Num(n), "whole") => {
                            let mut k = *n as i64;
                            // Wide ranges (resolution, shadow map size) are typed or dragged, not slid.
                            let r = if f.max - f.min > 2000.0 {
                                ui.add(egui::DragValue::new(&mut k).range(f.min as i64..=f.max as i64).speed(1.0))
                            } else {
                                ui.add(egui::Slider::new(&mut k, f.min as i64..=f.max as i64))
                            };
                            *n = k as f64;
                            r.changed()
                        }
                        (Variant::Num(n), _) if f.max > f.min => ui.add(egui::Slider::new(n, f.min..=f.max).max_decimals(3)).changed(),
                        (Variant::Num(n), _) => ui.add(egui::DragValue::new(n).speed(0.05)).changed(),
                        (Variant::Bool(b), _) => ui.checkbox(b, "").changed(),
                        (Variant::Color(c), _) => {
                            let mut c32 = egui::Color32::from_rgba_unmultiplied((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8);
                            let r = egui::color_picker::color_edit_button_srgba(ui, &mut c32, egui::color_picker::Alpha::OnlyBlend);
                            if r.changed() {
                                let [rr, g, b, a] = c32.to_srgba_unmultiplied();
                                *c = [rr as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0];
                            }
                            r.changed()
                        }
                        (Variant::Vec2(p), _) => {
                            let mut ch = false;
                            ui.horizontal(|ui| {
                                ch |= ui.add(egui::DragValue::new(&mut p[0]).prefix("x ").speed(1.0)).changed();
                                ch |= ui.add(egui::DragValue::new(&mut p[1]).prefix("y ").speed(1.0)).changed();
                            });
                            ch
                        }
                        (Variant::Vec3(p), _) => {
                            let mut ch = false;
                            ui.horizontal(|ui| {
                                for (k, l) in ["x ", "y ", "z "].iter().enumerate() {
                                    ch |= ui.add(egui::DragValue::new(&mut p[k]).prefix(*l).speed(0.05)).changed();
                                }
                            });
                            ch
                        }
                        _ => false,
                    };
                    if changed {
                        changes.push((f.name.to_string(), v));
                    }
                    ui.end_row();
                }
            });
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form notices settings changed by something else, so it doesn't write its old ones back.
    #[test]
    fn the_form_sees_changes_made_elsewhere() {
        let mut cfg = gex_core::project::ProjectConfig { name: "Game".into(), main_blueprint: "res://a.jblueprint".into(), ..Default::default() };
        let mut f = SettingsForm::default();
        f.load(&cfg);
        f.apply(&mut cfg, true);
        f.applied = Some(cfg.clone());
        assert!(!f.changed_elsewhere(&cfg), "its own changes don't count");
        cfg.main_blueprint = "res://b.jblueprint".into();
        assert!(f.changed_elsewhere(&cfg));
        f.load(&cfg);
        f.apply(&mut cfg, true);
        assert_eq!(cfg.main_blueprint, "res://b.jblueprint");
    }
}
