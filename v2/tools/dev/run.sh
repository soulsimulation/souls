#!/usr/bin/env bash
# One command for a local world of the new engine (V3, #4039): N2's test world served by `worldd`, its gateway
# (`gatewayd`), the directory with the dev sign-in (`directoryd --test-sign-in`), the viewers' origin
# (`tools/origin/origin.mjs`) and the page (`v2/web`, built from this checkout), behind the front door's own routing
# (`tools/ops/proxy/soul-game.caddy`, its addresses replaced), all on loopback. No model runs: the engine has no mind.
#
#   v2/tools/dev/run.sh [--port <n>] [--dir <folder>] [--host <name>] [--facts <file>] [--stock <file>] [--client <folder>]
#
# It prints `ready <url>` and runs until it is stopped (Ctrl-C or SIGTERM), which stops everything it started.
# SIGUSR1, once it is ready, restarts the world server alone on the same folder and socket (the gateway reconnects; a
# survey's page stays open): it prints `restarted worldd`, or `restart-failed <why>` and ends as a program that ends.
#
#   --port  the page's port (default 7400); the directory, the gateway and the origin take the next three.
#   --dir   everything the run writes (default <repo>/.local/v2-dev): the world's folder, the accounts, the logs
#           (`logs/`). A folder that already holds a world serves it again; a new folder seeds a new world.
#   --host  the page's host (default 127.0.0.1). The dev sign-in is for loopback only: with any other host the
#           directory refuses to start and so does this command, before anything listens.
#   --client a local served client build (the output of the Soul repository's served/build.mjs --out).
#           The standalone world defaults to the pinned client. A front door of its own serves its own client.
#   --facts a world's facts (`v2/tools/import-eden/export/export.ts --template <file>`) to seed instead of N2's test
#           world, with every entry in content/kinds. Read only when the folder holds no world yet.
#   --bodies the world's body catalogue (`souls/bodies/1`, a placed world's bodies.json) to seed it with. Read only when
#           the folder holds no world yet.
#   --stock the world's stock (`content/worlds/<world>/stock.json`, #4837) to seed it with, as a release seeds Eden:
#           what its containers hold and the title and first page each book carries. Read only when the folder holds no
#           world yet.
#
# The world is at <url>/w/dev/: its agents' paths, its pairing and its stream, as soul.game's front door routes them.
# The world page (apps/web, what soul.game draws) is not here: on soul.game the launcher serves it, and locally
# `tools/playtest/arena/new-engine/old-page.mjs` runs this command with the launcher and the front door in front of it
# (#7508; docs/development.md, "A local world on the new engine"). Its creator is the test person Ada (any other
# name is a test person who owns nothing). V2_SEED_SOULS=<n> seeds n test Souls on its open ground (a viewer bench's
# bodies; default 0). V2_CREATOR=<name> makes another test person the creator in Ada's place, read only when the folder
# holds no world yet (the old page's dev sign-in gives lower-case names: old-page.mjs --create --maker). Otherwise no
# Soul stands in it until one joins: a client pairs against the directory (port + 1) and a test person approves, as
# client/served/e2e/world.test.mjs does.
#
# What it needs: `caddy` and `node` on PATH (CADDY names another caddy). Its programs (release) and replica's WASM
# package are this engine version's shared build (`engine-build.mjs`: built once per v2/ version on this machine, and
# only when that version is new); in CI, what is missing it builds, as `tools/ci.sh` does (`cargo build`, into
# target/debug, and target/wasm-load/pkg). The page is this checkout's: built (`vite build`) at a start when what it is
# built from changed since its last build, else reused (`page-reuse.mjs`, #8388).
# Prebuilt instead: V2_BIN names the folder holding worldd, gatewayd, directoryd, testworld and assets-check (the
# gateway's uploads checker); V2_REPLICA_PKG the WASM package; V2_WEB a built page (its `dist`).
# Local only: loopback ports, its own folder, never a production world or its data.
set -euo pipefail
V2=$(cd "$(dirname "$0")/../.." && pwd)
PORT=7400 HOST=127.0.0.1 DIR=$V2/../.local/v2-dev FACTS= BODIES= STOCK= CLIENT=
CREATOR_NAME=${V2_CREATOR:-Ada}
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT=$2; shift 2 ;;
    --dir) DIR=$2; shift 2 ;;
    --host) HOST=$2; shift 2 ;;
    --client) [ "$#" -gt 1 ] && [ -d "$2" ] || { echo "run.sh: --client needs a built client folder" >&2; exit 2; }; CLIENT=$(cd "$2" && pwd); shift 2 ;;
    --facts) FACTS=$(cd "$(dirname "$2")" && pwd)/$(basename "$2"); shift 2 ;;
    --bodies) BODIES=$(cd "$(dirname "$2")" && pwd)/$(basename "$2"); shift 2 ;;
    --stock) STOCK=$(cd "$(dirname "$2")" && pwd)/$(basename "$2"); shift 2 ;;
    *) sed -n '2,34p' "$0" >&2; exit 2 ;;
  esac
