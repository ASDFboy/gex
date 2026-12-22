# Exporting games

**File → Export game…** makes a copy of your game that runs without GEX. Pick the system under
**For**, then **As**: an installer, or a portable copy that runs from wherever it's unzipped.
The game gets the icon from **File → Project settings** (or the GEX game icon when there's none).

Each system has a *player*: the part of GEX that runs games. On Windows and Linux it's
`gex-game`, the player without the editor (a fraction of GEX's size); Windows' GEX.zip has it
next to GEX.exe. Players that aren't there are downloaded from GEX's GitHub release the first time
you export for them (once for each version of GEX; they're kept in GEX's settings folder under
`players`) and checked against the release's SHA-256 list. There are no macOS or iOS exports (dropped for now;
their players aren't built). Without the internet, games for the
system you're on are made with GEX itself as their program, as before. Exporting needs no other
tools, accounts or SDKs.

A script error shows for a few seconds in a corner of a built or exported game (Project settings →
General: Show script errors in the game). If a game crashes, it says so with its own name and
keeps a log, `log.txt`, in its save folder.

| For | Installer | Portable |
|---|---|---|
| Windows | `Name Setup.exe` | `Name (Windows).zip`: the program and its `game` folder |
| Linux | `name_1.0.N_amd64.deb` (Ubuntu, Debian, Mint...) | `Name (Linux).zip`: the program and its `game` folder |
| Web | `Name (web app).zip`: a page browsers can install | `Name (web).zip`: a page |
| Android | `Name.apk` | (none: Android only runs installed apps), or `Name.aab` for Google Play |

The same from the command line (for scripts):
`gex --export <project folder> <windows|linux|web|android> <installer|portable|store> <to folder> [name]`.

Games from projects that mount other games' files (`hl2://`) don't include those files; Export
warns about the scripts and blueprints that use them.

## File names

Windows doesn't care about capitals in file names; Linux, Android and the web do. GEX finds the
file anyway (`res://Art/Hero.png` for `art/hero.png`), so a game that works on Windows works there.

## Fonts look the same everywhere

A font asked for by its name (`font: "Times New Roman"`) is a font installed on your computer.
Other computers, phones and browsers may not have it, so Export puts a copy of each one your
game names in the game (in `bundled-fonts`), and the game uses that copy wherever it runs. Text
looks exactly the same on every system. Export lists the fonts it included.

**Check each one's license allows sharing it.** Fonts that come with Windows or macOS (Times New
Roman, Arial, Segoe UI...) usually don't. Free fonts, such as those on Google Fonts, do: put the
.ttf in your project and use it by path (`font: "res://fonts/Lora.ttf"`), or install it and use
its name.

On phones and in browsers, a font that wasn't bundled (a game exported before GEX 0.7) is GEX's
own on every device alike.

## Windows

**Installer:** `Name Setup.exe` installs the game for whoever runs it (no administrator
password) into `%LOCALAPPDATA%\Programs\Name`, adds a Start menu shortcut (and a desktop one if
they tick the box), and an entry in Settings → Apps to uninstall it. Running a newer Setup over
it updates it. Uninstalling keeps the game's saves.

**Portable:** unzip anywhere (a USB stick too) and run `Name.exe`; nothing is installed.

Neither is code-signed (that needs a paid certificate), so the first time Windows may say it
"protected your PC": More info → Run anyway.

From a script: `"Name Setup.exe" --install-quiet [folder]` and `Name.exe --uninstall-quiet`.

## Linux

**Installer:** the .deb installs with the software manager (double-click it) or
`sudo apt install ./name_1.0.N_amd64.deb`, into `/opt/name`, with a menu entry, its icon, and a
command (`name`) to start it. The software manager (or `sudo apt remove name`) removes it.

**Portable:** unzip anywhere and run the program; nothing is installed. Unzipped with a zip
tool, the program keeps its "runnable" mark (even when the zip was made on Windows).

Games run on 64-bit Linux from 2020 on (glibc 2.31: Ubuntu 20.04, Debian 11, Mint 20, Fedora 32,
SteamOS and newer).

## Web

The zip holds `index.html`, the player (`gex_web.js`, `gex_web_bg.wasm`) and your game packed
into `game.gexpack`. Browsers don't run it straight from the disk (double-clicking `index.html`
won't work); it needs a web server:

- **itch.io:** upload the zip as an HTML game ("This file will be played in the browser"). Set
  the embed size to your game's width and height, or full screen.
- **GitHub Pages, Netlify, your own site:** upload the files in the zip.
- **To try it on your computer:** unzip it, and in that folder run `python -m http.server`, then
  open http://localhost:8000.

The page shows the game's name and a Play button (browsers only let a page play sound after a
click), then loads. Games draw with WebGPU where the browser has it and WebGL 2 elsewhere.
Saves (SAVE_DATA, display settings) are kept in the browser's storage for that site.

