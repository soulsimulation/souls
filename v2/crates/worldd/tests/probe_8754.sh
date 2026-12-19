#!/usr/bin/env bash
# Temporary (#8754): the probe on the test world and on the district with the card table, built once.
set -uo pipefail
mkdir -p .local/facts
facts() {
  if command -v pnpm >/dev/null; then pnpm install --frozen-lockfile --ignore-scripts; else corepack pnpm install --frozen-lockfile --ignore-scripts; fi
  node -e "import('./tools/playtest/gathering/rehearse.mjs').then((m) => console.log(m.gatheringFacts('.local/facts')))"
}
facts > .local/facts.log 2>&1 & f=$!
(cd v2 && cargo test -p worldd --test probe_8754 --no-run 2>&1 | tail -30) || exit 1
wait $f; echo "facts: $?"; tail -4 .local/facts.log
cd v2
cargo test -q -p worldd --test probe_8754 -- --nocapture > ../.local/testworld.out 2>&1 & a=$!
PROBE_ONLY=hall PROBE_FACTS=$PWD/../.local/facts/facts.json cargo test -q -p worldd --test probe_8754 -- --nocapture > ../.local/district.out 2>&1 & b=$!
wait $a; ra=$?; wait $b; rb=$?
echo "== testworld $ra"; grep -c '^BAD' ../.local/testworld.out; grep DOOR ../.local/testworld.out; grep '^BAD' ../.local/testworld.out | head -25; tail -8 ../.local/testworld.out
echo "== district $rb"; grep DOOR ../.local/district.out; grep -- 'table (-1.400' ../.local/district.out | head -30; grep '^BAD' ../.local/district.out | head -25; tail -8 ../.local/district.out
