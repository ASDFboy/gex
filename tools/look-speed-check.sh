#!/bin/bash
# Look-and-speed check: does GEX still look, behave and run as before? Run before a release
# (and around big changes) on the same machine for both sides.
#
#   tools/look-speed-check.sh record <dir>             record this checkout (builds release first)
#   tools/look-speed-check.sh compare <before> <after> short PASS/FAIL summary, exit 1 on FAIL
#
# Records: what every blueprint of the demo, the CI check game and a heavy 2D scene prints over
# 10 game seconds (behaviour) and how long that takes (logic speed); heavy_scene_timing; the
# editor and the player headless (screenshots, startup, CPU, memory). Needs Xvfb, xdotool,
# ImageMagick, bc, python3. Takes about 5 minutes after the build.
set -u
cd "$(dirname "$0")/.."
REPO=$PWD

record() {
  local OUT; OUT=$(realpath -m "$1"); mkdir -p "$OUT/logic"
  local W=/tmp/gex-lsc; rm -rf $W; mkdir -p $W/p
  export DISPLAY=:78 XDG_CONFIG_HOME=$W/cfg XDG_DATA_HOME=$W/data GEX_NO_UPDATE=1
  git log -1 --format='%h %s' > "$OUT/info.txt"
  cargo build -q --release -p gex-editor --bin gex -p gex-script --example run_blueprint || exit 1
  local T=${CARGO_TARGET_DIR:-$REPO/target}; local GEX=$T/release/gex RUN=$T/release/examples/run_blueprint
  cp -r crates/gex-editor/src/demo $W/p/demo; cp -r .github/ci/check-game $W/p/check
  heavy_project $W/p/heavy
  : > "$OUT/logic-ms.tsv"
  for p in demo check heavy; do
    for bp in $(cd $W/p/$p && find . -name '*.jblueprint' | sed 's|^\./||' | sort); do
      local n=$p-$(basename $bp .jblueprint) s; s=$(date +%s%N)
      timeout 300 $RUN $W/p/$p "res://$bp" 10 "right@1-3,space@2-2.2" > "$OUT/logic/$n.log" 2>&1
      printf '%s\t%d\n' $n $(( ($(date +%s%N)-s)/1000000 )) >> "$OUT/logic-ms.tsv"
    done
  done
  : > "$OUT/heavy.txt"
  for i in 1 2 3; do cargo test -q --release -p gex-script --lib heavy_scene_timing -- --ignored --nocapture 2>&1 | grep -E '^frame' >> "$OUT/heavy.txt"; done
  pkill -f "Xvfb :78"; sleep 0.5; Xvfb :78 -screen 0 1600x900x24 &>/dev/null & local X=$!; sleep 1.5
  printf 'what\tstartup_ms\tcpu_pct\trss_mb\tpeak_mb\n' > "$OUT/perf.tsv"
  for p in demo check heavy; do
    run_one "editor-$p" 15 10 $GEX $W/p/$p
    run_one "play-$p" 6 6 $GEX --play $W/p/$p
  done
  kill $X
  echo "recorded $(cat "$OUT/info.txt") in $OUT"
}

# run_one <name> <settle s> <measure s> <command...>: start, time to window, screenshot, CPU, memory.
run_one() {
  local name=$1 settle=$2 meas=$3; shift 3
  local s e pid a b; s=$(date +%s%N); "$@" > /tmp/gex-lsc/$name.log 2>&1 & pid=$!
  for _ in $(seq 1200); do xdotool search --onlyvisible --name . >/dev/null 2>&1 && break; kill -0 $pid 2>/dev/null || break; sleep 0.05; done; e=$(date +%s%N)
  kill -0 $pid 2>/dev/null || { echo "$name did not start: see /tmp/gex-lsc/$name.log" >&2; printf '%s\tinf\tinf\tinf\tinf\n' $name >> "$OUT/perf.tsv"; return; }
  sleep $settle; case $name in play-heavy|play-check) ;; *) import -window root "$OUT/$name.png" ;; esac # those two move with the clock (sprites, a video)
  a=$(awk '{print $14+$15}' /proc/$pid/stat); sleep $meas; b=$(awk '{print $14+$15}' /proc/$pid/stat)
  printf '%s\t%d\t%s\t%s\n' $name $(( (e-s)/1000000 )) "$(echo "scale=1; ($b-$a)*100/$(getconf CLK_TCK)/$meas" | bc)" \
    "$(awk '/VmRSS/{r=$2}/VmHWM/{h=$2}END{printf "%d\t%d", r/1024, h/1024}' /proc/$pid/status)" >> "$OUT/perf.tsv"
  kill $pid; wait $pid 2>/dev/null; sleep 1
}

