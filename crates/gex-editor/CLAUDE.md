# gex-editor

The editor (egui/eframe), binary `gex`. Tests: `cargo test --release -p gex-editor --bin gex`. Verify UI changes headless (headless-run skill).

- Everything the editor knows is `EditorState` (`state.rs`, `state/`). Undo is whole-tree snapshots: call `will_change` before an edit, or `begin_change`/`end_change` around a drag.
- Keys: every shortcut is an action in `shortcuts.rs`; never hard-code a key.
- Look: theme colours only (`theme.rs`, `themes.rs`); icons through `icons.rs`.
- Middle-click docs: mark UI with `docs::mark` so `docs::find` (and the tutorials) can point at it.
- A new file type (like `.sfx`): how it's listed and opened (`panels/assets.rs`), renamed with references fixed (`files.rs`, `state/files.rs`), and opened in a tab (`state/scripts.rs`); gex-assets `formats.rs` if the engine reads it.
- Sprite editor: `pixel/` (document, tools, canvas, tiles, slices, timeline, files, tab UI). The window, menus and settings windows: `app/`. EditorState's work by area: `state/` (blueprints, edit, play, watch, files, scripts, export, overrides, config).
