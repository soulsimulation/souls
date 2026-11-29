#!/bin/bash
# THROWAWAY (Memory M4, #5484), farm box only, never production: one world with no Souls, served alone.
# usage: m4-run.sh <variant: count|dhat|plain> <world> <facts> <label> [ENV=VAL ...]
# env: SOULS (0), SETTLE (40), ENTRIES (the library copy), STARTS (1: how many starts; the last one is measured)
set -u
D=$HOME/souls-farm/data/m4; SRC=$HOME/souls-farm/lanes/m4-measure/src
variant=$1; wname=$2; facts=$3; label=$4; shift 4
B=$D/bin/worldd-$variant; SETTLE=${SETTLE:-40}
[ -f "$D/entries/ok" ] || { mkdir -p "$D/entries"; cp -r "$SRC/content/kinds/." "$D/entries/"; touch "$D/entries/ok"; }
E=${ENTRIES:-$D/entries}
W=$D/w-$wname
if [ ! -f "$W/world.json" ]; then
  "$D/bin/worldd-count" seed --facts "$facts" --dir "$W" --entries "$E" --souls "${SOULS:-0}" > "$D/seed-$wname.log" 2>&1 || { echo seed failed; tail -5 "$D/seed-$wname.log"; exit 1; }
  echo "seeded $wname: $(du -sh "$W" | cut -f1)"
fi
for n in $(seq "${STARTS:-1}"); do
  rm -f "$W.sock" "$D/$label.dhat.json"
  env M4=1 M4_SETTLE=$SETTLE M4_DHAT_OUT="$D/$label.dhat.json" "$@" "$B" serve --dir "$W" --socket "$W.sock" > "$D/$label.log" 2>&1 &
  P=$!
  mark="settled+${SETTLE}s"; [ "$variant" = dhat ] && mark="dhat written"
  for _ in $(seq 3600); do grep -q "$mark" "$D/$label.log" 2>/dev/null && break; kill -0 $P 2>/dev/null || { echo "worldd died"; tail -5 "$D/$label.log"; exit 1; }; sleep 1; done
  if [ "$n" = "${STARTS:-1}" ]; then
    echo "== $label variant=$variant world=$wname start=$n ($*)"
    grep -E "^(VmHWM|VmRSS|RssAnon|RssFile|RssShmem|VmData|Threads)" /proc/$P/status | tr '\n' ' ' | tr -s '\t ' ' '; echo
    cat /proc/$P/smaps > "$D/$label.smaps"
    python3 "$D/smaps.py" "$D/$label.smaps"
    echo "  threads: $(cat /proc/$P/task/*/comm 2>/dev/null | sort | uniq -c | sort -rn | awk '{printf "%s x%s, ", $2, $1}')"
    grep -E "^m4" "$D/$label.log"
    grep -E "^start-up|^world |memory:" "$D/$label.log" | tr '\n' ';' | cut -c1-1500; echo
  fi
  kill $P; wait $P 2>/dev/null
done
