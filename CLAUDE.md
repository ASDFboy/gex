# GEX: working notes

How the owner (ASDFboy) wants GEX to work. Read this first, keep it up to date as decisions are
made, and follow it. Don't mention this file in conversation.

## Working rules

- Credit only "ASDFboy" (commits: `git -c user.name=ASDFboy -c user.email=57370309+ASDFboy@users.noreply.github.com`, no co-author lines). No real names or personal emails anywhere.
- Save tokens: batch the work, test only what changed while working, then one full build, test run and push at the end. Don't narrate.
- Release: bump `Cargo.toml` version, notes under "New in X:" at the top of `.github/release-notes.md`, push main (CI publishes). Tests: `cargo test --release -p gex-script --lib`, `-p gex-editor --bin gex`, `-p gex-core`, `-p gex-assets`, `-p gex-render`, `-p gex-player`, `-p gex-export --lib`; JLB's own: `cargo test --release` in `third_party/jlb`.
- Free tools only; mind CPU/RAM (no idle redraws, no busy threads). Verify by running before calling anything done.
- Games stay out of this repo. Don't install GEX builds on the owner's laptop.
- Icons: the Silk icon set, used with discretion (only where an icon helps). Oxygen (KDE, LGPL) is the alternative pack: `icons.rs` TO_OXYGEN maps each Silk name GEX uses; add a mapping when using a new Silk icon.
- Prefer making a real game in GEX and fixing what gets in the way over adding breadth.

## Agreed work for 0.9 (the owner said yes to these; tick them off here as they're done)
- [x] Sprite editor slice tool (slices = picture parts: PictureSettings.parts, Sprite2D `part`). [x] Sprite editor tilemap layers (Layer.tiles; cels stay pixels, `Doc::retile` keeps them tiles; File → use on a TileMap2D).
- [x] Solid tiles on rotated tile maps. [x] 3D collider outlines while playing.
- [x] Google Play Games on Android (sign-in, achievements): gex-android/java GexPlay (Google's libraries, R8 with -dontoptimize), play_games.rs over JNI with the NativeActivity (ndk-context's context is the Application); the Players check needs "GexPlay : starting with android.app.NativeActivity". Status 10 = not set up in the Play Console.
- [x] Blueprint file format frozen: every old format keeps loading (tests with old files).
- [x] Autosave and backups of blueprints and scripts (backups.rs; config dir/backups, KEEP 30; Assets → Earlier versions).
- [x] GEX's log and crash reports viewable inside GEX (logs.rs; crash reports kept by gex_player::startup).
- [x] Performance test on a big tile map scene, and fixes (`heavy_scene_timing`, ignored test; COLLIDING keeps areas per event: world.rs AreaCache).
- [x] Tutorials: written ones removed; three interactive ones in GEX (tutorial.rs; start screen "Learn GEX" and Help menu). Pop-ups point at what `docs::find` finds from the last frame's marks (`ui:`, `named:`, `tip:`, `tab:`); a step waits for Next or a condition (script steps wait for clean, settled typing). 1 ends back at the start screen; 2 is kept as a project; 3 offers keep or leave. Tutorial projects live in config dir/tutorials, aren't remembered or backed up. `the_tutorials_games_work` checks the scripts they teach.
- Not wanted: building one of his game areas to playable as a test; running exports on each platform as a test.
- Not wanted: a built-in way for MOVE to slide plain objects along walls with their colliders. Movement is each game's own business (one system would limit what games can do).

## Decided behavior

### Origin (2D and 3D)
- An object's origin is a point of its own picture/box, in pixels (metres in 3D) from its top-left corner. That point sits at the object's position.
- The object turns and scales around its origin. Move/rotate/scale handles, the selection marker and script wires sit on it.
- Children are placed from the parent's origin point; the parent's origin does not move its children. Example: parent at 0,0 with origin 0,0; a 10x10 sprite at 0,0 with origin 5,5 looks centered on the parent.
- Origin has its own rotation (`origin_rotation`): children are placed turned by it; the object's own drawing doesn't turn.
- No "Centered" switch and no pivot_x/pivot_y: the origin replaces them. New sprites and 2D shapes start with the origin in the middle (16,16 for 32x32). Resizing keeps the origin's relative place.
- Inspector: a nine-point picker next to the origin fields (opens on hover) sets corners/edges/middle.
- Toolbar: an Object / Origin switch (default Object). In Origin mode, Move and Rotate move/turn the origin (drawing stays put, children follow); no Scale.
- Old blueprints (format < 2) are converted on load so nothing moves.

