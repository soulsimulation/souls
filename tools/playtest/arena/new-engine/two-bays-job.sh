# THE INTERRUPTION AND THE DISCONNECT ARE THIS HARNESS'S OWN DESIGN, NOT T7'S. EVERY POST AND RESULT MUST SAY SO, AND THE
# RESENT MESSAGE IS NO PROOF THAT AN AGENT CAN HANDLE AN INTERRUPTION.
#
# The strangers' two-bay runs (E401, #5442) as one job on the test farm: seeds 1 and 2, one run each, and NO reruns.
# NOT RUN YET. It waits for #5651's outcome, the way-out tests (#5652) and the coordinator's go-ahead.
#
# Its one argument is the commit it must be run at. Both settings below must be filled in, reviewed and committed first.
# They are the whole ids (40 characters) of the commits whose engine and whose client the run is for, once #5651's
# outcome is known. With either missing, or the checkout's own engine or client not exactly those, it stops.
ENGINE_COMMIT=""
CLIENT_COMMIT=""
#
# THE COMMAND'S DESCRIPTION MUST SAY ALL OF THIS, with the lane's name, the commit and the keep-alive's length filled in:
#   Through the test farm's connection script (run, not read), queue and run one job with farm-exec, FARM_SLOTS=4 for
#   this job only, lane <lane>, at <commit>. A local `sleep 14400` holds its input open, starts with it and can outlast
#   the job. farm-exec waits for a slot, makes or resets this lane's checkout at that commit, reads farm.conf itself, and
#   sets the build folders and compiler cache, which the build reads and writes. The job runs two-bays-job.sh, with this
#   commit as its argument. Before anything else, before the worlds and before seed 2, it lists farm jobs by lane name
#   only (ps, grep, cut, sort, uniq). It ends only itself if a release job or more than four jobs are there. It reads the
#   checkout's commits, trees and status with git, rustc's version, and the pinned Rust 1.94.0 wasm32 entry in
#   $HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu/lib/rustlib/components, and uses that toolchain's programs.
#   It makes one new folder, $FARM_DATA/tb1 (temp, a one-line web page, hashes, and a folder for each seed with
#   strangers.json, its world with keys, pairing, account and log files, and its creator's and seats' own folders), after
#   checking that a world's path is at most 48 characters. Installs and builds, in the checkout and this lane's own
#   target folder: `corepack pnpm install --frozen-lockfile --ignore-scripts` (package registry and package store),
#   cargo release builds of worldd, gatewayd, directoryd, testworld and assets-check, wasm-bindgen-cli 0.2.130 --locked
#   (crate registry), and the replica wasm package. It runs the no-world tests (one uses loopback connections inside its
#   own process), and skips the one that deletes a temp folder. Each run twice uses pgrep and ps to find its own eight
#   seats' client processes by their home folders, and keeps only their ids and start times. It hashes the built programs, the wasm package and the
#   page before the first world and after each seed, and compares them. Each seed runs strangers.mjs once. That starts
#   run.sh (worldd, gatewayd, directoryd, origin, caddy and node) and one seat's relay on loopback ports, and reads the
#   public stream, the creator file, world.kinds and the engine's and client's source for code names. It pairs the
#   creator and eight fake-mind Souls, approving them as test people through the local directory. It sends the creator's
#   edits and each owner's one message, then one owner's same message again at a time from the seed. It starts eight
#   policy processes, whose clients run in their own homes. At a time from the seed, it closes one client's relayed
#   connections, takes none for 30 to 80 s, and then takes them again. It reads the stopped world's own log for a fixed
#   list of fields, and strangers-outcome.mjs reads strangers.json. Nobody opens a seat's log or home, except its own
#   client and policy, which read and write theirs. It ends only what it started: policy processes (SIGTERM, then SIGKILL
#   after 3 s, through their handles), client and pairing commands past their time limits, clients by their own quit, and
#   run.sh's own process group by the harness (SIGTERM, then SIGKILL after 15 s). run.sh stops its own programs, including
#   the seeding directoryd, and runs its usual `rm -f w.sock` in each new world folder, where no socket exists yet. After
#   each seed, the job looks at process lines in memory and prints only how many name its new folder. It signals none of
#   those, and ends if there are any. Everything else is kept.
#
# STOP RULES. Each ends the job. Nothing is run again and no other seed starts. Tell the coordinator first:
#   2 a setting, the argument or a folder is missing or wrong; 3 the checkout, engine, client or toolchain isn't the one
#   named; 5 something built changed during the runs; 6 a process still names the job's folder; 7 a release job is
#   there; 8 more than four jobs; 9 a run printed a fault, or ended by itself without results; and 10 to 20, each a
#   run's own (strangers-outcome.mjs STOPS): a fault (10), the world stopped (11), a signal (12), a seat's process (13),
#   something not read (14), a holder moved by the world (15), a Soul taken out of its crew while its client should have
#   been there (16), the two events not both whole (17), a counted holder past 700 mm or never read (18), a harness fault
#   in the disconnect (19), and results that can't be read (20). Any other exit is a build's or a test's own failure. A seed whose time was up, with
#   everything read, doesn't stop the next seed. Nor does a pass. "Way out not tested" is said of a Soul, never "stuck"
#   or "free". It needs its own test in another world (#5652), and this job never tries one.
#
# KEPT: all of $FARM_DATA/tb1, the checkout, the target folder and the job's output. Nothing is deleted.
# MAY BE READ: the job's output, hashes.*, and in strangers.json the fields strangers-outcome.mjs reads and the harness's
#   header names. A world's log may be read only through world-log.mjs or another checked reader with a fixed list.
# MAY NOT BE READ, by anyone: any seat's or creator's folder (commands.jsonl, policy.jsonl, any `.souls`), tokens, keys,
#   pairing, account and mailbox files, view.key, and the world folder's `seed` folder and `logs` folder.
set -euo pipefail
stop() { echo "stop rule $1: $2"; exit "$1"; }
for NAME in ENGINE_COMMIT CLIENT_COMMIT; do
  [[ "${!NAME}" =~ ^[0-9a-f]{40}$ ]] || stop 2 "$NAME isn't filled in with a whole commit id: nothing has started"
