#!/usr/bin/env bash
# WIP, never merged: #5765's filming pass. One farm job in lane 5765-film, at the commit it runs:
#   film (default): packages (no install scripts), the camera tests, typecheck and bundle gate, media, the Rust
#     programs, wasm-bindgen and the replica, the pages; then the camera reel (run.mjs) on broadcast-busy-eden and
#     broadcast-quiet-hamlet, main (broadcast=old) vs new (broadcast=new), 3 min each, one world at a time; scores and
#     sheets of both.
#   send <file under the run folder>: prints that file's size, sha256 and its bytes as base64 between two marker lines.
# Everything it writes is in the job's own new folder ($FARM_DATA/f3; f1 and f2 were tries that stopped early), the first try's package store and caches
# ($FARM_DATA/f1, which the checkout's node_modules was installed from: a new store makes pnpm want to remove
# node_modules, which it refuses without a terminal) or the checkout's and lane's build output. It
# removes nothing itself and signals nothing itself. The reel removes only what its own run made (a world's folder and
# a take's frame and aligned folders inside its own new run folder, a /tmp link it made to its own world folder) and
# stops the worlds and browsers it started, through their own handles.
set -euo pipefail
D=$FARM_DATA/f3
S=$PWD
stop() { echo "STOP: $*"; exit 3; }

echo "== $(date -u) job start at $(git rev-parse HEAD), mode ${1:-film}"
[ "$FARM_LANE" = 5765-film ] || stop "lane is $FARM_LANE"
if [ "${1:-}" = send ]; then
  f=$D/run/${2:?send needs a file}
  case "$2" in *..*) stop "no .. in the file" ;; esac
  [ -f "$f" ] || stop "no $2"
  echo "== size $(stat -c %s "$f") sha256 $(sha256sum "$f" | cut -d' ' -f1)"
  echo "BEGIN-FILE"
  base64 -w 0 "$f"
  echo
  echo "END-FILE"
  exit 0
fi
[ ! -e "$D" ] || stop "the job folder is already there"
for l in $(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort -u); do
  case "$l" in rel0153*) stop "a release job is listed: $l" ;; esac
done

mkdir -p "$D/tmp"
# XDG_CACHE_HOME is left as it is: Playwright's Chromium is installed for the user under its cache
export TMPDIR=$D/tmp XDG_DATA_HOME=$D/share XDG_STATE_HOME=$D/state XDG_CONFIG_HOME=$D/config
C=$FARM_DATA/f1
[ -d "$C/pnpm-store" ] || stop "no package store from the first try"
export COREPACK_HOME=$C/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
export npm_config_store_dir=$C/pnpm-store npm_config_cache=$C/npm-cache npm_config_update_notifier=false
export SIM_ASSETS_CACHE=$C/assets CARGO_HOME=$C/cargo
export BRAIN_MODE=fake PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64
unset PLAYWRIGHT_BROWSERS_PATH

T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
for f in rustc cargo; do [ -x "$T/bin/$f" ] || stop "1.94.0 has no $f"; done
[ -d "$T/lib/rustlib/wasm32-unknown-unknown" ] || stop "1.94.0 has no wasm32 target"
export PATH=$T/bin:$PATH
command -v caddy > /dev/null || stop "no caddy"
command -v ffmpeg > /dev/null || stop "no ffmpeg"

echo "== $(date -u) packages (no install scripts)"
corepack pnpm install --frozen-lockfile --ignore-scripts

