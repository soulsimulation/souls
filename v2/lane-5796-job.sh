#!/usr/bin/env bash
# #5796 lane job on the test farm (temporary: removed before the PR is ready). Run from the lane checkout's root.
# Writes only its own new folder under $FARM_DATA (logs, the Eden facts file), the lane's build folder and the
# checkout's node_modules. Prints each step's exit code and its test result lines.
set -u
out="$FARM_DATA/5796-seated-reach-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir "$out" || exit 2
echo "out: $out"
root="$(pwd)"
cd v2 || exit 2
step() {
  local name="$1"; shift
  "$@" > "$out/$name.log" 2>&1
  local code=$?
  echo "== $name exit $code"
  grep -E "^test result:|^test .* FAILED|^failures:|panicked at|^error" "$out/$name.log" | head -40
}
step fmt cargo fmt --check -p skills -p sim -p worldd
sed -n '1,80p' "$out/fmt.log"
step sim cargo test -p sim
step worldd cargo test -p worldd --tests
cd "$root" || exit 2
step install corepack pnpm install --frozen-lockfile --ignore-scripts
step export node v2/tools/import-eden/export/export.ts --map content/worlds/eden/map.json --out "$out/eden-2026.facts.json"
cd v2 || exit 2
export EDEN_FACTS="$out/eden-2026.facts.json"
step eden cargo test -p worldd --test eden -- --ignored --nocapture --test-threads 4 i5796 a_soul_boards_the_rowing_boat a_soul_sits_at_a_picnic_table a_soul_walks_down_from_a_roof a_toilet_upstairs c17_a1 c15_ c19_ c23_a2 c25_lights i3691 i3802 p1_a_soul_boards p2_only_the_driver land_features indoor_things
grep -E "i5796|from outside the classroom|from the chair|sit on the classroom" "$out/eden.log" | head -20
echo "== job end $(date -u +%H:%M:%SZ)"