done
[[ "${1:-}" =~ ^[0-9a-f]{40}$ ]] || stop 2 "the commit to run at isn't given: nothing has started"
[ -n "${FARM_DATA:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ] || stop 2 "this isn't a farm job: nothing has started"

TOOLCHAIN="$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu"
export PATH="$TOOLCHAIN/bin:$PATH" RUSTUP_AUTO_INSTALL=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 BRAIN_MODE=fake
jobs_now() {
  local names
  names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
  echo "jobs, by name, at $(date -u +%FT%TZ):"
  echo "$names"
  case "$names" in *rel0153*) stop 7 "a release job is there" ;; esac
  [ "$(echo "$names" | wc -l)" -le 4 ] || stop 8 "more than four jobs"
}
jobs_now

# The checkout, its engine and its client are exactly the ones named.
[ "$(git rev-parse HEAD)" = "$1" ] || stop 3 "the checkout isn't at the commit given"
[ -z "$(git status --porcelain --untracked-files=no)" ] || stop 3 "the checkout's files are changed"
same() { # <commit> <path>: the checkout has that commit's own <path>
  local theirs ours
  theirs=$(git rev-parse --verify "$1:$2") || stop 3 "$2 can't be found at the commit named"
  ours=$(git rev-parse --verify "HEAD:$2") || stop 3 "$2 isn't in this checkout"
  [ "$theirs" = "$ours" ] || stop 3 "$2 isn't the named commit's"
}
for PART in v2/crates v2/Cargo.toml v2/Cargo.lock v2/tools/dev v2/tools/testworld v2/tools/import-eden content/kinds worlds/templates/empty; do same "$ENGINE_COMMIT" "$PART"; done
same "$CLIENT_COMMIT" v2/client
rustc --version
grep -x "rust-std-wasm32-unknown-unknown" "$TOOLCHAIN/lib/rustlib/components" || stop 3 "the pinned toolchain has no wasm32"

