#!/usr/bin/env bash
# Temporary (#8754): the branch's doorway cases, sweep and worlds; the pre-push check on the tree as published; the
# doorway cases and worlds on main's places.rs; then the timed served suites on their own.
set -uo pipefail
mkdir -p .local; R=$PWD; L=$R/.local; f=v2/crates/worldd/src/places.rs
rm -f $L/side-* $L/sweep-branch* $L/*.bin
S="--test pockets --test no_reach --test class_seats --test restart_places --test resting_slots --test moved_places"
build() { # build <which> <cargo targets>
  local k=$1; shift
  (cd v2; cargo test -p worldd "$@" --no-run) > $L/build-$k.txt 2>&1 || { grep -E "^error" -A9 $L/build-$k.txt | head -60; return 1; }
  for t in stand_side probe_sweep; do
    b=$(sed -n "s/.*Executable tests\/$t.rs (\(.*\))/\1/p" $L/build-$k.txt); [ -n "$b" ] && cp "$b" $L/$t-$k.bin
  done; true
}
side() { (cd v2/crates/worldd; $L/stand_side-$1.bin --nocapture > $L/side-$1.txt 2>&1); echo "== side $1"; grep -E "^test |test result|^card_table|^bench|panicked" $L/side-$1.txt | cut -c1-330 | head -50; }
build branch --lib --test stand_side --test probe_sweep --test probe_dump $S || exit 1
side branch
(cd v2/crates/worldd; $L/probe_sweep-branch.bin --nocapture > $L/sweep-branch.txt 2>&1; echo "== sweep branch"; grep -E "^SWEEP|test result|panicked" $L/sweep-branch.txt) & w=$!
bash v2/crates/worldd/tests/probe_dump.sh branch > $L/worlds.txt 2>&1; echo "== worlds"; grep -E "places, | total|failed" $L/worlds.txt
(cd $L; diff -r places-base places-branch | sed -E "s/Scope\(\[[^]]*\]\)/S/g" | cut -c1-330 | head -60)
wait $w
rm -f v2/crates/worldd/tests/probe_*.rs v2/crates/worldd/tests/places_main.txt; echo "== quick"
V2_QUICK_BASE=$BASE bash v2/tools/ci.sh quick 2>&1 | grep -E "^v2:|^error|^warning|Diff in|rror:" -A6 | head -60; echo "quick exit ${PIPESTATUS[0]}"
git checkout -q -- v2/crates/worldd/tests
cp $f $L/places.rs.branch; cp v2/crates/worldd/tests/places_main.txt $f; touch $f
build main --test stand_side --test probe_dump; built=$?
[ $built = 0 ] && { side main; bash v2/crates/worldd/tests/probe_dump.sh main > $L/worlds-main.txt 2>&1; echo "== judged: main against branch"; diff -r $L/places-base $L/places-main > /dev/null && echo "main's places as recorded before"
  for m in $L/places-main-judged-*; do diff $m ${m/places-main/places-branch}; done | head -60; }
cp $L/places.rs.branch $f; touch $f
echo "== suites"
cd v2; cargo test -p worldd --lib places 2>&1 | grep -E "FAILED|test result|panicked"
cargo test -p worldd --no-fail-fast $S 2>&1 | grep -E "^test |test result|panicked|Running" | cut -c1-200
