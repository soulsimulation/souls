#!/usr/bin/env bash
# Worlds on more than one machine, the stand-in (#6537): two "machines" on this one, each with a world (worldd), its
# gateway (gatewayd) and its own viewers' origin over its own folder, and in front of them, as on machine 1, one
# viewers' origin and one agents' relay that read the routes file and the machines list. Through that one address, for
# the world on each machine: an agent's socket signs in, a creator's call (`kinds`) answers, and a viewer reads the
# stream's head (two-machines.mjs). The later tasks of the plan (placing, moving, install) reuse this.
# Machine 2's world is placed and given its tokens only through machine 2's host agent (#6538, host-agent/stand-in.mjs):
# its Soul's token is refused until the agent has written the world's tokens file, and signs in after. It is placed from
# the records the directory's request carries, and machine 2 holds no copy of the directory's store (#7105).
#
# Machine 2's address is a second loopback address, 127.0.0.2, which Linux has (CI runs this there). A system without
# one (macOS) prints `two-machines: skipped` and ends 0: a machines list names each address once, so the two cannot
# share 127.0.0.1. Machine 2's files are in machine 2's folder only, and the front origin is given no path to them but
# machine 2's origin.
#
#   bash v2/tools/ops/tests/two-machines.sh <folder with worldd, gatewayd and testworld> <replica's wasm package> [--keep]
#   (cargo build -p worldd -p gatewayd -p testworld; outside CI: node v2/tools/dev/engine-build.mjs --env names both)
# Local only: loopback, fake nothing (no mind runs), its own scratch folder (removed after a pass unless --keep).
set -euo pipefail
B=$(cd "${1:?a folder with worldd, gatewayd and testworld}" && pwd)
PKG=$(cd "${2:?replica\'s wasm package (replica.js)}" && pwd)
KEEP=${3:-}
V2=$(cd "$(dirname "$0")/../../.." && pwd)
for b in worldd gatewayd testworld; do [ -x "$B/$b" ] || { echo "two-machines: no $b in $B" >&2; exit 2; }; done
[ -f "$PKG/replica.js" ] || { echo "two-machines: no replica.js in $PKG" >&2; exit 2; }
A1=127.0.0.1 A2=127.0.0.2
node -e 's=require("net").createServer().on("error",()=>process.exit(1)).listen(0,process.argv[1],()=>s.close())' "$A2" \
  || { echo "two-machines: skipped (no second loopback address, $A2, on this system)"; exit 0; }
