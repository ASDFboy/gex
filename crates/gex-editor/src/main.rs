//! gex: the editor, or (with --play) just the game.
//!
//!   gex                  the project library
//!   gex <project folder> open a project
//!   gex --play <folder>  run a project's main blueprint
//!   gex --export ...     export a game (see export_command)
//!
//! Exported games run gex-game (crates/gex-game), the player alone.

// No console window behind the editor on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod backups;
mod logs;
mod tutorial;
pub use gex_player::{gamepad, hitch, text, ui_layer};
mod code;
mod folds;
mod code_schemes;
mod export;
mod files;
mod panels;
mod preview;
mod startup;
mod state;
mod templates;
mod theme;
mod themes;
mod appearance;
mod theme_pick;
mod effects;
mod backdrop;
mod fx_script;
mod timeline;
mod tools;
mod vim;
mod gizmo;
mod launcher;
mod docs;
mod icons;
mod viewport;
mod poly_edit;
mod workspace;
mod sprites;
mod update;
mod github;
mod collab;
mod view_tools;
mod docks;
mod neo_ui;
mod prefabs;
mod sfx_ui;
mod online_ui;
mod asset_store;
mod pixel;
mod shortcuts;
mod shader_ui;
mod jlb_docs;
mod materials;
mod values;
mod sequence_ui;
mod inspector_mem;
mod color_pick;
mod outside;
mod undo_steps;
#[cfg(test)]
mod fixed_tests;
mod bg;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub use gex_player::{png_icon, GAME_ICON};

/// The GEX icon (the editor's window and taskbar).
pub const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// The editor's icon while the console holds errors nobody has looked at yet.
pub const ERROR_ICON: &[u8] = include_bytes!("../assets/error-icon.png");
/// The GEX logo (the project library).
pub const LOGO: &[u8] = include_bytes!("../assets/logo.png");

#[cfg(not(target_arch = "wasm32"))]
/// `gex --export <project folder> <windows|linux|web|android> <installer|portable|store> <to folder> [name]`:
/// exports like File → Export game does, without the window (the player for another system is
/// downloaded the first time, as there).
fn export_command(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;
    let usage = "gex --export <project folder> <windows|linux|web|android> <installer|portable|store> <to folder> [name]";
    let (Some(dir), Some(platform), Some(kind), Some(dest)) = (args.first(), args.get(1).and_then(|p| export::Platform::from_word(p)), args.get(2).and_then(|k| export::Kind::from_word(k)), args.get(3)) else {
        eprintln!("{}", usage);
        return ExitCode::FAILURE;
    };
    let project = match gex_core::project::Project::open(std::path::Path::new(dir)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e);
            return ExitCode::FAILURE;
        }
    };
    let name = args.get(4).cloned().unwrap_or_else(|| project.config.name.clone());
    let player = match export::local_player(platform) {
        Some(p) => Ok(p),
        None => {
            println!("downloading the {} player…", platform.label());
            export::download_player(platform)
        }
    };
    let r = player.and_then(|player| state::EditorState::new(project).export(std::path::Path::new(dest), platform, kind, &player, &name));
    match r {
        Ok((made, warnings)) => {
            for w in warnings {
                println!("note: {}", w);
            }
            println!("made {}", made.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", e);
            ExitCode::FAILURE
        }
    }
}

/// In a browser the page starts the editor (`web::start`).
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // An exported game's program (games exported before gex-game, or when it's missing): the
    // game's own startup, log and crash report, and its installer.
    if gex_player::desktop::is_installer(&args) || (args.is_empty() && gex_player::desktop::exported_game_dir().is_some()) {
        return gex_player::desktop::game_main(&args);
    }
    startup::init();
    if args.first().map(|a| a.as_str()) == Some("--export") {
        return export_command(&args[1..]);
    }
    if args.first().map(|a| a.as_str()) == Some("--play") {
        let dir = PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
        return match gex_core::project::Project::open(&dir) {
            Ok(p) => gex_player::desktop::play(p),
            Err(e) => {
                log::error!(target: "gex", "{}", e);
                std::process::ExitCode::FAILURE
            }
        };
    }
    let project = args.first().map(PathBuf::from);
    // The editor draws its own title bar buttons in the menu bar (more room for everything else).
    let mut opts = gex_player::desktop::options("GEX", [1500.0, 900.0]);
    opts.viewport = opts.viewport.with_decorations(false);
    if let Some(icon) = png_icon(ICON) {
        opts.viewport = opts.viewport.with_icon(icon);
    }
    startup::run(eframe::run_native("GEX", opts, Box::new(move |cc| Ok(Box::new(app::EditorApp::new(cc, project))))))
}
