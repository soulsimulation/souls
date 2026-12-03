#!/usr/bin/env bash
# Test farm job for #5820 (job branch only, removed before ready): build what the old page needs in this checkout, then
# film the 70 s three-Soul scene with farm-5820-film.mjs (the take plus the page probe). Everything it writes is under
# $FARM_DATA/5820-<name>-<stamp>/ (logs, worlds, the bodies catalogue, clips, sidecars, probe records) or is this
# checkout's own build output (node_modules, built pages, .local/import-body) and the lane's CARGO_TARGET_DIR.
#   bash tools/launch-video/farm-5820-job.sh <name> [seconds]
set -uo pipefail
name="${1:-take}"; seconds="${2:-70}"
out="$FARM_DATA/5820-$name-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$out"
echo "== out $out"
echo "== commit $(git rev-parse HEAD)"
step() { local s=$SECONDS; echo "== $* ($(date -u +%H:%M:%S))"; "$@"; local c=$?; echo "== exit $c, $((SECONDS - s)) s"; return $c; }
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
# not on a loaded machine: the load and the GPUs as filming starts
echo "== load $(cat /proc/loadavg) of $(nproc) CPUs"
nvidia-smi --query-gpu=index,name,utilization.gpu,memory.used --format=csv,noheader
echo "== farm jobs:"; ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c
load=$(cut -d' ' -f1 /proc/loadavg)
if [ "$(node -e 'console.log(+process.argv[1] < +process.argv[2] / 2 ? 1 : 0)' "$load" "$(nproc)")" != 1 ]; then echo "== loaded: $load; not filming"; exit 5; fi
export LV_CHROME_ARGS="--no-sandbox --disable-dev-shm-usage --enable-gpu --use-gl=angle --use-angle=gl-egl"
step timeout -k 30 1500 node tools/launch-video/farm-5820-film.mjs "$out/lv" "$out/bodies" "$name" "$seconds" 2> "$out/film.err"
echo "== film exit $?"
tail -n 30 "$out/film.err" | cut -c1-300
ls -la "$out/lv/$name"
echo "== probe black lines"; grep -c '^black ' "$out/lv/$name/diag.jsonl"
echo "== probe sums"; grep '^sum ' "$out/lv/$name/diag.jsonl" | tail -n 3
