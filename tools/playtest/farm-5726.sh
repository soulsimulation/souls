#!/usr/bin/env bash
# TEMPORARY (#5726): the fix's checks and the meal's filmed join-once walk, as one test farm job. Removed in a normal
# commit before the PR is ready. Run by farm-exec in this lane's checkout. Writes this checkout (node_modules, builds,
# and the meal PR's four files copied in from its commit, untracked) and one new folder under FARM_DATA, whose path it
# prints. Fake minds, loopback only.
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

# 1. Format, lints and the kind-name rule on sim, then the ground tests with the fix.
(set +e; cd v2 && cargo fmt -p sim -- --check; echo "fmt exit: $?")
(set +e; cd v2 && cargo clippy -p sim --all-targets --locked -- -D warnings 2>&1 | tail -30; echo "clippy exit: ${PIPESTATUS[0]}")
(set +e; cd v2 && grep -rniEw --include="*.rs" "lamps?|seats?|cups?" crates/sim/src/ground | grep -vE "^[^:]+:[0-9]+:[[:space:]]*//"; echo "kind-name grep exit (1 is none): $?")
(set +e; cd v2 && cargo test -p sim --test table_top --test under_seats 2>&1 | grep -E "^test |test result:|panicked|points where"; echo "tests exit: ${PIPESTATUS[0]}")

# 2. No ground newly sealed off on Eden or Mars camp, with the wider box.
node v2/tools/import-eden/export/export.ts --out "$OUT/eden-2026.facts.json" | cut -c1-200
node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-camp.json --map content/worlds/mars/map.json --out "$OUT/mars-camp.facts.json" | cut -c1-200
(set +e; cd v2 && UNDER_FACTS="$OUT/eden-2026.facts.json,$OUT/mars-camp.facts.json" cargo test -p sim --release --test under_seats -- --ignored --nocapture 2>&1 | grep -vE "^\s+(Compiling|Running)" | tail -20; echo "sealed exit: ${PIPESTATUS[0]}")

# 3. The meal (PR #5717's entry, supplement and runner, at its head) on a world built from this commit, filmed.
mkdir -p tools/playtest/join-once
for f in content/kinds/food/shared_meal.json packages/conformance/conformance/shared-meal-20261202.json \
  tools/playtest/join-once/cases.mjs tools/playtest/join-once/join-once.mjs; do
  test ! -e "$f"
  git show "$MEAL:$f" > "$f"
done
node tools/assets/pull.mjs --set web,runtime,test --quiet
npx -y pnpm@10.27.0 --filter web build
node tools/assets/mars-web.mjs
SOULS_ENGINE_BUILDS="$OUT/engine-builds" node v2/tools/dev/engine-build.mjs > "$OUT/engine-build.json"
cat "$OUT/engine-build.json"
V2_BIN="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).bin)' "$OUT/engine-build.json")"
SOULS_REPLICA_PKG="$(node -e 'console.log(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).pkg)' "$OUT/engine-build.json")"
export V2_BIN SOULS_REPLICA_PKG
JOIN_ONCE_OUT="$OUT/run" BRAIN_MODE=fake node tools/playtest/join-once/join-once.mjs run --case meal --dir "$OUT/run" --film 2>&1 | tee "$OUT/run.log" | tail -30
echo "frames: $(ls "$OUT/run/frames" | wc -l)"
ls -la "$OUT/run/page.webm"
# A contact sheet of the joins (the film's seconds 15 to 38), four across, for looking at on the laptop.
if command -v ffmpeg; then
  ffmpeg -loglevel error -start_number 15 -i "$OUT/run/frames/f%04d.png" -frames:v 1 -vf "select='lte(n,23)',scale=480:-1,tile=4x6" "$OUT/joins.png"
  ls -la "$OUT/joins.png"
fi
