---
name: headless-run
description: Run the GEX editor or a game headless in the Linux container (Xvfb), click, type and take screenshots. Use to verify a change by running GEX.
---
- Needs: `apt-get install xvfb xdotool imagemagick libxkbcommon-x11-0 libasound2-dev libudev-dev` and a current stable Rust (`rustup update stable`).
- `Xvfb :77 -screen 0 1600x900x24 &`, then `DISPLAY=:77 XDG_CONFIG_HOME=/tmp/gexcfg GEX_NO_UPDATE=1` (keeps settings out of the way).
- `target/release/gex <project>` opens the editor on a project; `gex --play <project>` plays it. `crates/gex-editor/src/demo` and `.github/ci/check-game` are ready-made projects (copy them first).
- Screenshot: `import -window root shot.png`. The container draws with llvmpipe at a few fps on big scenes: wait longer than you'd think.
- Click: `xdotool mousemove X Y; sleep 0.25; xdotool mousedown 1; sleep 0.12; xdotool mouseup 1` (a quick `xdotool click` is missed).
- Type: `w=$(xdotool search --name GEX | head -1); xdotool windowfocus $w; xdotool type --window $w 'text'`.
- No window, just a script check: `cargo run --release -p gex-script --example run_blueprint -- <project> res://<blueprint> <seconds> [keys]`.
- Game saves land in `~/.local/share/GEX/saves/<project name>/`.
- A building worktree in another folder can poison gex-assets' build-script include paths: `touch crates/gex-assets/build.rs`.
