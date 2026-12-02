#!/usr/bin/env bash
# A stuck disk under load (2 Dec soak follow-up), one farm job, run from v2/: builds a `log-stall` worldd with gatewayd and driver,
# then run.mjs in this job's own folder under $FARM_DATA. LABEL names the folder; STALL, AGENTS and SECONDS go to
# run.mjs. FACTS is the Eden facts file (`node v2/tools/import-eden/export/export.ts`); it is copied in and checked.
set -u
J=$FARM_DATA/log-stall-${LABEL:?}
echo "job $J commit $(git rev-parse HEAD)"
mkdir -p "$J/bin"
cargo build --locked --release -p worldd -p gatewayd -p driver --features worldd/log-stall || exit 1
cp "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/release/gatewayd" "$CARGO_TARGET_DIR/release/driver" "$J/bin/"
cp "${FACTS:?}" "$J/facts.json" || exit 3
sha256sum "$J/facts.json" "$J/bin/"*
node tools/soak/log-stall/run.mjs "$J" "$J/bin" "$J/facts.json"
echo "run exit $?"
node tools/soak/log-stall/read.mjs "$J"
