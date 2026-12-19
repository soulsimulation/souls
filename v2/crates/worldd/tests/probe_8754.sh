#!/usr/bin/env bash
# Temporary (#8754): main's places.rs built and its sweep started; the branch built beside it; then the branch's doorway
# cases, sweep and worlds together, and the timed served suites on their own at the end.
set -uo pipefail
mkdir -p .local; L=$PWD/.local; cd v2; f=crates/worldd/src/places.rs
rm -f $L/side-* $L/sweep-* $L/*.bin
build() { # build <which> <more cargo options>
  local k=$1; shift
  cargo test -p worldd --test stand_side --test probe_sweep "$@" --no-run > $L/build-$k.txt 2>&1 || { grep -E "^error" -A9 $L/build-$k.txt | head -60; return 1; }
  for t in stand_side probe_sweep; do cp "$(sed -n "s/.*Executable tests\/$t.rs (\(.*\))/\1/p" $L/build-$k.txt)" $L/$t-$k.bin; done
}
run() {
  (cd crates/worldd; $L/stand_side-$1.bin --nocapture > $L/side-$1.txt 2>&1
   $L/probe_sweep-$1.bin --nocapture > $L/sweep-$1.txt 2>&1
   { echo "== side $1"; tail -25 $L/side-$1.txt | cut -c1-420
     echo "== sweep $1"; grep -E "^SWEEP|test result|panicked" $L/sweep-$1.txt; grep -E "^BAD|^   " $L/sweep-$1.txt | cut -c1-250 | head -90; } > $L/said-$1.txt; cat $L/said-$1.txt)
}
cp $f $L/places.rs.branch
cp crates/worldd/tests/places_main.txt $f; touch $f
build main; built=$?; cp $L/places.rs.branch $f; touch $f
[ $built = 0 ] || exit 1
run main & m=$!
S="--test pockets --test no_reach --test class_seats --test restart_places --test resting_slots --test moved_places"
build branch --lib --test probe_dump $S || exit 1
run branch & b=$!
(cd ..; bash v2/crates/worldd/tests/probe_dump.sh branch > $L/worlds.txt 2>&1; echo "== worlds"; grep -E "places, | total" $L/worlds.txt; cd $L; diff -r places-base places-branch | sed -E "s/Scope\(\[[^]]*\]\)/S/g" | cut -c1-500 | head -40)
# The tree as it would be published: the pre-push check on it, while the sweeps run from their own programs.
(cd ..; rm -f v2/crates/worldd/tests/probe_* v2/crates/worldd/tests/places_main.txt; echo "== quick"; V2_QUICK_BASE=$BASE bash v2/tools/ci.sh quick 2>&1 | grep -E "^v2:|^error|^warning|Diff in|rror:" -A6 | head -60; echo "quick exit ${PIPESTATUS[0]}"; git status --short | head)
wait $m $b
echo "== suites"
cargo test -p worldd --lib places 2>&1 | grep -E "^test .*(FAILED|places)|test result|panicked"
cargo test -p worldd --no-fail-fast $S 2>&1 | grep -E "^test |test result|panicked|Running" | cut -c1-200
