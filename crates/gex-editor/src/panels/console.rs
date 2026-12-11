//! The Console: what scripts print, their errors, and the debugger.

use super::*;

// ---------------------------------------------------------------- console

/// The debugger, while the game is stopped at a breakpoint.
pub(crate) fn debugger(ui: &mut egui::Ui, st: &mut EditorState) {
    let Some(p) = st.playing.as_mut() else { return };
    let Some(at) = p.handle.paused.clone() else { return };
    egui::Frame::group(ui.style()).fill(theme::warn().gamma_multiply(0.08)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⏸ paused at {} line {}", at.file.rsplit(['/', '\\']).next().unwrap_or(""), at.line)).strong().color(theme::warn()));
            if ui.button("Continue").tip(crate::shortcuts::tip("Runs the game on from the breakpoint", "resume")).clicked() {
                p.handle.resume();
            }
            if ui.button("Step").tip(crate::shortcuts::tip("Runs one more line, then stops again", "step")).clicked() {
                p.handle.step();
            }
        });
        ui.columns(3, |c| {
            c[0].label(RichText::new("Calls").small().color(theme::text_dim()));
            for (f, l) in &at.stack {
                c[0].label(RichText::new(format!("{}  line {}", f, l)).monospace());
            }
            c[1].label(RichText::new("Local variables").small().color(theme::text_dim()));
            for (k, v) in &at.locals {
                c[1].label(RichText::new(format!("{} = {}", k, v)).monospace());
            }
            c[2].label(RichText::new("Script variables").small().color(theme::text_dim()));
            for (k, v) in &at.outside {
                c[2].label(RichText::new(format!("{} = {}", k, v)).monospace());
            }
        });
    });
    watches(ui, st, &at);
}

/// Watch expressions: worked out each time the game stops.
pub(crate) fn watches(ui: &mut egui::Ui, st: &mut EditorState, at: &gex_script::thread::Paused) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Watch").small().color(theme::text_dim()));
        let mut remove = None;
        for (i, w) in st.watches.iter().enumerate() {
            let shown = at.watches.iter().find(|(k, _)| k == w).map(|(_, v)| v.clone()).unwrap_or_else(|| "(at the next stop)".into());
            let color = if shown.starts_with('⚠') { theme::bad() } else { theme::text() };
            ui.label(RichText::new(format!("{} = {}", w, shown)).monospace().color(color));
            if ui.small_button("✖").tip("Stops watching this").clicked() {
                remove = Some(i);
            }
        }
        if let Some((_, e)) = at.watches.iter().find(|(k, _)| k == "⚠") {
            ui.label(RichText::new(e).color(theme::bad()));
        }
        let r = ui.add(egui::TextEdit::singleline(&mut st.watch_input).hint_text("+ watch: hp * 2").desired_width(140.0).font(egui::TextStyle::Monospace));
        let mut changed = false;
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !st.watch_input.trim().is_empty() {
            st.watches.push(st.watch_input.trim().to_string());
            st.watch_input.clear();
            changed = true;
        }
        if let Some(i) = remove {
            st.watches.remove(i);
            changed = true;
        }
        if changed {
            st.sync_breakpoints();
        }
    });
}

pub fn console(ui: &mut egui::Ui, st: &mut EditorState) {
    crate::docs::mark(ui, ui.available_rect_before_wrap(), "ui:console");
    debugger(ui, st);
    ui.horizontal(|ui| {
        if !st.logs.is_empty() && ui.button("Clear").tip("Empties the console.").clicked() {
            st.logs.clear();
        }
        let errors = st.logs.iter().filter(|l| l.kind == LogKind::Error).count();
        if errors > 0 {
            ui.label(RichText::new(crate::theme::count(errors, "error")).color(theme::bad()));
        }
    });
    ui.separator();
    let mut open = None;
    egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
        let start = st.logs.len().saturating_sub(2000);
        for (i, l) in st.logs[start..].iter().enumerate() {
            let (c, prefix) = match l.kind {
                LogKind::Print => (theme::text(), ""),
                LogKind::Info => (theme::text_dim(), "· "),
                LogKind::Error => (theme::bad(), "✖ "),
            };
            // An error: its headline (click to open the script there), then the line of code
            // and a hint, dimmer; the call chain and variables fold out.
            let mut lines = l.text.lines();
            let first = lines.next().unwrap_or("");
            let text = RichText::new(format!("{}{}", prefix, first)).monospace().color(c);
            if let Some(f) = &l.file {
                if ui.link(text).tip("open at this line").clicked() {
                    open = Some((f.clone(), l.line));
                }
            } else {
                ui.label(text);
            }
            for more in lines {
                let hint = more.trim_start().starts_with('→');
                ui.label(RichText::new(more).monospace().color(if hint { theme::text() } else { theme::text_dim() }));
            }
            if !l.details.is_empty() {
                egui::CollapsingHeader::new(RichText::new("details").small().color(theme::text_dim())).id_salt(("log details", start + i)).default_open(false).show(ui, |ui| {
                    ui.label(RichText::new(&l.details).monospace().small().color(theme::text_dim()));
                });
            }
        }
    });
    if let Some((file, line)) = open {
        if let Some(res) = st.project.path_to_res(std::path::Path::new(&file)) {
            st.open_script(&res, Some(line));
        } else if let Ok(c) = std::path::Path::new(&file).canonicalize() {
            if let Some(res) = st.project.dir.canonicalize().ok().and_then(|d| c.strip_prefix(&d).ok().map(|r| format!("res://{}", r.to_string_lossy().replace('\\', "/")))) {
                st.open_script(&res, Some(line));
            }
        }
    }
}