# A short folder: a socket's path has at most 107 bytes.
R=$(mktemp -d /tmp/tmXXXXXX); R=$(cd "$R" && pwd)
# ports <addresses>...: one port for each argument, free on every address it lists (comma-separated), all chosen in one
# call and held together. A port chosen and let go is free again: the next port-0 bind on that address can be given it
# (Linux picks at random among about 7,000), and one listener of this run then cannot start (EADDRINUSE). Machine 2's
# gateway listens on its own address and on loopback (stand-in.mjs, as place-world.sh), and here that loopback is
# machine 1's address: its port must be free on both (#8669). A port drawn on the first address that is taken on another
# is kept held, so it is not drawn again, and a new one is drawn.
ports() { node -e '
const net = require("net"), held = [], out = [];
const hold = (port, host) => new Promise((yes, no) => { const s = net.createServer().once("error", no); s.listen(port, host, () => { held.push(s); yes(s.address().port); }); });
(async () => {
  for (const spec of process.argv.slice(1)) {
    const [first, ...others] = spec.split(",");
    for (let draw = 1; ; draw++) {
      const port = await hold(0, first);
      try { for (const at of others) await hold(port, at); out.push(port); break; } catch (e) { if (e.code !== "EADDRINUSE" || draw === 100) throw e; }
    }
  }
  console.log(out.join(" "));
  for (const s of held) s.close();
})().catch((e) => { console.error(`ports: ${e.code ?? e.message}`); process.exit(1); });' "$@"; }
PIDS=()
finish() {
  status=$?
  trap - EXIT
  [ ${#PIDS[@]} -eq 0 ] || kill "${PIDS[@]}" 2> /dev/null || true
  wait 2> /dev/null || true
  if [ $status = 0 ] && [ "$KEEP" != --keep ]; then rm -rf "$R"; else echo "two-machines: kept $R"; fi
  exit $status
}
trap finish EXIT
die() { echo "two-machines: $*" >&2; exit 1; }
# until <what> <log> <test command...>: up to 60 s
until_ready() {
  local what=$1 log=$2 pid=${PIDS[${#PIDS[@]} - 1]}; shift 2
  for _ in $(seq 600); do
    "$@" > /dev/null 2>&1 && return 0
    kill -0 "$pid" 2> /dev/null || die "$what did not start: $(grep -m 1 -oE "code: '[A-Z0-9_]+'" "$log" || true) $(tail -n 3 "$log")"
    sleep 0.1
  done
  die "$what was not ready in 60 s: $(tail -n 3 "$log")"
}

# Machine 1's ports (its gateway, the front origin, the relay) and machine 2's (its origin, host agent and gateway; the
# gateway's on machine 2's address and on the loopback machine 1 shares here), chosen together.
read -r GP1 O1 AG O2 HP2 GP2 < <(ports "$A1" "$A1" "$A1" "$A2" "$A2" "$A2,$A1") && [ -n "$GP2" ] || die "no free ports for the two machines"

# machine <n> <address> <world> <gateway port>: a seeded world with one Soul, served, its gateway and its public files
machine() {
  local n=$1 at=$2 world=$3 gp=$4 D=$R/m$1
  mkdir -p "$D/seed/entries" "$D/public/w/$world"
  "$B/testworld" --seed "$n" --things 0 --out "$D/seed" > "$D/seed.log"
  cp "$V2/../content/kinds/body/humanoid.json" "$D/seed/entries/"
  "$B/worldd" seed --facts "$D/seed/testworld-s$n-t0.facts.json" --dir "$D/world" --souls 1 --at 0,0 --entries "$D/seed/entries" >> "$D/seed.log" 2>&1 \
    || die "machine $n: worldd seed failed: $(tail -n 3 "$D/seed.log")"
  "$B/worldd" serve --dir "$D/world" --socket "$D/w.sock" > "$D/worldd.log" 2>&1 &
  PIDS+=($!)
  until_ready "machine $n's worldd" "$D/worldd.log" test -S "$D/w.sock" -a -f "$D/world/views/world.json" -a -f "$D/world/world.kinds"
  "$B/gatewayd" --listen "$at:$gp" --world "$D/w.sock" --tokens "$D/world/tokens" --build "1220$(printf '%064d' 0)" --entries "$D/world/entries" > "$D/gatewayd.log" 2>&1 &
  PIDS+=($!)
  until_ready "machine $n's gatewayd" "$D/gatewayd.log" grep -Fq "listening $at:$gp" "$D/gatewayd.log"
  ln -sfn "$D/world/views" "$D/public/w/$world/views"
  ln -sfn "$D/world/history" "$D/public/w/$world/history"
  echo "$gp" > "$D/gateway.port"
  node -p 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).stream.replace(/\/$/, "")' "$D/world/views/world.json" > "$D/stream"
}
machine 1 "$A1" one "$GP1"

# The two root-owned files, before machine 2's world is placed: its gateway listens for the listed machines (#7348).
cat > "$R/machines.json" << JSON
{"schema": "souls/machines/1", "machines": {
  "m1": {"address": "$A1", "memory_bytes": 68719476736, "accepts": false, "origin_port": $O1},
  "m2": {"address": "$A2", "memory_bytes": 68719476736, "accepts": true, "origin_port": $O2}}}
JSON
# The list must be root's alone; this stand-in is not root, so it names itself as the owner the readers expect.
chmod 644 "$R/machines.json"
export SOULS_MACHINES=$R/machines.json SOULS_MACHINES_OWNER=$(id -u)

# Machine 2: its host agent places the world and writes its tokens; the calls are the directory's, from machine 1.
HOST=$V2/tools/ops/host-agent
call() { node "$HOST/stand-in.mjs" call "$A2:$(cat "$R/m2/host.port")" "$R/host.key" "$@"; }
placed() {
  local n=2 at=$A2 world=two D=$R/m2 request lineage gp answer instance folder token grant
  mkdir -p "$D/seed/entries" "$D/public/w/$world"
  "$B/testworld" --seed "$n" --things 0 --out "$D/seed" > "$D/seed.log"
  cp "$V2/../content/kinds/body/humanoid.json" "$D/seed/entries/"
  node -e 'process.stdout.write(require("crypto").randomBytes(32).toString("hex"))' > "$R/host.key"
  mkdir -p "$R/directory"
  read -r request lineage < <(node "$HOST/stand-in.mjs" create "$D" "$world" "$R/directory/create-$world.json")
  echo "$HP2" > "$D/host.port"
  gp=$GP2
  SOULS_MACHINE=m2 node "$HOST/stand-in.mjs" serve "$D" "$B" "$at" "$(cat "$D/host.port")" "$gp" "$D/seed/testworld-s$n-t0.facts.json" "$D/seed/entries" "$R/host.key" > "$D/host.log" 2>&1 &
  PIDS+=($!)
  until_ready "machine 2's host agent" "$D/host.log" grep -q "^host: listening $at:" "$D/host.log"
  call request "{\"request\": \"$request\", \"create\": \"@json:$R/directory/create-$world.json\", \"for_s\": 60}" > /dev/null \
    || die "the host agent refused the placement request"
  for _ in $(seq 600); do
    answer=$(call status "{\"name\": \"$world\", \"lineage\": \"$lineage\"}") || die "status refused: $answer"
    instance=$(node -p 'const a = JSON.parse(process.argv[1]); a.state === "placed" ? a.instance : ""' "$answer")
    [ -n "$instance" ] && break
    sleep 0.1
  done
  [ -n "$instance" ] || die "machine 2's world was not placed in 60 s: $answer; $(tail -n 3 "$D/host.log")"
  [ ! -e "$D/w/directory" ] || die "machine 2 holds a copy of the directory's store"
  folder=$D/w/worlds/$instance
  token=$(head -n 1 "$folder/souls.tokens")
  kinds() { node -e 'fetch(`http://${process.argv[1]}/v2/kinds`, { headers: { authorization: `Bearer ${process.argv[2]}` } }).then(r => console.log(r.status))' "$at:$gp" "$token"; }
  [ "$(kinds)" = 401 ] || die "machine 2's Soul was let in before the host agent wrote its tokens"
  call tokens "{\"world\": \"$instance\", \"tokens\": \"@file:$D/seeded.tokens\"}" > /dev/null || die "the host agent refused the tokens"
  for _ in $(seq 100); do [ "$(kinds)" = 200 ] && break; sleep 0.1; done
  [ "$(kinds)" = 200 ] || die "machine 2's Soul was not let in with the tokens the host agent wrote"
  grant=$(awk '/^soul-/ {print $1; exit}' "$D/seeded.tokens")
  answer=$(call presence "{\"world\": \"$instance\", \"grant\": \"$grant\"}")
  [ "$(node -p 'JSON.parse(process.argv[1]).presence' "$answer")" = disconnected ] || die "presence through the host agent: $answer"
  echo "two-machines: machine 2's world placed and given its tokens through its host agent; its gateway's presence answered"
  ln -sfn "$folder/views" "$D/public/w/$world/views"
  ln -sfn "$folder/history" "$D/public/w/$world/history"
  echo "$gp" > "$D/gateway.port"
  echo "$folder" > "$D/folder"
  node -p 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).stream.replace(/\/$/, "")' "$folder/views/world.json" > "$D/stream"
}
placed
cat > "$R/routes.json" << JSON
{"schema": "souls/world-routes/1", "worlds": {
  "one": {"gateway": "http://$A1:$(cat "$R/m1/gateway.port")", "stream": "/s/w/one/$(cat "$R/m1/stream")/", "history": "/s/w/one/history/", "canonical": true},
  "two": {"machine": "m2", "gateway": "http://$A2:$(cat "$R/m2/gateway.port")", "stream": "/s/w/two/$(cat "$R/m2/stream")/", "history": "/s/w/two/history/", "canonical": true}}}
JSON

# Machine 2's own origin, over machine 2's folder alone: no routes, no machines list.
ORIGIN_PROCESSES=1 SOULS_WORLD_ROUTES=$R/m2/none.json SOULS_MACHINES=$R/m2/none.json node "$V2/tools/origin/origin.mjs" "$R/m2/public" "$O2" "$A2" > "$R/m2/origin.log" 2>&1 &
PIDS+=($!)
until_ready "machine 2's origin" "$R/m2/origin.log" grep -q '^origin' "$R/m2/origin.log"

# Machine 1: the front origin (machine 1's own, over machine 1's folder) and the relay.
export SOULS_WORLD_ROUTES=$R/routes.json SOULS_MACHINE=m1
# #7348: machine 2's gateway listens on machine 2's listed address for the listed machines alone: a source the list does
# not name (a third loopback address) gets 403 at once; machine 1's front reaches it there (two-machines.mjs).
stranger=$(node -e 'const s = require("net").connect({ host: process.argv[1], port: +process.argv[2], localAddress: "127.0.0.3" }, () => s.write("GET /v2/kinds HTTP/1.1\r\nHost: x\r\n\r\n")); let o = ""; s.on("data", (d) => o += d).on("close", () => console.log(o.split("\r\n")[0])).on("error", (e) => console.log(e.code)); setTimeout(() => s.destroy(), 3000)' "$A2" "$(cat "$R/m2/gateway.port")")
[ "$stranger" = "HTTP/1.1 403 Forbidden" ] || die "machine 2's gateway answered an unlisted source: $stranger"
echo "two-machines: machine 2's gateway refuses an unlisted source (403) and answers the listed machines"
ORIGIN_STATS=$R/origin-stats.json ORIGIN_STATS_MS=500 ORIGIN_PROCESSES=1 node "$V2/tools/origin/origin.mjs" "$R/m1/public" "$O1" "$A1" > "$R/origin.log" 2>&1 &
PIDS+=($!)
until_ready "the front origin" "$R/origin.log" grep -q '^origin' "$R/origin.log"
node "$V2/tools/origin/agents.mjs" "$AG" "$A1" > "$R/agents.log" 2>&1 &
PIDS+=($!)
until_ready "the relay" "$R/agents.log" grep -q '^agents' "$R/agents.log"

echo "two-machines: machine 1 at $A1, machine 2 at $A2"
node "$(dirname "$0")/two-machines.mjs" --pkg "$PKG" --origin "http://$A1:$O1" --relay "$A1:$AG" --stats "$R/origin-stats.json" \
  --world "one=$R/m1/world=http://$A1:$O1" --world "two=$(cat "$R/m2/folder")=http://$A2:$O2"
