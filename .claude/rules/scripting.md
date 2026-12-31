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

## Input
- The owner wants GEX to see every key and input a player can make. Every key has one GEX name (`gex_core::input::canonical` turns typed characters and other common names into it: "." → period, "?" → question, "esc" → escape, "cmd" → super, "kp5" → numpad5); a test checks every egui `Key` has a name that is its own canonical form (gex-player keys.rs).
- Keys come from `gex_player::keys::Keys` (player and editor alike): tracked by physical key, so a shifted character lets go with its key; letters/punctuation go by what they type (layouts), digits/numpad/left-right modifiers also by place; the typed character (Event::Text) is added too ("é"). Ctrl+C/X/V arrive as Copy/Cut/Paste on desktop: still "c"/"x"/"v".
- The egui patch (third_party/egui `Key`, third_party/egui-winit) adds the keys egui lacked (numpad's own, locks, media, browser, international); the browser side needs only egui's `Key::from_name` (it reads `KeyboardEvent.code`).
- "any", KEYS_DOWN(), KEYS_PRESSED(); mouse "back"/"forward"; MOUSE_WHEEL_X; wheel read raw (`keys::wheel`, unsmoothed, Shift/Ctrl don't change it, same per-notch size as before); "pad_home"/"pad_c"/"pad_z"; TOUCHES() works while playing in the editor too.
- VIEW_SIZE(): how much of the game shows in its own pixels (`viewport::ui_visible`, in FrameInput::view); touch controls at the window's edges need it (anchored UI objects sit further out than the resolution under expand).
- System info for games: DATE() is UTC, DATE(TRUE) the player's zone (offset in minutes, IANA zone name); PLATFORM() "windows"/"linux"/"mac"/"web"/"android"/"ios"; LANGUAGE() "en-US"; GEX_VERSION(). Games that must also run on older GEX wrap them in TRY.

## Timing, pausing, changing blueprint
- MOVEs between two physics steps add up (`move_body` starts from the body's next position), so on_step movement is the same at every frame rate.
- CHANGE_BLUEPRINT keeps music, VOLUME, held keys/buttons (no second on_press), and sounds of persistent objects; TIME_SCALE and PAUSE start normal (a carried TIME_SCALE(0) would freeze the next level). The target is loaded before the old one ends: a missing one is reported once and the game goes on. Fades run on real time.
- Paused: `Game::pausable` events (clicks too) and START tasks of paused objects wait; while_paused objects' tasks run (`run_tasks_but`).
- RAYCAST/RAYCAST_3D go through Collider2D/3D unless the optional last input `colliders` is TRUE (default kept so existing games' rays don't stop at areas). Before the first physics step they look in a throwaway world (`Physics::early`).
- ANIMATE called every frame on a finished one-shot stays on its last frame; called again after a gap it plays again.
- Canvas drawing with a picture still loading waits for it (`CanvasWait` in gex-render), then is drawn once, in order.
- neoScript: a row that sets one of the sheet's variables gets `name @= name` at the top of its event (shares the script's own; not GLOBAL, which is program-wide). Typed code rows follow JLB's own rules.
