#!/usr/bin/env bash
# #5796 test farm film job (job branch only, removed before the PR is ready), after #5798's job: build what the old
# page needs in this checkout, then film one 20 s take on the GPU (v2/lane-5796-film.mjs). Everything it writes is under
# $FARM_DATA/5796-film-<stamp>/ (logs, the world, seats, the bodies catalogue, the clip, its sidecar, run.json) or is
# this checkout's own build output (node_modules, built pages) and the lane's CARGO_TARGET_DIR.
set -uo pipefail
out="$FARM_DATA/5796-film-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir "$out" || exit 2
echo "== out $out"
echo "== commit $(git rev-parse HEAD)"
step() { local s=$SECONDS; echo "== $* ($(date -u +%H:%M:%S))"; "$@" > "$out/step-$((++n)).log" 2>&1; local c=$?; echo "== exit $c, $((SECONDS - s)) s"; [ $c = 0 ] || tail -n 15 "$out/step-$n.log"; return $c; }
n=0
command -v caddy || { echo "no caddy"; exit 1; }
command -v ffmpeg || { echo "no ffmpeg"; exit 1; }
step corepack pnpm install --frozen-lockfile --config.confirmModulesPurge=false || exit 1
step corepack pnpm assets:pull || exit 1
step corepack pnpm --filter @souls/web build || exit 1
step corepack pnpm build:viewer || exit 1
(cd v2 && step cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld && step cargo build --release --locked -p assets --bin assets-check && step cargo build --release --locked -p directoryd --bin register-world) || exit 1
bindgen=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' v2/Cargo.lock)
tools="$CARGO_TARGET_DIR/tools"
if ! { [ -x "$tools/bin/wasm-bindgen" ] && [ "$("$tools/bin/wasm-bindgen" --version)" = "wasm-bindgen $bindgen" ]; }; then step cargo install wasm-bindgen-cli --version "$bindgen" --locked --root "$tools" || exit 1; fi
(cd v2 && step cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors) || exit 1
step "$tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm" || exit 1
export V2_BIN="$CARGO_TARGET_DIR/release" V2_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg" SOULS_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg"
[ -d v2/web/node_modules ] || step npm ci --prefix v2/web --no-audit --no-fund || exit 1
step node v2/tools/import-body/presets.ts --out "$out/bodies" || exit 1
echo "== load $(cat /proc/loadavg) of $(nproc) CPUs"
nvidia-smi --query-gpu=index,name,utilization.gpu,memory.used --format=csv,noheader
echo "== farm jobs:"; ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c
export LV_CHROME_ARGS="--no-sandbox --disable-dev-shm-usage --enable-gpu --use-gl=angle --use-angle=gl-egl"
timeout -k 30 900 node v2/lane-5796-film.mjs "$out/take" "$out/bodies" 2> "$out/film.err"
echo "== film exit $?"
tail -n 20 "$out/film.err" | cut -c1-300
ls -la "$out/take"
