#!/bin/bash
# stream-bytes-t3 farm job: the viewer bench (tools/bench/capacity/viewers/v2.mjs) at 6, 25 and 100 Souls, as the
# 2 Dec measurement ran it (--steps 1 --window-sec 300 --drivers 1 --repeats 1 --origin-memory-mb 0), fake minds
# (scripted walkers, no model), then part-bytes.mjs (read only) over each run's world folder.
#   bash v2/tools/bench/stream-bytes/job.sh <arm>   from the farm lane checkout, inside a farm job ($FARM_DATA set)
# Writes only: the lane's node_modules (pnpm install), the lane's media (assets pull), the lane's CARGO_TARGET_DIR
# (release worldd/gatewayd, the wasm32 replica, wasm-bindgen-cli under $CARGO_TARGET_DIR/tools), and the new folder
# $FARM_DATA/stream-bytes-t3-<arm> (replica package, Eden facts, one bench run folder per size with its world, logs
# and results, one analysis each). The worlds the bench starts remove their own older stream generations (view_out's
# prune), inside their own folder.
set -euo pipefail
ARM="$1"
test -n "${FARM_DATA:-}"
O="$FARM_DATA/stream-bytes-t3-$ARM"
test ! -e "$O"
mkdir -p "$O"
echo "out=$O"
date -u; uptime; nproc
echo "cwd=$PWD head=$(git rev-parse HEAD)"
echo "CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-unset}"
test -f v2/Cargo.toml
test -n "${CARGO_TARGET_DIR:-}"
source ~/.nvm/nvm.sh && nvm use 22 >/dev/null
node --version
corepack pnpm install --frozen-lockfile --prefer-offline
node tools/assets/pull.mjs --set web,runtime --quiet
(cd v2 && cargo build --release --locked -p worldd -p gatewayd)
BG=$(grep -A1 '^name = "wasm-bindgen"$' v2/Cargo.lock | grep '^version' | cut -d'"' -f2)
echo "wasm-bindgen $BG"
(cd v2 && cargo install wasm-bindgen-cli --locked --root "$CARGO_TARGET_DIR/tools" --version "$BG")
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$O/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
node v2/tools/import-eden/export/export.ts --template worlds/templates/eden-2026.json --map content/worlds/eden/map.json --out "$O/eden-facts.json"
date -u; echo "built"
for S in ${SIZES:-6 25 100}; do
  date -u; uptime
  node tools/bench/capacity/viewers/v2.mjs --facts "$O/eden-facts.json" --bin "$CARGO_TARGET_DIR/release" --pkg "$O/pkg" \
    --steps 1 --souls "$S" --window-sec 300 --drivers 1 --repeats 1 --origin-memory-mb 0 --out "$O/s$S" || echo "bench s$S exit $?"
  node -e 'const r=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));for(const x of r.repeats[0].rows)if(x.viewers)console.log(JSON.stringify({souls:+process.argv[2],totalBytesPerViewerS:x.totalBytesPerViewerS,bytesPerViewerS:x.bytesPerViewerS,latencyP50:x.latencyP50,latencyP99:x.latencyP99,errors:x.errors,firstPictureP95:x.firstPictureP95}))' "$O/s$S/results.json" "$S" || echo "summary s$S exit $?"
  node v2/tools/bench/stream-bytes/part-bytes.mjs "$O/s$S/r1/world" > "$O/s$S.analysis.json" || echo "analyse s$S exit $?"
  cat "$O/s$S.analysis.json"
done
date -u; uptime; echo "job done"
