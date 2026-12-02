#!/usr/bin/env bash
# #5239 bench job (WIP, removed before the PR is ready). Runs from the checkout's root on the test farm:
#   bash tools/bench/cold-join-5239/run.sh <main's full commit> <#5666's full commit, merged with main> <label>
# Writes only in a new folder under $FARM_DATA (its path is printed), plus node_modules in this checkout from the
# local pnpm store (offline: nothing is fetched or written to the store). Starts origin and client processes through the
# benches, which end them. Deletes nothing itself (see each bench's head for its origins' own temporary files).
set -u
MAIN="$1"
EARLIER="$2"
LABEL="$3"
OUT="$FARM_DATA/5239-cold-join-3-$LABEL"
mkdir "$OUT" || exit 3
echo "OUT=$OUT"
node -v
uptime
B=tools/bench/cold-join-5239
corepack pnpm install --frozen-lockfile --ignore-scripts --offline > "$OUT/install.log" 2>&1
echo "install exit $?"
node "$B/main-copies.mjs" "$MAIN" "$EARLIER" "$OUT/main" || exit 4
for r in 1 2; do
  for p in 1 6; do
    for arm in main 5666 branch; do
      node "$B/worlds.mjs" "$arm" "$p" 10000 "$OUT/worlds-$p-$arm-$r" "$OUT/main" > "$OUT/worlds-$p-$arm-$r.log" 2>&1
      echo "worlds $p $arm $r exit $?"
    done
  done
  for c in "even 1000" "uneven 1000" "even 8000" "even 40000"; do
    set -- $c
    for arm in main 5666 branch; do
      node "$B/crowd.mjs" "$arm" "$1" "$2" "$OUT/crowd-$1-$2-$arm-$r" "$OUT/main" > "$OUT/crowd-$1-$2-$arm-$r.log" 2>&1
      echo "crowd $1 $2 $arm $r exit $?"
    done
  done
  for arm in main 5666 branch; do
    node "$B/crowd.mjs" "$arm" even 1000 "$OUT/crowd2000-even-1000-$arm-$r" "$OUT/main" 2000 60000 > "$OUT/crowd2000-even-1000-$arm-$r.log" 2>&1
    echo "crowd2000 $arm $r exit $?"
  done
done
uptime
node "$B/summarize.mjs" "$OUT"
