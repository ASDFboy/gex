//! gex-game: an exported game's program on Windows, Linux and macOS. Only the player (no
//! editor), so a game's download is a fraction of GEX's size. It plays the `game` folder next
//! to it (or `gex-game --play <folder>`), and on Windows is also the game's installer and
//! uninstaller (see gex_player::install).

// No console window behind the game on Windows (release builds).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    gex_player::desktop::game_main(&args)
}
