#!/usr/bin/env bash
# WIP, never merged: the #5716 clip. One farm job in lane conf-s3-looks: brings the lane checkout's builds up to this
# commit (packages with no install scripts, media, the Rust programs, the replica, the pages), then ONE fake-mind
# rehearsal filmed by the camera reel's take (conf-s3-film.mjs). Everything it writes is in the job's own new folders
# ($FARM_DATA/s3f and $FARM_DATA/r3) or the checkout's build output; it removes nothing itself and signals nothing.
set -euo pipefail
D=$FARM_DATA/s3f2
R=$FARM_DATA/r3
S=$PWD
stop() { echo "STOP: $*"; exit 3; }

echo "== $(date -u) job start at $(git rev-parse HEAD)"
# "send": prints the filmed clip's size, sha256 and its bytes as base64 between two marker lines, nothing else
if [ "${1:-}" = send ]; then
  f=$D/film/conference-rehearsal.mp4
  [ -f "$f" ] || stop "no clip"
  echo "== size $(stat -c %s "$f") sha256 $(sha256sum "$f" | cut -d' ' -f1)"
  cat "$D/film/film.json"
  echo "BEGIN-CLIP"
  base64 -w 0 "$f"
  echo
  echo "END-CLIP"
  exit 0
fi
[ "$FARM_LANE" = conf-s3-looks ] || stop "lane is $FARM_LANE"
[ ! -e "$D" ] || stop "the film job folder is already there"
[ ! -e "$R" ] || stop "the film run folder is already there"
w=$R/page/world/world
echo "world folder: ${#w} characters"
[ ${#w} -le 48 ] || stop "the world folder is longer than 48 characters, so a /tmp link would be made"
for l in $(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort -u); do
  case "$l" in rel0153*) stop "a release job is listed: $l" ;; esac
done

mkdir -p "$D/tmp"
# XDG_CACHE_HOME is left as it is: Playwright's Chromium is installed for the user under its cache
export TMPDIR=$D/tmp XDG_DATA_HOME=$D/share XDG_STATE_HOME=$D/state XDG_CONFIG_HOME=$D/config
# the package store, caches and cargo home of this lane's first job (s3), which the checkout's node_modules was
# installed from: a new store makes pnpm want to remove node_modules, which it refuses without a terminal
C=$FARM_DATA/s3
[ -d "$C/pnpm-store" ] || stop "no package store from the first job"
export COREPACK_HOME=$C/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
export npm_config_store_dir=$C/pnpm-store npm_config_cache=$C/npm-cache npm_config_update_notifier=false
export SIM_ASSETS_CACHE=$C/assets CARGO_HOME=$C/cargo
export BRAIN_MODE=fake PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64
unset PLAYWRIGHT_BROWSERS_PATH

T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
for f in rustc cargo; do [ -x "$T/bin/$f" ] || stop "1.94.0 has no $f"; done
export PATH=$T/bin:$PATH
command -v caddy > /dev/null || stop "no caddy"
command -v ffmpeg > /dev/null || stop "no ffmpeg"

echo "== $(date -u) packages (no install scripts)"
corepack pnpm install --frozen-lockfile --ignore-scripts
echo "== $(date -u) media"
corepack pnpm assets:pull --set web,runtime
echo "== $(date -u) Rust programs"
(cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked -p assets --bin assets-check)
echo "== $(date -u) replica"
[ -x "$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" ] || stop "no wasm-bindgen from the first job"
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
PKG=$S/v2/target/wasm-load/pkg
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
echo "== $(date -u) page, character set and engine page"
corepack pnpm --filter @souls/web build
corepack pnpm build:viewer
npm --prefix v2/web ci --ignore-scripts --no-audit --no-fund
V2_REPLICA_PKG=$PKG npm --prefix v2/web run build

export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
for b in worldd gatewayd directoryd testworld assets-check register-world; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" "$V2_WEB/index.html" apps/web/dist/index.html mars/viewer/dist/client/modular/humanoid/kit.json; do [ -f "$f" ] || stop "no $f"; done

echo "== $(date -u) load before the run"
uptime
echo "== $(date -u) the filmed rehearsal (fake minds)"
rc=0
node tools/playtest/conference/conf-s3-film.mjs --run "$R" --out "$D/film" > "$D/film.out" 2>&1 || rc=$?
echo "== $(date -u) the filmed rehearsal ended with exit $rc; its last lines:"
tail -12 "$D/film.out" | cut -c1-600
echo "== processes still naming this run's folder (listed only, nothing is stopped)"
ps -eo pid,ppid,user,args | grep -F "$R/" | cut -c1-160 || true
ls -l "$D/film" | cut -c1-200
echo "== $(date -u) film done (exit $rc)"
exit "$rc"
