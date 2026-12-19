#!/usr/bin/env bash
# Temporary (#8754): the doorway cases and the sweep, on this branch's places.rs and on main's. The branch's run starts
# while main's builds; each result is printed as it ends.
set -uo pipefail
mkdir -p .local; L=$PWD/.local; cd v2; f=crates/worldd/src/places.rs; bins=$CARGO_TARGET_DIR/debug/deps
rm -f $L/side-* $L/sweep-*
build() { # build <which>
  cargo test -p worldd --test stand_side --test probe_sweep --no-run > $L/build-$1.txt 2>&1 || { grep -E "^error" -A9 $L/build-$1.txt | head -60; return 1; }
  for t in stand_side probe_sweep; do cp "$(sed -n "s/.*Executable tests\/$t.rs (\(.*\))/\1/p" $L/build-$1.txt)" $L/$t-$1.bin; done
}
run() { # run <which>
  (cd crates/worldd; $L/stand_side-$1.bin --nocapture > $L/side-$1.txt 2>&1; echo "== side $1"; tail -25 $L/side-$1.txt | cut -c1-420
   $L/probe_sweep-$1.bin --nocapture > $L/sweep-$1.txt 2>&1
   { echo "== sweep $1"; grep -E "^SWEEP|test result|panicked" $L/sweep-$1.txt; grep -E "^BAD|^   " $L/sweep-$1.txt | cut -c1-250 | head -90; })
}
cp $f $L/places.rs.branch
build branch || exit 1
run branch & b=$!
cp crates/worldd/tests/places_main.txt $f; touch $f
build main && run main
cp $L/places.rs.branch $f; wait $b
