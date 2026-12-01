//! A web page: the web player (gex_web.js, gex_web_bg.wasm), its index.html with the game's
//! name, and the game's pack beside them. Put the folder on any web server (itch.io takes it
//! zipped); browsers don't run it straight from the disk.

use std::path::Path;

/// `player`: the web player's folder (gex_web.js, gex_web_bg.wasm, index.html).
pub fn export(dest: &Path, player: &Path, game: &crate::Game) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {}", dest.display(), e))?;
    for f in ["gex_web.js", "gex_web_bg.wasm"] {
        std::fs::copy(player.join(f), dest.join(f)).map_err(|e| format!("the web player's {}: {}", f, e))?;
    }
    let page = std::fs::read_to_string(player.join("index.html")).map_err(|e| format!("the web player's page: {}", e))?;
    let name = game.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    std::fs::write(dest.join("index.html"), page.replace("GEX_GAME_NAME", &name)).map_err(|e| e.to_string())?;
    std::fs::write(dest.join(gex_player::pack::FILE), &game.pack).map_err(|e| e.to_string())?;
    std::fs::write(dest.join("favicon.png"), game.icon_png(64, &[])).map_err(|e| e.to_string())?;
    Ok(())
}
