# gex-export

Exports a project for each platform, made here without the platforms' own tools. Tests: `cargo test --release -p gex-export --lib`. The web, Android and iOS start from that platform's player build plus the game's pack (`gex_player::pack`).
