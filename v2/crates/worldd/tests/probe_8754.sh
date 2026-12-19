#!/usr/bin/env bash
# Temporary (#8754): both builds first, then every check side by side, each into .local/.
set -uo pipefail
mkdir -p .local; L=$PWD/.local; cd v2; f=crates/worldd/src/places.rs; bins=$CARGO_TARGET_DIR/debug/deps
build() { cargo test -p worldd "$@" --no-run 2>&1 | tee -a $L/build.txt | grep -E "^error|^warning|Executable" -A8 | cut -c1-300; }
keep() { cp "$(ls -t $bins/$1-* | grep -v '\.d$' | head -1)" $L/$2; }
: > $L/build.txt; cp $f $L/places.rs.branch; cp crates/worldd/tests/places_main.txt $f
build --test stand_side --test probe_sweep; keep stand_side side-main.bin; keep probe_sweep sweep-main.bin
cp $L/places.rs.branch $f; touch $f
build --lib --test stand_side --test probe_sweep --test probe_dump --test pockets --test no_reach --test class_seats --test restart_places --test resting_slots --test moved_places
keep stand_side side-branch.bin; keep probe_sweep sweep-branch.bin
cd crates/worldd
$L/side-main.bin --nocapture > $L/side-main.txt 2>&1 & 
$L/side-branch.bin --nocapture > $L/side-branch.txt 2>&1 &
$L/sweep-main.bin --nocapture > $L/sweep-main.txt 2>&1 &
$L/sweep-branch.bin --nocapture > $L/sweep-branch.txt 2>&1 &
wait; cd ../../..
for k in branch main; do echo "== side $k"; tail -25 $L/side-$k.txt | cut -c1-420; done
for k in branch main; do echo "== sweep $k"; grep -E "^SWEEP|test result|panicked" $L/sweep-$k.txt; grep -E "^BAD|^   " $L/sweep-$k.txt | cut -c1-250 | head -70; done
bash v2/crates/worldd/tests/probe_dump.sh branch > $L/worlds.txt 2>&1 & w=$!
echo "== clippy"; (cd v2; cargo clippy -p worldd --lib --test stand_side --locked -- -D warnings 2>&1 | grep -E "^(error|warning)|Finished" -A9 | head -60)
wait $w; echo "== worlds"; tail -12 $L/worlds.txt; (cd $L; diff -r places-base places-branch | cut -c1-900 | head -40)
echo "== suites"; (cd v2; cargo test -p worldd --lib places 2>&1 | grep -E "^test |test result|panicked"; cargo test -p worldd --no-fail-fast --test pockets --test no_reach --test class_seats --test restart_places --test resting_slots --test moved_places 2>&1 | grep -E "^test |test result|panicked|Running" | cut -c1-200)