done
die() { echo "run.sh: $*" >&2; exit 1; }
[[ "$PORT" =~ ^[0-9]+$ ]] && [ "$PORT" -ge 1024 ] && [ "$PORT" -le 65532 ] || die "--port is a number from 1024 to 65532"
CADDY=${CADDY:-caddy}
command -v "$CADDY" > /dev/null || die "caddy is not on PATH (CADDY names another)"
command -v node > /dev/null || die "node is not on PATH"
mkdir -p "$DIR/logs"
DIR=$(cd "$DIR" && pwd)
BASE=http://$HOST:$PORT
# The address people reach the world at (the pairing link the directory gives): this run's page, or V2_PUBLIC_URL, a
# front door in front of it (tools/playtest/arena/new-engine/old-page.mjs), as soul.game is the directory's on the host.
PUBLIC=${V2_PUBLIC_URL:-$BASE}
DIRECTORY=127.0.0.1:$((PORT + 1)) GATEWAY=127.0.0.1:$((PORT + 2)) ORIGIN=127.0.0.1:$((PORT + 3))

if [ -n "$CLIENT" ]; then
  for f in soul-client.json soul.mjs eden.mjs replica.js replica_bg.wasm; do
    [ -f "$CLIENT/$f" ] || die "--client folder has no $f"
  done
elif [ "$PUBLIC" = "$BASE" ]; then
  CLIENT="$DIR/client"
  node "$V2/client/pin.mjs" served --out "$CLIENT" > "$DIR/logs/client.log" 2>&1 ||
    die "the pinned client could not be prepared: $(tail -n 3 "$DIR/logs/client.log")"
else
  # The external front door and launcher already choose their own served client.
  CLIENT="$DIR/no-client"
fi

# What is missing is built, as tools/ci.sh builds it.
TARGET=${CARGO_TARGET_DIR:-$V2/target}
BIN=${V2_BIN:-$TARGET/debug}
PKG=${V2_REPLICA_PKG:-$TARGET/wasm-load/pkg}
# Outside CI, what V2_BIN and V2_REPLICA_PKG do not name is this engine version's shared build (#5500).
if [ -z "${CI:-}" ] && [ -z "${V2_BIN:-}" -o -z "${V2_REPLICA_PKG:-}" ]; then
  SHARED=$(node "$V2/tools/dev/engine-build.mjs" --env) || die "engine-build.mjs failed"
  BIN=${V2_BIN:-$(sed -n 's/^V2_BIN=//p' <<< "$SHARED")} PKG=${V2_REPLICA_PKG:-$(sed -n 's/^V2_REPLICA_PKG=//p' <<< "$SHARED")}
fi
for b in worldd gatewayd directoryd testworld assets-check; do
  [ -x "$BIN/$b" ] && continue
  [ -z "${V2_BIN:-}" ] || die "V2_BIN has no $b"
  # Two builds: `--bin` narrows a build to that binary alone, so one command with it would build only assets-check.
  (cd "$V2" && cargo build --locked -p worldd -p gatewayd -p directoryd -p testworld && cargo build --locked -p assets --bin assets-check)
  break
done
if [ ! -f "$PKG/replica.js" ]; then
  [ -z "${V2_REPLICA_PKG:-}" ] || die "V2_REPLICA_PKG has no replica.js"
  (cd "$V2" &&
    cargo install wasm-bindgen-cli --locked --root "$TARGET/tools" --quiet \
      --version "$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)" &&
    cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors &&
    "$TARGET/tools/bin/wasm-bindgen" --target web --out-dir "$PKG" "$TARGET/wasm32-unknown-unknown/release/replica.wasm")
