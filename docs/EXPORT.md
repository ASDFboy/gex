# Exporting games

**File → Export game…** makes a copy of your game that runs without GEX. Pick the system under
**For**, a folder, and a name. The game gets the icon from **File → Project settings** (or the
GEX game icon when there's none).

Each system has a *player*: the part of GEX that runs games. The player for the system you're on
is GEX itself. The others are downloaded from GEX's GitHub release the first time you export for
them (once for each version of GEX; they're kept in GEX's settings folder under `players`) and
checked against the release's SHA-256 list. Exporting needs no other tools, accounts or SDKs.

| For | You get | How people play it |
|---|---|---|
| Windows | a folder: `Name.exe` and `game` | double-click `Name.exe` (zip the folder to share it) |
| macOS | `Name.app` (and `Name (macOS).zip` when exported from Windows) | the first time: right-click → Open, since it isn't signed by Apple |
| Linux | a folder: `Name` and `game` | run `Name` (`chmod +x Name` first if it came from Windows) |
| Web | a folder: `Name (web)` | put it on a web server, see below |
| Android | `Name.apk` | install it on the phone, see below |
| iOS | `Name.ipa` | sign it, then install it, see below |

Games from projects that mount other games' files (`hl2://`) don't include those files; Export
warns about the scripts and blueprints that use them.

## Web

The folder holds `index.html`, the player (`gex_web.js`, `gex_web_bg.wasm`) and your game packed
into `game.gexpack`. Browsers don't run it straight from the disk (double-clicking `index.html`
won't work); it needs a web server:

- **itch.io:** zip the folder's *contents* and upload the zip as an HTML game ("This file will be
  played in the browser"). Set the embed size to your game's width and height, or full screen.
- **GitHub Pages, Netlify, your own site:** upload the folder's files.
- **To try it on your computer:** in the folder, run `python -m http.server` and open
  http://localhost:8000.

The page shows the game's name and a Play button (browsers only let a page play sound after a
click), then loads. Games draw with WebGPU where the browser has it and WebGL 2 elsewhere.

Things that work differently in a browser:
- **Saves** (SAVE_DATA, display settings) are kept in the browser's storage for that site.
- **Fonts:** a browser has no installed fonts to borrow, so a font asked for by name (`font:
  "Times New Roman"`) falls back to GEX's own. Put the .ttf files your game uses in the project
  and use them by path.
- **Videos** (Sprite2D `video`) don't play yet.
- **Multiplayer** (HOST_GAME, JOIN_GAME) isn't available: browsers can't open the connections it
  uses.

## Android

`Name.apk` runs on Android 8 and newer, on phones and tablets with 64-bit ARM chips (nearly all)
and on x86-64 (emulators, Chromebooks). The game turns sideways when it's wider than it is tall.

It's signed with a key GEX makes on your computer the first time (`android-signing.pem` in GEX's
settings folder). **Keep that file:** a phone only installs a newer export of your game over the
old one when both are signed with the same key. Back it up if you'll be updating the game.

To install it: copy the .apk to the phone and open it (Android asks to allow installing apps from
that place), or with a cable: `adb install Name.apk`. The .apk also works for itch.io and other
stores that take one; Google Play wants an app bundle (.aab), which GEX doesn't make yet.

On phones, a touch acts as the mouse (MOUSE_X/Y, mouse clicks), and saves go in the app's own
storage. Videos don't play yet.

## iOS (iPhone and iPad)

`Name.ipa` isn't signed: Apple only lets iPhones run apps signed by someone with an Apple account.
There are two free ways and one paid one:

- **Sideloadly** (Windows or Mac, free) or **AltStore** (free): sign it with your own Apple ID
  and install it over a cable. Apps signed with a free Apple ID stop opening after 7 days; sign
  and install it again. A free account can have 3 such apps at a time.
- **Apple Developer Program** (paid, yearly): sign it for a year, share it with testers through
  TestFlight, or put it on the App Store.

iOS 15 and newer. Videos don't play yet, and as on Android a touch acts as the mouse.

## Players from source

The players are built by GitHub (`.github/workflows/players.yml`) for every release:
`gex-macos` (the editor for Apple Silicon and Intel Macs, ad-hoc signed), `gex-web.zip`
(`cargo build -p gex-web --target wasm32-unknown-unknown`, then `wasm-bindgen --target web`),
`gex-android.zip` (`-p gex-android` with the Android NDK, for `aarch64-linux-android` and
`x86_64-linux-android`, 16 KB pages) and `gex-ios.zip` (`-p gex-ios --target aarch64-apple-ios`,
put together by `.github/ci/ios-app.sh`). The same workflow exports the demo with each one and
runs it in Chromium, an Android emulator, the iOS simulator and on a Mac.
