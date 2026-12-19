# gex-export

Exports a project for each platform, made here without the platforms' own tools. Tests: `cargo test --release -p gex-export --lib`. The web and Android start from that platform's player build plus the game's pack (`gex_player::pack`). `macos`, `ios` and `bom` are kept but unused: the editor no longer offers macOS/iOS exports and CI builds no players for them.
