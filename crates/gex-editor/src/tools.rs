//! Editor tool panels: the profiler and find-in-files.

use gex_core::disk::PathExt as _;
use crate::docs::Tip as _;
use eframe::egui::{self, Color32, RichText};

use crate::state::EditorState;
use crate::theme;

/// How the running game spends its time.
pub fn profiler(ui: &mut egui::Ui, st: &mut EditorState) {
    if let Some(p) = &mut st.playing {
        p.profiled = Some(gex_core::time::Instant::now());
    }
    let Some(p) = &st.playing else {
        ui.label(RichText::new("Press Play: frame times, script and physics costs, and the slowest event handlers show here.").color(theme::text_dim()));
        return;
    };
    if p.stats.is_empty() {
        ui.label("waiting for frames…");
        return;
    }
    let n = p.stats.len() as f32;
    let avg = |f: &dyn Fn(&(f32, gex_script::world::FrameStats)) -> f32| p.stats.iter().map(f).sum::<f32>() / n;
    let frame = avg(&|s| s.0);
    let game = avg(&|s| s.1.total_ms);
    let scripts = avg(&|s| s.1.scripts_ms);
    let physics = avg(&|s| s.1.physics_ms);
    let last = &p.stats.back().unwrap().1;
    egui::Grid::new("prof").num_columns(2).show(ui, |ui| {
        ui.label("Frames per second");
        ui.label(RichText::new(format!("{:.0}", 1000.0 / frame.max(0.01))).strong());
        ui.end_row();
        ui.label("Game step");
        ui.label(format!("{:.2} ms", game));
        ui.end_row();
        ui.label("  scripts");
        ui.label(format!("{:.2} ms", scripts));
        ui.end_row();
        ui.label("  physics");
        ui.label(format!("{:.2} ms", physics));
        ui.end_row();
        ui.label("Objects / sprites / meshes");
        ui.label(format!("{} / {} / {}", last.objects, last.sprites, last.meshes));
        ui.end_row();
    });
    // The last few seconds of frame times, as bars (green under 16.7 ms, yellow under 33, red above).
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(100.0), 80.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_gray(18));
    let max_ms = 50.0;
    let w = rect.width() / 240.0;
    for (i, (ft, s)) in p.stats.iter().enumerate() {
        let x = rect.left() + i as f32 * w;
        let h = (ft / max_ms).min(1.0) * rect.height();
        let c = if *ft < 17.0 { Color32::from_rgb(80, 180, 100) } else if *ft < 34.0 { Color32::from_rgb(220, 190, 60) } else { Color32::from_rgb(220, 80, 70) };
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, rect.bottom() - h), egui::pos2(x + w.max(1.0), rect.bottom())), 0.0, c);
        let gh = (s.total_ms / max_ms).min(1.0) * rect.height();
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, rect.bottom() - gh), egui::pos2(x + w.max(1.0), rect.bottom())), 0.0, Color32::from_rgb(90, 150, 230));
    }
    let y60 = rect.bottom() - 16.7 / max_ms * rect.height();
    painter.hline(rect.x_range(), y60, egui::Stroke::new(1.0, Color32::from_gray(90)));
    ui.label(RichText::new("bars: time between frames (line = 60 fps); blue: the game's own step").small().color(theme::text_dim()));
    // Where the time goes: every event, by script, over the last second.
    let recent: Vec<&(f32, gex_script::world::FrameStats)> = p.stats.iter().rev().take(60).collect();
    let mut by: std::collections::HashMap<(String, String), (f32, u32)> = std::collections::HashMap::new();
    let mut counted = 0;
    for (_, s) in &recent {
        if !s.handlers.is_empty() {
            counted += 1;
        }
        for (r, h, ms, n) in &s.handlers {
            let e = by.entry((r.clone(), h.clone())).or_default();
            e.0 += ms;
            e.1 += n;
        }
    }
    let mut open_script = None;
    ui.separator();
    ui.label(RichText::new("Events by script (last second, per frame)").strong()).tip("Each event's time per frame, added up over every object that has it: what to look at first when the game is slow.");
    if counted == 0 {
        ui.label(RichText::new("measuring…").color(theme::text_dim()));
    } else {
        let mut rows: Vec<_> = by.into_iter().collect();
        rows.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
        egui::Grid::new("prof handlers").num_columns(3).striped(true).show(ui, |ui| {
            for ((res, h), (ms, n)) in rows.into_iter().take(12) {
                ui.label(RichText::new(format!("{:.3} ms", ms / counted as f32)).monospace());
                ui.label(RichText::new(format!("{:.0}×", n as f32 / counted as f32)).monospace().color(theme::text_dim())).tip("calls per frame (objects that have it)");
                if ui.link(format!("{}  {}()", res.trim_start_matches("res://"), h)).clicked() {
                    open_script = Some(res.clone());
                }
                ui.end_row();
            }
        });
    }
    // The worst frames still on the chart, and what was slowest in each.
    ui.separator();
    ui.label(RichText::new("Slowest frames").strong()).tip("The longest frames of the last few seconds: a stutter shows up here.");
    let mut worst: Vec<&(f32, gex_script::world::FrameStats)> = p.stats.iter().collect();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (ft, s) in worst.into_iter().take(4) {
        let top = s.slowest.first().map(|(r, h, ms)| format!("  {} {}() {:.2} ms", r.trim_start_matches("res://").trim_start_matches("scripts/"), h, ms)).unwrap_or_default();
        ui.label(RichText::new(format!("{:.1} ms (game {:.2} ms){}", ft, s.total_ms, top)).monospace().small());
    }
    if let Some(r) = open_script {
        st.open_script(&r, None);
        return;
    }
    let Some(p) = &st.playing else { return };
    let last = &p.stats.back().unwrap().1;
    ui.separator();
    ui.label(RichText::new("Slowest events last frame").strong());
    if last.slowest.is_empty() {
        ui.label(RichText::new("nothing over 0.05 ms").color(theme::text_dim()));
    }
    for (res, h, ms) in last.slowest.clone() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{:.2} ms", ms)).monospace());
            if ui.link(format!("{}  {}()", res.trim_start_matches("res://"), h)).clicked() {
                st.open_script(&res, None);
            }
        });
    }
}

