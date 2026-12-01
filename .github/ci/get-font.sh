#!/bin/bash
# Installs DejaVu Serif (the check game's font) for this user, so exports bundle it:
# get-font.sh <this user's font folder>
set -euo pipefail
mkdir -p "$1"
tmp="${RUNNER_TEMP:-/tmp}/dejavu"
rm -rf "$tmp" && mkdir -p "$tmp"
curl -fsSL -o "$tmp/f.zip" https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.zip
unzip -q -j "$tmp/f.zip" '*/ttf/DejaVuSerif.ttf' -d "$1"
ls -l "$1/DejaVuSerif.ttf"
