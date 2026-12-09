#!/usr/bin/env bash
# Builds what the camera reel needs in this checkout, on the machine that will run it (remote.sh runs this there after
# every checkout; a second run only rebuilds what changed). Needs on PATH: Node 22.18+, corepack, cargo with the
# wasm32-unknown-unknown target, ffmpeg, and caddy (or CADDY=<file>). Playwright's Chromium must be installed for the
# user (`corepack pnpm --filter @souls/web exec playwright install chromium`, once).
set -euo pipefail
cd "$(dirname "$0")/../.."
step() { local s=$SECONDS; echo "== $*"; "$@"; echo "== $((SECONDS - s)) s"; }
command -v "${CADDY:-caddy}" >/dev/null || { echo "no caddy on PATH and no CADDY"; exit 1; }
step corepack pnpm install --frozen-lockfile
step corepack pnpm assets:pull
step corepack pnpm --filter @souls/web build
step corepack pnpm build:viewer
cd v2
# the programs run.mjs runs (old-page.mjs `releaseBin`), then the Soul client's replica package (as v2/tools/ci.sh builds it)
step cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld
step cargo build --release --locked -p assets --bin assets-check
step cargo build --release --locked -p directoryd --bin register-world
bindgen=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
[ -x target/tools/bin/wasm-bindgen ] && [ "$(target/tools/bin/wasm-bindgen --version)" = "wasm-bindgen $bindgen" ] ||
  step cargo install wasm-bindgen-cli --version "$bindgen" --locked --root target/tools --quiet
step cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
step target/tools/bin/wasm-bindgen --target web --out-dir target/wasm-load/pkg target/wasm32-unknown-unknown/release/replica.wasm
