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

- GEX itself (the editor) is built and released for Windows only (and the web, once the browser editor exists): no gex-linux / gex-macos. Exports still cover every platform, so the game programs (gex-game-windows.exe, -linux, -macos) and the web/Android/iOS players are still released. CI may build an editor on a runner only to run an export check, never to publish.
- Achievements: Steam, Game Jolt, Newgrounds, Game Center (iOS/macOS, done via objc2-game-kit in gex-player), Google Play Games (Android: the player's java/ part, put in the export when the project has a Play Games project ID).
- Google Play Games: gex-android/java GexPlay (Google's libraries, R8 with -dontoptimize), play_games.rs over JNI with the NativeActivity (ndk-context's context is the Application). The Players CI check needs "GexPlay : starting with android.app.NativeActivity" in the log. Status 10 = not set up in the Play Console.
- Not wanted: running exports on each platform as a test.

## Closing
- Everything holding the GPU is dropped in `on_exit` (wgpu's GL backend panics on Windows if dropped after the window); a panic after that is logged and exits quietly (`startup::CLOSING`).