fi
WEB=${V2_WEB:-$V2/web/dist}
if [ -z "${V2_WEB:-}" ]; then
  [ -d "$V2/web/node_modules" ] || npm ci --prefix "$V2/web" --no-audit --no-fund
  # #8388: built again only when what it is built from changed since the last build (page-reuse.mjs)
  if V2_REPLICA_PKG=$PKG node "$V2/tools/dev/page-reuse.mjs" fresh "$WEB" "$PKG"; then
    echo "run.sh: the page is unchanged since its last build: reused" >&2
  else
    (cd "$V2/web" && V2_REPLICA_PKG=$PKG V2_PAGE_INPUTS="$V2/web/node_modules/.page-build/inputs.json" npx vite build --logLevel warn) &&
      V2_REPLICA_PKG=$PKG node "$V2/tools/dev/page-reuse.mjs" record "$WEB" "$PKG" || die "the page did not build"
  fi
fi
[ -f "$WEB/index.html" ] || die "no built page in $WEB"

cd "$DIR"

PIDS=() NAMES=()
stop() {
  trap - EXIT INT TERM
  [ ${#PIDS[@]} -eq 0 ] || kill "${PIDS[@]}" 2> /dev/null || true
  wait 2> /dev/null || true
}
trap stop EXIT
trap 'exit 0' INT TERM
# start <name> <command...>: in the background, its output in logs/<name>.log.
start() {
  local name=$1
  shift
  "$@" > "logs/$name.log" 2>&1 &
  PIDS+=($!) NAMES+=("$name")
}
# until_up <name> <test command...>: waits for a program's own ready signal for as long as it runs (#8388: a world
# still loading on a busy machine is not a failed one); one that ended is reported with its last lines, and every
# 30 s it says it is still waiting, with the program's last line.
until_up() {
  local name=$1 pid=${PIDS[${#PIDS[@]} - 1]} t0=$SECONDS next=30
  shift
  until "$@" > /dev/null 2>&1; do
    kill -0 "$pid" 2> /dev/null || die "$name ended before it was ready: $(tail -n 3 "logs/$name.log")"
    # by the clock (SECONDS), not by turns of this loop: on a busy machine a turn takes far longer than its sleep
    if [ $((SECONDS - t0)) -ge "$next" ]; then
      echo "run.sh: still waiting for $name ($((SECONDS - t0)) s): $(tail -n 1 "logs/$name.log")" >&2
      next=$((next + 30))
    fi
    sleep 0.1
  done
}
# said <log> <text>: whether a line of the log ends with the text. A program's ready line is one write of its own, but
# its other output (its stderr, written in pieces) can land just before it in the shared log, so the line need not
# start with it: matching from the start of a line once missed a gateway that was listening.
said() { [ "$(heard "$@")" -gt 0 ]; }
# heard <log> <text>: how many lines of the log end with the text (0 when there is no log).
heard() {
  awk -v t="$2" 'length($0) >= length(t) && substr($0, length($0) - length(t) + 1) == t { n++ } END { print n + 0 }' "$1" 2> /dev/null || echo 0
}
# until_ready <name> <test command...>: waits up to 60 s; a program that ended is reported with its last lines.
until_ready() {
  local name=$1 pid=${PIDS[${#PIDS[@]} - 1]}
  shift
  for _ in $(seq 600); do
    "$@" > /dev/null 2>&1 && return 0
    kill -0 "$pid" 2> /dev/null || die "$name did not start: $(tail -n 3 "logs/$name.log")"
    sleep 0.1
  done
  die "$name was not ready in 60 s: $(tail -n 3 "logs/$name.log")"
}

# The world: N2's test world and the body's family from the repository's own entries, its creator the test person
# Ada. Seeded once per folder. The gateway's session exchange compares a session's principal with the world's creator
# (gatewayd `creator.rs`), and the directory makes Ada's principal, at random, on her first sign-in: so the directory
# signs her in once here, and the world is seeded with that principal (`creator`, kept beside it).
if [ ! -f world/world.json ]; then
  mkdir -p seed/entries
  od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > view.key
  start directoryd "$BIN/directoryd" --listen "$DIRECTORY" --public-url "$PUBLIC" --store "$DIR/accounts.sqlite" \
    --pairing "$DIR/pairing.sqlite" --gateway-tokens "$DIR/seed/tokens" --view-key "$DIR/view.key" --test-sign-in
  until_ready directoryd said logs/directoryd.log "listening on $DIRECTORY"
  node -e 'fetch(process.argv[1], { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: process.argv[2] }) })
    .then((r) => r.json()).then((b) => console.log(b.principal.replace(":", "-")))' "http://$DIRECTORY/v1/account/test-sign-in" "$CREATOR_NAME" > creator
  printf '%s\n' "$CREATOR_NAME" > creator-name
  kill "${PIDS[0]}" && wait "${PIDS[0]}" 2> /dev/null || true
  PIDS=() NAMES=()
  grep -Eq '^[0-9a-f]{32}-[0-9]+$' creator || die "the directory gave $CREATOR_NAME no principal: $(tail -n 3 logs/directoryd.log)"
  if [ -n "$FACTS" ]; then
    cp -R "$V2/../content/kinds/." seed/entries/ && cp "$FACTS" seed/world.facts.json
  else
    "$BIN/testworld" --seed 1 --things 0 --out seed > logs/seed.log && mv seed/testworld-s1-t0.facts.json seed/world.facts.json
    cp "$V2/../content/kinds/body/humanoid.json" seed/entries/
  fi
  "$BIN/worldd" seed --facts seed/world.facts.json --dir world --souls "${V2_SEED_SOULS:-0}" --at 0,0 --entries seed/entries \
    --creator "$(cat creator)" ${BODIES:+--bodies "$BODIES"} ${STOCK:+--stock "$STOCK"} >> logs/seed.log 2>&1 || die "worldd seed failed: $(tail -n 3 logs/seed.log)"
fi
[ -f creator ] || die "$DIR holds a world seeded before its creator was Ada's principal: use a new --dir"
CREATOR=$(cat creator)
# the folder's creator stays the one it was seeded with (a folder seeded before creator-name was Ada's)
CREATOR_NAME=$(cat creator-name 2> /dev/null || echo Ada)
# The owner's messages (R13): the directory keeps them, the gateway gives them to the Souls' sockets, sharing a key.
[ -f mailbox.key ] || od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > mailbox.key

# The directory first: with the dev sign-in it refuses a page address that is not loopback, and nothing else starts.
start directoryd "$BIN/directoryd" --listen "$DIRECTORY" --public-url "$PUBLIC" --store "$DIR/accounts.sqlite" \
  --pairing "$DIR/pairing.sqlite" --gateway-tokens "$DIR/world/tokens" --view-key "$DIR/view.key" \
  --test-sign-in --test-own "$CREATOR_NAME=creator-$CREATOR" --mailbox-key "$DIR/mailbox.key"
until_ready directoryd said logs/directoryd.log "listening on $DIRECTORY"

# The world's folder and socket by their full paths: a `pkill -f` aimed at another run's world then cannot match this
# one (the same relative words in every run's command line let one run's cleanup stop every local world).
rm -f w.sock
start worldd "$BIN/worldd" serve --dir "$DIR/world" --socket "$DIR/w.sock"
WORLDD=$((${#PIDS[@]} - 1))
# its ready signal: the "listening <socket>" line it prints once it serves (views/world.json can come after it, below)
until_up worldd said logs/worldd.log "listening $DIR/w.sock"
start gatewayd "$BIN/gatewayd" --listen "$GATEWAY" --world "$DIR/w.sock" --tokens world/tokens --build "1220$(printf '%064d' 0)" \
  --entries world/entries --view-key view.key --creator "$CREATOR" --directory "$DIRECTORY" --mailbox "$DIRECTORY" --mailbox-key mailbox.key \
  --uploads world/uploads --inbox-dir world/inbox
until_ready gatewayd said logs/gatewayd.log "listening $GATEWAY"

# The origin serves the world's stream and history as a placed world's (place-world.sh's links), and routes the
# world's name to its gateway (world-routes.mjs). No provider is configured, so the page signs in with `as=`.
mkdir -p public/w/dev slugs
ln -sfn "$DIR/world/views" public/w/dev/views
ln -sfn "$DIR/world/history" public/w/dev/history
: > slugs/dev
# The stream's pointer (views/world.json): worldd listens before its public stream's first flush writes it (#8398), and
# a stream still recovering (its store slow or out of reach) writes it later (#8388). Waited for as long as worldd
# runs, saying every 30 s what worldd last said; a stream that stopped, or a worldd that ended, ends the run by name.
t0=$SECONDS next=30
until [ -f world/views/world.json ]; do
  kill -0 "${PIDS[$WORLDD]}" 2> /dev/null || die "worldd ended before its public stream's pointer (views/world.json): $(tail -n 3 logs/worldd.log)"
  stopped=$(grep -m 1 'the public stream stopped' logs/worldd.log || true)
  [ -z "$stopped" ] || die "worldd serves no public stream, so no views/world.json: $stopped"
  if [ $((SECONDS - t0)) -ge "$next" ]; then
    echo "run.sh: still waiting for worldd's public stream (views/world.json, $((SECONDS - t0)) s): $(tail -n 1 logs/worldd.log)" >&2
    next=$((next + 30))
  fi
  sleep 0.1
done
STREAM=$(node -p 'JSON.parse(require("fs").readFileSync("world/views/world.json", "utf8")).stream')
cat > routes.json << JSON
{"schema": "souls/world-routes/1", "worlds": {"dev": {"gateway": "http://$GATEWAY", "stream": "/s/w/dev/${STREAM%/}/",
  "history": "/s/w/dev/history/", "canonical": true}}}
JSON
start origin env -u AUTH_PROVIDER SOULS_WEB="$WEB" SOULS_DATA="$DIR" SOULS_CLIENT="$CLIENT" SOULS_WORLD_ROUTES="$DIR/routes.json" \
  node "$V2/tools/origin/origin.mjs" "$DIR/public" "${ORIGIN#*:}" 127.0.0.1
until_ready origin grep -q '^origin' logs/origin.log

# The page: the front door's own routes, with this run's addresses and folders in place of the install's.
{
  printf '{\n\tadmin off\n\tauto_https off\n\tpersist_config off\n\tdefault_bind 127.0.0.1\n\tstorage file_system "%s"\n}\n' "$DIR/caddy"
  sed -e "s|https://soul.game|$BASE|" -e "s|/usr/local/lib/souls/web|$WEB|g" \
    -e "s|/var/lib/souls-routes/slugs|$DIR/slugs|g" -e "s|/var/lib/souls-routes|$DIR/routes|g" \
    -e "s|/var/lib/souls/models|$DIR/models|g" -e "s|localhost:7310|$DIRECTORY|g" -e "s|localhost:7320|$ORIGIN|g" -e "s|localhost:7330|$ORIGIN|g" \
    -e "s|localhost:@@PRODUCTION_PORT@@|$ORIGIN|g" -e "s|/srv/sim-worlds/production/apps/web|$V2/../apps/web|g" "$V2/tools/ops/proxy/soul-game.caddy"
} > Caddyfile
start caddy env XDG_CONFIG_HOME="$DIR/caddy" XDG_DATA_HOME="$DIR/caddy" "$CADDY" run --adapter caddyfile --config Caddyfile
until_ready caddy node -e 'fetch(process.argv[1]).then(async (r) => process.exit(r.ok && (await r.json()).world === "dev" ? 0 : 1), () => process.exit(1))' \
  "$BASE/w/dev/v1/bootstrap"

# SIGUSR1: worldd stopped, then started again on its folder and socket, its log kept (the header's restart).
restart_world() {
  kill "${PIDS[$WORLDD]}" 2> /dev/null || true
  wait "${PIDS[$WORLDD]}" 2> /dev/null || true
  echo "run.sh: worldd stopped for a restart at $(date -u +%FT%TZ)" >> logs/worldd.log
  rm -f w.sock
  # #8388: ready at its next "listening" line, for as long as it runs
  local before
  before=$(heard logs/worldd.log "listening $DIR/w.sock")
  "$BIN/worldd" serve --dir "$DIR/world" --socket "$DIR/w.sock" >> logs/worldd.log 2>&1 &
  PIDS[$WORLDD]=$!
  while kill -0 "${PIDS[$WORLDD]}" 2> /dev/null; do
    [ "$(heard logs/worldd.log "listening $DIR/w.sock")" -gt "$before" ] && echo "restarted worldd" && return 0
    sleep 0.1
  done
  echo "restart-failed worldd: $(tail -n 3 logs/worldd.log | tr '\n' ' ')"
  die "worldd did not restart: $(tail -n 3 logs/worldd.log)"
}
trap restart_world USR1
echo "ready $BASE"
echo "world $BASE/w/dev/   signed in as $CREATOR_NAME: $BASE/w/dev/?as=$CREATOR_NAME   logs: $DIR/logs"
# A program that ends is named with its exit status, here and at the end of its own log (128+n: signal n; 143 is a
# SIGTERM from outside this run, which a world server answers with no line of its own).
while sleep 1; do
  for k in "${!PIDS[@]}"; do
    kill -0 "${PIDS[$k]}" 2> /dev/null && continue
    status=0
    wait "${PIDS[$k]}" || status=$?
    echo "run.sh: ${NAMES[$k]} ended with exit status $status at $(date -u +%FT%TZ)" >> "logs/${NAMES[$k]}.log"
    die "${NAMES[$k]} ended with exit status $status (128+n: signal n); see $DIR/logs"
  done
done
