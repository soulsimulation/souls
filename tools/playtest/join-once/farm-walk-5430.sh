#!/usr/bin/env bash
# TEMPORARY (#5430): the dance floor's join-once walk as one test farm job. Removed in a normal commit before the PR is
# ready. Run by farm-exec in this lane's checkout. Writes only this checkout (node_modules, builds) and one new folder
# under FARM_DATA, whose path it prints. Fake minds, loopback only.
set -euo pipefail
OUT="$FARM_DATA/5430-dance-$1"
test ! -e "$OUT"
mkdir -p "$OUT"
echo "out: $OUT"
# The engine change (sim forms): its new test, first with the change taken back out of this checkout (it must fail),
# then with it put back (it must pass), then every forms test and the pre-push check (format, no kind names, Clippy).
FIX="$(git diff 156d7426f5e42bfe910690076fd6eac06af66b08 HEAD -- v2/crates/sim/src/forms/mod.rs)"
TEST=a_body_held_standing_in_a_slot_makes_a_move_that_claims_the_legs_where_it_stands
printf '%s\n' "$FIX" | git apply -R
if (cd v2 && cargo test -p sim --lib "$TEST" -- --nocapture) > "$OUT/test-without-change.log" 2>&1; then
  echo "test without the change: PASSED (expected a failure)"; tail -n 30 "$OUT/test-without-change.log"; exit 3
fi
echo "test without the change: failed, as expected"; grep -E "#5430|panicked|resource-held|test result" "$OUT/test-without-change.log" | head -n 12
printf '%s\n' "$FIX" | git apply
git diff --stat
(cd v2 && cargo test -p sim --lib "$TEST" -- --nocapture) 2>&1 | grep -E "#5430|test result|panicked"
(cd v2 && cargo test -p sim --lib forms::) 2>&1 | grep -E "test result|FAILED|panicked"
V2_QUICK_BASE=bac33c40cf28c4e65ee7fabb4d71a49b8f6ea35c bash v2/tools/ci.sh quick 2>&1 | tail -n 15
source ~/.nvm/nvm.sh
nvm use 22
node --version
npx -y pnpm@10.27.0 install --frozen-lockfile --prefer-offline
node tools/assets/pull.mjs --set web,runtime,test --quiet
npx -y pnpm@10.27.0 --filter web build
node tools/assets/mars-web.mjs
SOULS_ENGINE_BUILDS="$OUT/engine-builds" node v2/tools/dev/engine-build.mjs > "$OUT/engine-build.json"
cat "$OUT/engine-build.json"
V2_BIN="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bin)' "$OUT/engine-build.json")"
SOULS_REPLICA_PKG="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).pkg)' "$OUT/engine-build.json")"
export V2_BIN SOULS_REPLICA_PKG
node --test tools/playtest/join-once/join-once.test.mjs v2/client/src/together/join.test.mjs
FILM=()
if node --input-type=module -e 'import { existsSync } from "node:fs"; import { resolvePlaywright, browsersPath } from "./tools/playtest/lib/platform.mjs"; browsersPath(); const pw = resolvePlaywright(); process.exit(pw && existsSync(pw.chromium.executablePath()) ? 0 : 1);'; then
  FILM=(--film)
else
  echo "no Chromium for Playwright: the walk runs without --film"
fi
JOIN_ONCE_OUT="$OUT/run" BRAIN_MODE=fake node tools/playtest/join-once/join-once.mjs run --case dance --dir "$OUT/run" "${FILM[@]}" 2>&1 | tee "$OUT/run.log"
if [ "${#FILM[@]}" -gt 0 ]; then
  echo "frames: $(ls "$OUT/run/frames" | wc -l)"
  ls -la "$OUT/run/page.webm"
fi
