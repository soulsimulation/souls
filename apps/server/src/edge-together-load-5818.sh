#!/usr/bin/env bash
# WIP for #5818 (removed before the PR is ready): the together test many times at once, beside other edge server
# test files, on the job's CPUs. Writes only under its own new folder in $FARM_DATA. Deletes nothing.
set -u
ROUNDS=${ROUNDS:-4}; COPIES=${COPIES:-8}; PATTERN=${PATTERN:-^together: hug}
OUT="$FARM_DATA/5818-together/$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$OUT/data" || exit 1
echo "out=$OUT"; node -v; nproc; git rev-parse HEAD
corepack pnpm install --frozen-lockfile --ignore-scripts > "$OUT/install.log" 2>&1 || { echo "install failed"; tail -20 "$OUT/install.log"; exit 1; }
cd apps/server || exit 1
# CPUS (e.g. 0-3) pins every test process to those CPUs, so the copies and the load really contend
PIN=(); if [ -n "${CPUS:-}" ]; then PIN=(taskset -c "$CPUS"); fi
echo "rounds=$ROUNDS copies=$COPIES loadx=${LOADX:-1} cpus=${CPUS:-all} pattern=$PATTERN"
LOAD=(src/edge-ledger-leisure-activities.test.ts src/edge-ledger-cn5-activities.test.ts src/edge-ledger-nav.test.ts
  src/edge-ledger-districts.test.ts src/edge-ledger-act-on-demand-id.test.ts src/edge-ledger-read-library.test.ts)
for r in $(seq 1 "$ROUNDS"); do
  for x in $(seq 1 "${LOADX:-1}"); do for f in "${LOAD[@]}"; do
    BRAIN_MODE=fake DATA_DIR="$OUT/data" "${PIN[@]}" node --test --test-reporter=dot "$f" > "$OUT/load-r$r-x$x-$(basename "$f").log" 2>&1 &
  done; done
  for i in $(seq 1 "$COPIES"); do
    ids=""
    # odd copies pin fresh random ids (so a failure can be replayed without load); even copies use the fixture's own ids
    # SEEDED: every id (souls, invites, receipts) comes from a per-run seed instead, so a failure replays exactly
    seedv=""; if [ -n "${SEEDED:-}" ]; then seedv="$(basename "$OUT")-r$r-i$i"; fi
    if [ -n "${REPLAY_SEED:-}" ] && [ "$r" = 1 ] && [ "$i" = 1 ]; then seedv="$REPLAY_SEED"; fi
    if [ -z "$seedv" ] && { [ $((i % 2)) -eq 1 ] || [ -n "${PINALL:-}" ]; }; then ids=$(node -e 'const h=()=>"s_"+require("crypto").randomBytes(5).toString("hex");console.log([h(),h(),h()].join(","))'); fi
    (
      start=$(date +%s)
      if [ -n "$ids" ]; then export TOGETHER_DIAGNOSTIC_IDS="$ids"; fi
      if [ -n "$seedv" ]; then export TOGETHER_SEED="$seedv" NODE_OPTIONS="--import=$PWD/src/edge-together-seed-5818.mjs"; ids="seed:$seedv"; fi
      BRAIN_MODE=fake DATA_DIR="$OUT/data" "${PIN[@]}" node --test --test-reporter=spec --test-name-pattern="$PATTERN" src/edge-ledger-together.test.ts > "$OUT/together-r$r-i$i.log" 2>&1
      code=$?
      echo "r$r i$i exit=$code secs=$(( $(date +%s) - start )) ids=${ids:-fixture}" >> "$OUT/summary.txt"
    ) &
  done
  wait
  uptime
done
cat "$OUT/summary.txt"
echo "together runs: $(wc -l < "$OUT/summary.txt"), failed: $(grep -vc 'exit=0' "$OUT/summary.txt")"
for f in "$OUT"/together-*.log; do
  if ! grep -q '^ℹ fail 0' "$f"; then echo "=== $f"; grep -n -B2 -A40 '✖\|AssertionError\|Error' "$f" | grep -v 'group diagnostic' | head -80; fi
done
