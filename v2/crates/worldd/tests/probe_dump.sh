#!/usr/bin/env bash
# Temporary (#8754): the places of every template world into .local/places-$1 (one process a world, four at a time).
set -uo pipefail
out=$PWD/.local/places-$1; rm -rf "$out"; mkdir -p "$out" .local/worlds
(
  pnpm install --frozen-lockfile --ignore-scripts > .local/pnpm.log 2>&1 || { tail -20 .local/pnpm.log; exit 8; }
  for t in eden-2026 eden-district hello-hamlet littlemartians-two mars-camp mars-two party-rehearsal conference-rehearsal; do
    case $t in eden*|party*|conference*|hello*) m=content/worlds/eden/map.json ;; little*) m=content/worlds/little-martians/map.json ;; *) m=content/worlds/mars/map.json ;; esac
    echo "$t $m"
  done | xargs -P 4 -L 1 bash -c '[ -s .local/worlds/$0.json ] || node v2/tools/import-eden/export/export.ts --template worlds/templates/$0.json --map $1 --out .local/worlds/$0.json > /dev/null 2> .local/worlds/$0.err || { echo "export $0 failed"; tail -3 .local/worlds/$0.err; rm -f .local/worlds/$0.json; }'
) & e=$!
(cd v2 && cargo test -p worldd --test probe_dump --no-run 2>&1 | tail -4) || exit 1
wait $e; bin=$(ls -t "$CARGO_TARGET_DIR"/debug/deps/probe_dump-* | grep -v '\.d$' | head -1)
cd v2/crates/worldd
ls "$OLDPWD"/.local/worlds/*.json | DUMP_OUT=$out BIN=$bin xargs -P 4 -I{} bash -c 'DUMP_FACTS={} "$BIN" --nocapture 2> {}.run.err | grep places || { echo "dump {} failed"; tail -3 {}.run.err; }'
cd "$out" && wc -l *.places && grep -c '^passage=true' *.places; sha256sum *.places
