---
name: release
description: Release a new GEX version (bump, release notes, full checks, push main, watch CI). Use when the owner asks to release or ship.
---
1. Record the look-and-speed baseline on the last release's commit if none is kept: `git worktree add /tmp/gex-prev <tag>`; `CARGO_TARGET_DIR=/tmp/gex-prev-target /tmp/gex-prev/tools/look-speed-check.sh record /tmp/lsc-before` (its own target dir: sharing one with this checkout mixes the two builds up) (or use the copy of the script from this checkout). Record this checkout: `tools/look-speed-check.sh record /tmp/lsc-after`; `tools/look-speed-check.sh compare /tmp/lsc-before /tmp/lsc-after` must PASS, or every FAIL line must be an intended change.
2. Bump `version` in the root `Cargo.toml` (workspace.package).
3. Add "New in X:" at the top of `.github/release-notes.md`: plain language, what the owner would notice.
4. Run every check in CLAUDE.md (each test run takes minutes: background them).
5. Commit as ASDFboy (no co-author lines) and push main. CI (release.yml, players.yml, windows.yml) builds and publishes.
6. Watch CI: `gh api "repos/ASDFboy/gex/actions/runs?branch=main&per_page=6"`. Known quirks:
   - macOS jobs sometimes get cancelled with no log: `gh api -X POST repos/ASDFboy/gex/actions/runs/<id>/rerun-failed-jobs`.
   - The Players android job fails on "FATAL EXCEPTION" and needs `GexPlay : starting with android.app.NativeActivity` in the log (artifact `android-pictures` has `android-log.txt`).
   - The web check needs Chrome's software WebGL (`.github/ci/webshot.js`, `webapp.js` flags).
