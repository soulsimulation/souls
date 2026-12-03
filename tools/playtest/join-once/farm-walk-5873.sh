#!/usr/bin/env bash
# TEMPORARY (#5873): the dance's join-once walk as one test farm job, each Soul in its own body. Removed in a normal
# commit before the PR is ready. Run by farm-exec in this lane's checkout. Writes only this checkout (node_modules,
# v2/web's own node_modules from its lockfile, builds, the body importer's own scratch under .local/import-body, which it removes itself) and one new folder under
# FARM_DATA, whose path it prints. Fake minds, loopback only.
set -euo pipefail
OUT="$FARM_DATA/5873-dance-$1"
test ! -e "$OUT"
mkdir -p "$OUT"
echo "out: $OUT"
source ~/.nvm/nvm.sh
nvm use 22
node --version
corepack pnpm install --frozen-lockfile --prefer-offline
node tools/assets/pull.mjs --set web,runtime,test --quiet
corepack pnpm --filter web build
node tools/assets/mars-web.mjs
SOULS_ENGINE_BUILDS="$OUT/engine-builds" node v2/tools/dev/engine-build.mjs > "$OUT/engine-build.json"
cat "$OUT/engine-build.json"
V2_BIN="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bin)' "$OUT/engine-build.json")"
SOULS_REPLICA_PKG="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).pkg)' "$OUT/engine-build.json")"
export V2_BIN SOULS_REPLICA_PKG
npm install --prefix v2/web --no-audit --no-fund
node v2/tools/import-body/presets.ts --out "$OUT/bodies"
node --test tools/playtest/join-once/join-once.test.mjs v2/client/src/together/join.test.mjs
FILM=()
if node --input-type=module -e 'import { existsSync } from "node:fs"; import { resolvePlaywright, browsersPath } from "./tools/playtest/lib/platform.mjs"; browsersPath(); const pw = resolvePlaywright(); process.exit(pw && existsSync(pw.chromium.executablePath()) ? 0 : 1);'; then
  FILM=(--film)
else
  echo "no Chromium for Playwright: the walk runs without --film"
fi
JOIN_ONCE_OUT="$OUT/run" BRAIN_MODE=fake node tools/playtest/join-once/join-once.mjs run --case dance --dir "$OUT/run" --bodies "$OUT/bodies" "${FILM[@]}" 2>&1 | tee "$OUT/run.log"
if [ "${#FILM[@]}" -gt 0 ]; then
  echo "frames: $(ls "$OUT/run/frames" | wc -l)"
  ls -la "$OUT/run/page.webm"
fi
