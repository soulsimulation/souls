#!/usr/bin/env bash
# Lane #5791, temporary (removed before its pull request is ready): the R2 doorway test under load on the test farm.
# Usage: bash v2/tools/dev/lane-5791-load.sh <label> <rounds> <parallel>
# Builds the carry_served tests once, then runs the doorway test <rounds> x <parallel> times, <parallel> copies at a
# time, each its own process with its own world. Logs and the tests' scratch worlds go to a new folder under
# $FARM_DATA, printed first. Exits 0 only when every run passed.
set -u
label=$1 rounds=$2 par=$3
test_name=r2_a_beam_turns_through_a_doorway_narrower_than_it_is_long
out="$FARM_DATA/lane-5791-$label"
mkdir "$out" || exit 3
mkdir "$out/t" || exit 3
echo "out: $out"
cd v2 || exit 3
date -u
if ! cargo test -p worldd --test carry_served --no-run > "$out/build.log" 2>&1; then
  tail -40 "$out/build.log"
  exit 4
fi
bin=$(grep -o 'tests/carry_served\.rs ([^)]*)' "$out/build.log" | sed 's/.*(\(.*\))/\1/' | tail -1)
echo "bin: $bin"
test -x "$bin" || exit 5
date -u
n=0
for r in $(seq 1 "$rounds"); do
  for j in $(seq 1 "$par"); do
    n=$((n + 1))
    (
      TMPDIR="$out/t" "$bin" --exact "$test_name" --nocapture > "$out/run-$n.log" 2>&1
      echo "exit $?" >> "$out/run-$n.log"
    ) &
  done
  wait
  echo "round $r done: $(date -u)"
done
pass=0
fail=0
for k in $(seq 1 "$n"); do
  f="$out/run-$k.log"
  if grep -q '^test result: ok. 1 passed' "$f" && grep -q '^exit 0$' "$f"; then
    pass=$((pass + 1))
  else
    fail=$((fail + 1))
    echo "== run $k failed:"
    grep -m4 -E "panicked|walk [0-9]+:|^test result|^exit" "$f"
  fi
done
echo "runs: $n passed: $pass failed: $fail"
grep -h "^R2: " "$out"/run-*.log | sort | uniq -c
test "$fail" -eq 0
