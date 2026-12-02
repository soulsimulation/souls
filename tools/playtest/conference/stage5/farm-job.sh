#!/usr/bin/env bash
# WIP, never merged: the #5710 farm job, in the stage 3 clip job's form (agent/5716-conf-clip conf-s3-job.sh). In lane
# 5710-real-agents: brings the lane checkout's builds up to this commit (packages with no install scripts, media, the
# Rust programs, the replica, the page and its character set), prints the seats' preflight (the CLI's own version and
# status only), runs the stage 5 unit tests, and stops unless the CLI is signed in without a key. With `run <name>`,
# it then runs ONE real-agent conference, filmed, in $FARM_DATA/<name>. Everything it writes is in the job's own
# folders ($FARM_DATA/setup and $FARM_DATA/<name>) or the checkout's build output; it removes nothing itself and
# signals nothing but the run's own children (the runner ends its seats' listeners and the page it started).
#   bash tools/playtest/conference/stage5/farm-job.sh setup | run r1
set -euo pipefail
S=$PWD
C=$FARM_DATA/setup
stop() { echo "STOP: $*"; exit 3; }

echo "== $(date -u) job start at $(git rev-parse HEAD)"
[ "$FARM_LANE" = 5710-real-agents ] || stop "lane is $FARM_LANE"
for l in $(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort -u); do
  case "$l" in rel0153*) stop "a release job is listed: $l" ;; esac
done
mode=${1:-setup}
if [ "$mode" = run ]; then
  R=$FARM_DATA/${2:?a run name}
  [ ! -e "$R" ] || stop "the run folder is already there"
  w=$R/page/world/world
  echo "world folder: ${#w} characters"
  [ ${#w} -le 48 ] || stop "the world folder is longer than 48 characters"
fi

mkdir -p "$C/tmp"
T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
for f in rustc cargo; do [ -x "$T/bin/$f" ] || stop "1.94.0 has no $f"; done
command -v caddy > /dev/null || stop "no caddy"
PKG=$S/v2/target/wasm-load/pkg
(
  # the builds' own caches and homes, all in this lane's setup folder
  export TMPDIR=$C/tmp XDG_DATA_HOME=$C/share XDG_STATE_HOME=$C/state XDG_CONFIG_HOME=$C/config
  export COREPACK_HOME=$C/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
  export npm_config_store_dir=$C/pnpm-store npm_config_cache=$C/npm-cache npm_config_update_notifier=false
  export SIM_ASSETS_CACHE=$C/assets CARGO_HOME=$C/cargo PATH=$T/bin:$PATH
  echo "== $(date -u) packages (no install scripts)"
  corepack pnpm install --frozen-lockfile --ignore-scripts
  echo "== $(date -u) media"
  corepack pnpm assets:pull --set web,runtime
  echo "== $(date -u) Rust programs"
  (cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
  (cd v2 && cargo build --release --locked -p assets --bin assets-check)
  (cd v2 && cargo build --release --locked -p directoryd --bin register-world)
  echo "== $(date -u) replica"
  if [ ! -x "$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" ]; then
    v=$(grep -A1 '^name = "wasm-bindgen"$' v2/Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
    [ -n "$v" ] || stop "Cargo.lock names no wasm-bindgen version"
    cargo install wasm-bindgen-cli --locked --root "$CARGO_TARGET_DIR/tools" --version "$v"
  fi
  (cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
  "$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
  echo "== $(date -u) page and character set"
  corepack pnpm --filter @souls/web build
  corepack pnpm build:viewer
)
export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$PKG BRAIN_MODE=fake PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64
unset PLAYWRIGHT_BROWSERS_PATH
for b in worldd gatewayd directoryd testworld assets-check register-world; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" apps/web/dist/index.html mars/viewer/dist/client/modular/humanoid/kit.json; do [ -f "$f" ] || stop "no $f"; done

echo "== $(date -u) preflight (the CLI's version and status; no file of its own is read)"
p=$(node tools/playtest/conference/stage5/real-agents.mjs preflight)
echo "$p"
echo "== $(date -u) unit tests"
node --test tools/playtest/conference/stage5/real-agents.test.mjs
echo "$p" | node -e 'const p = JSON.parse(require("fs").readFileSync(0, "utf8")); process.exit(p.loggedIn === true && !p.apiKeyInEnv && !/api/i.test(String(p.authMethod)) && p.chromium ? 0 : 1)' \
  || stop "no signed-in subscription login without a key, or no Chromium"
[ "$mode" = run ] || { echo "== $(date -u) setup done"; exit 0; }

echo "== $(date -u) load before the run"
uptime
echo "== $(date -u) the run (real seats, fake world minds)"
rc=0
node tools/playtest/conference/stage5/real-agents.mjs run --dir "$R" --film --minutes 15 > "$FARM_DATA/${2}.out" 2>&1 || rc=$?
echo "== $(date -u) the run ended with exit $rc; its last lines:"
tail -40 "$FARM_DATA/${2}.out" | cut -c1-300
echo "== processes still naming this run's folder (listed only, nothing is stopped)"
ps -eo pid,ppid,user,args | grep -F "$R/" | cut -c1-160 || true
echo "== $(date -u) done (exit $rc)"
exit "$rc"
