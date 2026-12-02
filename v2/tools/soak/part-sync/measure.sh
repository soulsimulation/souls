#!/usr/bin/env bash
# The public stream thread before and after its part writer (stream-part-sync lane, 2 Dec 2026). Measurement only,
# not for merge. Run inside a farm job from v2/: `bash tools/soak/part-sync/measure.sh <tag>`.
#
# The world: testworld's seed 1 with 10,000 things (the repo's own content; no Eden facts file), seeded with N test
# Souls 2 m apart on a line from (-1000 m, -200 m), clear of its buildings. Fake minds: the driver's scripted agents, no model. For each N (1,000 then 500): a fresh world under
# `worldd serve` (STREAM_PROFILE=1) and its gatewayd on cores 36-46, the driver on core 47; `target` (uneven) for
# MINUTES, then `target-even` (even) for MINUTES, on the same world. sample.mjs writes a line every 5 s. Every
# process it starts ends by its own pid (SIGTERM); nothing is deleted; everything stays in the job's own new folder.
set -u
TAG=${1:?tag} MIN=${MINUTES:-20}
D=$FARM_DATA/stream-part-sync-$TAG
[ -e "$D" ] && { echo "measure: $D exists" >&2; exit 2; }
mkdir -p "$D" || exit 2
echo "measure: folder $D, $MIN min an arm, commit $(git rev-parse HEAD)"
export MALLOC_ARENA_MAX=2
cargo build --release --locked -p worldd -p gatewayd -p driver -p testworld || exit 1
T=$CARGO_TARGET_DIR/release
"$T"/testworld --things 10000 --out "$D/facts" > "$D/testworld.out" 2>&1 || { echo "testworld failed"; cat "$D/testworld.out"; exit 1; }
F=$D/facts/testworld-s1-t10000.facts.json
cat "$D/testworld.out"
for N in 1000 500; do
  R=$D/n$N
  mkdir -p "$R"
  date -u +"%FT%TZ n$N seeding" | tee -a "$D/times.txt"
  "$T"/worldd seed --facts "$F" --dir "$R/w" --souls "$N" --at -1000,-200 > "$R/seed.log" 2>&1 || { echo "seed $N failed"; tail -5 "$R/seed.log"; continue; }
  STREAM_PROFILE=1 taskset -c 36-46 "$T"/worldd serve --dir "$R/w" --socket "$R/w.sock" > "$R/worldd.log" 2>&1 &
  WP=$!
  for _ in $(seq 1200); do grep -q "listening " "$R/worldd.log" && break; sleep 0.1; done
  taskset -c 36-46 "$T"/gatewayd --listen 127.0.0.1:0 --world "$R/w.sock" --tokens "$R/w/tokens" --build 1220 > "$R/g.out" 2> "$R/g.log" &
  GP=$!
  for _ in $(seq 600); do grep -q "^listening " "$R/g.out" && break; sleep 0.1; done
  ADDR=$(sed -n "s/^listening //p" "$R/g.out" | head -1)
  echo "n$N: world $WP gateway $GP at $ADDR"
  node tools/soak/part-sync/sample.mjs "$R" "$WP" > "$R/sample.log" 2>&1 &
  SP=$!
  for arm in uneven even; do
    load=target
    [ "$arm" = even ] && load=target-even
    node tools/driver/loads.mjs "$load" --agents "$N" --seconds $((MIN * 60)) --seed 1 --out "$R/$arm.schedule.txt" > "$R/$arm.loads.out" 2>&1
    echo "$arm $(date +%s)" >> "$R/arms.txt"
    date -u +"%FT%TZ n$N $arm" | tee -a "$D/times.txt"
    taskset -c 47 "$T"/driver --schedule "$R/$arm.schedule.txt" --dir "$R/$arm" --tokens "$R/w/souls.tokens" \
      --remote "ws://$ADDR" > "$R/$arm.driver.out" 2>&1
    rc=$?
    echo "$arm-end $(date +%s) $rc" >> "$R/arms.txt"
    grep -E '^Acts|under-driven' "$R/$arm.driver.out" | cut -c1-200
  done
  kill "$SP" "$GP" "$WP"
  wait "$SP" "$GP" "$WP"
  date -u +"%FT%TZ n$N ended" | tee -a "$D/times.txt"
done
node tools/soak/part-sync/read.mjs "$D"
