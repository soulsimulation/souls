#!/usr/bin/env bash
# TEMPORARY (#5726): the meal's filmed join-once walk with the world's position of each body every tick and, from the
# page, where it depicts and draws each Soul every frame. Never merged. Run by farm-exec in this lane's checkout. Writes
# this checkout (builds) and one new folder under FARM_DATA, whose path it prints. Fake minds, loopback only.
set -euo pipefail
OUT="$FARM_DATA/5726-seat-$1"
test ! -e "$OUT"
mkdir -p "$OUT"
echo "out: $OUT"
source ~/.nvm/nvm.sh
nvm use 22
node --version
npx -y pnpm@10.27.0 install --frozen-lockfile --prefer-offline
node tools/assets/pull.mjs --set web,runtime,test --quiet
npx -y pnpm@10.27.0 --filter web build > "$OUT/web-build.log" 2>&1
node tools/assets/mars-web.mjs
SOULS_ENGINE_BUILDS="$OUT/engine-builds" node v2/tools/dev/engine-build.mjs > "$OUT/engine-build.json"
V2_BIN="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bin)' "$OUT/engine-build.json")"
SOULS_REPLICA_PKG="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).pkg)' "$OUT/engine-build.json")"
export V2_BIN SOULS_REPLICA_PKG
export SIT_TRACE_5726=1
JOIN_ONCE_OUT="$OUT/run" BRAIN_MODE=fake node tools/playtest/join-once/join-once.mjs run --case meal --dir "$OUT/run" --film 2>&1 | tee "$OUT/run.log" | tail -12
echo "frames: $(ls "$OUT/run/frames" | wc -l)"
grep -rh "pos-trace" "$OUT/run" > "$OUT/pos-trace.txt" || true
echo "pos-trace lines: $(wc -l < "$OUT/pos-trace.txt")"
ls -la "$OUT/run/page-feet.json" "$OUT/run/page.webm"
node -e 'const f=require(process.argv[1]); console.log("page frames", f.frames.length, "err", f.err, "souls", JSON.stringify(f.souls)); const x=f.frames.find(q=>q.r.length); console.log("sample", JSON.stringify(x).slice(0,600))' "$OUT/run/page-feet.json"
