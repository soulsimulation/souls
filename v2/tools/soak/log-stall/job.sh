#!/usr/bin/env bash
# A stuck disk under load (2 Dec soak follow-up), one farm job, run from v2/: builds a `log-stall` worldd with gatewayd and driver,
# then run.mjs in this job's own folder under $FARM_DATA. LABEL names the folder; STALL, AGENTS and SECONDS go to
# run.mjs. FACTS is the Eden facts file (`node v2/tools/import-eden/export/export.ts`); without it, the copy kept in
# the 2 Dec gateway soak's run folder (beside $FARM_DATA's parent) with sha256 c0e1bb2b…, read only. It is copied in.
set -u
J=$FARM_DATA/log-stall-${LABEL:?}
echo "job $J commit $(git rev-parse HEAD)"
mkdir -p "$J/bin"
cargo build --locked --release -p worldd -p gatewayd -p driver --features worldd/log-stall || exit 1
cp "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/release/gatewayd" "$CARGO_TARGET_DIR/release/driver" "$J/bin/"
F=${FACTS:-}
if [ -z "$F" ]; then
  O=$(dirname "$(dirname "$FARM_DATA")")/gateway-soak-20261202
  for f in "$O"/*.json "$O"/*facts*; do
    [ -f "$f" ] && [ "$(sha256sum "$f" | cut -c1-8)" = c0e1bb2b ] && F=$f
  done
fi
[ -n "$F" ] || { echo "no Eden facts file"; exit 3; }
cp "$F" "$J/facts.json" || exit 3
sha256sum "$J/facts.json" "$J/bin/"*
# BEFORE names a commit to run first the same way, for a before and after at the same load in one job (#5707): its
# tree, from `git archive`, is built in this job's folder (`$J-before/src`) and run in `$J-before`.
if [ -n "${BEFORE:-}" ]; then
  K=$J-before
  mkdir -p "$K/src" "$K/bin"
  git -C "$(git rev-parse --show-toplevel)" archive "$BEFORE" | tar -x -C "$K/src" || exit 1
  (cd "$K/src/v2" && cargo build --locked --release -p worldd -p gatewayd -p driver --features worldd/log-stall) || exit 1
  cp "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/release/gatewayd" "$CARGO_TARGET_DIR/release/driver" "$K/bin/"
  cp "$J/facts.json" "$K/facts.json" || exit 3
  echo "before $BEFORE"; sha256sum "$K/bin/"*
  node tools/soak/log-stall/run.mjs "$K" "$K/bin" "$K/facts.json"
  echo "before run exit $?"
  node tools/soak/log-stall/read.mjs "$K"
fi
node tools/soak/log-stall/run.mjs "$J" "$J/bin" "$J/facts.json"
echo "run exit $?"
node tools/soak/log-stall/read.mjs "$J"
# COMPARE names an earlier run's label: its samples read the same way.
[ -z "${COMPARE:-}" ] || node tools/soak/log-stall/read.mjs "$FARM_DATA/log-stall-$COMPARE"
