#!/usr/bin/env bash
# Stream-thread probe job (2 Dec, not for merge), run from v2/ inside farm-exec. Reads the room, takes the Eden facts
# file of the 2 Dec gateway soak (read only, checked by its sha256 c0e1bb2b), builds release worldd, gatewayd and
# driver, then runs run.mjs at 1,000 agents (15 min uneven, 20 min even), 500 and 250 (8 min uneven, 10 min even each),
# each in its own new folder under this job's folder, and prints read.mjs's tables and the perf reports. Deletes
# nothing of its own; the world program manages its own folder as it always does.
set -u
J=$FARM_DATA/stream-thread-20261202
echo "job $J commit $(git rev-parse HEAD) $(date -u +%FT%TZ)"
echo "CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
mkdir -p "$J/bin"
echo "== room"
uptime
ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c
echo "perf: $(command -v perf || echo none); perf_event_paranoid $(cat /proc/sys/kernel/perf_event_paranoid)"
echo "== facts"
F=
for f in ../../../gateway-soak-20261202/src/.local/import-eden/eden-2026.facts.json "$(dirname "$(dirname "$FARM_DATA")")"/gateway-soak-20261202/*.json; do
  [ -f "$f" ] || continue
  s=$(sha256sum "$f" | cut -c1-64)
  echo "$s $f"
  case "$s" in c0e1bb2b*) F=$f; break ;; esac
done
[ -n "$F" ] || { echo "no facts file with sha c0e1bb2b: stopping"; exit 3; }
cp "$F" "$J/facts.json"
echo "== build $(date -u +%FT%TZ)"
cargo build --locked --release -p worldd -p gatewayd -p driver || exit 1
cp "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/release/gatewayd" "$CARGO_TARGET_DIR/release/driver" "$J/bin/"
sha256sum "$J/bin/"* "$J/facts.json"
for spec in "1000 900 1200 uneven:300:public-stream:30,even:300:public-stream:30,even:420:clock:30" \
  "500 480 600 even:300:public-stream:30" "250 480 600 even:300:public-stream:30"; do
  set -- $spec
  R=$J/n$1
  echo "== run $1 agents $(date -u +%FT%TZ)"
  uptime
  node tools/soak/stream/run.mjs "$R" "$J/facts.json" "$J/bin" "$1" "$2" "$3" "$4"
  echo "run exit $? $(date -u +%FT%TZ)"
  node tools/soak/stream/read.mjs "$R" | tee "$R/read.txt"
  for p in "$R"/perf-*.data; do
    [ -f "$p" ] || continue
    echo "== perf self $p"
    perf report -i "$p" --stdio --no-children --sort symbol --percent-limit 0.7 -g none > "$p.self.txt" 2>&1
    grep -v '^#' "$p.self.txt" | grep -v '^$' | cut -c1-200 | head -45
    echo "== perf children $p"
    perf report -i "$p" --stdio --children --sort symbol --percent-limit 3 -g none > "$p.children.txt" 2>&1
    grep -v '^#' "$p.children.txt" | grep -v '^$' | cut -c1-200 | head -45
  done
done
echo "job ended $(date -u +%FT%TZ)"