# The heavy_scene_timing scene as a project: 3 tile maps of 200x200, 1,500 scripted sprites with colliders.
heavy_project() {
  python3 -I - "$1" <<'P'
import sys, os, struct, zlib
d = sys.argv[1]; os.makedirs(d, exist_ok=True)
m = "\\n".join(",".join(str((i * 7) % 5) for i in range(200)) for _ in range(200))
k = ['(name: "Camera2D", kind: Some(Camera2D), transform: Some((position: (1500.0, 700.0, 0.0))))']
k += ['(name: "map%d", kind: Some(TileMap2D), props: {"tiles": Text("%s"), "tile_width": Num(16.0), "tile_height": Num(16.0), "tileset": Res("res://t.png")})' % (n, m) for n in range(3)]
k += ['(name: "s%d", kind: Some(Sprite2D), transform: Some((position: (%d.0, %d.0, 0.0))), scripts: ["res://s.jlb"], children: [(name: "Collider2D", kind: Some(Collider2D), props: {"width": Num(8.0), "height": Num(8.0)})])' % (i, (i % 60) * 50, (i // 60) * 50) for i in range(1500)]
open(f"{d}/main.jblueprint", "w").write('(root: (name: "Root", kind: Some(Object2D), children: [%s]))' % ",\n".join(k))
open(f"{d}/s.jlb", "w").write("def on_step(dt) {\n\tx += 1 * dt\n\tif len(colliding()) > 5 { y += 1 }\n}\n")
open(f"{d}/project.jproj", "w").write('(\n    name: "Heavy",\n    main_blueprint: "res://main.jblueprint",\n    window_size: (1280, 720),\n    mounts: [],\n)\n')
raw = b"".join(b"\0" + b"\xc8\xc8\xc8\xff" * 80 for _ in range(16))
c = lambda t, b: struct.pack(">I", len(b)) + t + b + struct.pack(">I", zlib.crc32(t + b))
open(f"{d}/t.png", "wb").write(b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">IIBBBBB", 80, 16, 8, 6, 0, 0, 0)) + c(b"IDAT", zlib.compress(raw)) + c(b"IEND", b""))
P
}

compare() {
  local B=$1 A=$2 out=""
  for f in "$B"/logic/*.log; do
    local n; n=$(basename "$f")
    cmp -s <(sed 's/^\[[0-9.]*\] //' "$f") <(sed 's/^\[[0-9.]*\] //' "$A/logic/$n" 2>/dev/null) || out+="behaviour: ${n%.log} prints something different (diff $f $A/logic/$n)"$'\n'
  done
  for f in "$B"/*.png; do
    local n d; n=$(basename "$f"); d=$(command compare -metric AE -fuzz 3% "$f" "$A/$n" "/tmp/diff-$n" 2>&1 >/dev/null)
    [ "${d%%.*}" = "0" ] || out+="look: $n differs in $d pixels (/tmp/diff-$n)"$'\n'
  done
  out+=$(python3 -I - "$B" "$A" <<'P'
import sys, re
b, a = sys.argv[1:]
def tsv(p): return {l.split("\t")[0]: l.rstrip("\n").split("\t")[1:] for l in open(p) if not l.startswith("what")}
def chk(name, x, y, tol, floor):
    if y > x * (1 + tol) + floor: print(f"speed: {name} {x:g} -> {y:g}")
lb, la = tsv(f"{b}/logic-ms.tsv"), tsv(f"{a}/logic-ms.tsv")
for k in lb: chk(f"{k} logic ms", float(lb[k][0]), float(la.get(k, ["inf"])[0]), .15, 50)
h = lambda p: min([float(x) for x in re.findall(r"frame.*?: ([0-9.]+) ms", open(p).read())] or [0])
r = lambda p: min([float(x) for x in re.findall(r"render list: ([0-9.]+) ms", open(p).read())] or [0])
chk("heavy frame ms", h(f"{b}/heavy.txt"), h(f"{a}/heavy.txt"), .15, .5)
chk("heavy render list ms", r(f"{b}/heavy.txt"), r(f"{a}/heavy.txt"), .15, .3)
pb, pa = tsv(f"{b}/perf.tsv"), tsv(f"{a}/perf.tsv")
for k, x in pb.items():
    y = pa.get(k, ["inf"] * 4)
    for i, (what, tol, floor) in enumerate([("startup ms", .15, 150), ("CPU %", .15, 3), ("memory MB", .10, 10), ("peak memory MB", .10, 10)]):
        chk(f"{k} {what}", float(x[i]), float(y[i]), tol, floor)
P
)
  echo "before $(cat "$B/info.txt") / after $(cat "$A/info.txt")"
  if [ -z "${out//[$'\n ']/}" ]; then echo "PASS: same behaviour and look, nothing slower"; else echo "FAIL:"; echo "$out" | sed '/^$/d;s/^/  /'; exit 1; fi
}

case "${1:-}" in
  record) record "${2:?dir}" ;;
  compare) compare "${2:?before}" "${3:?after}" ;;
  *) sed -n 2,11p "$0"; exit 2 ;;
esac