echo "== $(date -u) checks: the camera's, Broadcast's and the director's tests; typecheck"
rc_tests=0
node --test apps/web/src/camera/*.test.ts apps/web/src/camera/planner/*.test.ts apps/web/test/broadcast-*.test.ts \
  apps/web/test/world-broadcast*.test.ts apps/web/test/world-director.test.ts > "$D/tests.out" 2>&1 || rc_tests=$?
grep -E "^(ℹ (tests|pass|fail|skipped|todo|cancelled))|^✖" "$D/tests.out" | head -40 || true
echo "tests exit $rc_tests"
rc_tsc=0
corepack pnpm exec tsc --noEmit -p apps/web > "$D/tsc.out" 2>&1 || rc_tsc=$?
tail -20 "$D/tsc.out"
echo "tsc exit $rc_tsc"

echo "== $(date -u) media"
corepack pnpm assets:pull --set web,runtime
echo "== $(date -u) page (also the bundle gate's build), bundle gate"
corepack pnpm --filter @souls/web build
rc_bundle=0
node tools/test-harness/bundle-budget/budget.mjs --check > "$D/bundle.out" 2>&1 || rc_bundle=$?
tail -30 "$D/bundle.out"
echo "bundle exit $rc_bundle"

echo "== $(date -u) Rust programs"
(cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked -p assets --bin assets-check)
(cd v2 && cargo build --release --locked -p directoryd --bin register-world)
echo "== $(date -u) wasm-bindgen (built into this lane's build folder) and the replica"
bindgen=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' v2/Cargo.lock)
WB=$CARGO_TARGET_DIR/tools/bin/wasm-bindgen
if ! { [ -x "$WB" ] && [ "$("$WB" --version)" = "wasm-bindgen $bindgen" ]; }; then
  cargo install wasm-bindgen-cli --version "$bindgen" --locked --root "$CARGO_TARGET_DIR/tools" --target-dir "$CARGO_TARGET_DIR/bindgen-build"
fi
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
PKG=$S/v2/target/wasm-load/pkg
"$WB" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
echo "== $(date -u) character set and engine page"
corepack pnpm build:viewer
npm --prefix v2/web ci --ignore-scripts --no-audit --no-fund
V2_REPLICA_PKG=$PKG npm --prefix v2/web run build

export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
for b in worldd gatewayd directoryd testworld assets-check register-world; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" "$V2_WEB/index.html" apps/web/dist/index.html mars/viewer/dist/client/modular/humanoid/kit.json; do [ -f "$f" ] || stop "no $f"; done

echo "== $(date -u) GPUs (the reel films in its default GPU mode)"
nvidia-smi -L || echo "nvidia-smi exit $?"
echo "== $(date -u) load before the run"
uptime
echo "== $(date -u) the reel: two Broadcast sessions, main vs new (fake minds)"
rc=0
node tools/camera-reel/run.mjs --scene broadcast-busy-eden,broadcast-quiet-hamlet --variants main=broadcast=old,new=broadcast=new \
  --out "$D/run" --port 9740 --jobs 1 > "$D/run.out" 2>&1 || rc=$?
echo "== $(date -u) the reel ended with exit $rc; its last lines:"
tail -30 "$D/run.out" | cut -c1-400
for s in broadcast-busy-eden broadcast-quiet-hamlet; do
  echo "== $(date -u) $s: score, sheets"
  node tools/camera-reel/score.mjs "$D/run/$s" > "$D/run/$s/score.txt" 2>&1 || echo "score exit $?"
  head -60 "$D/run/$s/score.txt" | cut -c1-300
  node tools/camera-reel/sheet.mjs --run "$D/run" --scene "$s" > "$D/run/$s/sheet.out" 2>&1 || echo "sheet exit $?"
  tail -3 "$D/run/$s/sheet.out" | cut -c1-300
done
echo "== the takes' frame rates (scene.json)"
for s in broadcast-busy-eden broadcast-quiet-hamlet; do
  node -e 'const r=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));console.log(process.argv[2],JSON.stringify((r.takes??[]).map(t=>({v:t.variant,fps:t.fps,gl:t.gl}))),"lowFps",JSON.stringify(r.lowFps??null),"residual",JSON.stringify(r.align?.residual??null))' "$D/run/$s/scene.json" "$s" || true
done
echo "== the reel's renderer and LOW / SOFTWARE GL lines"
grep -E "SOFTWARE GL|LOW|gl[:=]|renderer" "$D/run.out" | head -20 | cut -c1-300 || true
echo "== frame rates of the clips (ffprobe)"
for f in $(find "$D/run" -maxdepth 2 -name '*.mp4' | sort); do
  echo "$f" | sed "s|$D/run/||"
  ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=r_frame_rate,avg_frame_rate,nb_read_frames,width,height,duration -of compact "$f" || echo "ffprobe exit $?"
  echo "distinct frames (mpdecimate): $(ffmpeg -v info -nostats -i "$f" -vf mpdecimate,showinfo -f null - 2>&1 | grep -c "showinfo.*pts_time" || true)"
done
echo "== the run's files (sizes)"
find "$D/run" -maxdepth 3 -type f \( -name '*.mp4' -o -name '*.png' -o -name '*.json' -o -name '*.txt' \) -printf '%s %P\n' | sort -k2 | cut -c1-200
echo "== processes still naming this job's folder (listed only, nothing is stopped)"
ps -eo pid,ppid,user,args | grep -F "$D/" | cut -c1-160 || true
echo "== $(date -u) done: tests $rc_tests tsc $rc_tsc bundle $rc_bundle reel $rc"
exit "$rc"
