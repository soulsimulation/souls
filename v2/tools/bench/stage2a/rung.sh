#!/usr/bin/env bash
# One rung of stage 2a's ladder (#4154): Eden with N test Souls under `worldd serve`, its gatewayd and the viewers'
# origin (tools/origin/origin.mjs) over the world's public stream, driven by the driver with the real Soul Actions mix
# (loads.mjs `mix-<n>-<even|uneven>-<rate>`, a rate of its RATES), act wait read to the public stream (--stream), on Linux.
#
#   v2/tools/bench/stage2a/rung.sh <n> <even|uneven> <every4|burst|gene17|gene42> <world cpus|all> [seconds] [out folder]
#
# <world cpus> (taskset's list, e.g. 16-23) holds every world process (worldd, gatewayd, the origin); `all` leaves
# them on every core. The driver runs on DRIVER_CPUS (default 40-47), apart from them. Needs: the release worldd,
# gatewayd and driver in $CARGO_TARGET_DIR/release, node, and Eden's facts at $EDEN_FACTS (default
# $FARM_DATA/eden-2026-current.facts.json, else exported from this checkout into .local/import-eden). Fake minds
# only: no model runs, nothing leaves loopback.
# Prints the analyser's summary (analyze.mjs) and leaves the run in the out folder.
#
# VIEWERS=<m> (0.133 P3) adds m viewers on the world's public stream while the agents act (viewers.mjs; its arm is
# this rung's), on VIEWER_CPUS (default DRIVER_CPUS); they need replica's wasm-bindgen package at REPLICA_PKG
# (default $CARGO_TARGET_DIR/wasm-load/pkg). The rung's own processes are stopped by pid when it ends or is stopped,
# and it refuses a folder under /var/lib/souls or /etc/souls (a served machine's worlds). TRACE=1 has the driver write
# its trace (run/trace.txt), whose `sent`, `first`, `ack` and `end` lines time each act to its first answer and its end.
# RELAY=1 (#6528) puts the agents' relay (tools/origin/agents.mjs) between the driver and gatewayd, on the world's cores,
# as a created world's agents reach it: the driver dials the relay's `/w/<world>/v2/ws`. Its gauge (processor seconds,
# resident memory, sockets) is written to relay.json every 5 s and its last line to relay.log.
set -u
N=$1 ARM=$2 RATE=$3 CPUS=$4 SECS=${5:-120}
V2=$(cd "$(dirname "$0")/../../.." && pwd)
B=${CARGO_TARGET_DIR:-$V2/target}/release
FACTS=${EDEN_FACTS:-${FARM_DATA:-/nonexistent}/eden-2026-current.facts.json}
# #7479: with no facts there (a farm whose data folder lacks the file), Eden's facts are exported from this checkout
# (v2/tools/import-eden/README.md), once, into its .local; with no workspace install to export them, a named refusal.
if [ ! -f "$FACTS" ]; then
  [ -n "${EDEN_FACTS:-}" ] && { echo "rung.sh: no Eden facts at EDEN_FACTS ($FACTS)" >&2; exit 2; }
  FACTS=$V2/../.local/import-eden/eden-2026.facts.json
  if [ ! -f "$FACTS" ]; then
    [ -d "$V2/../node_modules" ] || { echo "rung.sh: no Eden facts: set EDEN_FACTS, or run \`pnpm install --frozen-lockfile\` in the checkout so they are exported (node v2/tools/import-eden/export/export.ts)" >&2; exit 2; }
    (cd "$V2/.." && node v2/tools/import-eden/export/export.ts > /dev/null) || { echo "rung.sh: exporting Eden's facts failed (node v2/tools/import-eden/export/export.ts)" >&2; exit 2; }
  fi
