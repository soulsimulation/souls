#!/usr/bin/env bash
# Temporary (#8754): the rehearsal on an engine that logs each stand point it judges, stopped once the join is refused.
set -uo pipefail
mkdir -p .local
pnpm install --frozen-lockfile > .local/pnpm.log 2>&1 & i=$!
node v2/tools/dev/engine-build.mjs --env > .local/engine.env 2> .local/engine.err || { tail -40 .local/engine.err; exit 9; }
wait $i || { tail -20 .local/pnpm.log; exit 8; }
set -a; . ./.local/engine.env; set +a
export SOULS_REPLICA_PKG=$V2_REPLICA_PKG BRAIN_MODE=fake
d=.local/gathering-$(date +%s)
timeout 2400 node tools/playtest/gathering/rehearse.mjs --dir $d 2> .local/run.err & r=$!
while kill -0 $r 2>/dev/null && ! grep -q 'souls:no-way' $d/rehearsal-private.json 2>/dev/null; do sleep 1; done
log=$(find $d/ -name worldd.log | head -1)
echo "== refusal"; grep -o '.\{300\}no place to stand.\{200\}' $d/rehearsal-private.json | head -3
echo "== judged after the start"; grep -n P8754 "$log" | tail -60
kill -TERM $r 2>/dev/null; wait $r; echo "rehearsal ended $?"; tail -5 .local/run.err
