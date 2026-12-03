#!/usr/bin/env bash
# #5808 diagnostic (not for merge): the pinned motion history run twice, with the walk's place kept while it waits to be
# sent again (DIAG5808_OLD=1, main's rule) and released (the fix); each run's re-send lines, hash and records dumped to
# a new .local/5808-pin-<time>/ in this checkout, then where the two first differ.
set -u
cd "$(dirname "$0")/../../.."
out=$PWD/.local/5808-pin-$(date -u +%H%M%S)
mkdir -p "$out"
T=motion_history_is_bit_identical_to_its_pinned_hash
cargo test -p worldd --locked --test join --no-run 2>&1 | tail -2
for arm in old new; do
  if [ "$arm" = old ]; then export DIAG5808_OLD=1; else unset DIAG5808_OLD; fi
  DIAG5808_DUMP=$out/$arm.dump cargo test -p worldd --locked --test join "$T" -- --exact --nocapture > "$out/$arm.log" 2>&1
  echo "== $arm: exit $?"
  grep -E "motion history:|test result" "$out/$arm.log" | cut -c1-200
  grep -c "DIAG5808 resend" "$out/$arm.log"
  grep -E "DIAG5808 (wait|resend|final)" "$out/$arm.log" | sed -E "s/Id \{ scope: Scope\(\[[^]]*\]\), counter: ([0-9]+) \}/b\1/" > "$out/$arm.diag"
  cut -c10- "$out/$arm.diag" | tr "\n" ";"; echo
done
echo "== records: old $(wc -l < "$out/old.dump") new $(wc -l < "$out/new.dump")"
first=$(cmp "$out/old.dump" "$out/new.dump" | head -1)
echo "first difference: $first"
line=$(cmp "$out/old.dump" "$out/new.dump" | sed -n 's/.* line \([0-9]*\)$/\1/p')
if [ -n "$line" ]; then
  echo "tick field: $(sed -n "${line}p" "$out/new.dump" | grep -o "5: Uint([0-9]*)" | head -1)"
  diff "$out/old.diag" "$out/new.diag" | head -12
  echo "-- old record (line $line):"; sed -n "${line}p" "$out/old.dump" | cut -c1-3000
  echo "-- new record (line $line):"; sed -n "${line}p" "$out/new.dump" | cut -c1-3000
fi
