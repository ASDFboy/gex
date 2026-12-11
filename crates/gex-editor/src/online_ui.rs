//! Project settings → Online: achievements, score boards, and the services they go to.

use eframe::egui::{self, RichText};
use gex_core::project::{Achievement, OnlineKeys, ScoreBoard, ONLINE_KEYS_FILE};

use crate::docs::Tip as _;
use crate::state::EditorState;
use crate::theme;

fn keys_path(st: &EditorState) -> std::path::PathBuf {
    st.project.dir.join(ONLINE_KEYS_FILE)
}

fn load_keys(st: &EditorState) -> OnlineKeys {
    gex_core::disk::read_to_string(keys_path(st)).ok().and_then(|t| ron::from_str(&t).ok()).unwrap_or_default()
}

/// A secret: dots until shown.
fn secret(ui: &mut egui::Ui, id: &str, value: &mut String, hint: &str) -> bool {
    let show_id = egui::Id::new(("show secret", id));
    let mut show: bool = ui.data(|d| d.get_temp(show_id)).unwrap_or(false);
    let r = ui.add(egui::TextEdit::singleline(value).password(!show).hint_text(hint).desired_width(260.0));
    if ui.small_button(if show { "Hide" } else { "Show" }).clicked() {
        show = !show;
    }
    ui.data_mut(|d| d.insert_temp(show_id, show));
    r.changed()
}

fn id_field(ui: &mut egui::Ui, v: &mut u32, tip: &str) {
    ui.add(egui::DragValue::new(v).speed(0.2)).tip(tip);
}

