//! Exports a project with a player, like the editor does (used by CI to try the players).
//! cargo run -p gex-export --example export -- <web|webapp|android|aab|ios> <project folder> <player> <out>
//! The player: the web player's folder; the Android player's folder (lib/<abi>/libgex_android.so);
//! the iOS player's GEX.app. Android apps are signed with a new key each time. GEX_PLAY_GAMES_ID
//! (a Google Play Games project id) puts Play Games in an Android app, as if the project had it.

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [kind, project, player, out] = a.as_slice() else {
        return Err("usage: export <web|android|ios> <project folder> <player> <out>".into());
    };
    let dir = std::path::Path::new(project);
    let p = gex_core::project::Project::open(dir)?;
    // As the editor does: the game as exported (fonts it names included), then packed.
    let stage = std::env::temp_dir().join(format!("gex-example-export-{}", gex_core::disk::pid()));
    let _ = std::fs::remove_dir_all(&stage);
    let (_, notes) = gex_export::stage::stage_game(&p, &stage, std::path::Path::new(out))?;
    for n in notes {
        println!("note: {}", n);
    }
    if let Ok(id) = std::env::var("GEX_PLAY_GAMES_ID") {
        let mut staged = gex_core::project::Project::open(&stage)?;
        staged.config.online.google_play_app = id;
        staged.save()?;
    }
    let text = std::fs::read_to_string(stage.join(gex_core::project::PROJECT_FILE)).map_err(|e| e.to_string())?;
    let pack = gex_player::pack::pack(&stage, &text)?;
    let _ = std::fs::remove_dir_all(&stage);
    let d = &p.config.display;
    let game = gex_export::Game { name: p.config.name.clone(), pack, icon: image::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../gex-editor/assets/game-icon.png")).ok().map(|i| i.to_rgba8()), landscape: d.width >= d.height, play_games: gex_export::PlayGames::from_player(std::path::Path::new(player), &std::env::var("GEX_PLAY_GAMES_ID").unwrap_or_else(|_| p.config.online.google_play_app.clone())) , version: p.config.version.clone() };
    let player = std::path::Path::new(player);
    let out = std::path::Path::new(out);
    match kind.as_str() {
        "web" | "webapp" => gex_export::web::export(out, player, &game, kind == "webapp"),
        "android" | "aab" => {
            let libs = gex_export::android::player_libs(player)?;
            if kind == "aab" {
                gex_export::aab::bundle(out, &libs, &game, &gex_export::aab::new_rsa_key("GEX test")?)
            } else {
                gex_export::android::export(out, &libs, &game, &gex_export::android::new_key("GEX test")?)
            }
        }
        "ios" => gex_export::ios::export(out, player, &game),
        k => Err(format!("{}: web, android or ios", k)),
    }?;
    println!("made {}", out.display());
    Ok(())
}
