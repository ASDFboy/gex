//! Starting the editor safely (see gex_player::startup): its log is gex.log in GEX's settings
//! folder (build.log for a game started by Build).

use std::path::PathBuf;

pub use gex_player::startup::{mark_running, run};

pub fn log_path() -> PathBuf {
    // A game started by Build has a log of its own (it used to empty the editor's).
    let name = if std::env::var_os("GEX_STOP_ON_EOF").is_some() { "build.log" } else { "gex.log" };
    crate::state::config_dir().join(name)
}

pub fn init() {
    gex_player::startup::init("GEX", log_path());
}
