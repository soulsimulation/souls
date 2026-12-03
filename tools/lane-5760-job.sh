#!/usr/bin/env bash
# Lane #5760 A4's farm job (removed before the PR is ready). Run from the lane checkout's v2 folder.
# Writes only the tests' logs and their kept world folders, under its own new folder in $FARM_DATA (printed).
set -u
out="$FARM_DATA/5760-a4-$1"
mkdir "$out" || exit 3
export RESTART_OUT="$out"
echo "out=$out"
cargo fmt --all --check > "$out/fmt.log" 2>&1
echo "fmt-exit=$?"
cargo clippy -p worldd --lib --test carry_served --locked -- -D warnings > "$out/clippy.log" 2>&1
echo "clippy-exit=$?"
run() {
  local name=$1
  shift
  cargo test --release -p worldd --locked "$@" > "$out/$name.log" 2>&1
  echo "$name-exit=$?"
  grep -E "^test result|FAILED|panicked|^then to another point|^to 1 m outside" "$out/$name.log"
}
run lib --lib
run walk_goal --test carry_served walk_goal -- --nocapture
run join --test join
run restart_places --test restart_places
run standing_restart --test standing_restart
run restart_crew_walk --test restart_crew_walk
run first_walk --test first_walk
run court_spots --test court_spots
