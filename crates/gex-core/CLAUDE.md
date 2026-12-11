# gex-core

The data model everything shares; no graphics, no scripting (it must build for wasm). Tests: `cargo test --release -p gex-core`.

- A new object kind: `object.rs` (the `ObjectKind` variant, `name`/`from_name`, `is_2d`/`is_ui`/`is_3d`, `default_props`, `default_origin`), `props.rs` (each property's section, range and help line), `render.rs` (what it draws). Then the compiler and `grep -rn 'ObjectKind::<a similar kind>'` find the rest: gex-script `world/`, `hit.rs`, `physics.rs`; gex-editor `viewport.rs`, `panels/inspector.rs`, `icons.rs`; gex-player `ui_layer.rs` for UI kinds.
- Blueprint files: the format is frozen; every old format must keep loading (`testdata/blueprints/format*`, tests in `tests.rs`). A new format version converts on load.
