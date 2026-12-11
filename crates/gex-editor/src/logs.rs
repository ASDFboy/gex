//! GEX's own log and crash reports, inside GEX (GEX settings → Log, or File → GEX log and
//! crash reports): what GEX wrote this time it ran, and the logs of the times it crashed,
//! kept by gex_player::startup.

use crate::docs::Tip as _;
use eframe::egui::{self, RichText};
use std::path::PathBuf;

use crate::theme;

fn crash_dir() -> PathBuf {
    crate::startup::crash_dir(&crate::startup::log_path())
}

/// The crash reports, newest first: (file, when it happened, what it says crashed).
pub fn crashes() -> Vec<(PathBuf, String, String)> {
    let mut v: Vec<(PathBuf, String, String)> = gex_core::disk::read_dir(crash_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .map(|p| {
            let secs: i64 = p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.split(' ').next()).and_then(|s| s.parse().ok()).unwrap_or(0);
            let when = chrono::DateTime::from_timestamp(secs, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
            let what = gex_core::disk::read_to_string(&p).ok().and_then(|t| t.lines().find_map(|l| l.split_once(crate::startup::CRASH_MARK).map(|(_, w)| w.to_string()))).unwrap_or_default();
            (p, when, what)
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}

/// A crash report newer than the last one looked at (for the notice when GEX starts).
pub fn unseen_crash() -> Option<String> {
    let newest = crashes().into_iter().next()?;
    let seen = gex_core::disk::read_to_string(crash_dir().join("seen.txt")).unwrap_or_default();
    let name = newest.0.file_name()?.to_string_lossy().into_owned();
    (seen.trim() != name).then(|| format!("GEX closed unexpectedly on {}: {}", newest.1, newest.2))
}

/// The crash reports have been looked at: no notice for them next time.
pub fn mark_seen() {
    if let Some((p, _, _)) = crashes().into_iter().next() {
        let _ = gex_core::disk::write(crash_dir().join("seen.txt"), p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    }
}

/// The page: this run's log, then the crash reports.
pub fn page(ui: &mut egui::Ui) {
    mark_seen();
    let id = egui::Id::new("gex log page");
    // Which report is shown (None: this run's log).
    let mut shown: Option<PathBuf> = ui.data(|d| d.get_temp::<Option<PathBuf>>(id)).flatten();
    let reports = crashes();
    ui.horizontal(|ui| {
        if ui.selectable_label(shown.is_none(), "This time").tip("What GEX has written to its log since it started").clicked() {
            shown = None;
        }
        ui.label(RichText::new(format!("Crash reports: {}", reports.len())).color(theme::text_dim()));
    });
    if !reports.is_empty() {
        egui::ScrollArea::vertical().id_salt("crash list").max_height(120.0).show(ui, |ui| {
            for (p, when, what) in &reports {
                let label = format!("{}  {}", when, what);
                if ui.selectable_label(shown.as_ref() == Some(p), label).tip("The log of that time, up to the crash").clicked() {
                    shown = Some(p.clone());
                }
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(id, shown.clone()));
    let file = shown.clone().unwrap_or_else(crate::startup::log_path);
    let text = gex_core::disk::read_to_string(&file).unwrap_or_else(|e| format!("(couldn't read {}: {})", file.display(), e));
    ui.horizontal(|ui| {
        if ui.button("Copy").tip("Copies all of it, to paste into a message or a bug report").clicked() {
            ui.ctx().copy_text(text.clone());
        }
        if ui.button("Open its folder").tip(file.parent().map(|d| d.display().to_string()).unwrap_or_default()).clicked() {
            if let Some(d) = file.parent() {
                crate::files::reveal(d);
            }
        }
        if let Some(p) = &shown {
            if ui.button(RichText::new("Delete this report").color(theme::bad())).clicked() {
                let _ = gex_core::disk::remove_file(p);
                ui.data_mut(|d| d.insert_temp::<Option<PathBuf>>(id, None));
            }
        }
    });
    ui.separator();
    egui::ScrollArea::both().id_salt("log text").auto_shrink([false, false]).stick_to_bottom(shown.is_none()).show(ui, |ui| {
        let mut t = text.as_str();
        ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
    });
}