fi
DRIVER_CPUS=${DRIVER_CPUS:-40-47}
D=${6:-${FARM_DATA:-$V2/../.local}/stage2a/$N-$ARM-$RATE-$CPUS}
E=$(dirname "$D")/entries
case "$(realpath -m "$D")/ $(realpath -m "${WORLD_ROOT:-/nonexistent}")/" in
  */var/lib/souls/* | */etc/souls/*) echo "rung.sh: refusing a folder under /var/lib/souls or /etc/souls" >&2; exit 2 ;;
esac
# The world's folder: in the run's folder, or with WORLD_ROOT (e.g. /dev/shm) on a disk of its own, removed after the
# run. On a shared machine whose disk another job saturates, the log's sync is that job's cost, not this load's.
W=${WORLD_ROOT:+$WORLD_ROOT/stage2a-$N-$ARM-$RATE-${CPUS//,/_}}
W=${W:-$D}/w
rm -rf "$D" "$(dirname "$W")"; mkdir -p "$D/run" "$E" "$(dirname "$W")"
[ -f "$E/ok" ] || { cp -r "$V2/../content/kinds/." "$E/"; touch "$E/ok"; }
# Run in the background (`pin ... &`), so `exec`: the background job's pid is the program's own.
pin() { if [ "$CPUS" = all ]; then exec "$@"; else exec taskset -c "$CPUS" "$@"; fi; }
cat /proc/loadavg > "$D/loadavg.before"
# Stopped or not, the rung's own processes end with it, by pid (never by name: other runs use the same programs).
SP= VP= GP= OP= WP= TP= DP= RP=
stop_all() { for p in ${IP:-} $DP $SP $VP $RP $GP $OP $TP $WP; do kill "$p" 2> /dev/null; done; [ -z "${INJ:-}" ] || rm -f "$INJ"; }
trap stop_all EXIT
trap 'exit 143' INT TERM HUP
echo "world folder: ${WORLD_ROOT:-run folder}" > "$D/world-root.txt"
# INJECT=<MB> (#4973): another process's writes on the world's disk. INJECT_AT seconds (default 20) into the driver's
# run, `dd` writes that many MB of zeros beside the world's folder and does not sync them; the kernel writes them
# back about 30 s later (vm.dirty_expire_centisecs), while the agents act. Its start and end are in inject.txt; the
# file goes when the rung ends.
INJ=$(dirname "$W")/inject.bin IP=
inject() {
  sleep "${INJECT_AT:-20}"
  echo "dd $INJECT MB start $(date +%s.%N)" >> "$D/inject.txt"
  dd if=/dev/zero of="$INJ" bs=1M count="$INJECT" status=none
  echo "dd end $(date +%s.%N); dirty $(grep -E '^Dirty:' /proc/meminfo | tr -s ' ')" >> "$D/inject.txt"
}

"$B/worldd" seed --facts "$FACTS" --dir "$W" --entries "$E" --souls "${N%%x*}" > "$D/seed.log" 2>&1 \
  || { echo "seed failed"; tail "$D/seed.log"; exit 1; }
# SYNC_TRACE=1: the world under strace, every fsync and fdatasync of every thread written with its time
# (syncs.txt), to count disk syncs a second against acts a second. strace is the world's parent then, so the
# sampler and the stop find worldd as its child.
if [ "${SYNC_TRACE:-0}" = 1 ]; then
  pin strace -f -qq --seccomp-bpf -e trace=fsync,fdatasync,sync_file_range,syncfs -ttt -o "$D/syncs.txt" \
    "$B/worldd" serve --dir "$W" --socket "$W.sock" > "$D/worldd.log" 2>&1 &
  TP=$!
  for _ in $(seq 1 50); do WP=$(pgrep -P "$TP" -n) && break; sleep 0.1; done
else
  pin "$B/worldd" serve --dir "$W" --socket "$W.sock" > "$D/worldd.log" 2>&1 &
  WP=$!
fi
for _ in $(seq 1 120); do [ -S "$W.sock" ] && [ -f "$W/views/world.json" ] && break; sleep 1; done
sleep 2
pin "$B/gatewayd" --listen 127.0.0.1:0 --world "$W.sock" --tokens "$W/tokens" --build 1220 \
  --entries "$W/entries" > "$D/gw.log" 2>&1 &
GP=$!
# Its address is waited for and read by one match, at the end of its line: gatewayd's diagnostics share the log
# and can begin the line its announcement ends (#8586).
for _ in $(seq 1 60); do
  ADDR=$(sed -nE 's/.*listening (127\.0\.0\.1:[1-9][0-9]{0,4})$/\1/p' "$D/gw.log" | head -1)
  [ -n "$ADDR" ] && break; sleep 1
done
# The viewers' origin over the world's folder; the stream's path is the one world.json names.
pin env ORIGIN_PROCESSES=1 node "$V2/tools/origin/origin.mjs" "$W" 0 127.0.0.1 > "$D/origin.log" 2>&1 &
OP=$!
for _ in $(seq 1 60); do grep -q '^origin' "$D/origin.log" && break; sleep 1; done
OPORT=$(sed -n 's/^origin \([0-9]*\).*/\1/p' "$D/origin.log" | head -1)
STREAM=$(node -p 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).stream' "$W/views/world.json")
STREAM_URL="http://127.0.0.1:$OPORT/${STREAM#/}"
[ "${STREAM_URL%/}" = "$STREAM_URL" ] && STREAM_URL="$STREAM_URL/"
echo "rung $N $ARM $RATE cpus=$CPUS: world $WP gateway $GP ($ADDR) origin $OP ($STREAM_URL)"
REMOTE=ws://$ADDR
if [ "${RELAY:-0}" = 1 ]; then
  # A route's stream is a public `/s/...` path; the agents never read it through the relay.
  printf '{"schema":"souls/world-routes/1","worlds":{"ladder":{"gateway":"http://%s","stream":"%s","canonical":true}}}' \
    "$ADDR" "/s/${STREAM#/}" > "$D/routes.json"
  pin env SOULS_WORLD_ROUTES="$D/routes.json" SOULS_MACHINES="$D/no-machines.json" AGENTS_STATS="$D/relay.json" \
    AGENTS_STATS_MS=5000 node "$V2/tools/origin/agents.mjs" 0 127.0.0.1 > "$D/relay.log" 2>&1 &
  RP=$!
  for _ in $(seq 1 60); do grep -q '^agents' "$D/relay.log" && break; sleep 1; done
  REMOTE=ws://127.0.0.1:$(sed -n 's/^agents \([0-9]*\).*/\1/p' "$D/relay.log" | head -1)/w/ladder/v2/ws
  echo "relay $RP ($REMOTE)"
