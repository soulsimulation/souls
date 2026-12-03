#!/usr/bin/env bash
# #5808 diagnostic (not for merge): build edit_served once, then run the deck test ROUNDS x PAR times, PAR at once
# (load like CI's: several tests and their served worlds sharing the job's CPUs). Each run's output goes to its own
# log under .local/5808-runs/ in this checkout; the summary and each failure's DIAG5808 and panic lines are printed.
set -u
cd "$(dirname "$0")/../../../.."
ROUNDS=${ROUNDS:-2}
PAR=${PAR:-12}
TEST=deck_kinds::deck_two_carry_a_plywood_sheet_and_a_crew_seats_a_two_by_four_across_two_seated_beams
out=$PWD/.local/5808-runs-$(date -u +%H%M%S)
mkdir -p "$out"
bin=$(cargo test -p worldd --locked --test edit_served --no-run 2>&1 | sed -n 's/.*Executable .*(\(.*\))$/\1/p')
echo "binary: ${bin##*/}"
[ -x "$bin" ] || { echo "no test binary"; exit 1; }
bin=$(realpath "$bin")
cd crates/worldd
for r in $(seq 1 "$ROUNDS"); do
  for i in $(seq 1 "$PAR"); do
    (timeout 1500 "$bin" "$TEST" --exact --nocapture > "$out/run-$r-$i.log" 2>&1; echo "run $r-$i exit $?") &
  done
  wait
  date -u +"round $r done %H:%M:%S"
done
pass=$(grep -l "test result: ok. 1 passed" "$out"/run-*.log | wc -l)
total=$(ls "$out"/run-*.log | wc -l)
echo "passed $pass of $total"
for f in "$out"/run-*.log; do
  grep -q "test result: ok. 1 passed" "$f" && continue
  echo "== ${f##*/}"
  grep -E "DIAG5808|panicked|assertion|Soul [0-9]:" "$f" | tail -8 | cut -c1-600
done