**Installable web app:** the same page, plus a web app manifest and a service worker. Chrome and
Edge show an Install button in the address bar, and Safari offers Add to Dock / Add to Home
Screen; installed, it opens in a window of its own with its icon, and plays without the
internet. It needs to be on https (itch.io and GitHub Pages are).

**When something goes wrong**, everything the game PRINTs and every script error is in the
browser's console (F12), and a game that stops says so on the page.

**Videos** play through the browser's own decoder (any .mp4 the browser plays).

**Multiplayer:** a game in a browser can join a game hosted by the Windows, Mac, Linux, Android
or iPhone version (it connects with a WebSocket, which the host takes on its usual port). It
can't host: browsers can't take connections. A page on http (or opened on the host's own
computer) joins `JOIN_GAME("192.168.1.20")` directly. A page on https (itch.io, GitHub Pages)
may only connect to secure `wss://` addresses: the host can get one for free with a tunnel,
such as Cloudflare's: `cloudflared tunnel --url http://localhost:7777` prints an address like
`https://name.trycloudflare.com`, and players join with `JOIN_GAME("wss://name.trycloudflare.com")`.
(That also lets players join over the internet without forwarding a port.)

## Android

**`Name.apk`** runs on Android 8 and newer, on phones and tablets with 64-bit ARM chips (nearly
all) and on x86-64 (emulators, Chromebooks). The game turns sideways when it's wider than it is
tall, and fills the screen. Copy it to the phone and open it (Android asks to allow installing
apps from that place), or with a cable: `adb install Name.apk`. itch.io and other stores that
take an .apk take it as it is.

It's signed with a key GEX makes on your computer the first time (`android-signing.pem` in GEX's
settings folder). **Keep that file:** a phone only installs a newer export of your game over the
old one when both are signed with the same key. Back it up if you'll be updating the game.

**`Name.aab`** (Google Play bundle) is what Google Play takes: upload it in Play Console, which
makes each phone's own app from it and signs them with Play's key (Play App Signing). It's
signed with your *upload key*, an RSA key GEX makes once (`android-upload-key.pem` in GEX's
settings folder): the first upload registers it, so keep it too. A Google Play developer account
is a one-time paid sign-up with Google; GEX doesn't need one for anything else.

A game may use the internet (multiplayer, score boards) without asking the player anything.

On phones, a touch acts as the mouse (MOUSE_X/Y, mouse clicks), and saves go in the app's own
storage.

## Videos

A Sprite2D's `video` (an .mp4) plays on every system. Windows and browsers decode it with their
own decoders (any .mp4 they play). macOS, Linux, Android and iOS use OpenH264, which plays
H.264 without B-frames: most encoders can be told to make that, for example
`ffmpeg -i in.mp4 -c:v libx264 -bf 0 -c:a aac out.mp4`. For a video that plays everywhere,
encode it that way.

## Players from source

The players are built by GitHub (`.github/workflows/players.yml`) for every release:
`gex-web.zip` (`cargo build -p gex-web --target wasm32-unknown-unknown`, then `wasm-bindgen --target web`),
`gex-android.zip` (`-p gex-android` with the Android NDK, for `aarch64-linux-android` and
`x86_64-linux-android`, 16 KB pages, with the NDK's `libc++_shared.so` beside it), and `gex-game-linux` (built on
Ubuntu 20.04, so it starts on older systems too). The same workflow exports a check game (`.github/ci/check-game`: a
video, and text in a font the export bundles) every way and runs it: in Chromium (as a page, as
an installed web app offline, and joining a multiplayer host), an Android emulator (the .apk,
and the .aab through Google's bundletool) and Linux (installed from the .deb); `windows.yml` installs, plays and uninstalls it on Windows.