### Sprite editor
- UI, tools and keyboard shortcuts should match Aseprite closely (the owner's pixel-art workflow). Edits standard image formats and .aseprite; no custom formats.
- Done: Aseprite layout, keys, most tools (incl. polygon, curve, blur/jumble, text, polygonal lasso, slice), inks, brush type, tilemap layers.
- Slices mean picture parts: a Sprite2D shows one by name (`part`), nine-slice edges become its slice; kept as Aseprite slices or in .sprite settings.

### Shortcuts
- A Shortcuts page in GEX settings; any action in the engine can be rebound. Sprite editor defaults = Aseprite's, and they apply only while the sprite editor tab is active.
- Registry: `crates/gex-editor/src/shortcuts.rs` (scopes Everywhere / Blueprint view / Script editor / Sprite editor / Node shader editor; overrides in `shortcuts.ron` in GEX's config dir). New keys go there, never hard-coded.

### Scripting (JLB in GEX)
- Built-in commands may be typed in lowercase in GEX (the JLB language itself is unchanged). The user's own names win over a lowercase command name.
- Hovering a built-in shows its documentation. Script editor suggests command names while typing: nothing is inserted unless Tab is pressed, and inputs are shown only as a hint (never typed in).
- Dragging a script into an open script adds `IMPORT "res://..."` (skipped if already there).
- Docs windows (GEX and JLB): search looks inside every category, not just category names.
- Code folding: { } [ ] ( ) blocks spanning lines fold from an arrow in the gutter (arrows show while the mouse is near; a folded one always shows, with a "⋯" after the line that opens it). Folded lines stay in the text, drawn with no height (`folds.rs`); Up/Down step over them, an edit or a jump into them opens the fold. Kept per script in the project's `.gex/folds.ron`.
- Tab on a selection spanning lines indents each by one tab; Shift+Tab outdents (one tab or up to four spaces), the selected lines or the cursor's line (`script.indent` / `script.outdent` in shortcuts.rs).
- While playing in the editor, Assets → Data shows every GLOBAL variable's live value (the project's data first, then ones scripts made), read-only like Properties shows the selected object.

### Platforms
- Achievements: Steam, Game Jolt, Newgrounds, Game Center (iOS/macOS, done via objc2-game-kit in gex-player), Google Play Games (Android: the player's java/ part, put in the export when the project has a Play Games project ID).

### Node shaders
- `.jshader` (gex-core `shader_graph`: graph → WGSL; the renderer reads it wherever a .wgsl goes). Editor: `shader_ui.rs`. Must feel like the rest of GEX; Unreal-like boxes and wires.
- Styling: theme colours only (no hard-coded RGB); canvas = blueprint view gradient + grid; boxes = palette window/edge/shadow, header strip with the group's colour as a thin top bar; box list = hierarchy-like rows in a glass "Boxes" panel (click adds, drag onto the canvas places); WGSL and Preview in glass panels.

### Script coloring
- `code.rs` `highlight` must follow JLB's lexer exactly (raw multi-line "..." with no escapes; '...' with \n \t \' \" \\; 0x/exponent numbers; >> and >>> <<< comments) and GEX casing (lowercase built-ins coloured unless the script's own name, via `casing::own_names`).
- Code color schemes (`code_schemes.rs`) are chosen apart from the GEX theme (stored in code_colors.txt in the config dir; "" = the theme's own). Code that reads code colors uses `code_schemes::look()`, not `themes::current().code`.

### Closing
- Everything holding the GPU is dropped in `on_exit` (wgpu's GL backend panics on Windows if dropped after the window); a panic after that is logged and exits quietly (`startup::CLOSING`).

### Objects
- One switch, one job. Never tie features to another switch (the owner calls this out): `visible` only decides drawing (hidden things still collide, get mouse events, emit particles, run); `clickable` (every 2D object with an area, and Button) only decides mouse events; `lit` only decides lighting (2D sprites are lit per sprite in the shader, so unlit ones keep their layer); `solid`/`collision` only collision; Particles3D `glow` only bloom, `lit` only lighting. `disabled` (UI) is greyed + unusable, as UI toolkits mean it.
- Tile maps' cells are counted from where they're drawn (`content_matrix`, i.e. from the origin), everywhere: painting, TILE_AT, FIND_PATH, solids.
- Solid: Sprite2D, Canvas2D (`solid` + `solid_shape`), TileMap2D, Sprite3D (`solid`, thin box), Mesh3D (`collision`). Objects without a shape can't be solid.
- Object types: root prop `editor_object_type` (inspector switch on non-main blueprints' roots) puts the blueprint in + Object's "Your objects" column (2D/3D filtered like kinds) instead of + Instance; placing one makes an instance.
- Inspector: 3D rotations are yaw (y), pitch (x), roll (z); "Origin Rotation".
- Collider outline colour: view toolbar colour button (ViewTools.collider_color), editor and play.
- Undo: a viewport drag is one step (`begin_change`/`end_change`); a click with no move makes no step and keeps redo.

### Instances
- An instance (and each object inside one) follows its blueprint in everything not set on it; what's set on it (Object::overridden: property names, `@position` and the other transform parts, `@visible`) stays until reset with the undo-arrow button beside it in Properties. Edits mark what they change (state/overrides.rs compares with the undo step from before). Format 3 writes only the set transform parts (`placed`); older files' whole instance transforms keep the parts that differ from the blueprint, as set.

### Editor UI conventions
- Dialogs: always `theme::dialog` (modal, title, main button + Cancel; Enter = main button except deleting, Esc/click outside = Cancel). No hand-made dialog windows.
- Undo: Edit → Undo / Ctrl+Z covers settings pages and the Data panel too (`undo_steps::route`/`asked`: the page changed after the blueprint, while showing, gets it). No per-page Undo buttons (Project settings keeps "Undo all").
- Small text is 10.5 pt (egui's 9 was too small). Main action of a window or dialog = `theme::primary_button`. Save buttons are plain text. Tabs drop GEX's own endings (.jblueprint, .jshader). Icon-only buttons always get a tip. Asset path fields use `panels::asset_field` (type, drop, or pick with the … button). Menu and button labels in sentence case; "…" when an entry opens a dialog. GEX Docs and JLB Docs are in both View and Help; the colour picker is on the menu bar and in Edit.

### Playing in the editor
- While playing with Play (not Build), tiny Pause and Next frame buttons sit between Play/Stop and Build, gone when stopped (`Playing.frozen`/`steps`; keys `pause` F7, `next_frame` Shift+F7). Paused = no frames are asked for and no redrawing; Next frame runs one 1/60 s frame.

### Asset browser
- Double-click: blueprints and text assets open in their editor; pictures open in the Sprite editor in a new tab.

### Icons
- Silk icons in the main menus (File/Edit/View). Context menus and the Sprite editor (Aseprite has none) left plain on purpose.
