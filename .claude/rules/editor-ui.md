---
paths:
  - "crates/gex-editor/**"
---

# Editor UI

## Shortcuts
- A Shortcuts page in GEX settings; any action in the engine can be rebound. Sprite editor defaults = Aseprite's, and they apply only while the sprite editor tab is active.
- Registry: `crates/gex-editor/src/shortcuts.rs` (scopes Everywhere / Blueprint view / Script editor / Sprite editor / Node shader editor; overrides in `shortcuts.ron` in GEX's config dir). New keys go there, never hard-coded.

## Conventions
- Dialogs: always `theme::dialog` (modal, title, main button + Cancel; Enter = main button except deleting, Esc/click outside = Cancel). No hand-made dialog windows.
- Undo: Edit → Undo / Ctrl+Z covers settings pages and the Data panel too (`undo_steps::route`/`asked`: the page changed after the blueprint, while showing, gets it). No per-page Undo buttons (Project settings keeps "Undo all").
- Small text is 10.5 pt (egui's 9 was too small). Main action of a window or dialog = `theme::primary_button`. Save buttons are plain text. Tabs drop GEX's own endings (.jblueprint, .jshader). Icon-only buttons always get a tip. Asset path fields use `panels::asset_field` (type, drop, or pick with the … button). Menu and button labels in sentence case; "…" when an entry opens a dialog. GEX Docs and JLB Docs are in both View and Help; the colour picker is on the menu bar and in Edit.

## Playing in the editor
- While playing with Play (not Build), tiny Pause and Next frame buttons sit between Play/Stop and Build, gone when stopped (`Playing.frozen`/`steps`; keys `pause` F7, `next_frame` Shift+F7). Paused = no frames are asked for and no redrawing; Next frame runs one 1/60 s frame.

## Asset browser
- Double-click: blueprints and text assets open in their editor; pictures open in the Sprite editor in a new tab.

## Icons
- Silk icons in the main menus (File/Edit/View). Context menus and the Sprite editor (Aseprite has none) left plain on purpose.
- Icon packs: Silk, used with discretion (only where an icon helps). Oxygen (KDE, LGPL) is the alternative: `icons.rs` TO_OXYGEN maps each Silk name GEX uses; add a mapping when using a new Silk icon.
- Tutorials (tutorial.rs): pop-ups point at what `docs::find` finds from the last frame's marks (`ui:`, `named:`, `tip:`, `tab:`); a step waits for Next or a condition. Tutorial projects live in config dir/tutorials, aren't remembered or backed up. `the_tutorials_games_work` checks their scripts.
- Backups: backups.rs (config dir/backups, keeps GEX settings → Editor's count, default 30; Assets → Earlier versions). Logs and crash reports: logs.rs.

## Themes (Appearance)
- Theme data in themes.rs (new fields need serde defaults that look exactly as before; empty maps skipped). Appearance page rows go through `color_row`/`slider`/`check`/`hit` so the search box finds them; anything else is hidden while searching (`searching()`).
- Find by clicking: theme_pick.rs (GEX's own surfaces note themselves through `effects::paint`/`note_own`; panels through `theme::panel_inside`). Panel colors: `theme::panel_frame` + `panel_inside`.
- Follow the system's light/dark: `themes::follow_system` each frame, choices in config dir/appearance-follow.ron.
- GEX settings → Editor: indent (tabs or 2/4 spaces), auto-close, open last project (not after a crash), undo steps per blueprint (default 200), backups kept.

## Hierarchy and blueprint view
- Hierarchy: Filter box (names, shows what matches are in), Shift+click range, Ctrl+click toggle; drop on a row's top/bottom edge = before/after, middle = child; the selection moves together. Eye/lock on hover (`editor_hidden`/`editor_locked` props, inherited by children): hidden = not drawn while editing (game unaffected), locked = view clicks/boxes pass through.
- View: drag on empty space = box select (Ctrl adds); F (`bp.frame`) shows the selection; Local switch (`bp.local`) = Move/Rotate along the object's own axes.
- Properties with several selected: a change goes to each selected object that has that property (`edit_like`), one undo step.
- Placing a blueprint with a placed one selected puts it beside it, not inside (`instance_blueprint`; `instance_blueprint_in` for an explicit parent). Anything that adds or finds an object ends with `st.select(...)`, never `st.selected = `.
- The Timeline's preview is not an edit: `timeline::end_preview` puts the blueprint back before any change, save, tab switch or play. Scrubbing by hand is an edit (its pose is what + Key records).
- Closing the window with unsaved changes asks (`EditorApp::before_closing`); closing a tab (cross or Ctrl+W) saves it.
