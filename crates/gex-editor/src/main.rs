//! gex: the editor, or (with --play) just the game.
//!
//!   gex                  the project library
//!   gex <project folder> open a project
//!   gex --play <folder>  run a project's main blueprint

// No console window behind the editor on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
pub use gex_player::{gamepad, hitch, text, ui_layer};
mod code;
mod export;
mod files;
mod panels;
mod preview;
mod startup;
mod state;
mod templates;
mod theme;
mod timeline;
mod tools;
mod vim;
mod gizmo;
mod launcher;
mod docs;
mod icons;
mod viewport;
mod workspace;
mod sprites;
mod update;
mod github;
mod collab;
mod firewall;

use std::path::PathBuf;

use eframe::egui;

fn options(title: &str, size: [f32; 2]) -> eframe::NativeOptions {
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut wgpu_options.wgpu_setup {
        // Compressed textures (BC7: big pictures in a quarter of the video memory), when the
        // graphics card has them (every desktop one does); everything else as egui asks.
        let base = new.device_descriptor.clone();
        new.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut d = base(adapter);
            d.required_features |= adapter.features() & eframe::wgpu::Features::TEXTURE_COMPRESSION_BC;
            d
        });
    }
    eframe::NativeOptions {
        wgpu_options,
        viewport: egui::ViewportBuilder::default().with_title(title).with_inner_size(size).with_min_inner_size([640.0, 400.0]),
        renderer: eframe::Renderer::Wgpu,
        // Come back from run_native on errors (instead of eframe quietly exiting), so
        // startup::run can try another graphics API or say what went wrong.
        run_and_return: true,
        ..Default::default()
    }
}

/// The GEX icon (the editor's window and taskbar).
pub const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// A game's window when its project has no icon of its own.
pub const GAME_ICON: &[u8] = include_bytes!("../assets/game-icon.png");
/// The editor's icon while the console holds errors nobody has looked at yet.
pub const ERROR_ICON: &[u8] = include_bytes!("../assets/error-icon.png");
/// The GEX logo (the project library).
pub const LOGO: &[u8] = include_bytes!("../assets/logo.png");

/// A .png as a window icon.
pub fn png_icon(png: &[u8]) -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    Some(egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

/// The project's icon picture for the game's window, or the GEX game icon.
fn window_icon(p: &gex_core::project::Project) -> Option<egui::IconData> {
    let own = (!p.config.icon.is_empty()).then(|| {
        let vfs = gex_assets::Vfs::new(&p.dir, &p.config);
        gex_assets::load_image(&vfs, &p.config.icon).ok().map(|img| egui::IconData { rgba: img.pixels, width: img.width, height: img.height })
    });
    own.flatten().or_else(|| png_icon(GAME_ICON))
}

fn main() -> std::process::ExitCode {
    startup::init();
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // An exported game: the program sits next to a "game" folder; play it.
    if args.is_empty() {
        if let Some(dir) = export::exported_game_dir() {
            args = vec!["--play".into(), dir.to_string_lossy().into_owned()];
        }
    }
    if args.first().map(|a| a.as_str()) == Some("--play") {
        let dir = PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
        let mut project = match gex_core::project::Project::open(&dir) {
            Ok(p) => p,
            Err(e) => {
                log::error!(target: "gex", "{}", e);
                return std::process::ExitCode::FAILURE;
            }
        };
        // Display settings the game kept with SAVE_DISPLAY win over the project's.
        if let Some(d) = gex_script::extras::saved_display(&project.config.name) {
            project.config.display = d;
        }
        let title = project.config.name.clone();
        let d = &project.config.display;
        let mut opts = options(&title, [d.width as f32, d.height as f32]);
        if !d.vsync {
            opts.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
        }
        // The real size (in screen pixels, inside the screen) is set on the first frame:
        // the screen's scaling isn't known yet. A full-screen window gets no size at all, or
        // the OS shrinks it back to that size.
        let mut vp = egui::ViewportBuilder::default().with_title(&title).with_min_inner_size([160.0, 90.0]).with_resizable(d.resizable).with_fullscreen(d.fullscreen);
        if !d.fullscreen {
            vp = vp.with_inner_size([d.width as f32 * d.window_scale, d.height as f32 * d.window_scale]).with_clamp_size_to_monitor_size(true);
        }
        opts.viewport = vp;
        if let Some(icon) = window_icon(&project) {
            opts.viewport = opts.viewport.with_icon(icon);
        }
        return startup::run(eframe::run_native(
            &title,
            opts,
            Box::new(move |cc| {
                cc.egui_ctx.set_theme(egui::Theme::Dark);
                // A test build run from the editor: when the editor stops it (closes our
                // input), close like the window's X, so the game ends properly (saves written).
                if std::env::var_os("GEX_STOP_ON_EOF").is_some() {
                    let ctx = cc.egui_ctx.clone();
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ctx.request_repaint();
                    });
                }
                app::PlayerApp::new(project)
                    .map(|mut a| {
                        a.on_frame = Some(Box::new(startup::mark_running));
                        Box::new(a) as Box<dyn eframe::App>
                    })
                    .map_err(|e| e.into())
            }),
        ));
    }
    let project = args.first().map(PathBuf::from);
    // The editor draws its own title bar buttons in the menu bar (more room for everything else).
    let mut opts = options("GEX", [1500.0, 900.0]);
    opts.viewport = opts.viewport.with_decorations(false);
    if let Some(icon) = png_icon(ICON) {
        opts.viewport = opts.viewport.with_icon(icon);
    }
    startup::run(eframe::run_native("GEX", opts, Box::new(move |cc| Ok(Box::new(app::EditorApp::new(cc, project))))))
}
