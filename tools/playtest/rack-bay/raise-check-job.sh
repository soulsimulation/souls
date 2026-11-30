# #5442's raise check as one job on the test farm: its no-world tests, the build, then worlds 1, 2 and 3 in turn, each
# only if the one before did what its steps need. Its one argument is the commit it must be run at. Everything it
# makes is in the checkout's and the build's own folders and one new folder, and is kept.
set -euo pipefail
export PATH="$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu/bin:$PATH" RUSTUP_AUTO_INSTALL=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0
jobs_now() {
  NAMES=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
  echo "jobs, by name, at $(date -u +%FT%TZ):" && echo "$NAMES"
  case "$NAMES" in *rel0153*) echo "a release job is there: this job ends" && exit 7 ;; esac
  [ "$(echo "$NAMES" | wc -l)" -le 4 ] || { echo "more than four jobs: this job ends" && exit 8; }
}
jobs_now
test "$(git rev-parse HEAD)" = "$1"
ROOT=$(git rev-parse --show-toplevel)
rustc --version
grep -x "rust-std-wasm32-unknown-unknown" "$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu/lib/rustlib/components"
OUT="$FARM_DATA/rc1"
LENGTH=$(printf %s "$OUT/1/w" | wc -c)
echo "a world's path has $LENGTH characters (at most 48)"
test "$LENGTH" -le 48
mkdir "$OUT"
mkdir "$OUT/tmp" "$OUT/web"
export TMPDIR="$OUT/tmp"
echo '<!doctype html><title>5442 raise check: no page</title>' > "$OUT/web/index.html"
corepack pnpm install --frozen-lockfile --ignore-scripts
node --test "$ROOT/tools/playtest/arena/new-engine/holders.test.mjs" "$ROOT/tools/playtest/rack-bay/raise-check.test.mjs"
cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld
cargo build --release --locked -p assets --bin assets-check
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
sha256sum "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/wasm-load/pkg/replica_bg.wasm"
export V2_BIN="$CARGO_TARGET_DIR/release" V2_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg" V2_WEB="$OUT/web"
export SOULS_REPLICA_PKG="$V2_REPLICA_PKG" BRAIN_MODE=fake
jobs_now
echo "world 1 at $(date -u +%FT%TZ)"
node "$ROOT/tools/playtest/rack-bay/raise-check.mjs" --world 1 --dir "$OUT/1"
echo "world 2 at $(date -u +%FT%TZ)"
node "$ROOT/tools/playtest/rack-bay/raise-check.mjs" --world 2 --dir "$OUT/2"
echo "world 3 at $(date -u +%FT%TZ)"
node "$ROOT/tools/playtest/rack-bay/raise-check.mjs" --world 3 --dir "$OUT/3"
echo "every world's steps are done at $(date -u +%FT%TZ)"
