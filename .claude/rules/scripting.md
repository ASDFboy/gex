---
paths:
  - "crates/gex-script/**"
  - "third_party/jlb/**"
  - "crates/gex-editor/src/code*"
  - "crates/gex-editor/src/folds.rs"
  - "crates/gex-editor/src/vim.rs"
  - "crates/gex-editor/src/jlb_docs.rs"
  - "crates/gex-editor/src/neo_ui.rs"
---

# Scripting (JLB in GEX)

- Built-in commands may be typed in lowercase in GEX (the JLB language itself is unchanged). The user's own names win over a lowercase command name, and so do the own names of every script linked to it through IMPORT, either way and transitively (`casing::linked_names`; the editor's check and colouring use it too).
- A script's own names may have capitals in GEX (`Score`, `MAX_SPEED`, `addPoints`, `$Speed`): `jlb::host::any_case_names(true)`, turned on in `commands::register` (JLB alone still wants lowercase; its standalone repos are unchanged). A word in ALL CAPS that JLB/GEX knows stays that keyword or command; a mixed-case one (`Print`, `Move`) is the script's own name (an undefined one says "did you mean PRINT?").
- Scripts GEX writes (new script, Add event, prefabs) use `def` in small letters. Code that looks for a function line uses `casing::def_rest` (DEF/def, FUNC, GLOBAL DEF), never `strip_prefix("DEF ")`.
- Hovering a built-in shows its documentation. Script editor suggests command names while typing: nothing is inserted unless Tab is pressed, and inputs are shown only as a hint (never typed in).
- Dragging a script into an open script adds `IMPORT "res://..."` (skipped if already there).
- Docs windows (GEX and JLB): search looks inside every category, not just category names.
- Code folding: { } [ ] ( ) blocks spanning lines fold from an arrow in the gutter (arrows show while the mouse is near; a folded one always shows, with a "⋯" after the line that opens it). Folded lines stay in the text, drawn with no height (`folds.rs`); Up/Down step over them, an edit or a jump into them opens the fold. Kept per script in the project's `.gex/folds.ron`.
- Tab on a selection spanning lines indents each by one tab; Shift+Tab outdents (one tab or up to four spaces), the selected lines or the cursor's line (`script.indent` / `script.outdent` in shortcuts.rs).
- While playing in the editor, Assets → Data shows every GLOBAL variable's live value (the project's data first, then ones scripts made), read-only. Properties shows the selected object's live values and can change them (position, rotation, scale, Visible, numbers, switches, colors, text): the change goes into the running game (`ToGame::Edit`, `Game::live_edit`) for that run only.

## Script coloring
- `code.rs` `highlight` must follow JLB's lexer exactly (raw multi-line "..." with no escapes; '...' with \n \t \' \" \\; 0x/exponent numbers; >> and >>> <<< comments) and GEX casing (lowercase built-ins coloured unless the script's own name, via `casing::own_names`).
- Code color schemes (`code_schemes.rs`) are chosen apart from the GEX theme (stored in code_colors.txt in the config dir; "" = the theme's own). Code that reads code colors uses `code_schemes::look()`, not `themes::current().code`.

## Which child fired a parent's event
- Events a child reports up to its parent's script take an optional extra last input naming the child (its name, not path: only direct children speak for a parent). `on_collide_start/on_collide/on_collide_end(other, part)`: decided per script by how many inputs its handler declares (`Game::part_scripts`); with `part` they come once per touching child, without it once per object touched, as before. `on_clip_end(clip, animator)`. `COLLIDING(child)` gives what that child touches. Mouse events: only a handler that declares the extra last input (`on_mouse_enter(part)`, `on_clicked(button, part)`...) hears its script-less 2D children, once per child (`Game::object_mouse`, `hovered_parts`); without it nothing changes. The owner stressed OPTIONAL: never make it default. neoScript triggers keep `(other)`.

## Engine commands
- Every command has a guide entry (`command_guide.rs`; a test checks it). Built-in names may be typed lowercase (`casing.rs`).
- Not wanted: a built-in way for MOVE to slide plain objects along walls with their colliders. Movement is each game's own business.
- Frame order = `gex_core::sequence` (Assets → Sequence tab, `sequence_ui.rs`; saved as `sequence` in project.jproj, left out when default). `Game::step` runs `Sequence::frame()`: script stages move, engine work (`Engine::*`) keeps its slot; the default must stay exactly the old order. "Scripts that go first" ranks objects in `with_handler` (cached, so free per frame) and `when_` checks (now tree order, were HashMap order).
