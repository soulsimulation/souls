#!/bin/bash
# #5712 farm job (work in progress, removed before the pull request is ready). Runs from the farm lane's checkout (cwd)
# at the commit under test; journeys.mjs and view-steps.mjs are read from this script's own folder.
# 1. Installs Playwright's Chromium at the revision the checkout's pinned Playwright (mars/viewer's @playwright/test)
#    expects, into Playwright's default folder for this user, where later jobs find it with no setting
#    (tools/playtest/lib/platform.mjs browsersPath). PLAYWRIGHT_SKIP_BROWSER_GC=1: no installed revision is removed.
# 2. Builds the old page's local stack with no downloads: node_modules (pnpm store), media (shared cache, --offline),
#    apps/web, the character set, release engine programs and the replica's WASM package (lane's CARGO_TARGET_DIR,
#    cargo --offline; the package into the checkout's v2/target/wasm-load/pkg, where the first-day agent reads it).
# 3. journeys.mjs: the first-run, Follow and Broadcast journeys on a loopback fake-mind stack in this job's folder.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
OUT="$FARM_DATA/5712-farm-chromium/$(date -u +%Y%m%dT%H%M%SZ)-$(git rev-parse --short=9 HEAD)"
mkdir -p "$OUT"
echo "out=$OUT"
date -u; uptime
echo "head=$(git rev-parse HEAD)"
test -n "${CARGO_TARGET_DIR:-}"
source ~/.nvm/nvm.sh && nvm use 22 >/dev/null
echo "node $(node --version); PLAYWRIGHT_BROWSERS_PATH=${PLAYWRIGHT_BROWSERS_PATH:-unset}"
CADDY_BIN=$(command -v "${CADDY:-caddy}") || { echo "no caddy: stopping"; exit 3; }
echo "caddy: $CADDY_BIN"
corepack pnpm install --frozen-lockfile --prefer-offline --ignore-scripts

echo "== 1. Playwright's Chromium"
export PLAYWRIGHT_SKIP_BROWSER_GC=1
corepack pnpm --dir mars/viewer exec playwright --version
corepack pnpm --dir mars/viewer exec playwright install --dry-run chromium
corepack pnpm --dir mars/viewer exec playwright install chromium
node --input-type=module -e "
const m = await import('$PWD/tools/playtest/lib/platform.mjs');
console.log('browsers folder: ' + m.browsersPath());
const pw = m.resolvePlaywright();
console.log('playwright from: ' + pw.from + '; chromium: ' + pw.chromium.executablePath());
const b = await pw.chromium.launch({ headless: true, args: m.launchArgs({ gpu: 'swiftshader' }).args });
console.log('launched headless: ' + b.version());
await b.close();
"
date -u

echo "== 2. build (offline)"
node tools/assets/pull.mjs --offline --quiet
corepack pnpm --filter @souls/web build
corepack pnpm build:viewer
(cd v2 && cargo build --release --locked --offline -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked --offline -p assets --bin assets-check)
(cd v2 && cargo build --release --locked --offline -p directoryd --bin register-world)
BG=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' v2/Cargo.lock)
echo "wasm-bindgen $BG"
(cd v2 && cargo install wasm-bindgen-cli --locked --offline --root "$CARGO_TARGET_DIR/tools" --version "$BG")
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --offline --features vectors)
PKG="$PWD/v2/target/wasm-load/pkg"
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
date -u; echo "built"

echo "== 3. journeys"
export V2_BIN="$CARGO_TARGET_DIR/release" SOULS_REPLICA_PKG="$PKG" CADDY="$CADDY_BIN" BRAIN_MODE=fake HOLD_MS=360000
node "$HERE/journeys.mjs" "$OUT"
date -u; echo "job done; out=$OUT"