pub fn page(ui: &mut egui::Ui, st: &mut EditorState) {
    let keys_id = egui::Id::new(("online keys", st.project.dir.clone()));
    let mut keys: OnlineKeys = ui.data(|d| d.get_temp(keys_id)).unwrap_or_else(|| load_keys(st));
    let mut keys_changed = false;
    egui::ScrollArea::vertical().auto_shrink([false, true]).max_height(520.0).show(ui, |ui| {
        ui.label(
            RichText::new("Achievements and score boards for scripts: ACHIEVE(\"name\"), POST_SCORE(\"name\", score), on_achievement(name) and on_online(service, what, ok, message). They're always kept on the player's computer; set up a service below and they go there too (in Build and exported games). Save keeps changes.")
                .small()
                .color(theme::text_dim()),
        );
        let o = &mut st.project.config.online;
        ui.add_space(4.0);
        theme::title(ui, "Services");
        egui::Grid::new("online services").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(RichText::new("Newgrounds").strong()).tip("For games on newgrounds.com. Players sign in with ONLINE_LOGIN(\"newgrounds\") (games played on Newgrounds' site are signed in already). Medals and scoreboards are made on your project's API Tools page.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut o.newgrounds_app).hint_text("App ID, like 12345:AbCdEfGh").desired_width(200.0));
                keys_changed |= secret(ui, "ng", &mut keys.newgrounds_key, "encryption key (AES-128, base64)");
            });
            ui.end_row();
            ui.label(RichText::new("Game Jolt").strong()).tip("For games on gamejolt.com. Games played on Game Jolt (site or app) are signed in already; elsewhere use ONLINE_LOGIN(\"gamejolt\", name, game token). Trophies and score tables are made in your game's Game API page.");
            ui.horizontal(|ui| {
                ui.label("Game ID");
                id_field(ui, &mut o.gamejolt_game, "Your game's number on Game Jolt");
                keys_changed |= secret(ui, "gj", &mut keys.gamejolt_key, "private key");
            });
            ui.end_row();
            ui.label(RichText::new("Steam").strong()).tip("For games sold on Steam (Steamworks). Achievements are made in the Steamworks site; they unlock when the game runs from Steam.");
            ui.horizontal(|ui| {
                ui.label("App ID");
                id_field(ui, &mut o.steam_app, "Your game's Steam app id");
                ui.add(egui::TextEdit::singleline(&mut o.steam_lib_dir).hint_text("folder with steam_api64.dll (the Steamworks SDK's redistributable_bin)").desired_width(330.0))
                    .tip("Exports for Windows, macOS and Linux copy Steam's library from here, next to the game. It comes with the Steamworks SDK (sdk/redistributable_bin).");
            });
            ui.end_row();
            ui.label(RichText::new("Game Center").strong()).tip("Apple's achievements and leaderboards, on iPhone, iPad and Mac. The player signs in as the game starts (iOS asks once). Make them in App Store Connect, turn on Game Center for the app, and sign the app with a paid Apple Developer account.");
            ui.checkbox(&mut o.game_center, "Use Game Center (iOS and macOS exports)");
            ui.end_row();
            ui.label(RichText::new("Google Play Games").strong()).tip("Google's achievements and leaderboards, on Android. Make them in the Play Console (Grow → Play Games Services) and put the game's project id here: Export puts Play Games in the Android app, the player is signed in as the game starts, and ACHIEVE and POST_SCORE go to the ids below.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut o.google_play_app).hint_text("project id from the Play Console, like 123456789012").desired_width(260.0));
            });
            ui.end_row();
        });
        ui.label(RichText::new(format!("Keys are kept in {} next to the project file, which GEX keeps off GitHub. Exported games carry them, since they need them to talk to the services. itch.io has no achievement or score service, so on itch.io they stay on the player's computer.", ONLINE_KEYS_FILE)).small().color(theme::text_dim()));
        ui.add_space(8.0);
        theme::title(ui, "Achievements");
        let mut remove = None;
        egui::Grid::new("online achievements").num_columns(9).spacing([6.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Name (in scripts)", "Title", "Description", "Newgrounds medal", "Game Jolt trophy", "Steam API name", "Game Center id", "Google Play id", ""] {
                ui.label(RichText::new(h).small().color(theme::text_dim()));
            }
            ui.end_row();
            for (i, a) in o.achievements.iter_mut().enumerate() {
                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut a.name).hint_text("first_coin"));
                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut a.title).hint_text("First coin"));
                ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(&mut a.description));
                id_field(ui, &mut a.newgrounds, "The medal's id (0: not on Newgrounds)");
                id_field(ui, &mut a.gamejolt, "The trophy's id (0: not on Game Jolt)");
                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut a.steam).hint_text("ACH_FIRST_COIN"));
                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut a.game_center).hint_text("first_coin"));
                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut a.google_play).hint_text("CgkI…"));
                if ui.small_button("✖").tip("Remove this achievement").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            o.achievements.remove(i);
        }
        if ui.button("+ Achievement").clicked() {
            let n = o.achievements.len() + 1;
            o.achievements.push(Achievement { name: format!("achievement_{}", n), ..Default::default() });
        }
        ui.add_space(8.0);
        theme::title(ui, "Score boards");
        let mut remove = None;
        egui::Grid::new("online boards").num_columns(6).spacing([6.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Name (in scripts)", "Newgrounds scoreboard", "Game Jolt table", "Game Center leaderboard", "Google Play leaderboard", ""] {
                ui.label(RichText::new(h).small().color(theme::text_dim()));
            }
            ui.end_row();
            for (i, b) in o.boards.iter_mut().enumerate() {
                ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut b.name).hint_text("high_scores"));
                id_field(ui, &mut b.newgrounds, "The scoreboard's id (0: not on Newgrounds)");
                id_field(ui, &mut b.gamejolt, "The score table's id (0: the game's main table)");
                ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut b.game_center).hint_text("high_scores"));
                ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut b.google_play).hint_text("CgkI…"));
                if ui.small_button("✖").tip("Remove this board").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            o.boards.remove(i);
        }
        if ui.button("+ Score board").clicked() {
            let n = o.boards.len() + 1;
            o.boards.push(ScoreBoard { name: format!("board_{}", n), ..Default::default() });
        }
    });
    if keys_changed {
        let p = keys_path(st);
        if keys == OnlineKeys::default() {
            let _ = gex_core::disk::remove_file(&p);
        } else {
            let text = ron::ser::to_string_pretty(&keys, Default::default()).unwrap_or_default();
            if let Err(e) = gex_core::disk::write(&p, text) {
                st.status = format!("couldn't keep the keys: {}", e);
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(keys_id, keys));
}