/// Searching every text file in the project.
#[derive(Default)]
pub struct Search {
    pub query: String,
    pub case: bool,
    /// (file, line number, the line)
    pub results: Vec<(String, usize, String)>,
    pub searched: String,
    /// Put the cursor in the search box (Ctrl+F).
    pub focus: bool,
    /// The find window is showing (over everything else).
    pub open: bool,
}

/// Find in files: a window over whatever is open (Ctrl+F; Escape in its box closes it).
pub fn search_window(ctx: &egui::Context, st: &mut EditorState) {
    if !st.search.open {
        return;
    }
    let mut open = true;
    crate::docks::show(ctx, crate::docks::Pane::Find, &mut open, |ui| {
        crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:find");
        search(ui, st)
    });
    if !open {
        st.search.open = false;
    }
}

pub fn search(ui: &mut egui::Ui, st: &mut EditorState) {
    let mut go = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut st.search.query).hint_text("find in every script and blueprint…").desired_width(ui.available_width() - 120.0));
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            go = true;
        }
        // Escape in the search box closes it (not Escape anywhere: a script's Vim keys use it).
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            st.search.open = false;
        }
        if std::mem::take(&mut st.search.focus) {
            r.request_focus();
        }
        ui.checkbox(&mut st.search.case, "Aa").tip("match case");
        if ui.button("Find").tip("Searches now.").clicked() {
            go = true;
        }
    });
    if go && !st.search.query.is_empty() {
        st.search.results = find_in_files(&st.project.dir, &st.search.query, st.search.case);
        st.search.searched = st.search.query.clone();
    }
    ui.separator();
    if !st.search.searched.is_empty() {
        ui.label(RichText::new(format!("{} match(es) for {:?}", st.search.results.len(), st.search.searched)).color(theme::text_dim()).small());
    }
    let mut open = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (file, line, text) in &st.search.results {
            ui.horizontal(|ui| {
                if ui.link(RichText::new(format!("{}:{}", file.trim_start_matches("res://"), line)).monospace()).clicked() {
                    open = Some((file.clone(), *line, text.clone()));
                }
                ui.label(RichText::new(text.trim()).monospace().color(theme::text_dim()));
            });
        }
    });
    if let Some((file, line, text)) = open {
        st.search.open = false;
        if file.ends_with(".jblueprint") {
            if st.playing.is_none() {
                st.open_blueprint(&file);
                // The object the line belongs to is selected.
                if let Some(name) = text.split("name: \"").nth(1).and_then(|r| r.split('"').next()) {
                    if let Some(id) = st.tree.find_named(name) {
                        st.selected = Some(id);
                    }
                }
            }
        } else {
            st.open_script(&file, Some(line));
        }
    }
}

