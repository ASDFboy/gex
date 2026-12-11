# gex-script

The running game: `world/` (the Game, one frame at a time), `commands/` (engine commands), physics (rapier), audio, net, online. Tests: `cargo test --release -p gex-script --lib` (the `Game::from_blueprint` harness is in `tests.rs`). Script check without a window: `cargo run --release -p gex-script --example run_blueprint -- <project> res://<blueprint> <seconds>`.

- A new engine command: its line in `COMMANDS` (`commands/mod.rs`: name, inputs, one-line help), its arm in the group's file (`commands/<group>.rs`, groups as in `command_guide::GROUPS`), and its guide entry in `command_guide.rs` (a test fails without one and checks the example is valid JLB).
- The game runs on its own thread (`thread.rs`); the interpreter is single-threaded (`Rc`), so nothing here may be shared across threads.
- `heavy_scene_timing` (ignored test) times a big 2D scene: run it with `--ignored --nocapture` after touching per-frame code.
