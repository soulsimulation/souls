# #5658: one filmed run of the strangers' two-bay build on the test farm, for looking at between fixes. Fake minds only.
#   bash tools/playtest/arena/new-engine/two-bays-film-job.sh <run name, at most 6 characters> <case> <minutes> <seed> [passes: 1 or 0] [a worldd unit test filter, run after the film] [lint]
# It lists farm jobs by lane name only, and ends only itself if a release job or more than four jobs are there. In the
# lane's checkout and target folder it runs the installs and builds the #5435 film used (pnpm install with no install
# scripts, assets:pull for web and runtime, cargo release builds with the pinned 1.94.0 toolchain, wasm-bindgen-cli
# 0.2.130, the replica package, the web page, the viewer's character set and the engine page). Then it runs strangers.mjs
# once with --film into one new folder, $FARM_DATA/<run name> (the world, the seats' folders, the film, stills and
# strangers.json), and prints the film's size and hash. It deletes nothing and signals nothing but what strangers.mjs
# itself started. A seat's folder is opened by nobody but its own client and policy.
set -euo pipefail
stop() { echo "STOP: $*"; exit 3; }
[[ "${1:-}" =~ ^[a-z0-9]{1,6}$ ]] || stop "no run name"
[ -n "${FARM_DATA:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ] || stop "this isn't a farm job"
[[ "${FARM_LANE:-}" =~ ^5658-build ]] || stop "the lane is not 5658-build"
CASE=$2 MINUTES=$3 SEED=$4
# POLICY_AGAIN (a test setting, 0 = off): the seats' policy may choose a refused command again after that many turns
echo "the policy's try-again setting: ${POLICY_AGAIN:-0}"
export WORLDD_TRIAL_PASSES=${5:-1}
D=$FARM_DATA/$1
S=$PWD
[ ! -e "$D" ] || stop "the run's folder is already there"
names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
echo "jobs, by name, at $(date -u +%FT%TZ):"; echo "$names"
case "$names" in *rel0153*) stop "a release job is there" ;; esac
[ "$(echo "$names" | wc -l)" -le 4 ] || stop "more than four jobs"
git status --short
T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
grep -qx rust-std-wasm32-unknown-unknown "$T/lib/rustlib/components" || stop "1.94.0 has no wasm32"
export PATH=$T/bin:$PATH RUSTUP_AUTO_INSTALL=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 BRAIN_MODE=fake
rustc --version
mkdir "$D"; mkdir "$D/tmp"
K=$FARM_DATA/keep58
mkdir -p "$K"
export TMPDIR=$D/tmp XDG_CACHE_HOME=$K/cache XDG_DATA_HOME=$K/share XDG_STATE_HOME=$K/state XDG_CONFIG_HOME=$K/config
export COREPACK_HOME=$K/corepack npm_config_store_dir=$K/pnpm-store npm_config_cache=$K/npm-cache npm_config_update_notifier=false
export SIM_ASSETS_CACHE=$K/assets
echo "== $(date -u +%T) packages and media"
corepack pnpm install --frozen-lockfile --ignore-scripts
corepack pnpm assets:pull --set web,runtime
echo "== $(date -u +%T) Rust programs and replica"
(cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked -p assets --bin assets-check)
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
PKG=$S/v2/target/wasm-load/pkg
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
echo "== $(date -u +%T) pages"
corepack pnpm --filter @souls/web build
corepack pnpm build:viewer
npm --prefix v2/web ci --ignore-scripts --no-audit --no-fund
V2_REPLICA_PKG=$PKG npm --prefix v2/web run build
export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
echo "== $(date -u +%T) the run: $CASE, $MINUTES minutes, seed $SEED"
rc=0
node tools/playtest/arena/new-engine/strangers.mjs --case "$CASE" --seats 8 --minutes "$MINUTES" --late 60 --seed "$SEED" --dir "$D/r" --film --policy-again "${POLICY_AGAIN:-0}" || rc=$?
echo "== $(date -u +%T) the run ended with exit $rc"
n=$(ps -eo args | FOLDER="$D" awk 'index($0, ENVIRON["FOLDER"]) { n++ } END { print n + 0 }')
echo "processes that name the run's folder: $n"
film=$(find "$D/r/wide" -maxdepth 1 -name '*.webm' -print -quit)
[ -n "$film" ] || stop "no film"
echo "film: $film"
sha256sum "$film"; stat -c '%s bytes' "$film"
ffprobe -v error -show_entries format=duration -of default=nw=1 "$film"
node "$S/tools/playtest/arena/new-engine/strangers-outcome.mjs" "$D/r/strangers.json" || echo "outcome exit $?"
echo "== the world's refusals (its own log, by the checked reader), and where each Soul ended"
node -e '
const o = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")), w = o.worldLog ?? {};
console.log("policy try-again:", o.policyAgain ?? "off");
console.log("ended:", o.ended, "| failed:", o.failed ?? null, "| film seats start s:", o.filmSeatsStart_s ?? null);
console.log("by code:", JSON.stringify(w.byCode ?? w.why ?? null));
console.log("let through, by the world records:", JSON.stringify(w.passes ?? "not read"));
console.log("holders farthest from their hands, mm:", JSON.stringify(Object.values(o.holderFarthest ?? {}).map((h) => h.mm)));
for (const r of (w.refusals ?? []).slice(-60)) console.log(JSON.stringify(r));
for (const t of (o.timeline ?? [])) console.log("t", t.s, "filled", t.filled, JSON.stringify(t.places), "crews", t.crews?.length, "held", t.held);
for (const r of (o.end?.souls ?? [])) console.log("soul", JSON.stringify(r));
' "$D/r/strangers.json" || echo "summary exit $?"
if [ -n "${6:-}" ]; then
  echo "== $(date -u +%T) unit tests of worldd named $6 (no world)"
  (cd v2 && cargo test --locked -p worldd --lib "$6") || echo "unit tests exit $?"
fi
if [ "${7:-}" = lint ]; then
  echo "== $(date -u +%T) format (kept as a patch in the run's folder; the checkout's files are changed by it) and Clippy"
  (cd v2 && cargo fmt --all) || echo "fmt exit $?"
  git diff > "$D/fmt.patch"
  wc -c "$D/fmt.patch"
  (cd v2 && cargo clippy --locked -p sim -p worldd --all-targets -- -D warnings) || echo "clippy exit $?"
  echo "== kind names in engine source (the no-kind-names step of v2/tools/ci.sh is not run here)"
fi
echo "== $(date -u +%T) done (run exit $rc)"
exit "$rc"
