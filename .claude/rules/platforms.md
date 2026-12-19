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
- Not wanted: running exports on each platform as a test.

## Closing
- Everything holding the GPU is dropped in `on_exit` (wgpu's GL backend panics on Windows if dropped after the window); a panic after that is logged and exits quietly (`startup::CLOSING`).
