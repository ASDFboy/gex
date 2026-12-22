//! gex-core: the parts of the engine everything else shares. No graphics, no scripting
//! here: just the object tree, blueprint files, projects, input state and render extraction.

pub mod autotile;
pub mod anim;
pub mod sfx;
pub mod fs;
pub mod disk;
pub mod time;
pub mod input;

/// Where GEX keeps things for this user (saves, logs, caches): %APPDATA% on Windows,
/// $XDG_DATA_HOME or ~/.local/share elsewhere, then GEX/ inside it.
pub fn user_data_dir() -> std::path::PathBuf {
    // In a browser: the page's own files.
    if cfg!(target_arch = "wasm32") {
        return std::path::PathBuf::from("/gex/data");
    }
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("GEX")
}
pub mod loading;
pub mod neo;
pub mod object;
pub mod project;
pub mod propmap;
pub mod props;
pub mod render;
pub mod blueprint;
pub mod sequence;
pub mod shapes;
pub mod settings;
pub mod shader_graph;
pub mod tiles;
pub mod tree;
pub mod variant;
pub mod video;

pub use glam;
pub use object::{Object, ObjectId, ObjectKind, Transform};
pub use tree::BlueprintTree;
pub use variant::Variant;

#[cfg(test)]
mod tests;
