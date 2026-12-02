#!/usr/bin/env bash
# Release e2e for 0.153.0 on the test farm, at the pinned head plus this one file. Fake minds, loopback, every
# world's data in this job's own new folder under $FARM_DATA. Builds the page, the character set and the engine's
# release programs from this checkout, then films:
#   (a) a new person's first run: tools/release/first-day/steps.mjs, takes a and b (pair, approve, the Soul visible);
#   (b)+(c) the camera reel on Eden 2026: group-tennis-eden (Follow, 4 Souls) and broadcast-busy-eden (6 Souls, 180 s),
#       variants new (default page) and bnew (?broadcast=new).
set -uo pipefail
OUT=${FARM_DATA:?}/rel0153-e2e-$(date -u +%Y%m%dT%H%M%SZ)
mkdir -p "$OUT"
echo "out $OUT"
echo "head $(git rev-parse HEAD)"
source ~/.nvm/nvm.sh && nvm use 22 > "$OUT/nvm.log" 2>&1 || { echo "STOP no node 22"; exit 10; }
node --version
step() { local s=$SECONDS name=$1; shift; echo "== $name start $(date -u +%T)"; "$@" > "$OUT/$name.log" 2>&1; local c=$?; echo "== $name exit $c after $((SECONDS - s)) s"; return $c; }
need() { command -v "$1" > /dev/null && echo "have $1" || { echo "STOP missing $1"; exit 11; }; }
need caddy; need ffmpeg; need cargo
rustup target list --installed | grep -qx wasm32-unknown-unknown && echo "have wasm32 target" || { echo "STOP no wasm32 target"; exit 11; }
PNPM="npx -y pnpm@10.27.0"
step install $PNPM install --frozen-lockfile --prefer-offline || exit 12
node --input-type=module -e "import { resolvePlaywright, browsersPath } from './tools/playtest/lib/platform.mjs'; const b = browsersPath(); const pw = resolvePlaywright(); if (!pw) { console.log('STOP no playwright'); process.exit(13); } const exe = pw.chromium.executablePath(); const fs = await import('node:fs'); console.log('chromium', fs.existsSync(exe) ? 'present' : 'MISSING', 'browsers path set', !!b); if (!fs.existsSync(exe)) process.exit(13);" || exit 13
step assets $PNPM assets:pull || exit 14
step web $PNPM --filter @souls/web build || exit 15
step viewer $PNPM build:viewer || exit 16
T=${CARGO_TARGET_DIR:?}
PKG=$PWD/v2/target/wasm-load/pkg
(
  cd v2 || exit 1
  step cargo-progs cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld || exit 17
  step cargo-check cargo build --release --locked -p assets --bin assets-check || exit 17
  step cargo-register cargo build --release --locked -p directoryd --bin register-world || exit 17
  bindgen=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
  [ -x "$T/tools/bin/wasm-bindgen" ] && [ "$("$T/tools/bin/wasm-bindgen" --version)" = "wasm-bindgen $bindgen" ] ||
    step bindgen-install cargo install wasm-bindgen-cli --version "$bindgen" --locked --root "$T/tools" --quiet || exit 17
  step replica cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors || exit 17
  step bindgen "$T/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$T/wasm32-unknown-unknown/release/replica.wasm" || exit 17
) || { echo "STOP engine build failed"; exit 17; }
export V2_BIN=$T/release SOULS_REPLICA_PKG=$PKG
ls "$V2_BIN" | grep -E '^(worldd|gatewayd|directoryd|testworld|assets-check|register-world)$' | tr '\n' ' '; echo

# (a) first run: the prod-like stack, then the two takes
FD=$OUT/first-day
mkdir -p "$FD"
mkfifo "$FD/old-page.fifo"
node tools/playtest/arena/new-engine/old-page.mjs --dir "$FD/stack" > "$FD/old-page.fifo" 2> "$FD/old-page.err" &
OLD=$!
echo "old-page pid $OLD"
exec 3< "$FD/old-page.fifo"
# read its two address lines as it prints them (EOF if it ends first); fd 3 stays open so it never blocks on output
while read -r -u 3 line; do echo "$line" >> "$FD/old-page.out"; case "$line" in "new engine "*) break ;; esac; done
if grep -q '^ready ' "$FD/old-page.out"; then
  PAGE=$(sed -n 's/^ready //p' "$FD/old-page.out")
  ENG=$(sed -n 's/^new engine \([^ ]*\) .*/\1/p' "$FD/old-page.out")
  DIRY=$(sed -n 's/.* directory \([^ ]*\) .*/\1/p' "$FD/old-page.out")
  GW=$(sed -n 's/.* gateway \([^ ]*\)$/\1/p' "$FD/old-page.out")
  echo "first-day stack ready $(date -u +%T)"
  FIRST_DAY_OUT=$FD/a DIRECTORY=$DIRY GATEWAY=$GW ADVERT=${ENG}views/world.json NAME=Wren TAKE=a \
    step first-day-a node .claude/skills/proof/record.mjs --url "${PAGE}?hour=12:00" --time-of-day keep --local-storage sim.dev=Tess \
      --steps tools/release/first-day/steps.mjs --out "$FD/take-a.mp4" --viewport desktop
  SOUL=$(node -e 'try{console.log(JSON.parse(require("fs").readFileSync(process.argv[1],"utf8")).soul)}catch{}' "$FD/a/table.json")
  echo "take a soul ${SOUL:-none}"
  if [ -n "$SOUL" ]; then
    FIRST_DAY_OUT=$FD/b SOUL=$SOUL TAKE=b \
      step first-day-b node .claude/skills/proof/record.mjs --url "${PAGE}?hour=12:00#soul/$SOUL" --time-of-day keep --local-storage sim.dev=Tess \
        --steps tools/release/first-day/steps.mjs --out "$FD/take-b.mp4" --viewport desktop
  fi
  cat "$FD"/a/steps.jsonl "$FD"/b/steps.jsonl
else
  echo "first-day stack not ready"; tail -c 1500 "$FD/old-page.err"
fi
kill -TERM $OLD; wait $OLD; echo "old-page ended $?"; exec 3<&-

# (b) Follow and (c) Broadcast ?broadcast=new, on busy Eden
step reel node tools/camera-reel/run.mjs --scene group-tennis-eden,broadcast-busy-eden --variants new,bnew=broadcast=new --out "$OUT/reel" --port 7640
tail -n 40 "$OUT/reel.log"
echo "files"; find "$OUT" -maxdepth 3 \( -name '*.mp4' -o -name 'report.json' -o -name 'scene.json' -o -name 'steps.jsonl' \) | sed "s|$OUT/||"
echo "processes left with this folder:"; ps -eo pid,pgid,ppid,args | grep -F "$OUT" | cut -c1-200
echo "done $(date -u +%T)"
