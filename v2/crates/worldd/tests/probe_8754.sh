#!/usr/bin/env bash
# Temporary (#8754): the sweep on this branch's places.rs, then on main's (put back after), each into .local/.
set -uo pipefail
mkdir -p .local; cd v2
cargo test -p worldd --test stand_side "$@" -- --nocapture > ../.local/side-branch.txt 2>&1; echo "branch exit $?"
grep -E "^error|^warning: unused|-->" -A6 ../.local/side-branch.txt | head -60
f=crates/worldd/src/places.rs; cp $f ../.local/places.rs.branch; cp ../v2/crates/worldd/tests/places_main.txt $f
cargo test -p worldd --test stand_side "$@" -- --nocapture > ../.local/side-main.txt 2>&1; echo "main exit $?"
cp ../.local/places.rs.branch $f
for k in branch main; do echo "== $k"; grep -E "^OPENING|^SWEEP|test result|panicked" ../.local/side-$k.txt | cut -c1-260; grep -E "^BAD|^   " ../.local/side-$k.txt | cut -c1-330 | head -50; done
