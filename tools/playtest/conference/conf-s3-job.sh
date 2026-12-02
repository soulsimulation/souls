#!/usr/bin/env bash
# WIP, removed before this PR is ready. Conference stage 3 (#5269): one farm job in lane conf-s3-looks. Checks, the
# setup filmed runs use (packages with no install scripts, media, the Rust programs, the replica, the pages), the
# conference's node tests, then ONE rehearsal with fake minds and the bodies read back from that world's own history.
# No film, no browser. Everything it writes is in the job's own folder ($FARM_DATA) or the checkout's build output;
# it removes nothing itself and signals nothing. It stops before the run if the world's folder would need a /tmp link.
set -euo pipefail
D=$FARM_DATA/s3
S=$PWD
stop() { echo "STOP: $*"; exit 3; }

echo "== $(date -u) job start at $(git rev-parse HEAD)"
[ "$FARM_LANE" = conf-s3-looks ] || stop "lane is $FARM_LANE"

# "second": no build. One more rehearsal with fake minds on the first job's builds (still in the lane checkout), the
# world asked where each speaker is once its form is answered, and the world kept 65 s after the run so the history
# window holding its end is written; then the pose reader on it. Everything in the job's new folders s3r2 and r2.
if [ "${1:-}" = second ]; then
  D=$FARM_DATA/s3r2
  R=$FARM_DATA/r2
  [ ! -e "$D" ] || stop "the second job folder is already there"
  [ ! -e "$R" ] || stop "the second run folder is already there"
  w=$R/page/world/world
  echo "world folder: ${#w} characters"
  [ ${#w} -le 48 ] || stop "the world folder is longer than 48 characters, so a /tmp link would be made"
  mkdir -p "$D/tmp"
  export TMPDIR=$D/tmp XDG_CACHE_HOME=$D/cache XDG_DATA_HOME=$D/share XDG_STATE_HOME=$D/state XDG_CONFIG_HOME=$D/config BRAIN_MODE=fake
  export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$S/v2/target/wasm-load/pkg V2_WEB=$S/v2/web/dist
  for b in worldd gatewayd directoryd testworld assets-check register-world; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
  for f in "$SOULS_REPLICA_PKG/replica.js" "$V2_WEB/index.html" apps/web/dist/index.html mars/viewer/dist/client/modular/humanoid/kit.json; do [ -f "$f" ] || stop "no $f"; done
  command -v caddy > /dev/null || stop "no caddy"
  trc=0; node --test tools/playtest/conference/rehearse.test.mjs tools/playtest/conference/poses.test.mjs > "$D/tests.out" 2>&1 || trc=$?
  echo "== rehearse and poses tests exit $trc: $(grep -E '^# (pass|fail) ' "$D/tests.out" | tr '\n' ' ')"
  uptime
  echo "== $(date -u) the second rehearsal (fake minds, world kept 65 s after)"
  rc=0
  node tools/playtest/conference/rehearse.mjs --dir "$R" --hold-seconds 65 > "$D/rehearse.out" 2>&1 || rc=$?
  echo "== $(date -u) the second rehearsal ended with exit $rc; its last lines:"
  tail -3 "$D/rehearse.out" | cut -c1-800
  echo "== processes still naming this run's folder (listed only, nothing is stopped)"
  ps -eo pid,ppid,user,args | grep -F "$R/" | cut -c1-160 || true
  echo "== $(date -u) bodies read back from the second run's history"
  prc=0
  node tools/playtest/conference/poses.mjs --dir "$R" > "$D/poses.out" 2>&1 || prc=$?
  echo "poses exit $prc"
  tail -c 9000 "$D/poses.out"
  echo
  echo "== $(date -u) second done (rehearsal $rc, poses $prc)"
  exit "$rc"
fi

# "reread <n>": no build and no new world. The pose tests, then the pose reader once more on the second run's folder,
# writing only into this job's own new folder s3p<n>.
if [ "${1:-}" = reread ]; then
  D=$FARM_DATA/s3p${2:?reread needs a number}
  R=$FARM_DATA/r2
  [ ! -e "$D" ] || stop "the reread folder is already there"
  [ -f "$R/cast.json" ] && [ -d "$R/page/world/world/history" ] || stop "no second run to read"
  mkdir -p "$D/tmp"
  export TMPDIR=$D/tmp BRAIN_MODE=fake
  trc=0; node --test tools/playtest/conference/poses.test.mjs > "$D/tests.out" 2>&1 || trc=$?
  echo "== poses tests exit $trc: $(grep -E '^. (pass|fail) ' "$D/tests.out" | tr '\n' ' ')"
  echo "== $(date -u) bodies read back from the second run's history"
  prc=0
  node tools/playtest/conference/poses.mjs --dir "$R" --out "$D/poses.json" > "$D/poses.out" 2>&1 || prc=$?
  echo "poses exit $prc"
  tail -c 9000 "$D/poses.out"
  echo
  echo "== $(date -u) reread done (poses $prc)"
  exit 0
fi

# "again <n>": no build and no new world. The listed node tests one file at a time (packages, media and the replica are
# already in the lane checkout), the head of a failing one's output printed, then the pose reader once more on the
# first job's run folder, writing into this job's own new folder s3t<n>.
if [ "${1:-}" = again ]; then
  D=$FARM_DATA/s3t${2:?again needs a number}
  [ ! -e "$D" ] || stop "the tests folder is already there"
  mkdir -p "$D/tmp"
  export TMPDIR=$D/tmp BRAIN_MODE=fake
  [ -d node_modules ] || stop "no packages in the checkout"
  for f in tools/playtest/conference/lectern-geometry.test.mjs tools/playtest/conference/poses.test.mjs; do
    o=$D/$(basename "$f").out
    rc=0; node --test --test-reporter=tap "$f" > "$o" 2>&1 || rc=$?
    echo "== $f exit $rc: $(grep -E '^# (pass|fail) ' "$o" | tr '\n' ' ')"
    [ "$rc" = 0 ] || head -40 "$o" | cut -c1-300
    [ "$rc" = 0 ] || grep -n -A 30 "^not ok\|^    not ok" "$o" | cut -c1-300 | head -120
  done
  R=$FARM_DATA/r
  [ -f "$R/cast.json" ] && [ -d "$R/page/world/world/history" ] || stop "no first run to read"
  echo "== the first run's step_down sends and answers (its log, cut)"
  grep -n "step_down" "$FARM_DATA/s3/rehearse.out" | cut -c1-500 | tail -24 || true
  for f in "$FARM_DATA"/r/*.json; do echo "-- $(basename "$f")"; grep -o '.\{0,240\}step_down.\{0,360\}' "$f" | tail -12 || true; done
  echo "== $(date -u) bodies read back from the first run's history"
  prc=0
  node tools/playtest/conference/poses.mjs --dir "$R" --out "$D/poses.json" > "$D/poses.out" 2>&1 || prc=$?
  echo "poses exit $prc"
  tail -c 8000 "$D/poses.out"
  echo
  echo "== $(date -u) again done (poses $prc)"
  exit 0
fi
[ ! -e "$D" ] || stop "the job folder is already there"
# The run folder is the shorter of the job's own folder and the checkout's .local/: a world folder over 48 characters
# would get a /tmp link from the world starter, and this job makes none.
R=$FARM_DATA/r
[ ${#R} -le ${#S} ] || R=$S/.local/r
[ ! -e "$R" ] || stop "the run folder is already there: this run is made once"
w=$R/page/world/world
echo "world folder: ${#w} characters ($([ "$R" = "$FARM_DATA/r" ] && echo 'in the job folder' || echo 'in the checkout'))"
[ ${#w} -le 48 ] || stop "the world folder is longer than 48 characters, so a /tmp link would be made"

echo "== farm jobs after getting a slot (lane names only)"
ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c
for l in $(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort -u); do
  case "$l" in rel0153*) stop "a release job is listed: $l" ;; esac
done

mkdir -p "$D/tmp"
export TMPDIR=$D/tmp XDG_CACHE_HOME=$D/cache XDG_DATA_HOME=$D/share XDG_STATE_HOME=$D/state XDG_CONFIG_HOME=$D/config
export COREPACK_HOME=$D/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
export npm_config_store_dir=$D/pnpm-store npm_config_cache=$D/npm-cache npm_config_update_notifier=false
export SIM_ASSETS_CACHE=$D/assets CARGO_HOME=$D/cargo
export BRAIN_MODE=fake

echo "== toolchain, by its own binaries (no rustup)"
T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
for f in rustc cargo; do [ -x "$T/bin/$f" ] || stop "1.94.0 has no $f"; done
grep -qx rust-std-wasm32-unknown-unknown "$T/lib/rustlib/components" || stop "1.94.0 has no wasm32"
export PATH=$T/bin:$PATH
rustc --version
node --version
node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||(a===22&&b>=18)?0:1)' || stop "Node is older than 22.18"
command -v caddy > /dev/null || stop "no caddy"

echo "== $(date -u) packages (no install scripts)"
corepack pnpm install --frozen-lockfile --ignore-scripts
echo "== $(date -u) media"
corepack pnpm assets:pull --set web,runtime

echo "== $(date -u) the conference's node tests (no world)"
trc=0
node --test tools/playtest/conference/lectern-geometry.test.mjs tools/playtest/conference/rehearse.test.mjs tools/playtest/conference/poses.test.mjs tools/playtest/conference/owned-seats.test.mjs tools/proof/drivers/conference-native-page.test.mjs apps/web/vite.test.ts apps/web/src/v2-engine/bridge.test.ts > "$D/tests.out" 2>&1 || trc=$?
grep -E '^(not ok|ok) |^# (tests|pass|fail|skipped|cancelled)|^ℹ (tests|pass|fail|skipped|cancelled)|^✖' "$D/tests.out" | tail -60 || true
echo "node tests exit $trc"

echo "== $(date -u) Rust programs"
(cd v2 && cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld)
(cd v2 && cargo build --release --locked -p assets --bin assets-check)

echo "== $(date -u) replica"
[ -x "$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" ] || cargo install wasm-bindgen-cli --version 0.2.130 --locked --root "$CARGO_TARGET_DIR/tools"
(cd v2 && cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors)
PKG=$S/v2/target/wasm-load/pkg
"$CARGO_TARGET_DIR/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"

echo "== $(date -u) page, character set and engine page"
corepack pnpm --filter @souls/web build
corepack pnpm build:viewer
npm --prefix v2/web ci --ignore-scripts --no-audit --no-fund
V2_REPLICA_PKG=$PKG npm --prefix v2/web run build

export V2_BIN=$CARGO_TARGET_DIR/release SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
for b in worldd gatewayd directoryd testworld assets-check register-world; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" "$V2_WEB/index.html" apps/web/dist/index.html mars/viewer/dist/client/modular/humanoid/kit.json; do [ -f "$f" ] || stop "no $f"; done

echo "== $(date -u) load before the run"
uptime
echo "== $(date -u) the one rehearsal (fake minds)"
rc=0
node tools/playtest/conference/rehearse.mjs --dir "$R" > "$D/rehearse.out" 2>&1 || rc=$?
echo "== $(date -u) the rehearsal ended with exit $rc; its last lines:"
tail -3 "$D/rehearse.out" | cut -c1-800
echo "== processes still naming this run's folder (listed only, nothing is stopped)"
ps -eo pid,ppid,user,args | grep -F "$R/" | cut -c1-160 || true

echo "== $(date -u) bodies read back from the world's own history"
prc=0
node tools/playtest/conference/poses.mjs --dir "$R" > "$D/poses.out" 2>&1 || prc=$?
echo "poses exit $prc"
tail -c 6000 "$D/poses.out"
echo
git status --short
echo "== $(date -u) job done (tests $trc, rehearsal $rc, poses $prc)"
exit "$rc"
