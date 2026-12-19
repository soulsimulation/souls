#!/usr/bin/env bash
# Temporary (#8754): the card gathering's rehearsal with fake minds, to its end, and each step's answer.
set -uo pipefail
mkdir -p .local
pnpm install --frozen-lockfile > .local/pnpm.log 2>&1 & i=$!
node v2/tools/dev/engine-build.mjs --env > .local/engine.env 2> .local/engine.err || { tail -40 .local/engine.err; exit 9; }
wait $i || { tail -20 .local/pnpm.log; exit 8; }
set -a; . ./.local/engine.env; set +a
export SOULS_REPLICA_PKG=$V2_REPLICA_PKG BRAIN_MODE=fake
d=.local/gathering-$(date +%s)
timeout 2400 node tools/playtest/gathering/rehearse.mjs --dir $d 2> .local/run.err; echo "rehearsal exit $?"
grep -E "^gathering: [0-9]+ " .local/run.err
node -e 'const s=JSON.parse(require("fs").readFileSync(process.argv[1]+"/steps.json"));
  for (const r of s.rows.filter(r=>r.n>=19)) console.log("STEP", r.n, r.who, JSON.stringify(r.words), r.outcome, JSON.stringify(r.facts).slice(0,400), JSON.stringify((r.checks??[]).map(c=>[c.name,c.pass,c.detail])));
  console.log("SUMMARY", JSON.stringify(s.summary)); console.log("ROOM", JSON.stringify(s.room));' $d
