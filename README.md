<img src="crates/gex-editor/assets/logo.png" width="64" height="64" alt="GEX logo">

# GEX

A 2D and 3D game engine with a GameMaker-style editor (a tab per blueprint), Godot-style blueprints, and game logic written in
[.jlb](https://github.com/ASDFboy/jlb-rust), using GameMaker-style events.

By ASDFboy. **[Website](https://asdfboy.github.io/gex/) · [Download](https://github.com/ASDFboy/gex/releases/latest)**

## Run it

Download it from [Releases](https://github.com/ASDFboy/gex/releases/latest). It's one program with
no installer, and the docs are inside it.

- **Windows 10 or 11:** `GEX.zip`; unzip it anywhere and run `GEX.exe`.
- **macOS 11 or newer** (Apple Silicon or Intel): `gex-macos`; in Terminal,
  `chmod +x gex-macos && xattr -c gex-macos && ./gex-macos`.
- **Linux** (x86-64, Vulkan or OpenGL): `gex-linux`; `chmod +x gex-linux && ./gex-linux`.

```
gex                       the start screen (your projects, new, open)
gex <project folder>      open a project in the editor
gex --play <folder>       run a project's main blueprint, no editor
```

Build from source (Rust 1.85+):

```
cargo run --release -p gex-editor              # the editor
cargo test --workspace                         # everything's tests
```

Exporting needs a player for each system. Desktop games run `gex-game` (crates/gex-game: the
player without the editor), found next to `gex` when it's there; the players
(`gex-game-windows.exe`, `gex-game-linux`, `gex-game-macos`, `gex-web.zip`, `gex-android.zip`,
`gex-ios.zip`) are attached to each release and downloaded by Export the first time they're
needed, checked against the release's SHA-256 list. A `players` folder next to `gex` with any of
them in it is used first. See
[docs/EXPORT.md](docs/EXPORT.md); the players' own builds are in `.github/workflows/players.yml`.

GEX keeps itself up to date: when the editor starts (and every 6 hours) it checks this
repository's latest release; a newer one is downloaded, checked against the release's SHA-256
list, put in place and a restart offered. Settings → Updates (on the start screen, or File → GEX settings) chooses whether it installs by itself,
asks first or doesn't check; the old version is removed once the new one starts. It uses the system's `curl`,
which Windows 10 and later have.

**On several computers.** Sign in to GitHub once in Settings (on the start screen, or File →
GEX settings), and tick **Keep it on GitHub** when making a project (or use Project settings →
GitHub for one you have). That project then lives in a private repository on your GitHub
account and saves to and loads from it by itself whenever it's open: what you save goes up
(checked every 20 seconds) and what you did on your other computers comes in (when the project
opens, every two minutes, and when it closes). On your other computers, signed in to the same
account, it's listed on the start screen; one click gets it. It uses Git (Git for Windows
signs in to GitHub in the browser and keeps the sign-in; GEX only remembers who you are, and
can install Git with winget). GEX's own per-computer state (`.gex/`), `export/` and files over
95 MB stay on each computer; changes from elsewhere wait while something here is unsaved; and
when both computers changed the same lines without syncing, the newer change is kept and the
other is put in "<project> (sync conflicts)" beside the project. Each computer keeps its own
Half-Life 2 and asset-folder locations.

New releases are built by GitHub: raise the version in `Cargo.toml` and push to `main` (or push the
`release` branch, or run Actions → Release) and it builds Windows and Linux, runs the tests, and
publishes `GEX.zip`, `gex-windows.exe`, `gex-linux`, `gex-macos`, the players and `SHA256SUMS`
under that version.

If the window stays blank or GEX closes straight away, the graphics driver may not like the
default graphics API: set the `WGPU_BACKEND` environment variable to `vulkan`, `dx12` or `gl`
and start it again.

## What's in it

- **Blueprints all the way down.** A blueprint is an object tree saved as a `.jblueprint` file. Any object can be
  an instance of another blueprint, with overrides on top; a blueprint whose root is an instance is an
  inherited blueprint. Instances are saved by reference, so editing `enemy.jblueprint` updates every
  enemy everywhere. Right-click a branch → **Save branch as blueprint** to make one.
- **2D:** sprites with sprite-sheet animation, text, cameras, trigger areas, physics bodies
  (dynamic / kinematic / static, boxes, circles, capsules), tilemaps painted in the editor with
  automatic collision and A* pathfinding, nine-slice sprites for panels and frames, and `DRAW_*`
  commands for quick shapes.
- **3D:** cubes, spheres, planes and models (glTF/GLB with skeletal animation, FBX, COLLADA,
  OBJ, 3DS, STL, PLY, MagicaVoxel, Source `.mdl` and `.bsp`), directional / point / spot lights with shadows, sky, fog, physics bodies
  and mesh collision.
- **UI:** panels, labels, buttons, text inputs, progress bars and images.
- **Sound:** sound effects, music, Sound objects (WAV, MP3, OGG, Opus, FLAC, AIFF, M4A, WebM and
  tracker music: MOD, XM, S3M, IT).
- **Pictures:** PNG, JPEG, GIF, WebP, BMP, TGA, TIFF, SVG, Photoshop PSD, DDS, EXR, HDR and more
  ([every format](docs/OBJECTS.md#file-formats)). Every picture in a game is loaded in the background
  when it starts, and big ones are kept compressed in video memory.
- **Video:** .mp4 videos on sprites, with their sound (Windows' own decoders on Windows).
- **Input:** keyboard, mouse and gamepads, with named input actions set in Project settings.
- **Particles:** a Particles2D object for sparks, smoke and trails (previewed live in the editor).
- **Scripting in .jlb.** Any number of scripts per object. A script's outside variables are that
  object's instance variables, `self` is the object, and events are functions with fixed names
  (`on_create`, `on_step(dt)`, `on_collide_start(other)`, `on_press_space`, `on_timer_<name>`,
  `on_pressed_<button>`, custom `on_<event>` via `SEND`/`EMIT`, and condition events:
  `when_x()` turning TRUE runs `on_x()`). Save data between runs with `SAVE_DATA`.
  See [docs/SCRIPTING.md](docs/SCRIPTING.md).
- **The editor:** a GameMaker-style tab per blueprint for placing and editing instances, with its
  scripts in small windows wired to their objects; a Monokai Black look,
  2D/3D view with move / rotate / scale tools, undo/redo, copy/paste, a Neovim-style
  `:` command line, optional Vim keys in the script editor, completion, go to definition,
  find/replace, find in files, breakpoints (with conditions and watches) and a debugger, a
  profiler, an animation Timeline, Play/Stop with live values in the inspector, and scripts that
  reload while the game runs. Its windows are tabs: keep several together in one window, or drag
  one into the tabs at the top to fill the whole area.
- **Project files:** the Assets panel makes folders, blueprints and scripts, imports files dropped on
  the window, and renames (fixing every blueprint and script that uses the file) or deletes (into a
  hidden `.trash` folder) with a right-click; every one of those can be undone. It previews
  pictures, models and sounds.
- **Export:** File → Export game makes a copy of the game that runs without GEX, for Windows,
  macOS, Linux, the web (a page for itch.io or any web server), Android (an .apk, or an .aab for
  Google Play) or iPhone and iPad (an .ipa to sign), as an installer (Setup.exe, .pkg, .deb, an
  installable web app) or a portable .zip, named as you like and with your icon. Fonts the game
  names go in with it, so it looks the same everywhere. [docs/EXPORT.md](docs/EXPORT.md)
- **Multiplayer games:** `HOST_GAME()` and `JOIN_GAME(address)` in scripts; shared objects
  (`NET_SPAWN`, `NET_SYNC`) stay in step between players' games, and `NET_EMIT` runs events in
  everyone's. See [Multiplayer](docs/SCRIPTING.md#multiplayer).
- **Work together, live:** File → Work together shares the open project; others join with your
  address and invite code and get a copy. Blueprints sync property by property, scripts letter
  by letter (two people can type in one script), saved files sync; everyone sees the others'
  tabs, pointers, selections and text cursors, and can chat, follow someone and play together.
  Encrypted, with view-only and remove for the host. See [docs/COLLABORATION.md](docs/COLLABORATION.md).
- **Half-Life 2 assets**, read in place from your own Steam install (`hl2://`): VPK archives,
  VTF textures, VMT materials, models, maps and sounds. They are never copied into exports.
  See [docs/HL2.md](docs/HL2.md).

## Editor keys

| Key | |
|---|---|
| F5 | play the game from its main blueprint (again: stop) |
| F6 | play the blueprint you're editing (again: stop) |
| F1 | the Command reference (on a command in a script: its page) |
| F8 / F10 | continue / step one line (paused at a breakpoint) |
| Ctrl+S | save everything |
| Ctrl+Z / Ctrl+Y | undo / redo |
| Ctrl+C / Ctrl+V / Ctrl+D | copy / paste / duplicate objects |
| Delete | delete the selected objects |
| 1 / 2 / 3 | move / rotate / scale tool |
| W A S D (Q / E) | move the editor camera (Shift: fast) |
| `:` | the command line (`:w`, `:q`, `:play`, `:add Sprite2D`, `:e blueprints/level.jblueprint`, `:branch`, `:vim`, `:2d`, `:3d`…) |
| Right-drag / middle-drag (or Shift+right-drag) / wheel | look around (3D) or pan (2D) / pan / zoom in the blueprint view |
| F12 or Ctrl+click | go to a function's definition (script editor) |
| Ctrl+H | find and replace (script editor) |
| Ctrl+F | find in every script and blueprint |

## Learn it

1. [Tutorial 1: the basics](docs/TUTORIAL-1-BASICS.md): objects, scripts, collisions, reusable
   blueprints, a score, a menu, export.
2. [Tutorial 2: going further](docs/TUTORIAL-2-ADVANCED.md): physics, tilemaps and pathfinding,
   animation, cameras, tweens and particles, UI, input actions, saving, 3D, first person,
   Half-Life 2 assets, debugging.
3. Reference: [every object](docs/OBJECTS.md), [every script event and command](docs/SCRIPTING.md),
   [graphics and physics settings](docs/SETTINGS.md) (all changeable from scripts while playing),
   [the built-in placeholder art](docs/PLACEHOLDERS.md) (`gex://`: 700 shapes, patterns, icons
   and more, ready to drag into a blueprint), [working on a project together](docs/COLLABORATION.md).

## Layout

| Crate | What it is |
|---|---|
| `crates/gex-core` | object tree, blueprint files and instancing, projects, input state, render extraction |
| `crates/gex-script` | runs .jlb scripts: events, engine commands, the game loop, the game thread |
| `crates/gex-assets` | the virtual file system: `res://`, mounted game installs, VPK, VTF, VMT, images |
| `crates/gex-render` | wgpu renderer: 2D sprites, lit 3D meshes, lines; draws to a texture |
| `crates/gex-editor` | the `gex` program: editor and player, built with egui |
| `third_party/jlb` | the .jlb interpreter (jlb-rust), with an embedding API added |

How the pieces fit: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Credits

Icons: [Silk](http://www.famfamfam.com/lab/icons/silk/) by Mark James and [Silk Companion](https://damieng.com/creative/icons/silk-companion-1-icons) by Damien Guard, Creative Commons Attribution 2.5; [Oxygen](https://github.com/KDE/oxygen-icons) by the KDE community, LGPL 3 (crates/gex-editor/assets/OXYGEN-LICENSE.txt).
