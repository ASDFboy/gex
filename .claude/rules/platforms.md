---
paths:
  - "crates/gex-export/**"
  - "crates/gex-android/**"
  - "crates/gex-ios/**"
  - "crates/gex-web/**"
  - "crates/gex-game/**"
  - "crates/gex-player/**"
  - "crates/gex-script/src/online.rs"
  - ".github/**"
---

# Platforms and exports

- GEX itself (the editor) is built and released for Windows and the web only: no gex-linux / gex-macos. CI may build an editor on a runner only to run an export check, never to publish.
- Exports (owner, 19 Dec 2026): Windows, Linux, web and Android only. macOS and iOS were dropped "for now" (annoying, not useful to him): not in the Export window or `gex --export`, and CI/releases build no gex-game-macos or gex-ios.zip. The library code stays (gex-export `macos`/`ios`, `bom`, crates/gex-ios, Game Center in gex-player) so they can come back; don't re-add them without asking.
- Achievements: Steam, Game Jolt, Newgrounds, Game Center (iOS/macOS, done via objc2-game-kit in gex-player), Google Play Games (Android: the player's java/ part, put in the export when the project has a Play Games project ID).
- Google Play Games: gex-android/java GexPlay (Google's libraries, R8 with -dontoptimize), play_games.rs over JNI with the NativeActivity (ndk-context's context is the Application). The Players CI check needs "GexPlay : starting with android.app.NativeActivity" in the log. Status 10 = not set up in the Play Console.
- A player must be GEX's own version: each one carries `<GEX player X>` (`gex_player::BUILD_MARK`), Export passes over a file without this version's (`this_version`), and the release stops when one is missing. (An old `players/gex-linux` beside GEX.exe made games that didn't know new commands.)
- The Linux player is built in an ubuntu:20.04 container (glibc 2.31); players.yml checks that and starts it on Ubuntu 22.04, Debian 12 and Fedora. A runner's own build doesn't start on older systems.
- Android manifest (.apk in `android.rs`, .aab in `aab.rs`: change both): INTERNET permission, target 36 (`ANDROID_TARGET`: Google Play raises what it takes every August), Back stays a key.
- The release starts `web-editor.yml` again once it's out: exports from the browser editor need the release's players.
- Not wanted: running exports on each platform as a test.

## Window and sound
- A game's window opens centred in what a taskbar at the bottom leaves (`fit_window` in play.rs), never larger than fits.
- Sounds go through the game's own mixer, lent to the sound device (`Output`/`Lent` in audio.rs): a lost device is opened again every 2 s; meanwhile sounds end, the music waits.
- The mouse stays where it last was when a finger lifts or the mouse leaves the window (`touch::Pointer`; the editor's Play does the same).

## Closing
- Everything holding the GPU is dropped in `on_exit` (wgpu's GL backend panics on Windows if dropped after the window); a panic after that is logged and exits quietly (`startup::CLOSING`).

## Before the first frame
- Until the game thread's first frame arrives, the player and the editor's Play draw `render::before_first_frame` (the blueprint's settings: background, cameras, environment, preloads, window; no objects. Dropping the cameras/environment too made the demo use 37 MB more): the blueprint's objects never show before on_create has run (a start screen made there would flash the game under it). Test: play.rs `blueprint_objects_wait_for_the_first_game_frame`.

## Frame pacing (idle_fps)
- The player and the editor's Play draw at the screen's rate (or fps_cap). With the project's `idle_fps` above 0, once 3 game frames in a row give an identical RenderList (`PartialEq`), nothing is pressed or held (keys, mouse, pads, egui events) and the picture can't move by itself (`paint::can_idle`: no 3D, post shaders, canvases, videos, or sprite shaders that use the time, unless a comment in the shader says `steps_per_second: N` with N up to idle_fps; renderer `settled()`), frames come at idle_fps; anything changing or pressed brings the full rate back at once. Default 0 (off): other games behave exactly as before. The stutter log ignores those waits (`HitchLog::rest`). Pad presses between two slow frames still count (gilrs ButtonPressed events).
- Android: the player hides the system bars (immersive, swipe shows them; gex-android screen.rs on the NativeActivity callbacks, main thread) and keeps the game clear of the display cutout (gex_player::safe_area, insets made the same on both sides since a 180° turn sends no event; black strip). The container has no NDK: an Android player change reaches an APK only through CI/a release.

## Web player and web editor
- Tasks (START/WAIT) can't have threads there: jlb's build.rs makes a pausable (async) copy of the functions on its `PAUSABLE` list, used for tasks and for calls more than 80 deep (a browser's stack fits ~600). Change the ordinary functions only; `cargo test --release --features inline-tasks` in third_party/jlb runs every case that way too.
- What the player says goes through `log` there (`print_line` in play.rs): stderr goes nowhere in a browser.
- Web exports: every file's address in the page carries the export's fingerprint (`?v=`), so a browser never mixes two exports. The web app's `sw.js` asks the web first and uses kept files only offline; it removes only this game's older copies and reloads pages opened from a pre-0.9.15 one.
- `stage_game` leaves out the project's top `export` and `target` folders, wherever the export goes.
