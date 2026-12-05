#!/usr/bin/env bash
# What one world with no Souls holds, served alone (M12, #5511; README.md). A test box only, never production.
# usage: run.sh <worldd> <facts.json> <world> <label> [ENV=VAL ...]
#   <worldd>  a worldd built with `--features heap-count` or `--features heap-profile` (or neither: smaps only)
#   <world>   the world's folder name under $OUT, seeded from <facts.json> once and served again by later runs
#   <label>   names this run's files in $OUT: <label>.log, <label>.smaps and, for a profile build, <label>.dhat.json
#   ENV=VAL   more environment for `worldd serve`
# env: OUT (.local/memory under the repository), ENTRIES (content/kinds), SEED (the worldd that seeds; <worldd>),
#   SOULS (0), SETTLE (40 s after the world listens), STARTS (1: how many starts; the last one is measured)
# Prints the process's memory by map, its threads, and the heap lines (one per start-up stage, then settled ones).
set -u
T=$'\t'
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
[ $# -ge 4 ] || { sed -n 2,10p "$0" | sed 's/^# \{0,1\}//'; exit 2; }
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
facts=$2 wname=$3 label=$4
shift 4
OUT=${OUT:-$root/.local/memory} SETTLE=${SETTLE:-40} STARTS=${STARTS:-1}
mkdir -p "$OUT"
W=$OUT/$wname log=$OUT/$label.log
if [ ! -f "$W/world.json" ]; then
  "${SEED:-$bin}" seed --facts "$facts" --dir "$W" --entries "${ENTRIES:-$root/content/kinds}" --souls "${SOULS:-0}" \
    > "$OUT/seed-$wname.log" 2>&1 || { echo "seed failed: $OUT/seed-$wname.log"; tail -5 "$OUT/seed-$wname.log"; exit 1; }
  echo "seeded $wname: $(du -sh "$W" | cut -f1)"
fi
P=
trap '[ -n "$P" ] && kill "$P" 2>/dev/null' EXIT
for n in $(seq "$STARTS"); do
  rm -f "$W.sock" "$OUT/$label.dhat.json"
  env WORLDD_HEAP_SETTLE="$SETTLE" WORLDD_HEAP_OUT="$OUT/$label.dhat.json" "$@" \
    "$bin" serve --dir "$W" --socket "$W.sock" > "$log" 2>&1 &
  P=$!
  # Rest: the profile build says so when it has written its profile; the others after $SETTLE s past listening.
  for _ in $(seq 36000); do
    grep -q "^heap${T}profile written" "$log" 2>/dev/null && break
    if grep -q "^heap${T}settled+${SETTLE}s" "$log" 2>/dev/null && ! grep -q "max_B=" "$log"; then break; fi
    if ! grep -q "^heap${T}" "$log" && grep -q "^start-up: listening" "$log"; then sleep "$SETTLE"; break; fi
    kill -0 "$P" 2>/dev/null || { echo "worldd ended: $log"; tail -5 "$log"; exit 1; }
    sleep 1
  done
  if [ "$n" = "$STARTS" ]; then
    echo "== $label world=$wname start=$n $*"
    # No /proc on macOS (#6010): the heap lines only.
    if [ -d "/proc/$P" ]; then
      grep -E "^(VmHWM|VmRSS|RssAnon|RssFile|Threads)" "/proc/$P/status" | tr '\n' ' ' | tr -s '\t ' ' '; echo
      cat "/proc/$P/smaps" > "$OUT/$label.smaps"
      python3 "$here/smaps.py" "$OUT/$label.smaps"
      echo "  threads: $(cat /proc/"$P"/task/*/comm 2>/dev/null | sort | uniq -c | sort -rn | awk '{printf "%s x%s, ", $2, $1}')"
    fi
    grep "^heap${T}" "$log"
    [ -f "$OUT/$label.dhat.json" ] && echo "profile: $OUT/$label.dhat.json (python3 $here/owners.py <it> eb --rules $here/owners.txt)"
  fi
  kill "$P"; wait "$P" 2>/dev/null; P=
done
