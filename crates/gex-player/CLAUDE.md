# gex-player

The player every platform runs (`play.rs`), plus desktop startup, crash reports (`startup.rs`), the Windows installer (`install.rs`), Game Center. Tests: `cargo test --release -p gex-player`.

- Startup: everything holding the GPU is dropped in `on_exit`; a panic after that is logged and exits quietly (`startup::CLOSING`).
