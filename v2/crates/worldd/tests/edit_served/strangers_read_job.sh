# #5442 stage A: the one read-only farm job. Sourced by the job's own shell, in the checkout's root. It starts no world.
#
# It writes only in its own new folder, $FARM_DATA/5442read-1 (temp files, made-up files, build and test output), and
# in the lane's own Cargo target folder. It opens, outside the checkout:
# - $FARM_DATA/5377s/{s1,s2}/world/world/log and $FARM_DATA/5442e/{s1,s2}/world/world/log (hashed before and after)
# - $FARM_DATA/5644e, by loop_0_read_worlds only: it lists loop_0_holds, t and its six
#   worlds' entries folders, and reads each one's facts.json, world.json, world.kinds, log, one views header and entries
# - $FARM_DATA/5442e/{s1,s2}/strangers.json, by strangers-summary.mjs only, once its tests have passed
# - the farm's pinned Rust 1.94.0 and its offline crates, and the farm's lock files and process list
# The order is fixed: no real strangers.json before the made-up files pass, and no 5442e log before all four known
# answers pass.
set -u
stop() { echo "STOP: $1 ($(date -u +%FT%TZ))"; exit 3; }
echo "SLOT TAKEN $(date -u +%FT%TZ)"
lanes=$(ps -eo args | grep "^bash bin/farm-exec " | awk '{print $3}' | sort -u)
echo "lanes waiting or running:" $lanes
echo "slots held by:" $(awk 'FNR==1{print $1}' "$HOME"/souls-farm/locks/slot*/job)
echo "$lanes" | grep -qx "5442-read" || stop "the list does not show this job itself"
if echo "$lanes" | grep -q "^rel0153"; then stop "a release job is here"; fi
[ "$(echo "$lanes" | wc -l)" -le 4 ] || stop "more than 4 lanes have jobs, so one may be waiting"
git rev-parse HEAD
[ -z "$(git --no-optional-locks status --porcelain)" ] || stop "the checkout is not clean"

OUT="${FARM_DATA:?}/5442read-1"
mkdir "$OUT" || stop "the output folder is there already"
mkdir "$OUT/t" || stop "no temp folder"
export TMPDIR="$OUT/t"
command -v node || stop "no node"

echo "== strangers-summary.mjs on made-up files"
STRANGERS_MADE_UP="$OUT/made-up" node --test tools/playtest/arena/new-engine/strangers-summary.test.mjs > "$OUT/summary-test.txt" 2>&1
made=$?
echo "its tests exit $made"
grep -E "(tests|pass|fail) [0-9]+$" "$OUT/summary-test.txt"
if [ "$made" = 0 ]; then
  for n in s1 s2; do
    node tools/playtest/arena/new-engine/strangers-summary.mjs "$FARM_DATA/5442e/$n/strangers.json" "$n"
    echo "$n: summary exit $?"
  done
else
  echo "NOT READ: the summary's tests failed, so no strangers.json was opened"
fi

TC="$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu"
[ -x "$TC/bin/cargo" ] && [ -x "$TC/bin/rustc" ] || stop "the pinned toolchain is not complete"
export PATH="$TC/bin:$PATH" RUSTUP_AUTO_INSTALL=0 CARGO_NET_OFFLINE=true
[ "$(command -v cargo)" = "$TC/bin/cargo" ] || stop "cargo is not the toolchain's own"
cd v2 || stop "no v2"
cargo test --locked -p worldd --test edit_served --no-run > "$OUT/build.txt" 2>&1
built=$?
echo "== build exit $built ($(date -u +%FT%TZ))"
[ "$built" = 0 ] || { grep -E -A 14 "^error" "$OUT/build.txt" | head -c 8000; stop "the build failed"; }

AT=set_down_onto::seated_loop
# one <name> <test> [--ignored]: one test in its own process, its output kept and shown whole
one() {
  name=$1; shift
  cargo test --locked -p worldd --test edit_served -- --exact "$@" --nocapture > "$OUT/$name.txt" 2>&1
  code=$?
  echo "== $name exit $code ($(date -u +%FT%TZ))"
  grep -E "^\[|^test result|panicked|^NO RESULT|^assertion|^  (left|right)" "$OUT/$name.txt"
  return $code
}
hashes() { for n in s1 s2; do echo "$2 $n $(sha256sum < "$FARM_DATA/$1/$n/world/world/log")"; done; }

one made-up "$AT::strangers_read::strangers_0_made_up" || stop "a known answer failed"
one loop-made-up "$AT::loop_0_read_made_up" || stop "a known answer failed"
LOOP_OWN="$FARM_DATA/5644e" one loop-worlds "$AT::loop_0_read_worlds" --ignored || stop "a known answer failed"
hashes 5377s "before: 5377s"
STRANGERS_5377="$FARM_DATA/5377s" one kept "$AT::strangers_read::strangers_0_kept" --ignored
kept=$?
hashes 5377s "after: 5377s"
[ "$kept" = 0 ] || stop "a known answer failed, so 5442's logs were not opened"
hashes 5442e "before: 5442e"
STRANGERS_5442="$FARM_DATA/5442e" one read "$AT::strangers_read::strangers_1_read" --ignored
read=$?
hashes 5442e "after: 5442e"
echo "JOB END $(date -u +%FT%TZ)"
exit $read