OUT="$FARM_DATA/tb1"
LENGTH=$(printf %s "$OUT/2/world" | wc -c)
echo "a world's path has $LENGTH characters (at most 48)"
[ "$LENGTH" -le 48 ] || stop 2 "a world's path is too long"
[ ! -e "$OUT" ] || stop 2 "the job's folder is already there: there are no reruns"
mkdir "$OUT"
mkdir "$OUT/tmp" "$OUT/web"
export TMPDIR="$OUT/tmp"
echo '<!doctype html><title>5442 two bays: no page</title>' > "$OUT/web/index.html"
ROOT=$(git rev-parse --show-toplevel)
HERE="$ROOT/tools/playtest/arena/new-engine"
corepack pnpm install --frozen-lockfile --ignore-scripts
node --test --test-skip-pattern="a seat's summary reads each crew's ready" "$HERE/holders.test.mjs" "$HERE/run-end.test.mjs" "$HERE/seat-events.test.mjs" \
  "$HERE/strangers.test.mjs" "$HERE/strangers-building.test.mjs" "$HERE/strangers-two-bays.test.mjs" "$HERE/strangers-outcome.test.mjs" \
  "$HERE/world-log.test.mjs" "$ROOT/tools/playtest/rack-bay/raise-check.test.mjs"
cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld
cargo build --release --locked -p assets --bin assets-check
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$CARGO_TARGET_DIR/wasm-load/pkg" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
export V2_BIN="$CARGO_TARGET_DIR/release" V2_REPLICA_PKG="$CARGO_TARGET_DIR/wasm-load/pkg" V2_WEB="$OUT/web"
export SOULS_REPLICA_PKG="$V2_REPLICA_PKG"

hashes() { # <file>: what the worlds run, into a new file
  [ ! -e "$1" ] || stop 5 "a hash file is already there"
  sha256sum "$V2_BIN/worldd" "$V2_BIN/gatewayd" "$V2_BIN/directoryd" "$V2_BIN/testworld" "$V2_BIN/assets-check" \
    "$V2_REPLICA_PKG/replica.js" "$V2_REPLICA_PKG/replica_bg.wasm" "$V2_WEB/index.html" > "$1"
}
unchanged() { # <seed>
  hashes "$OUT/hashes.after-$1"
  cmp "$OUT/hashes.before" "$OUT/hashes.after-$1" || stop 5 "something built changed"
  [ "$(git -C "$ROOT" rev-parse HEAD)" = "$2" ] && [ -z "$(git -C "$ROOT" status --porcelain --untracked-files=no)" ] || stop 5 "the checkout changed"
}
leftovers() { # the folder's name is in awk's environment, not its words, so awk's own line doesn't name it
  local n
  n=$(ps -eo args | FOLDER="$OUT" awk 'index($0, ENVIRON["FOLDER"]) { n++ } END { print n + 0 }')
  echo "processes that name the job's folder: $n"
  [ "$n" -eq 0 ] || stop 6 "a process still names the job's folder (nothing is signalled)"
}
hashes "$OUT/hashes.before"
cat "$OUT/hashes.before"
leftovers

for SEED in 1 2; do
  jobs_now
  echo "seed $SEED starts at $(date -u +%FT%TZ)"
  RAN=0
  node "$HERE/strangers.mjs" --case rack-building-two-bays --seats 8 --minutes 60 --late 120 --seed "$SEED" --dir "$OUT/$SEED" || RAN=$?
  echo "seed $SEED ended at $(date -u +%FT%TZ), exit $RAN"
  SAID=0
  node "$HERE/strangers-outcome.mjs" "$OUT/$SEED/strangers.json" || SAID=$?
  # checked whatever the run came to; each is its own stop rule, and its run's outcome is already printed above
  leftovers
  unchanged "$SEED" "$1"
  [ "$SAID" -eq 0 ] || stop "$SAID" "seed $SEED's own outcome, as said above"
  [ "$RAN" -eq 0 ] || stop 9 "seed $SEED's run exited $RAN"
done
echo "both seeds' one run each is done at $(date -u +%FT%TZ)"