pub fn find_in_files(dir: &std::path::Path, query: &str, case: bool) -> Vec<(String, usize, String)> {
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in gex_core::disk::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') || e.file_name() == "target" {
                continue;
            }
            if p.fs_is_dir() {
                walk(&p, out);
            } else if matches!(p.extension().and_then(|x| x.to_str()), Some("jlb" | "neo" | "jblueprint" | "jproj" | "txt" | "wgsl" | "json" | "md")) {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    files.sort();
    let q = if case { query.to_string() } else { query.to_lowercase() };
    let mut out = Vec::new();
    for f in files {
        let Ok(text) = gex_core::disk::read_to_string(&f) else { continue };
        let res = format!("res://{}", f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/"));
        for (i, l) in text.lines().enumerate() {
            let hay = if case { l.to_string() } else { l.to_lowercase() };
            if hay.contains(&q) {
                out.push((res.clone(), i + 1, l.chars().take(200).collect()));
                if out.len() >= 2000 {
                    return out;
                }
            }
        }
    }
    out
}

/// The Command reference (View → Commands, F1), shown in a tab of its own: every engine
/// command with how to use it and an example, the events, and the basics. The list of
/// commands (searchable) on the left and the picked one's page.
pub fn command_page(ui: &mut egui::Ui, st: &mut EditorState) {
    use gex_script::command_guide::{BASICS, EVENTS, GROUPS, GUIDE};
    let id = egui::Id::new("command reference");
    let (mut filter, mut pick): (String, String) = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| (String::new(), "Basics".into()));
    if let Some(want) = st.commands_show.take() {
        pick = want;
        filter.clear();
    }
    egui::Panel::left("command list").resizable(true).default_size(230.0).min_size(160.0).show(ui, |ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut filter).hint_text("Search commands").desired_width(f32::INFINITY));
        if r.changed() {
            // The first match shows as you type.
            let f = filter.to_lowercase();
            if let Some(g) = GUIDE.iter().find(|g| !f.is_empty() && g.0.to_lowercase().contains(&f)) {
                pick = g.0.to_string();
            }
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let f = filter.to_lowercase();
            let hit = |g: &(&str, &str, &str, &str)| {
                let summary = gex_script::commands::COMMANDS.iter().find(|c| c.0 == g.0).map_or("", |c| c.2);
                f.is_empty() || g.0.to_lowercase().contains(&f) || summary.to_lowercase().contains(&f) || g.2.to_lowercase().contains(&f)
            };
            if f.is_empty() {
                for page in ["Basics", "Events"] {
                    if ui.selectable_label(pick == page, RichText::new(page).strong()).clicked() {
                        pick = page.into();
                    }
                }
            }
            let mut found = f.is_empty();
            if !f.is_empty() {
                // Events and the basics are searched too.
                let events: Vec<_> = EVENTS.iter().filter(|(n, w)| n.to_lowercase().contains(&f) || w.to_lowercase().contains(&f)).collect();
                if !events.is_empty() {
                    found = true;
                    ui.add_space(6.0);
                    ui.label(RichText::new("EVENTS").small().color(crate::theme::text_dim()));
                    for (n, w) in events {
                        if ui.selectable_label(false, RichText::new(*n).monospace()).on_hover_text(*w).clicked() {
                            pick = "Events".into();
                        }
                    }
                }
                if BASICS.to_lowercase().contains(&f) {
                    found = true;
                    if ui.selectable_label(pick == "Basics", RichText::new("Basics").strong()).clicked() {
                        pick = "Basics".into();
                    }
                }
            }
            for (group, _) in GROUPS {
                let cmds: Vec<_> = GUIDE.iter().filter(|g| g.1 == *group && hit(g)).collect();
                if cmds.is_empty() {
                    continue;
                }
                found = true;
                ui.add_space(6.0);
                ui.label(RichText::new(group.to_uppercase()).small().color(crate::theme::text_dim()));
                for g in cmds {
                    if ui.selectable_label(pick == g.0, RichText::new(g.0).monospace()).clicked() {
                        pick = g.0.to_string();
                    }
                }
            }
            // The language's own docs too (built-ins like ROUND, keywords, tables...).
            if !f.is_empty() {
                let hits = crate::jlb_docs::search(&f);
                if !hits.is_empty() {
                    found = true;
                    ui.add_space(6.0);
                    ui.label(RichText::new("IN JLB DOCS").small().color(crate::theme::text_dim()));
                    for (chapter, title, h, block) in hits.into_iter().take(30) {
                        if ui.selectable_label(false, h.as_str()).on_hover_text(title).clicked() {
                            let ctx = ui.ctx().clone();
                            crate::jlb_docs::show(st, &ctx, chapter, block);
                        }
                    }
                }
            }
            if !found {
                ui.label(RichText::new("Nothing found").color(crate::theme::text_dim()));
            }
        });
    });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(&pick).show(ui, |ui| {
            ui.add_space(4.0);
            match pick.as_str() {
                "Basics" => {
                    ui.heading("Using commands");
                    ui.add_space(6.0);
                    for para in BASICS.split("\n\n") {
                        ui.label(para);
                        ui.add_space(6.0);
                    }
                }
                "Events" => {
                    ui.heading("Events");
                    ui.label(RichText::new("Functions with these names in a script are called by the engine. Add them with Events → Add event.").color(crate::theme::text_dim()));
                    ui.add_space(8.0);
                    egui::Grid::new("events").num_columns(2).spacing([16.0, 6.0]).striped(true).show(ui, |ui| {
                        for (name, when) in EVENTS {
                            ui.label(RichText::new(*name).monospace().color(crate::theme::accent()));
                            ui.add(egui::Label::new(*when).wrap());
                            ui.end_row();
                        }
                    });
                }
                name => {
                    let Some(g) = GUIDE.iter().find(|g| g.0 == name) else { return };
                    let (inputs, summary) = gex_script::commands::COMMANDS.iter().find(|c| c.0 == name).map_or(("", ""), |c| (c.1, c.2));
                    ui.label(RichText::new(format!("{}{}", g.0, inputs)).monospace().size(18.0).color(crate::theme::accent()));
                    ui.label(RichText::new(summary).color(crate::theme::text_dim()));
                    ui.add_space(10.0);
                    for para in g.2.split("\n\n") {
                        ui.label(para);
                        ui.add_space(6.0);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("EXAMPLE").small().color(crate::theme::text_dim()));
                        if ui.small_button("Copy").on_hover_text("Copies the example, to paste into a script").clicked() {
                            ui.ctx().copy_text(g.3.to_string());
                            st.status = format!("copied the {} example", g.0);
                        }
                    });
                    egui::Frame::new().fill(Color32::from_rgb(0x12, 0x12, 0x12)).inner_margin(10.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let job = crate::code::highlight(&g.3.replace('\t', "    "), egui::FontId::monospace(14.0));
                        ui.label(job);
                    });
                    // The others in its group, to wander on to.
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("MORE IN {}", g.1.to_uppercase())).small().color(crate::theme::text_dim()));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        for o in GUIDE.iter().filter(|o| o.1 == g.1 && o.0 != g.0) {
                            if ui.link(RichText::new(o.0).monospace()).clicked() {
                                pick = o.0.to_string();
                            }
                        }
                    });
                }
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id, (filter, pick)));
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_across_files() {
        let dir = std::env::temp_dir().join(format!("gex-find-{}", gex_core::disk::pid()));
        let _ = gex_core::disk::remove_dir_all(&dir);
        crate::templates::create_demo(&dir).unwrap();
        let r = super::find_in_files(&dir, "change_blueprint", false);
        assert!(r.iter().any(|(f, _, _)| f == "res://scripts/menu.jlb"));
        assert!(r.iter().all(|(_, l, t)| *l > 0 && t.to_lowercase().contains("change_blueprint")));
        assert!(super::find_in_files(&dir, "change_blueprint", true).is_empty(), "case matters when asked");
    }
}
