# GEX: working notes

How the owner (ASDFboy) wants GEX to work. Read this first, keep it up to date as decisions are
made, and follow it. Don't mention this file in conversation. Decided behaviour for one area is in
`.claude/rules/` (loads with that area's files); each crate's own notes are in its CLAUDE.md.
Traps already hit are in LESSONS.md: add one when something cost real time.

## Working rules

- Credit only "ASDFboy" (commits: `git -c user.name=ASDFboy -c user.email=57370309+ASDFboy@users.noreply.github.com`, no co-author lines; a hook enforces it). No real names or personal emails anywhere.
- Save tokens: batch the work, test only what changed while working, then one full build, test run and push at the end. Don't narrate.
- Free tools only; mind CPU/RAM (no idle redraws, no busy threads). Verify by running GEX (headless is fine, see the headless-run skill) before calling anything done.
- Games stay out of this repo. Don't install GEX builds on the owner's laptop (GEX updates itself).
- Prefer making a real game in GEX and fixing what gets in the way over adding breadth. Ask before starting new features; fix bugs found along the way.
- One switch, one job: never tie a feature to another switch (the owner calls this out; details in rules/objects.md).
- Not wanted: building one of his game areas to playable as a test.
- GEX itself ships for Windows and the web (the browser editor has every feature of the Windows one, from the same code; ogb2.net/gex.html, in ASDFboy/ogb2-net, shows it in a frame). Code that runs in the editor uses `gex_core::disk` (not `std::fs`), `PathExt` (`fs_exists`...), `gex_core::time`, and `crate::bg::spawn` (not threads), so it works in a browser too.

## Checks

- Tests: `cargo test --release -p gex-script --lib`, `-p gex-editor --bin gex`, `-p gex-core`, `-p gex-assets`, `-p gex-render`, `-p gex-player`, `-p gex-export --lib`; JLB's own: `cargo test --release` in `third_party/jlb`. Also `cargo check --release --target wasm32-unknown-unknown -p gex-web` and `cargo clippy --release --workspace`.
- Look and speed: `tools/look-speed-check.sh record <dir>` on main before a change and after it, then `compare` (PASS/FAIL: same script output, same screenshots, nothing slower or bigger). Run before every release.
- Game speed under load: `cargo run --release -p gex-script --example stress [scene...]` (9 scenes: thousands of scripted sprites, bodies, colliders, particles, 3D, spawning, a 50,000-sprite still world, timers/events). It prints ms per frame and fingerprints of logic and look: a speed change must leave every fingerprint the same (particles: compare "look (any order)"). Timings wobble ~10% in the cloud: compare before/after alternating, best of a few runs.
- Release: the release skill (bump `Cargo.toml`, "New in X:" atop `.github/release-notes.md`, checks, push main, watch CI).

## Map

| Crate | What it is |
|---|---|
| `gex-core` | Data model: objects, kinds and their properties, blueprints, projects, render lists, node shaders, sfx, tiles. No graphics, no scripting. |
| `gex-script` | The running game: world (events, self sync), engine commands, physics, audio, net, online, the game thread. |
| `gex-render` | wgpu renderer: draws a RenderList into a texture. |
| `gex-assets` | Where asset bytes come from: images, fonts/text, Aseprite, models, Source (VPK/VTF/VMT), built-in pack. |
| `gex-player` | The player every platform runs (desktop, web, Android, iOS), startup and crash reports, installer. |
| `gex-export` | Exports: Windows, Linux, web, Android APK/AAB (macOS/iOS code kept but not offered or built). |
| `gex-editor` | The editor (egui), binary `gex`; the same code is the browser editor (wasm32, `web.rs`, `web/index.html`, `tools/web-editor.sh`, published to GitHub Pages /editor/ by `web-editor.yml`). |
| `gex-android`, `gex-web`, `gex-game` | Thin per-platform player programs (`gex-ios` kept, not built). |
| `third_party/jlb` | The JLB interpreter (vendored; embedding patch in `third_party/jlb-rust-embed.patch`). `third_party/egui*`, `epaint`: patched egui (egui-winit + egui's `Key`: every key has a variant, see rules/scripting.md Input); `third_party/winit`: winit with Android gamepads kept (patch marked "GEX patch"). |

More in `docs/ARCHITECTURE.md` (data flow, where to look, extension points).
