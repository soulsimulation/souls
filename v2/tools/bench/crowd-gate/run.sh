#!/usr/bin/env bash
# The crowd gate (#6523): one command, one verdict, absolute bars. Eden 2026 served in lockstep in one process
# (`v2/crates/worldd/tests/acts/crowd_gate.rs`), three scenes of ten world-minutes, three seeds each, the first seed of
# each run twice. Prints a table per scene and `crowd-gate: PASS` or `crowd-gate: FAIL` (exit 0 or 1), and writes
# `.local/crowd-gate/crowd-gate.json` and the full log beside it.
#
#   v2/tools/bench/crowd-gate/run.sh [--fast]     # --fast: one seed a scene
#
# Needs Eden's facts (`EDEN_FACTS`, else `.local/import-eden/eden-2026.facts.json`), which are not in git. A local and
# nightly command, not part of a pull request's ci.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
seeds=3
case "${1:-}" in
  --fast) seeds=1 ;;
  "") ;;
  *) echo "usage: v2/tools/bench/crowd-gate/run.sh [--fast]" >&2; exit 2 ;;
esac
facts=${EDEN_FACTS:-$root/.local/import-eden/eden-2026.facts.json}
if [[ ! -f $facts ]]; then
  echo "crowd-gate: no Eden facts at $facts" >&2
  echo "crowd-gate: make them from the repository root: node v2/tools/import-eden/export/export.ts" >&2
  exit 2
fi
facts=$(cd "$(dirname "$facts")" && pwd)/$(basename "$facts")
out=$root/.local/crowd-gate
mkdir -p "$out"
cd "$root/v2"
cargo build -p worldd --release --tests --quiet
EDEN_FACTS=$facts CROWD_GATE_SEEDS=$seeds CROWD_GATE_OUT=$out \
  cargo test -p worldd --release --test acts --quiet crowd_gate::crowd_gate -- --ignored --nocapture --exact \
  >"$out/crowd-gate.log" 2>&1 || true
grep -E '^(crowd-gate|  )' "$out/crowd-gate.log" || true
grep -q '^crowd-gate: PASS' "$out/crowd-gate.log" && exit 0
grep -q '^crowd-gate: FAIL' "$out/crowd-gate.log" && exit 1
echo "crowd-gate: the run did not finish; see $out/crowd-gate.log" >&2
exit 2
