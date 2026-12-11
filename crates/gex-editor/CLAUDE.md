# gex-editor

The editor (egui/eframe), binary `gex`. Tests: `cargo test --release -p gex-editor --bin gex`. Verify UI changes headless (headless-run skill).

- Everything the editor knows is `EditorState` (`state.rs`, `state/`). Undo is whole-tree snapshots: call `will_change` before an edit, or `begin_change`/`end_change` around a drag.
- Keys: every shortcut is an action in `shortcuts.rs`; never hard-code a key.
- Look: theme colours only (`theme.rs`, `themes.rs`); icons through `icons.rs`.
- Middle-click docs: mark UI with `docs::mark` so `docs::find` (and the tutorials) can point at it.
- A new file type (like `.sfx`): how it's listed and opened (`panels/assets.rs`), renamed with references fixed (`files.rs`, `state/files.rs`), and opened in a tab (`state/scripts.rs`); gex-assets `formats.rs` if the engine reads it.
- Sprite editor: `pixel/` (document, tools, canvas, tiles, slices, timeline, files, tab UI). The window, menus and settings windows: `app/`. EditorState's work by area: `state/` (blueprints, edit, play, watch, files, scripts, export, overrides, config).
- Browser editor (wasm32): files through `gex_core::disk` (std::fs on a computer; in memory in a browser, kept in IndexedDB by `web/index.html`'s gexStore), `PathExt` for exists/is_file/is_dir (Path's own always say no in a browser), clocks from `gex_core::time` (`std::time::Instant::now` and `SystemTime::now` panic there), background work through `crate::bg::spawn`. Anything only a computer has (processes, the system trash, the updater) is behind `#[cfg(not(target_arch = "wasm32"))]` with a browser way next to it in `web.rs` (zip import/download, folders in Chrome/Edge). Exports and Build work in the browser too: players come from the same site (`editor/players/v<version>/`, copied from the release by `web-editor.yml`), Build opens the game in a new tab (`web/play.html`), the result downloads. "Show in folder"/"Open with" download the folder (.zip) or file instead. HTTP goes through `web::http`/`web::get` (sync XHR, needs CORS). Build: `tools/web-editor.sh` (wipes its output folder); check: `.github/ci/web-editor-check.js`.
