#!/usr/bin/env bash
# Lane #5739's farm job (removed before the PR is ready). Run from the lane checkout's v2 folder.
# Writes only the tests' own outputs, under its own new folder in $FARM_DATA (printed).
set -u
out="$FARM_DATA/5739-ckpt-$1"
mkdir "$out" || exit 3
export RESTART_OUT="$out"
echo "out=$out"
cargo fmt --all --check > "$out/fmt.log" 2>&1
echo "fmt-exit=$?"
cargo clippy -p worldd --all-targets --locked -- -D warnings > "$out/clippy.log" 2>&1
echo "clippy-exit=$?"
for i in 1 2; do
  cargo test -p worldd --lib a5739 -- --nocapture > "$out/a5739-$i.log" 2>&1
  echo "a5739-$i-exit=$?"
  grep -E "^#5739|^test result" "$out/a5739-$i.log"
done
cargo test -p worldd --lib > "$out/lib.log" 2>&1
echo "lib-exit=$?"
grep -E "^test result|FAILED|panicked" "$out/lib.log"
cargo test -p worldd --test tick k18c -- --nocapture > "$out/tick.log" 2>&1
echo "tick-exit=$?"
grep -E "^A1|^A2|^test result" "$out/tick.log"
cargo test -p worldd --test restart_crew_walk -- --include-ignored checkpoint_restart > "$out/crew.log" 2>&1
echo "crew-exit=$?"
grep -E "^test |^test result|panicked" "$out/crew.log"
