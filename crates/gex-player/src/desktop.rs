//! A game's own program on Windows, Linux and macOS (gex-game, and the editor when it's an
//! exported game's program): finding the game next to it, playing it in a window, and its
//! Windows installer and uninstaller.

use gex_core::disk::PathExt as _;
use std::path::PathBuf;
use std::process::ExitCode;

use eframe::egui;

use crate::{install, startup};

pub use crate::{png_icon, program_name, GAME_ICON};

/// The project's icon picture for the game's window, or the GEX game icon.
fn window_icon(p: &gex_core::project::Project) -> Option<egui::IconData> {
    let own = (!p.config.icon.is_empty()).then(|| {
        let vfs = gex_assets::Vfs::new(&p.dir, &p.config);
        gex_assets::load_image(&vfs, &p.config.icon)
            .ok()
            .map(|img| egui::IconData {
                rgba: img.pixels,
                width: img.width,
                height: img.height,
            })
    });
    own.flatten().or_else(|| png_icon(GAME_ICON))
}

/// The game folder next to this program, when it's an exported game's program (`game`, or in
/// a Mac app `../Resources/game`).
pub fn exported_game_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    [dir.join("game"), dir.join("../Resources/game")]
        .into_iter()
        .find(|d| d.join(gex_core::project::PROJECT_FILE).fs_is_file())
}

/// The window options every GEX window starts from.
pub fn options(title: &str, size: [f32; 2]) -> eframe::NativeOptions {
    eframe::NativeOptions {
        wgpu_options: crate::wgpu_configuration(),
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(size)
            .with_min_inner_size([640.0, 400.0]),
        renderer: eframe::Renderer::Wgpu,
        // Come back from run_native on errors (instead of eframe quietly exiting), so
        // startup::run can try another graphics API or say what went wrong.
        run_and_return: true,
        ..Default::default()
    }
}

/// True when this program is a game's installer or is asked to uninstall one.
pub fn is_installer(args: &[String]) -> bool {
    install::setup_here().is_some()
        || matches!(
            args.first().map(|a| a.as_str()),
            Some("--uninstall" | "--uninstall-quiet")
        )
}

/// An exported game's installer (its Setup.exe) and uninstaller at work, when this program is
/// one: None otherwise.
pub fn installer(args: &[String]) -> Option<ExitCode> {
    let first = args.first().map(|a| a.as_str());
    let window = |vp: egui::ViewportBuilder| eframe::NativeOptions {
        viewport: vp,
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    if let Some(setup) = install::setup_here() {
        if first == Some("--install-quiet") {
            let r = crate::setup::open_setup(&setup).and_then(|(info, _)| {
                let dir = args
                    .get(1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| install::default_dir(&info));
                install::install(&setup, &dir, false, &mut |_| {})
            });
            return Some(match r {
                Ok(exe) => {
                    println!("installed {}", exe.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", e);
                    ExitCode::FAILURE
                }
            });
        }
        return Some(match install::InstallerApp::new(setup) {
            Ok(app) => {
                let vp = app.window();
                startup::run(eframe::run_native(
                    "Setup",
                    window(vp),
                    Box::new(move |cc| {
                        cc.egui_ctx.set_theme(egui::Theme::Dark);
                        Ok(Box::new(app))
                    }),
                ))
            }
            Err(e) => {
                eprintln!("{}", e);
                ExitCode::FAILURE
            }
        });
    }
    if matches!(first, Some("--uninstall" | "--uninstall-quiet")) {
        let Some(dir) = install::installed_here() else {
            eprintln!("this game wasn't installed by an installer");
            return Some(ExitCode::FAILURE);
        };
        if first == Some("--uninstall-quiet") {
            return Some(match install::uninstall(&dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{}", e);
                    ExitCode::FAILURE
                }
            });
        }
        let app = install::UninstallApp::new(dir);
        let vp = egui::ViewportBuilder::default()
            .with_title("Uninstall")
            .with_inner_size([420.0, 180.0])
            .with_resizable(false);
        return Some(startup::run(eframe::run_native(
            "Uninstall",
            window(vp),
            Box::new(move |cc| {
                cc.egui_ctx.set_theme(egui::Theme::Dark);
                Ok(Box::new(app))
            }),
        )));
    }
    None
}

/// Plays a project in a window of its own until it's closed.
pub fn play(mut project: gex_core::project::Project) -> ExitCode {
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
    // The real size (in screen pixels, inside the screen) is set on the first frame: the
    // screen's scaling isn't known yet. A full-screen window gets no size at all, or the OS
    // shrinks it back to that size.
    let mut vp = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_min_inner_size([160.0, 90.0])
        .with_resizable(d.resizable)
        .with_fullscreen(d.fullscreen);
    if !d.fullscreen {
        vp = vp
            .with_inner_size([
                d.width as f32 * d.window_scale,
                d.height as f32 * d.window_scale,
            ])
            .with_clamp_size_to_monitor_size(true);
    }
    if d.transparent {
        vp = vp.with_transparent(true);
    }
    opts.viewport = vp;
    if let Some(icon) = window_icon(&project) {
        opts.viewport = opts.viewport.with_icon(icon);
    }
    startup::run(eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            // A test build run from the editor: when the editor stops it (closes our input),
            // close like the window's X, so the game ends properly (saves written).
            if std::env::var_os("GEX_STOP_ON_EOF").is_some() {
                let ctx = cc.egui_ctx.clone();
                std::thread::spawn(move || {
                    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                });
            }
            crate::play::PlayerApp::new(project)
                .map(|mut a| {
                    a.on_frame = Some(Box::new(startup::mark_running));
                    Box::new(a) as Box<dyn eframe::App>
                })
                .map_err(|e| e.into())
        }),
    ))
}

/// A game's own program: installs or uninstalls it (Windows installers), or plays the game next
/// to it (or the one given with `--play <folder>`). Its log, and what a crash report points
/// to, is log.txt in the game's save folder.
pub fn game_main(args: &[String]) -> ExitCode {
    if is_installer(args) {
        startup::init("Setup", std::env::temp_dir().join("gex-setup.log"));
        return installer(args).unwrap_or(ExitCode::FAILURE);
    }
    let dir = match args.first().map(|a| a.as_str()) {
        Some("--play") => args.get(1).map(PathBuf::from),
        Some(d) if !d.starts_with('-') => Some(PathBuf::from(d)),
        _ => exported_game_dir(),
    };
    let Some(dir) = dir else {
        startup::init("Game", std::env::temp_dir().join("gex-game.log"));
        startup::message(
            "No game here",
            "This program plays the game in the \"game\" folder next to it, and there isn't one.",
        );
        return ExitCode::FAILURE;
    };
    match gex_core::project::Project::open(&dir) {
        Ok(p) => {
            startup::init(
                &p.config.name,
                gex_script::extras::save_dir(&p.config.name).join("log.txt"),
            );
            play(p)
        }
        Err(e) => {
            startup::init("Game", std::env::temp_dir().join("gex-game.log"));
            startup::message(
                "The game couldn't open",
                &format!("{}\n\n{}", dir.display(), e),
            );
            ExitCode::FAILURE
        }
    }
}
