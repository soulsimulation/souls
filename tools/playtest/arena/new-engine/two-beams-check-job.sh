# #5658: the short served check before a long run, on the test farm: the two-bay world with quick fake-mind seats, the
# ordinary client and the generic policy, ended as soon as five places are filled (three frames held by their crews
# and two beams beside each other), or after <minutes>. Not filmed. Exit 0 only when the five are filled.
#   bash tools/playtest/arena/new-engine/two-beams-check-job.sh <run name, at most 6 characters> [minutes, default 6] [passes: 1 or 0] [recover] [from commit] [to commit]
# It lists farm jobs by lane name only and ends only itself if a release job or more than four jobs are there. With the
# farm's own pinned 1.94.0 toolchain it runs pnpm install with no install scripts, the cargo release builds of worldd,
# gatewayd, directoryd, testworld and assets-check, wasm-bindgen-cli 0.2.130 and the replica package, in the lane's
# checkout and target folder. Then one strangers.mjs run into one new folder, $FARM_DATA/<run name> (the world, the
# seats' folders, strangers.json), and the world log's refusals and passes through the checked reader. It deletes
# nothing and signals nothing but what strangers.mjs itself started. A seat's folder is opened by nobody but its own
# client and policy.
set -euo pipefail
stop() { echo "STOP: $*"; exit 3; }
[[ "${1:-}" =~ ^[a-z0-9]{1,6}$ ]] || stop "no run name"
[ -n "${FARM_DATA:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ] || stop "this isn't a farm job"
[[ "${FARM_LANE:-}" =~ ^5658-build ]] || stop "the lane is not 5658-build"
MINUTES=${2:-6}
export WORLDD_TRIAL_PASSES=${3:-1}
D=$FARM_DATA/$1
S=$PWD
[ ! -e "$D" ] || stop "the run's folder is already there"
names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
echo "jobs, by name, at $(date -u +%FT%TZ):"; echo "$names"
case "$names" in *rel0153*) stop "a release job is there" ;; esac
[ "$(echo "$names" | wc -l)" -le 4 ] || stop "more than four jobs"
T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
grep -qx rust-std-wasm32-unknown-unknown "$T/lib/rustlib/components" || stop "1.94.0 has no wasm32"
export PATH=$T/bin:$PATH RUSTUP_AUTO_INSTALL=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 BRAIN_MODE=fake
mkdir "$D"; mkdir "$D/tmp" "$D/web"
echo '<!doctype html><title>5658 check: no page</title>' > "$D/web/index.html"
K=$FARM_DATA/keep58
mkdir -p "$K"
export TMPDIR=$D/tmp XDG_CACHE_HOME=$K/cache XDG_DATA_HOME=$K/share XDG_STATE_HOME=$K/state XDG_CONFIG_HOME=$K/config
export COREPACK_HOME=$K/corepack npm_config_store_dir=$K/pnpm-store npm_config_cache=$K/npm-cache npm_config_update_notifier=false
echo "== $(date -u +%T) at $(git rev-parse HEAD): packages, Rust programs and replica"
corepack pnpm install --frozen-lockfile --ignore-scripts
(cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked -p assets --bin assets-check)
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
export V2_BIN=$CARGO_TARGET_DIR/release V2_REPLICA_PKG=$CARGO_TARGET_DIR/wasm-load/pkg V2_WEB=$D/web
export SOULS_REPLICA_PKG=$V2_REPLICA_PKG
if [ -n "${5:-}" ] && [ -n "${6:-}" ]; then
  echo "== WITHOUT the client changes from $5 to $6: v2/client/src in this job's own checkout is changed back (never committed, never pushed)"
  git diff "$5" "$6" -- v2/client/src | git apply -R
  git status --short
fi
if [ "${4:-}" = recover ]; then
  echo "== $(date -u +%T) the recovery check (recover-check.mjs: two frames held, then two beams by one crew that runs only what its client prints)"
  rc=0
  node tools/playtest/arena/new-engine/recover-check.mjs --dir "$D/r" || rc=$?
  echo "== $(date -u +%T) the recovery check ended with exit $rc"
  node -e 'const o = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")); console.log("pass:", o.pass ?? false, "| failed:", o.failed ?? null, "| cases:", JSON.stringify(o.cases));' "$D/r/recover-check.json" || true
  exit "$rc"
fi
echo "== $(date -u +%T) the check: $MINUTES minutes at most, passes $WORLDD_TRIAL_PASSES"
rc=0
node tools/playtest/arena/new-engine/strangers.mjs --case CHECK-two-beams --seats 8 --minutes "$MINUTES" --late 20 --seed 1 --dir "$D/r" || rc=$?
echo "== $(date -u +%T) the run ended with exit $rc"
node -e '
const o = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")), w = o.worldLog ?? {};
console.log("ended:", o.ended, "| failed:", o.failed ?? null, "| s:", o.checked_s ?? null);
console.log("by code:", JSON.stringify(w.byCode ?? w.why ?? null), "| passes:", JSON.stringify(w.passes ?? "not read"));
for (const r of (w.refusals ?? []).slice(-40)) console.log(JSON.stringify(r));
let was = null;
for (const t of (o.timeline ?? [])) { const now = JSON.stringify(t.places); if (now !== was) console.log("t", t.s, "filled", t.filled, now); was = now; }
console.log("holders farthest from their hands, mm:", JSON.stringify(Object.values(o.holderFarthest ?? {}).map((h) => h.mm)));
process.exit(/places are filled$/.test(String(o.ended)) ? 0 : 1);
' "$D/r/strangers.json"
