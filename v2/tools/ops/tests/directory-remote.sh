#!/usr/bin/env bash
# A gateway reaches the directory from another machine (#6539), the stand-in. Two loopback addresses stand for two
# machines, as the machines list names them: machine 1 (127.0.0.2) runs the directory, machine 2 (127.0.0.1) a world
# and its gateway. The directory listens on loopback and on machine 1's listed address (`--machines --machine`); the
# gateway is given that address for the owner's messages and the creator's sign-in. A connection to it from an
# address the list does not name (127.0.0.3) is refused. Machine 2 is 127.0.0.1 because a loopback connection that
# binds no address comes from it: so the gateway's own connections are checked against the list as a second
# machine's are. directory-remote.mjs makes the checks.
#
#   bash v2/tools/ops/tests/directory-remote.sh <folder with worldd, gatewayd, directoryd and testworld> <replica's wasm package>
# Local only: loopback, no mind runs, its own scratch folder (removed after a pass). A system with no second loopback
# address (macOS) prints `directory-remote: skipped` and ends 0.
set -euo pipefail
B=$(cd "${1:?a folder with worldd, gatewayd, directoryd and testworld}" && pwd)
PKG=$(cd "${2:?replica\'s wasm package (replica.js)}" && pwd)
V2=$(cd "$(dirname "$0")/../../.." && pwd)
for b in worldd gatewayd directoryd testworld; do [ -x "$B/$b" ] || { echo "directory-remote: no $b in $B" >&2; exit 2; }; done
M1=127.0.0.2 M2=127.0.0.1 STRANGER=127.0.0.3
for a in "$M1" "$STRANGER"; do
  node -e 's=require("net").createServer().on("error",()=>process.exit(1)).listen(0,process.argv[1],()=>s.close())' "$a" \
    || { echo "directory-remote: skipped (no loopback address $a on this system)"; exit 0; }
done
R=$(mktemp -d /tmp/drXXXXXX); R=$(cd "$R" && pwd)
PIDS=()
finish() {
  status=$?
  trap - EXIT
  [ ${#PIDS[@]} -eq 0 ] || kill "${PIDS[@]}" 2> /dev/null || true
  wait 2> /dev/null || true
  if [ $status = 0 ]; then rm -rf "$R"; else echo "directory-remote: kept $R"; fi
  exit $status
}
trap finish EXIT
die() { echo "directory-remote: $*" >&2; exit 1; }
free() { node -e 's=require("net").createServer().listen(0,process.argv[1],()=>{console.log(s.address().port);s.close()})' "$1"; }
until_ready() {
  local what=$1 log=$2 pid=${PIDS[${#PIDS[@]} - 1]}; shift 2
  for _ in $(seq 600); do
    "$@" > /dev/null 2>&1 && return 0
    kill -0 "$pid" 2> /dev/null || die "$what did not start: $(tail -n 3 "$log")"
    sleep 0.1
  done
  die "$what was not ready in 60 s: $(tail -n 3 "$log")"
}

# The machines list, root's alone on a real machine; this stand-in names itself as the owner the readers expect.
cat > "$R/machines.json" << JSON
{"schema": "souls/machines/1", "machines": {
  "m1": {"address": "$M1", "memory_bytes": 68719476736, "accepts": false},
  "m2": {"address": "$M2", "memory_bytes": 68719476736, "accepts": true}}}
JSON
chmod 644 "$R/machines.json"
export SOULS_MACHINES_OWNER=$(id -u)
od -An -tx1 -N32 /dev/urandom | tr -d ' \n' > "$R/mailbox.key"

# Machine 1: the directory, on loopback and on its listed address. First, a list naming it at a public address: the
# directory refuses to start.
DP=$(free 127.0.0.1)
sed "s/\"$M1\"/\"8.8.8.8\"/" "$R/machines.json" > "$R/public.json" && chmod 644 "$R/public.json"
if "$B/directoryd" --listen "127.0.0.1:$DP" --public-url "http://127.0.0.1:$DP" --store "$R/public.sqlite" \
  --machines "$R/public.json" --machine m1 > "$R/public.log" 2>&1; then die "the directory started on a public address"; fi
grep -q "not a private one" "$R/public.log" || die "the public address was not refused by name: $(cat "$R/public.log")"
echo "directory-remote: a public address for the machines is refused at start"
"$B/directoryd" --listen "127.0.0.1:$DP" --public-url "http://127.0.0.1:$DP" --store "$R/accounts.sqlite" --test-sign-in \
  --mailbox-key "$R/mailbox.key" --machines "$R/machines.json" --machine m1 > "$R/directoryd.log" 2>&1 &
PIDS+=($!)
until_ready "the directory" "$R/directoryd.log" grep -q "^listening on $M1:$DP for the listed machines" "$R/directoryd.log"
CREATOR=$(node -e 'fetch(process.argv[1], { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: "Ada" }) })
  .then((r) => r.json()).then((b) => console.log(b.principal.replace(":", "-")))' "http://127.0.0.1:$DP/v1/account/test-sign-in")
[[ "$CREATOR" =~ ^[0-9a-f]{32}-[0-9]+$ ]] || die "the directory gave Ada no principal: $CREATOR"

# Machine 2: a world with one Soul, its creator Ada, and its gateway, given the directory at machine 1's address.
mkdir -p "$R/seed/entries"
"$B/testworld" --seed 2 --things 0 --out "$R/seed" > "$R/seed.log"
cp "$V2/../content/kinds/body/humanoid.json" "$R/seed/entries/"
"$B/worldd" seed --facts "$R/seed/testworld-s2-t0.facts.json" --dir "$R/world" --souls 1 --at 0,0 --entries "$R/seed/entries" \
  --creator "$CREATOR" >> "$R/seed.log" 2>&1 || die "worldd seed failed: $(tail -n 3 "$R/seed.log")"
"$B/worldd" serve --dir "$R/world" --socket "$R/w.sock" > "$R/worldd.log" 2>&1 &
PIDS+=($!)
until_ready "the world" "$R/worldd.log" test -S "$R/w.sock"
GP=$(free "$M2")
"$B/gatewayd" --listen "$M2:$GP" --world "$R/w.sock" --tokens "$R/world/tokens" --build "1220$(printf '%064d' 0)" \
  --mailbox "$M1:$DP" --mailbox-key "$R/mailbox.key" --creator "$CREATOR" --directory "$M1:$DP" > "$R/gatewayd.log" 2>&1 &
PIDS+=($!)
until_ready "machine 2's gateway" "$R/gatewayd.log" grep -Fq "listening $M2:$GP" "$R/gatewayd.log"

echo "directory-remote: the directory on machine 1 at $M1:$DP, machine 2's gateway at $M2:$GP"
node "$(dirname "$0")/directory-remote.mjs" --pkg "$PKG" --gateway "$M2:$GP" --directory "$M1:$DP" --loopback "127.0.0.1:$DP" \
  --token "$(head -n 1 "$R/world/souls.tokens")" --stranger "$STRANGER" --machine2 "$M2"
grep -q "refused a connection from $STRANGER: not a listed machine" "$R/directoryd.log" || die "the directory did not log the refusal"
echo "directory-remote: ok"
