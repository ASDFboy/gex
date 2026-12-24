//! The GEX game player, shared by the editor (`gex --play`) and every platform's player.

pub mod gamepad;
pub mod gpu_lost;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod game_center;
pub mod hitch;
pub mod keys;
pub mod pack;
pub mod paint;
pub mod play;
pub mod safe_area;
pub mod text;
pub mod touch;
pub mod ui_layer;

/// Scripts make and drop many small pieces of memory: with Windows' own allocator they took 1.2 to
/// 1.9 times as long (measured on a real game). Used by every GEX program for Windows.
#[cfg(windows)]
#[global_allocator]
static MEMORY: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The GEX version a player was built from, as text inside every player (the program, the .wasm,
/// the .so): Export reads it (`built_from`), so a game never goes into another version's player.
#[used]
static BUILD_MARK: &str = concat!("<GEX player ", env!("CARGO_PKG_VERSION"), ">");

/// What `BUILD_MARK` says in a player of this version. (Written in two parts, so the text looked
/// for isn't itself in the program.)
pub fn build_mark(version: &str) -> String {
    ["<GEX", " player ", version, ">"].concat()
}

/// Whether a player's bytes were built from this version of GEX.
pub fn built_from(player: &[u8], version: &str) -> bool {
    memchr::memmem::find(player, build_mark(version).as_bytes()).is_some()
}

/// Logs which GEX runs the game (and keeps the mark in the program).
pub fn log_version() {
    log::info!(target: "gex", "{}", std::hint::black_box(BUILD_MARK));
}

// (Shared by the desktop programs, the editor and its exports, also in a browser.)
/// A game's window when its project has no icon of its own.
pub const GAME_ICON: &[u8] = include_bytes!("../../gex-editor/assets/game-icon.png");

/// A .png as a window icon.
pub fn png_icon(png: &[u8]) -> Option<eframe::egui::IconData> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    Some(eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

/// A game's name as a file name (its program, its folder).
pub fn program_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        "game".into()
    } else {
        n
    }
}

// A game's own program on desktops: startup, the window, Windows installers.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub mod desktop;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub mod install;
// (also in the browser editor, which makes Windows installers)
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod setup;
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub mod startup;

/// How GEX sets up the graphics card (every player and the editor): compressed textures (BC7)
/// where the card has them, and no more of anything than the card can give (some phones and the
/// iOS simulator fall short of wgpu's usual minimums, which would stop the game from starting).
pub fn wgpu_configuration() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut c = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut c.wgpu_setup {
        let base = new.device_descriptor.clone();
        new.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut d = base(adapter);
            d.required_features |= adapter.features() & eframe::wgpu::Features::TEXTURE_COMPRESSION_BC;
            d.required_limits = d.required_limits.clone().or_worse_values_from(&adapter.limits());
            d
        });
    }
    c
}
