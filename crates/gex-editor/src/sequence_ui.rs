//! Assets → Sequence: the order each frame runs scripts in (gex_core::sequence), shown as it
//! is and changeable: the stages that run scripts move, the engine's own work stays put, and
//! some scripts' objects can go first in every event.

use eframe::egui::{self, RichText};
use gex_core::sequence::{Sequence, Slot, STAGES};

use crate::docs::Tip as _;
use crate::theme;

pub fn sequence_page(ui: &mut egui::Ui, st: &mut crate::state::EditorState) {
    let editing = st.playing.is_none();
    let mut seq = st.project.config.sequence.clone();
    let mut changed = false;
    ui.label(RichText::new("What each frame runs, top to bottom. Move the script stages with the arrows; the engine's own work (dim) keeps its place. A change applies the next time the game starts.").small().color(theme::text_dim()));
    ui.add_space(4.0);
    egui::ScrollArea::vertical().id_salt("sequence").auto_shrink([false, true]).min_scrolled_height(0.0).show(ui, |ui| {
        ui.add_enabled_ui(editing, |ui| {
            let mut order = seq.order();
            let mut swap = None;
            let mut n = 0;
            for (i, slot) in seq.frame().iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{:>2}", i + 1)).monospace().small().color(theme::text_dim()));
                    match slot {
                        Slot::Script(s) => {
                            let k = n;
                            n += 1;
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let down = ui.add_enabled(k + 1 < STAGES.len(), egui::Button::new("⏷").small()).tip("Run later");
                                let up = ui.add_enabled(k > 0, egui::Button::new("⏶").small()).tip("Run sooner");
                                if up.clicked() {
                                    swap = Some(k - 1);
                                }
                                if down.clicked() {
                                    swap = Some(k);
                                }
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.add(egui::Label::new(RichText::new(s.title()).strong()).truncate()).tip(s.events());
                                    ui.add(egui::Label::new(RichText::new(s.events()).small().color(theme::text_dim())).truncate()).tip(s.events());
                                });
                            });
                        }
                        Slot::Engine(e) => {
                            let r = ui.add(egui::Label::new(RichText::new(e.title()).color(theme::text_dim())).truncate());
                            let tip = if e.events().is_empty() { "The engine's own work (stays here)".to_string() } else { format!("The engine's own work (stays here); runs {}", e.events()) };
                            r.tip(tip);
                        }
                    }
                });
            }
            if let Some(k) = swap {
                order.swap(k, k + 1);
                seq.stages = if order == STAGES { Vec::new() } else { order.to_vec() };
                changed = true;
            }
            ui.add_space(6.0);
            theme::title(ui, "Scripts that go first");
            ui.label(RichText::new("In every event, objects with these scripts run before the rest, in this order. The rest run in the scene tree's order (parents first, top to bottom). An object's own scripts run in the order they're attached.").small().color(theme::text_dim()));
            let mut remove = None;
            let mut up = None;
            for (i, res) in seq.first.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").tip("Take off this list").clicked() {
                            remove = Some(i);
                        }
                        if ui.add_enabled(i > 0, egui::Button::new("⏶").small()).tip("Run sooner").clicked() {
                            up = Some(i);
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let name = res.strip_prefix("res://").unwrap_or(res);
                            let missing = !st.vfs.has_locally(res);
                            let text = RichText::new(name);
                            ui.add(egui::Label::new(if missing { text.color(theme::bad()) } else { text }).truncate()).tip(if missing { format!("{} isn't in the project", res) } else { res.clone() });
                        });
                    });
                });
            }
            if let Some(i) = up {
                seq.first.swap(i - 1, i);
                changed = true;
            }
            if let Some(i) = remove {
                seq.first.remove(i);
                changed = true;
            }
            ui.horizontal(|ui| {
                ui.menu_button("+ Script", |ui| {
                    let scripts: Vec<String> = scripts(st).into_iter().filter(|r| !seq.first.contains(r)).collect();
                    let mut any = false;
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for res in &scripts {
                            any = true;
                            if ui.button(res.strip_prefix("res://").unwrap_or(res)).clicked() {
                                seq.first.push(res.clone());
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                    if !any {
                        ui.label(RichText::new("No other scripts in the project").color(theme::text_dim()));
                    }
                })
                .response
                .tip("Pick a script whose objects run first");
                if ui.add_enabled(!seq.is_default(), egui::Button::new("Reset to default")).tip("GEX's own order, and no scripts first").clicked() {
                    seq = Sequence::default();
                    changed = true;
                }
            });
        });
    });
    if changed {
        st.project.config.sequence = seq;
    }
    crate::values::keep_config(ui, st, editing, changed);
}

/// The project's scripts (.jlb and .neo), as res:// paths, sorted.
fn scripts(st: &crate::state::EditorState) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec!["res://".to_string()];
    while let Some(dir) = todo.pop() {
        for e in st.vfs.list(&dir) {
            if e.name.starts_with('.') || out.len() >= 5000 {
                continue;
            }
            if e.is_dir {
                todo.push(e.path.clone());
            } else if e.name.ends_with(".jlb") || e.name.ends_with(".neo") {
                out.push(e.path);
            }
        }
    }
    out.sort();
    out
}
