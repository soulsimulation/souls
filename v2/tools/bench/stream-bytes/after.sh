#!/bin/bash
# stream-bytes-t3 farm job, after the change: replica's stream unit tests, then the bench (job.sh after), then
# v2/tools/ci.sh's six pull-request legs (rust, sim, worldd, worldd-edit, wasm, client), each run to its end with its
# log in $FARM_DATA/stream-bytes-t3-ci-<leg>.log and its exit code printed.
#   bash v2/tools/bench/stream-bytes/after.sh    from the farm lane checkout, inside a farm job
# ci.sh reads its builds under v2/target, so v2/target is made a link to this lane's CARGO_TARGET_DIR when it is absent.
set -uo pipefail
test -n "${CARGO_TARGET_DIR:-}" && test -n "${FARM_DATA:-}" || exit 2
source ~/.nvm/nvm.sh && nvm use 22 >/dev/null
date -u
(cd v2 && cargo test --locked -p replica --lib stream) || { echo "replica stream tests exit $?"; exit 1; }
bash v2/tools/bench/stream-bytes/job.sh after || echo "bench job exit $?"
# The before arm's parts again, through this analyser (packer check and what each change alone would take).
for S in 6 25 100; do
  a="$FARM_DATA/stream-bytes-t3-after/before-s$S.analysis.json"
  node v2/tools/bench/stream-bytes/part-bytes.mjs "$FARM_DATA/stream-bytes-t3-before/s$S/r1/world" > "$a" || echo "reanalyse s$S exit $?"
  node -e 'const a=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));console.log(JSON.stringify({before:+process.argv[2],parts:a.parts,secs:a.secs,bytesPerS:a.bytesPerS,field6Packer:a.field6Packer,contextForm:a.contextForm,counterfactual:a.counterfactual}))' "$a" "$S" || echo "summary s$S exit $?"
done
node --test apps/web/src/v2-engine/stream-format.test.ts apps/web/src/v2-engine/source/generations.test.ts 2>&1 | tail -8
(cd apps/web && npx tsc --noEmit -p .) && echo "web tsc ok" || echo "web tsc exit $?"
if [ ! -e v2/target ]; then ln -s "$CARGO_TARGET_DIR" v2/target; fi
ls -ld v2/target
for leg in rust sim worldd worldd-edit wasm client; do
  date -u
  log="$FARM_DATA/stream-bytes-t3-ci-$leg.log"
  bash v2/tools/ci.sh "$leg" > "$log" 2>&1
  echo "ci $leg exit $? log=$log"
  grep -E "^v2: .* took|^test result:|FAILED|panicked at" "$log" | tail -40
done
date -u; echo "after done"
