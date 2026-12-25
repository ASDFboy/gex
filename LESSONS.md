# Lessons

Traps worth knowing before working on GEX. Read first; add one line when you hit a new one.

## JLB
- Assigning an outside variable inside a function makes a local: write `GLOBAL name = ...`. Changing a table entry (`t[k] = v`) is fine.
- `t += v` with a table `v` nests instead of appending: use `INSERT(t, v, -1)`.
- `FOR i IN a TO b` counts down when b < a: guard empty lists.
- `==` / `!==` are loose (`0 == NULL` is true): use `===` / `!===` when NULL matters.
- Tables are copied on assignment; `@param` passes by reference.
- SPAWN runs the new object's `on_create` at once: set the GLOBALs it needs first.
- `visible` only decides drawing: hidden objects still get mouse events.
- GEX reads each script file on its own (casing::source): anything worked out from "the script's names" must also look at the files linked to it through IMPORT (`casing::linked_names`), or a `def play()` in one file turns into the PLAY command in another.
- PRINT goes through a buffered writer in the interpreter: anything that hands control to the editor mid-script (the debugger's pause) must flush `it.out` first.
- `TRY {} FAIL {}` is a parse error: FAIL needs a name (`FAIL problem {`). Command guide examples run at top level, where LOCAL isn't allowed.
- iana-time-zone ignores `TZ` on Linux while chrono's offset follows it: DATE(TRUE) reads TZ first so zone and offset agree. macOS can name its zone "GMT" (not Area/Place).

## Editor
- A test blueprint without `format: 3` loads as an old file: 2D shapes' origins get rewritten to their middles (blueprint.rs upgrade_origins). Write `(format: 3, root: ...)`.
- Dialogs go through `theme::dialog`; settings pages take Ctrl+Z through `undo_steps::asked` (no Undo buttons of their own).
- GEX writes editor.ron (and other settings) back when it closes: stop it and wait before editing them for a test run.
- Headless tests: keys need `xdotool windowfocus` + `--window`; a viewport click starts (then drops) an undo step. `xdotool key Shift_R` (Control_R, Alt_R) also presses the left one: not a GEX bug.
- egui's ScrollArea is at least 64 px tall even with less room, and then draws over what's below it: `.min_scrolled_height(0.0)` in panels that can get squeezed (the Blueprint list did).
- Key names in tips and labels come from `shortcuts::tip`/`label` (never typed in text: people rebind keys). Counts use `theme::count` ("1 error", not "1 error(s)").

## Browser editor (wasm32)
- `wasm-opt` on the editor saved nothing and broke the page ("WebAssembly.Table.set(): Argument 1 is invalid"): not used.
- In a browser `std::env::temp_dir`, `Instant::now`, `SystemTime::now` and `thread::spawn` panic; `Path::exists`/`is_file`/`is_dir` quietly say no; `std::fs` fails. Use gex_core::disk, PathExt, gex_core::time, bg::spawn.
- Playwright's Ctrl+V pastes nothing in headless Chrome (even in a plain textarea): to test pasting, dispatch `new ClipboardEvent('paste', {clipboardData})` with `setData('text', ...)` on `document.activeElement`.
- A cross-origin frame (ogb2.net showing the editor) can't open folder pickers, and its browser storage is separate from the editor's own page.

- rapier 2D `ColliderBuilder::triangle` is one-sided in practice: bodies fell through or were pushed out the wrong side. Ramp tiles use `convex_hull` instead.
- rapier `update_as_oneway_platform` takes the normal in collider1's OWN frame (not world): a turned body made one-way platforms solid or let it through. Rotate it into that frame.
- A tile map's text can start with blank lines (empty top rows): never trim the start of it when reading.

## Speed
- Splitting a hot Rust file into modules can make it slower (release builds cut a crate into codegen units by module, and inlining across them is weaker): gex-script and jlb build as one unit (`Cargo.toml`). Check with `tools/look-speed-check.sh`.
- Anything the game thread sends the editor every few frames (tree, live GLOBALs) must cost only what shows: a whole `repr` of a big table took ~50 ms.
- look-speed-check: the first `record` after a fresh build can show a slow or broken editor-demo startup (cold disk cache, or the last window still closing); record again before calling it a regression.
- winit is vendored (third_party/winit) only for Android gamepads: when updating eframe/winit, re-apply the GEX patch in platform_impl/android/mod.rs + platform/android.rs (grep "GEX patch").
- Props (gex_core::propmap): anything kept from an object's properties must key on `props.ver()` (any change) or `names_ver()` (names/places only); `insert` of an identical value doesn't change `ver`, so never rely on a write to signal "something happened".
- Recording an old tag (git worktree) for look-speed-check into the same target dir as main leaves cargo reusing the other checkout's objects (path crates go by file times, same version number): give the old one its own CARGO_TARGET_DIR.
- Cloud timings wobble 30%: for script speed compare instruction counts (`valgrind --tool=callgrind` on `run_blueprint`), which repeat to a fraction of a percent; `perf` blames parse time on the statement after an IMPORT.
- Perf work: `perf` is at /usr/lib/linux-tools-*/perf; the stress example's fingerprint Debug-formatting and load show up in profiles: look under Game::step / render_list only.

- Windows is its own case for speed: its allocator made scripts 1.2 to 1.9 times slower (mimalloc now, gex-player lib.rs), and its full paths start with `\\?\`, so a cache keyed by path can miss every file there without any test on Linux noticing. A Windows runner with a real game shows what Linux doesn't.

## Graphics
- When the graphics card's driver restarts (Windows TDR, driver update), wgpu doesn't always call the device-lost callback (destroy only reports it on a poll): egui-wgpu's `Renderer::skips_frame` (failed staging buffer) is the sure sign; `gpu_lost::check` uses both. Test without a real crash: `GEX_TEST_LOSE_GPU=<seconds>`.

## Network
- curl with only `--max-time` sits on a stalled connection until that time runs out (15 min for updates), and `%{http_code}` is `000` when nothing answered: every curl GEX runs gets `--connect-timeout`/`--speed-limit`/`--speed-time` (update.rs `STALL`), downloads retry with `-C -`.
- Never run `cargo fmt` here: the code isn't rustfmt-formatted (long lines), it rewrites whole crates.

## Exports
- A program built on a new Linux needs that Linux's glibc: `objdump -T prog | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1` says which.
- Playwright's phone emulation (`deviceScaleFactor` on a context) doesn't scale the canvas's device pixels, so touches seem off: launch with `--force-device-scale-factor` and `viewport: null` instead.
- Two `&mut` paths to one struct (pausable code polled by a method of the thing it changes): the compiler assumes the other didn't write, even when it "works" in debug. `Interp::go_on` hides the pointer with `black_box`.
- In JLB, `GLOBAL x` inside a function reaches the script's x but also makes it the program-wide GLOBAL.x; to share only the script's own into a function, `x @= x`.
- cpal's ALSA thread retries a dead device without end (a million errors a second, a full core): audio.rs `Output` drops the stream and opens the device again. Test: run a game on a `pulseaudio -n` with a null sink, then kill and restart it.
- Headless Chromium without flags has no WebGPU and quietly falls back to WebGL: test web games both ways (`PW_WEBGPU=1` for .github/ci/webshot.js). Chrome's WGSL checks are stricter than naga's (texture reads in an `if`): `.github/ci/shader-check.js`; every shader GEX makes starts with `diagnostic(off, derivative_uniformity);`.
- A START task has its own OS thread on desktop and Android (inline in browsers): anything in a `thread_local!` (host command names, kept blueprints, tile caches) is empty there, and an `Rc` it still holds is dropped on that thread after it gave its turn away. New ones that a script can reach go in `jlb::host::on_task_end` (gex-script `commands::register`).
- wgpu ends the program for every refused call by default (a texture over 8192 a side, for one): gpu_lost.rs notes them and plays on, except for GEX's own shaders. Pictures are shrunk with `loader::fit_card` before they reach the card.
- A service worker that serves its kept files first plays the OLD export on the first visit after an update. Test updates by swapping the folder under a running server with one browser context, not only fresh visits.
- An open sound device playing silence isn't awake: some laptop amplifiers wait for a real signal (audio.rs `wake_signal`). A test machine records every sound and can't show this. To record a game on Windows CI: `LABSN/sound-ci-helpers` gives windows-latest a sound device, "CABLE Output" is what was played.
