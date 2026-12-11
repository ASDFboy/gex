//! The Export game window, and its file and folder pickers.

use gex_core::disk::PathExt as _;
use super::*;

impl EditorApp {
    pub(super) fn export_window(&mut self, ctx: &egui::Context) {
        use crate::export::{Kind, Platform};
        type Done = Result<(std::path::PathBuf, Vec<String>), String>;
        type Fetch = std::sync::Arc<std::sync::Mutex<Option<Result<std::path::PathBuf, String>>>>;
        let Some(st) = &mut self.st else { return };
        if !st.show_export {
            return;
        }
        let mem = egui::Id::new("export folder");
        let mut folder: String = ctx.data(|d| d.get_temp(mem)).unwrap_or_else(|| st.project.dir.join("export").to_string_lossy().into_owned());
        let mut open = true;
        let mut result: Option<Done> = ctx.data(|d| d.get_temp(mem.with("result")));
        let mut pick: Platform = ctx.data(|d| d.get_temp(mem.with("platform"))).unwrap_or(Platform::current());
        let mut kind: Kind = ctx.data(|d| d.get_temp(mem.with("kind"))).unwrap_or(Kind::Installer);
        let mut name: String = ctx.data(|d| d.get_temp(mem.with("name"))).unwrap_or_else(|| st.project.config.name.clone());
        // A player being downloaded: which one, and its result when it's done.
        let mut fetch: Option<(Platform, Fetch)> = ctx.data(|d| d.get_temp(mem.with("fetch")));
        let mut go = false;
        let mut fetched = None;
        if let Some((p, f)) = &fetch {
            let done = f.lock().ok().and_then(|mut g| g.take());
            match done {
                Some(Ok(path)) => {
                    go = *p == pick;
                    fetched = Some(path);
                    fetch = None;
                }
                Some(Err(e)) => {
                    result = Some(Err(e));
                    fetch = None;
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        crate::docks::show(ctx, crate::docks::Pane::Export, &mut open, |ui| {
            ui.label("Makes a copy of your game that runs without GEX, for the system you pick.");
            egui::Grid::new("export grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("For");
                ui.horizontal_wrapped(|ui| {
                    for p in Platform::ALL {
                        ui.radio_value(&mut pick, p, p.label());
                    }
                });
                ui.end_row();
                let kinds = crate::export::kinds(pick);
                if !kinds.contains(&kind) {
                    kind = kinds[0];
                }
                ui.label("As");
                ui.horizontal_wrapped(|ui| {
                    for k in &kinds {
                        ui.radio_value(&mut kind, *k, k.label(pick));
                    }
                });
                ui.end_row();
                // (In a browser the game comes as a download instead.)
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.label("Folder");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut folder).desired_width(320.0));
                        if let Some(p) = browse_button(ui) {
                            folder = p;
                        }
                    });
                    ui.end_row();
                }
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
                ui.end_row();
                ui.label("Icon");
                if st.project.config.icon.is_empty() {
                    ui.label(RichText::new("the GEX game icon (set your own in File → Project settings)").color(theme::text_dim()));
                } else {
                    ui.label(&st.project.config.icon);
                }
                ui.end_row();
            });
            ui.label(RichText::new(kind.note(pick)).color(theme::text_dim()));
            match pick {
                Platform::Web => {
                    ui.label(RichText::new("Browsers only run it from a web server (itch.io, GitHub Pages...), not from files on your disk.").small().color(theme::text_dim()));
                }
                Platform::Android => {
                    ui.label(RichText::new(format!("Signed with a key made on this computer ({}). Keep it: phones only take an update to the app signed with the same key. To install, allow \"unknown apps\" on the phone, or use adb install.", crate::state::android_key_file().display())).small().color(theme::text_dim()));
                }
                Platform::Ios => {
                    ui.label(RichText::new("iPhones only run signed apps. Sign the .ipa with your Apple ID using a free tool like Sideloadly or AltStore (free signing lasts 7 days, then sign it again), or with a paid Apple Developer account for TestFlight and the App Store.").small().color(theme::text_dim()));
                }
                Platform::MacOs => {
                    ui.label(RichText::new("It isn't signed by Apple, so the first time, Mac users right-click it and choose Open.").small().color(theme::text_dim()));
                }
                Platform::Windows => {
                    ui.label(RichText::new("It isn't code-signed, so Windows may say it \"protected your PC\" the first time: More info → Run anyway.").small().color(theme::text_dim()));
                }
                _ => {}
            }
            let local = crate::export::local_player(pick);
            if local.is_none() && fetch.is_none() {
                ui.label(RichText::new(format!("The {} player is downloaded the first time (once for this version of GEX).", pick.label())).small().color(theme::text_dim()));
            }
            ui.add_enabled_ui(fetch.is_none(), |ui| {
                ui.add_space(4.0);
                if theme::primary_button(ui, "Export", theme::accent_dim()).clicked() {
                    result = None;
                    if local.is_some() {
                        go = true;
                    } else {
                        let f: Fetch = Default::default();
                        let f2 = f.clone();
                        let ctx2 = ui.ctx().clone();
                        crate::bg::spawn(move || {
                            let r = crate::export::download_player(pick);
                            if let Ok(mut g) = f2.lock() {
                                *g = Some(r);
                            }
                            ctx2.request_repaint();
                        });
                        fetch = Some((pick, f));
                    }
                }
            });
            if let Some((p, _)) = &fetch {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Downloading the {} player…", p.label()));
                });
            }
            if go {
                #[cfg(target_arch = "wasm32")]
                {
                    folder = "/tmp/export".into();
                    let _ = gex_core::disk::remove_dir_all(&folder);
                }
                let dest = std::path::Path::new(&folder);
                result = Some(match fetched.or_else(|| crate::export::local_player(pick)) {
                    None => Err(format!("the {} player isn't here", pick.label())),
                    Some(player) => st.export(dest, pick, kind, &player, &name),
                });
                #[cfg(target_arch = "wasm32")]
                if let Some(Ok((made, _))) = &result {
                    if let Err(e) = crate::web::download_made(made) {
                        result = Some(Err(e));
                    }
                }
            }
            match &result {
                Some(Ok((made, w))) => {
                    ui.horizontal(|ui| {
                        ui.colored_label(theme::good(), format!("Made {}", made.file_name().unwrap_or_default().to_string_lossy()));
                        #[cfg(not(target_arch = "wasm32"))]
                        if ui.small_button("Show").clicked() {
                            crate::files::reveal(made);
                        }
                        #[cfg(target_arch = "wasm32")]
                        if ui.small_button("Download again").clicked() {
                            let _ = crate::web::download_made(made);
                        }
                    });
                    for x in w {
                        ui.colored_label(theme::warn(), x);
                    }
                }
                Some(Err(e)) => {
                    ui.colored_label(theme::bad(), e);
                }
                None => {}
            }
        });
        ctx.data_mut(|d| {
            d.insert_temp(mem, folder);
            d.insert_temp(mem.with("platform"), pick);
            d.insert_temp(mem.with("kind"), kind);
            d.insert_temp(mem.with("name"), name);
            match fetch {
                Some(f) => { d.insert_temp(mem.with("fetch"), f); }
                None => { d.remove::<(Platform, Fetch)>(mem.with("fetch")); }
            }
            match result {
                Some(r) => { d.insert_temp(mem.with("result"), r); }
                None => { d.remove::<Done>(mem.with("result")); }
            }
        });
        if !open {
            st.show_export = false;
            ctx.data_mut(|d| d.remove::<Done>(mem.with("result")));
        }
    }
}

/// Every .jblueprint in the project, as res:// paths.
pub(super) fn blueprint_files(p: &Project) -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in gex_core::disk::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.fs_is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "jblueprint") {
                out.push(path);
            }
        }
    }
    let mut v = Vec::new();
    walk(&p.dir, &mut v);
    let mut r: Vec<String> = v.iter().filter_map(|x| p.path_to_res(x)).collect();
    r.sort();
    r
}

/// A "Browse…" button with the native folder dialog (Windows; elsewhere, type the path).
pub(super) fn browse_button(ui: &mut egui::Ui) -> Option<String> {
    #[cfg(windows)]
    {
        if ui.button("Browse…").clicked() {
            return rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
        }
    }
    #[cfg(not(windows))]
    let _ = ui;
    None
}
