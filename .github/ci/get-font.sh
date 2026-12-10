#!/bin/bash
# Installs DejaVu Serif (the check game's font) for this user, so exports bundle it:
# get-font.sh <this user's font folder>
set -euo pipefail
mkdir -p "$1"
tmp="${RUNNER_TEMP:-/tmp}/dejavu"
rm -rf "$tmp" && mkdir -p "$tmp"
curl -fsSL -o "$tmp/f.zip" https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.zip
# (Python rather than unzip: Windows runners no longer have unzip.)
py=python3; command -v python3 >/dev/null && python3 -c "" 2>/dev/null || py=python
"$py" - "$tmp/f.zip" "$1" <<'PY'
import sys, zipfile, os
with zipfile.ZipFile(sys.argv[1]) as z:
    name = next(n for n in z.namelist() if n.endswith('/ttf/DejaVuSerif.ttf'))
    open(os.path.join(sys.argv[2], 'DejaVuSerif.ttf'), 'wb').write(z.read(name))
PY
ls -l "$1/DejaVuSerif.ttf"
