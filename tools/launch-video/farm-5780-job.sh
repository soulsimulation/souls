#!/usr/bin/env bash
# Test farm job for #5780 (job branch only, never merged): build what the old page needs in this checkout, run the
# focused tests, then film the re-shoot example on the GPU. Everything it writes is under $FARM_DATA/5780-reshoot-<stamp>/
# (logs, the world, the bodies catalogue, clips, camera logs, records) or is this checkout's own build output
# (node_modules, built pages, .local/import-body) and the lane's CARGO_TARGET_DIR.
set -uo pipefail
out="$FARM_DATA/5780-reshoot-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$out"
echo "== out $out"
echo "== commit $(git rev-parse HEAD)"
step() { local s=$SECONDS; echo "== $* ($(date -u +%H:%M:%S))"; "$@"; local c=$?; echo "== exit $c, $((SECONDS - s)) s"; return $c; }
command -v caddy || { echo "no caddy"; exit 1; }
command -v ffmpeg || { echo "no ffmpeg"; exit 1; }
step corepack pnpm install --frozen-lockfile --config.confirmModulesPurge=false || exit 1
step corepack pnpm assets:pull || exit 1
step node --test tools/launch-video/reshoot.test.mjs tools/launch-video/scene.test.mjs tools/launch-video/shoot.test.mjs tools/launch-video/recording-meta.test.mjs tools/recording-meta/meta.test.mjs packages/camera/src/pathfinder.test.ts apps/web/src/v2-engine/history.test.ts apps/web/src/v2-engine/bridge.test.ts mars/viewer/app/engine-view/held-entry-replay.test.ts mars/viewer/app/engine-view/held-arm-origin.test.ts apps/web/src/v2-engine/humans-canonical-held.test.ts
echo "== tests exit $?"
step corepack pnpm exec tsc --noEmit -p packages/camera
echo "== tsc camera exit $?"
step corepack pnpm exec tsc --noEmit -p apps/web
echo "== tsc web exit $?"
step corepack pnpm exec tsc --noEmit -p mars/viewer
echo "== tsc viewer exit $?"
step corepack pnpm --filter @souls/web build || exit 1
step corepack pnpm build:viewer || exit 1
(cd v2 && step cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld && step cargo build --release --locked -p assets --bin assets-check && step cargo build --release --locked -p directoryd --bin register-world) || exit 1
bindgen=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' v2/Cargo.lock)
tools="$CARGO_TARGET_DIR/tools"
if ! { [ -x "$tools/bin/wasm-bindgen" ] && [ "$("$tools/bin/wasm-bindgen" --version)" = "wasm-bindgen $bindgen" ]; }; then step cargo install wasm-bindgen-cli --version "$bindgen" --locked --root "$tools" || exit 1; fi
(cd v2 && step cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors) || exit 1
step "$tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm" || exit 1
export V2_BIN="$CARGO_TARGET_DIR/release" V2_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg" SOULS_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg"
# v2/web's own packages (three), as run.sh installs them before it builds the page; the body catalogue imports from it
[ -d v2/web/node_modules ] || step npm ci --prefix v2/web --no-audit --no-fund || exit 1
step node v2/tools/import-body/presets.ts --out "$out/bodies" || exit 1
node -e 'console.log("== presets: " + JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bodies.map((b) => b.preset).join(" "))' "$out/bodies/bodies.json"
# not on a loaded machine: the load and the GPUs as filming starts
echo "== load $(cat /proc/loadavg) of $(nproc) CPUs"
nvidia-smi --query-gpu=index,name,utilization.gpu,memory.used --format=csv,noheader
echo "== farm jobs:"; ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c
load=$(cut -d' ' -f1 /proc/loadavg)
if [ "$(node -e 'console.log(+process.argv[1] < +process.argv[2] / 2 ? 1 : 0)' "$load" "$(nproc)")" != 1 ]; then echo "== loaded: $load; not filming"; exit 5; fi
export LV_CHROME_ARGS="--no-sandbox --disable-dev-shm-usage --enable-gpu --use-gl=angle --use-angle=gl-egl"
# #5780 probe: the page's heap and GPU counters each second, its errors and crashes, Chrome's own stderr, the cards' memory
export LV_PROBE=1 DEBUG=pw:browser LV_CHROME_ARGS="$LV_CHROME_ARGS --enable-logging=stderr --v=0"
nvidia-smi --query-gpu=timestamp,index,memory.used --format=csv,noheader -l 5 > "$out/gpu.log" & gpulog=$!
step timeout -k 30 1200 node tools/launch-video/farm-5780-film.mjs "$out/lv" "$out/bodies" 2> "$out/film.err"
echo "== film exit $?"
kill "$gpulog"
grep -v GLTFLoader "$out/film.err" | grep -v -E "^\s*$" | grep -E -i "probe|crash|disconnect|page error|page console|context|webgl|gpu|oom|memory|fatal|error|scene:|reshoot:" | cut -c1-400 | tail -n 400
echo "== gpu memory (every 5 s)"; cat "$out/gpu.log"
ls -la "$out/lv/hamlet-reshoot" "$out/lv/hamlet-reshoot/reshoots"
