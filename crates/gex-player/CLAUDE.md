# gex-player

The player every platform runs (`play.rs`), plus desktop startup, crash reports (`startup.rs`), the Windows installer (`install.rs`), Game Center. Tests: `cargo test --release -p gex-player`.

- Startup: everything holding the GPU is dropped in `on_exit`; a panic after that is logged and exits quietly (`startup::CLOSING`).
- Graphics card lost (driver restart): `gpu_lost.rs` notes it (no panic; egui-wgpu skips the frame) and the window closes and the program starts again (`startup::restart_after_gpu_loss`, at most 3 in a row; the editor autosaves and reopens its project; a Build waits for its new self so the editor still sees it). After a crash's message the program exits (no unwinding through driver clean-up: a second crash message).