fi
if [ "${VIEWERS:-0}" -gt 0 ]; then
  taskset -c "${VIEWER_CPUS:-$DRIVER_CPUS}" node "$V2/tools/bench/stage2a/viewers.mjs" "http://127.0.0.1:$OPORT/" "${STREAM_URL#*://*/}" \
    "${REPLICA_PKG:-$B/../wasm-load/pkg}" "$VIEWERS" "$ARM" "$SECS" "$D/win.txt" "$D" > "$D/viewers.log" 2>&1 &
  VP=$!
fi

node "$V2/tools/driver/loads.mjs" "mix-$N-$ARM-$RATE" --seconds "$SECS" --seed 1 --out "$D/schedule.txt" > "$D/loads.log" 2>&1
# Every 5 s: each process's cores and memory, and the world's health (ticks, phases).
cat > "$D/sampler.cjs" << 'JS'
const fs = require('fs'); const [wp, gp, op, wd, out] = process.argv.slice(2);
const cpu = (p) => { try { const s = fs.readFileSync(`/proc/${p}/stat`, 'utf8').split(') ')[1].split(' '); return (+s[11] + +s[12]) / 100; } catch { return null; } };
const kids = (p) => { try { return fs.readFileSync(`/proc/${p}/task/${p}/children`, 'utf8').trim().split(/\s+/).filter(Boolean); } catch { return []; } };
const tree = (p) => [p, ...kids(p).flatMap(tree)];
const rss = (p) => { try { return +fs.readFileSync(`/proc/${p}/status`, 'utf8').match(/VmRSS:\s+(\d+)/)[1]; } catch { return 0; } };
const sum = (f, p) => tree(p).reduce((s, q) => s + (f(q) || 0), 0);
// The world's threads by name, their processor seconds summed: which one a profile is bound by.
const threads = (p) => { const o = {}; try { for (const t of fs.readdirSync(`/proc/${p}/task`)) { try { const st = fs.readFileSync(`/proc/${p}/task/${t}/stat`, 'utf8'); const name = st.slice(st.indexOf('(') + 1, st.lastIndexOf(')')); const f = st.slice(st.lastIndexOf(')') + 2).split(' '); o[name] = (o[name] ?? 0) + (+f[11] + +f[12]) / 100; } catch {} } } catch {} return o; };
setInterval(() => { let h = null; try { h = JSON.parse(fs.readFileSync(wd + '/health.json', 'utf8')); } catch {}
  fs.appendFileSync(out, JSON.stringify({ t: Date.now() / 1000, wcpu: cpu(wp), gcpu: cpu(gp), ocpu: sum(cpu, op), wrss: rss(wp), grss: rss(gp), orss: sum(rss, op), wthreads: threads(wp), gthreads: threads(gp), h }) + '\n'); }, 5000);
JS
node "$D/sampler.cjs" "$WP" "$GP" "$OP" "$W" "$D/samples.jsonl" &
SP=$!
sleep 1
date +%s > "$D/win.txt"
taskset -c "$DRIVER_CPUS" "$B/driver" --schedule "$D/schedule.txt" --dir "$D/run" --tokens "$W/souls.tokens" \
  --remote "$REMOTE" --speech --stream "$STREAM_URL" ${TRACE:+--trace "$D/run/trace.txt"} > "$D/driver.out" 2>&1 &
# In the background and waited for, so a stop's trap runs at once rather than after the driver's end.
DP=$!
if [ "${INJECT:-0}" -gt 0 ]; then inject & IP=$!; fi
wait "$DP"
echo "driver exit $?" >> "$D/driver.out"
DP=
date +%s >> "$D/win.txt"
sleep 5
kill "$SP" 2> /dev/null
if [ -n "$VP" ]; then kill -TERM "$VP" 2> /dev/null; wait "$VP" 2> /dev/null; fi
if [ -n "$RP" ]; then kill -TERM "$RP" 2> /dev/null; wait "$RP" 2> /dev/null; RP=; fi
cp "$W/health.json" "$D/health.final.json" 2> /dev/null
kill "$GP" "$OP" "$WP" 2> /dev/null
wait "$GP" "$OP" $TP 2> /dev/null; while kill -0 "$WP" 2> /dev/null; do sleep 0.2; done
SP= VP= GP= OP= WP= TP=
# The world's folder (a few hundred MB at 500 Souls) goes once measured, unless KEEP_WORLD=1: a ladder on a disk
# would otherwise fill it (a full disk ends the world's log: `log-failed`, every act after it refused).
if [ -n "$IP" ]; then wait "$IP" 2> /dev/null; rm -f "$INJ"; IP=; fi
du -sh "$W" > "$D/world-size.txt" 2>&1
if [ "${KEEP_WORLD:-0}" != 1 ]; then rm -rf "$W"; [ -n "${WORLD_ROOT:-}" ] && rm -rf "$(dirname "$W")"; fi
node "$V2/tools/bench/stage2a/analyze.mjs" "$D"
