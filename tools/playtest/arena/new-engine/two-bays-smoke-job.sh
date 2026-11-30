# SMOKE: NOT A RESULT. One short run of the two-bay harness (#5442) on the test farm, to find faults in the HARNESS
# before a long run. It says nothing about independent Souls or building, and it can't pass. ONE run, NO rerun once the
# world starts. It is a copy of two-bays-job.sh that can only do this: its engine and client are fixed below, and its
# one case, seed and folder are written into the one line that starts a run. Every line this job prints carries its
# mark. So does every file the job and the harness write, or its folder does, through SMOKE-NOT-A-RESULT.txt (a world's,
# a client's and a page's own files can't carry a mark of their own).
#
# Its one argument is the commit it must be run at. The command's description must say what two-bays-job.sh's says, with
# one 6-minute seed, the marks, and the lines about the blank job and the results check.
ENGINE_COMMIT="ebd03bbec9388e14db229d2194ab376c0d5691f9"
CLIENT_COMMIT="ebd03bbec9388e14db229d2194ab376c0d5691f9"
MARK="SMOKE: NOT A RESULT"
#
# STOP RULES, each with its own exit, before any world: 2 a setting, the argument or a folder; 3 the checkout, engine,
# client, policy or toolchain; 4 the real job didn't stop when its settings were blank; 5 something built changed;
# 6 a process names the folder; 7 a release job; 8 more than four jobs. After the run, everything below is still checked
# and said, and the job ends with 9 if any of it isn't as it should be: the run's own exit, smoke-check.mjs (its 3 means
# something outside the approved list: nothing of the results is printed), leftovers, hashes, the checkout, and the farm.
set -euo pipefail
stop() { echo "stop rule $1: $2"; exit "$1"; }
jobs_now() {
  local names
  names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
  echo "jobs, by name, at $(date -u +%FT%TZ):"
  echo "$names"
  case "$names" in *rel0153*) stop 7 "a release job is there" ;; esac
  [ "$(echo "$names" | wc -l)" -le 4 ] || stop 8 "more than four jobs"
}
same() { # <commit> <path>: the checkout has that commit's own <path>
  local theirs ours
  theirs=$(git rev-parse --verify "$1:$2") || stop 3 "$2 can't be found at the commit named"
  ours=$(git rev-parse --verify "HEAD:$2") || stop 3 "$2 isn't in this checkout"
  [ "$theirs" = "$ours" ] || stop 3 "$2 isn't the named commit's"
}
hashes() { # <file>: what the world runs, into a new file whose first line is the mark
  [ ! -e "$1" ] || stop 5 "a hash file is already there"
  echo "$MARK" > "$1"
  sha256sum "$V2_BIN/worldd" "$V2_BIN/gatewayd" "$V2_BIN/directoryd" "$V2_BIN/testworld" "$V2_BIN/assets-check" \
    "$V2_REPLICA_PKG/replica.js" "$V2_REPLICA_PKG/replica_bg.wasm" "$V2_WEB/index.html" | while read -r line; do echo "$MARK | $line"; done >> "$1"
}
unchanged() {
  hashes "$OUT/hashes.after"
  cmp "$OUT/hashes.before" "$OUT/hashes.after" || stop 5 "something built changed"
  [ "$(git -C "$ROOT" rev-parse HEAD)" = "$1" ] && [ -z "$(git -C "$ROOT" status --porcelain --untracked-files=no)" ] || stop 5 "the checkout changed"
  echo "every hash, the commit and the checkout are the same as before the run"
}
leftovers() { # the folder's name is in awk's environment, not its words, so awk's own line doesn't name it
  local n
  n=$(ps -eo args | FOLDER="$OUT" awk 'index($0, ENVIRON["FOLDER"]) { n++ } END { print n + 0 }')
  echo "processes that name the job's folder: $n"
  [ "$n" -eq 0 ] || stop 6 "a process still names the job's folder (nothing is signalled)"
}
smoke() { # <commit>
  local name part length ran=0 checked=0 blank=0 bad=""
  for name in ENGINE_COMMIT CLIENT_COMMIT; do
    [[ "${!name}" =~ ^[0-9a-f]{40}$ ]] || stop 2 "$name isn't a whole commit id: nothing has started"
  done
  [[ "${1:-}" =~ ^[0-9a-f]{40}$ ]] || stop 2 "the commit to run at isn't given: nothing has started"
  [ -n "${FARM_DATA:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ] || stop 2 "this isn't a farm job: nothing has started"
  TOOLCHAIN="$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu"
  export PATH="$TOOLCHAIN/bin:$PATH" RUSTUP_AUTO_INSTALL=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 BRAIN_MODE=fake
  jobs_now
  [ "$(git rev-parse HEAD)" = "$1" ] || stop 3 "the checkout isn't at the commit given"
  [ -z "$(git status --porcelain --untracked-files=no)" ] || stop 3 "the checkout's files are changed"
  for part in v2/crates v2/Cargo.toml v2/Cargo.lock v2/tools/dev v2/tools/testworld v2/tools/import-eden content/kinds worlds/templates/empty; do same "$ENGINE_COMMIT" "$part"; done
  same "$CLIENT_COMMIT" v2/client
  same "$CLIENT_COMMIT" tools/playtest/arena/new-engine/strangers-policy.mjs
  echo "the engine, the client and the policy are the named commits' own"
  rustc --version
  grep -x "rust-std-wasm32-unknown-unknown" "$TOOLCHAIN/lib/rustlib/components" || stop 3 "the pinned toolchain has no wasm32"
  ROOT=$(git rev-parse --show-toplevel)
  HERE="$ROOT/tools/playtest/arena/new-engine"
  # the real job, with its settings blank, must stop before anything (its environment has no farm folder either)
  env -u FARM_DATA bash "$HERE/two-bays-job.sh" "$1" || blank=$?
  [ "$blank" -eq 2 ] || stop 4 "the real job with blank settings exited $blank, not 2"

  OUT="$FARM_DATA/SMOKE"
  length=$(printf %s "$OUT/1/world" | wc -c)
  echo "the world's path has $length characters (at most 48)"
  [ "$length" -le 48 ] || stop 2 "the world's path is too long"
  [ ! -e "$OUT" ] || stop 2 "the job's folder is already there: there are no reruns"
  mkdir "$OUT"
  mkdir "$OUT/tmp" "$OUT/web"
  echo "$MARK. Everything in this folder is from one short run that tested the harness only (#5442)." > "$OUT/SMOKE-NOT-A-RESULT.txt"
  echo "<!doctype html><title>$MARK: no page</title>" > "$OUT/web/index.html"
  export TMPDIR="$OUT/tmp"
  corepack pnpm install --frozen-lockfile --ignore-scripts
  node --test --test-skip-pattern="a seat's summary reads each crew's ready" "$HERE/holders.test.mjs" "$HERE/run-end.test.mjs" "$HERE/seat-clients.test.mjs" "$HERE/seat-events.test.mjs" \
    "$HERE/smoke-check.test.mjs" "$HERE/strangers.test.mjs" "$HERE/strangers-building.test.mjs" "$HERE/strangers-two-bays.test.mjs" "$HERE/strangers-outcome.test.mjs" \
    "$HERE/world-log.test.mjs" "$ROOT/tools/playtest/rack-bay/raise-check.test.mjs"
  cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld
  cargo build --release --locked -p assets --bin assets-check
  cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
  cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
  "$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
  export V2_BIN="$CARGO_TARGET_DIR/release" V2_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg" V2_WEB="$OUT/web"
  export SOULS_REPLICA_PKG="$V2_REPLICA_PKG"
  hashes "$OUT/hashes.before"
  cat "$OUT/hashes.before"
  leftovers
  jobs_now
  echo "the one run starts at $(date -u +%FT%TZ)"
  node "$HERE/strangers.mjs" --case SMOKE-two-bays --seed 1 --dir "$OUT/1" || ran=$?
  echo "the one run ended at $(date -u +%FT%TZ), exit $ran"
  # everything is checked and said, whatever the run came to
  [ "$ran" -eq 0 ] || bad="$bad the-run($ran)"
  node "$HERE/smoke-check.mjs" "$OUT/1/SMOKE-NOT-A-RESULT.json" || checked=$?
  [ "$checked" -eq 0 ] || bad="$bad the-checks($checked)"
  (leftovers) || bad="$bad leftovers($?)"
  (unchanged "$1") || bad="$bad unchanged($?)"
  (jobs_now) || bad="$bad jobs($?)"
  [ -z "$bad" ] || stop 9 "not as it should be:$bad"
  echo "the smoke run is done, and everything checked is as it should be, at $(date -u +%FT%TZ)"
}
smoke "$@" 2>&1 | awk -v mark="$MARK" '{ print mark " | " $0; fflush() }'
