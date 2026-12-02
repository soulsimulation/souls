#!/usr/bin/env bash
# TEMPORARY (#5726): the meal's join-once walk with a trace of where each sit starts and whether it glides, as one test
# farm job. Removed in a normal commit before the PR is ready. Run by farm-exec in this lane's checkout. Writes this
# checkout (builds, and the meal PR's four files copied in from its commit, untracked) and one new folder under
# FARM_DATA, whose path it prints. Fake minds, loopback only.
set -euo pipefail
OUT="$FARM_DATA/5726-seat-$1"
MEAL=613bf298fd9a5c2a968675b81eee29f49659b2e2
test ! -e "$OUT"
mkdir -p "$OUT"
echo "out: $OUT"
source ~/.nvm/nvm.sh
nvm use 22
node --version
npx -y pnpm@10.27.0 install --frozen-lockfile --prefer-offline

# The meal (PR #5717's entry, supplement and runner, at its head) on a world built from this commit, filmed, traced.
mkdir -p tools/playtest/join-once
for f in content/kinds/food/shared_meal.json packages/conformance/conformance/shared-meal-20261202.json \
  tools/playtest/join-once/cases.mjs tools/playtest/join-once/join-once.mjs; do
  git show "$MEAL:$f" > "$f"
done
# With "main-ground", the engine is built with the branch base's ground rule (no box under a slot-less table's top),
# for comparison; the file is put back from this commit when the job ends.
GROUND=v2/crates/sim/src/ground/scene.rs
if [ "${2:-}" = main-ground ]; then
  git show bac33c40cf28c4e65ee7fabb4d71a49b8f6ea35c:$GROUND > "$GROUND"
  trap 'git show HEAD:$GROUND > "$GROUND"' EXIT
  echo "ground: the branch base's"
fi
node tools/assets/pull.mjs --set web,runtime,test --quiet
npx -y pnpm@10.27.0 --filter web build
node tools/assets/mars-web.mjs
SOULS_ENGINE_BUILDS="$OUT/engine-builds" node v2/tools/dev/engine-build.mjs > "$OUT/engine-build.json"
cat "$OUT/engine-build.json"
V2_BIN="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bin)' "$OUT/engine-build.json")"
SOULS_REPLICA_PKG="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).pkg)' "$OUT/engine-build.json")"
export V2_BIN SOULS_REPLICA_PKG
export SIT_TRACE_5726=1
JOIN_ONCE_OUT="$OUT/run" BRAIN_MODE=fake node tools/playtest/join-once/join-once.mjs run --case meal --dir "$OUT/run" --film 2>&1 | tee "$OUT/run.log" | tail -30
echo "frames: $(ls "$OUT/run/frames" | wc -l)"
grep -rh "sit-trace" "$OUT/run" | cut -c1-400 || echo "no sit-trace lines"
# Every traced position of a body standing on the floor within the table top's footprint (x -450..450 mm, z 1800..4200
# mm in the world: the table at z 3000 mm, its top 900 x 2400 mm), then each body's track at the half second.
grep -rh "pos-trace" "$OUT/run" > "$OUT/pos-trace.txt" || true
echo "pos-trace lines: $(wc -l < "$OUT/pos-trace.txt")"
node -e '
const lines = require("fs").readFileSync(process.argv[1], "utf8").split("\n").filter(Boolean);
const rows = lines.map((l) => Object.fromEntries(l.split(" ").slice(1).map((kv) => kv.split("="))));
const on = rows.filter((r) => r.slot === "None" && Math.abs(+r.x) <= 450000 && +r.z >= 1800000 && +r.z <= 4200000);
console.log("on or over the table top:", on.length);
for (const r of on.slice(0, 40)) console.log("  over", r.at, r.body, r.x, r.y, r.z);
for (const r of rows.filter((r) => +r.at % 500000 === 0 || +r.at % 500000 < 50000)) console.log("track", r.at, r.body, r.slot, Math.round(r.x / 1000), Math.round(r.y / 1000), Math.round(r.z / 1000));
' "$OUT/pos-trace.txt" | head -400
node -e 'const r=require(process.argv[1]); for (const [k,v] of Object.entries(r.seats)) console.log("seat:", k, v.seat, JSON.stringify(v.walk))' "$OUT/run/report-private.json"
