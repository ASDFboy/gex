#!/bin/bash
# Blocks a git commit that credits anyone but ASDFboy (co-author or Claude lines).
cmd=$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("tool_input",{}).get("command",""))')
case "$cmd" in *"git "*commit*) ;; *) exit 0 ;; esac
if printf '%s' "$cmd" | grep -qiE 'co-authored-by|claude-session|generated with \[?claude'; then
  echo "GEX commits credit only ASDFboy: remove the co-author / Claude lines from the message." >&2
  exit 2
fi
exit 0
