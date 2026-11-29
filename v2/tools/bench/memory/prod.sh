#!/usr/bin/env bash
# A world made and served as production makes and serves one (Memory M19, #5518; README.md). A test box only.
# usage: prod.sh fork|history <bin> <kinds> <facts.json> <run folder>
#   <bin>    a folder with worldd-count, worldd-profile, gatewayd, driver and templates (publish-template), one commit's
#   <kinds>  that commit's content/kinds
#   fork     the facts seeded as a template's support, published (`templates`, installed as publish-template), forked
#            with a creator (`worldd fork --template --through`), then served with a folder store: run.sh's count
#            build (second start measured) and profile build (`$PSETTLE`, default 420 s)
#   history  the facts seeded with $SOULS Souls (50), served with a folder store and its gateway, the driver's $LOAD
#            (ladder-50-uneven: 600 s) run and stopped, the world stopped; then restarted with the count build for
#            $SETTLE s (600: what it holds ten minutes after the start) and with the profile build ($PSETTLE, 300)
# Every serve has MALLOC_ARENA_MAX=2, as production's unit. Read the results with owners.py (README.md).
set -u
here=$(cd "$(dirname "$0")" && pwd)
[ $# -ge 5 ] || { sed -n 2,13p "$0" | sed 's/^# \{0,1\}//'; exit 2; }
mode=$1 B=$(realpath "$2") K=$(realpath "$3") F=$(realpath "$4") D=$(realpath -m "$5")
mkdir -p "$D"
export OUT=$D ENTRIES=$K MALLOC_ARENA_MAX=2
store="WORLDD_STORE=folder:$D/store"
log() { echo "$(date -u +%FT%TZ) $*" | tee -a "$D/prod.log"; }
case $mode in
fork)
  if [ ! -f "$D/w/world.json" ]; then
    "$B/worldd-count" seed --facts "$F" --souls 0 --at 0,0 --entries "$K" --dir "$D/support" > "$D/support.log" 2>&1 ||
      { log "support seed failed"; exit 1; }
    "$B/templates" "$F" "$D/out" --name t --support "$D/support" > "$D/publish.log" 2>&1 || { log "publish failed"; exit 1; }
    "$B/worldd-count" fork --from "$D/out/t/ckpt" --template "$D/out/t" --to "$D/w" \
      --through "$(printf 'ab%.0s' {1..16}):1" > "$D/fork.log" 2>&1 || { log "fork failed"; exit 1; }
    log "forked: $(grep -m1 '^fork:' "$D/fork.log" | cut -c1-160); folders $(du -sh "$D/out" "$D/w" | cut -f1 | paste -sd/)"
  fi
  STARTS=2 SETTLE=${SETTLE:-40} "$here/run.sh" "$B/worldd-count" "$F" w fork-count "$store"
  STARTS=1 SETTLE=${PSETTLE:-420} "$here/run.sh" "$B/worldd-profile" "$F" w fork-profile "$store"
  ;;
history)
  W=$D/w
  if [ ! -f "$W/world.json" ]; then
    "$B/worldd-count" seed --facts "$F" --souls "${SOULS:-50}" --entries "$K" --dir "$W" > "$D/seed.log" 2>&1 ||
      { log "seed failed"; tail -3 "$D/seed.log"; exit 1; }
  fi
  if [ ! -f "$D/load.done" ]; then
    rm -f "$W.sock"
    env "$store" "$B/worldd-count" serve --dir "$W" --socket "$W.sock" > "$D/load-world.log" 2>&1 &
    WP=$!
    for _ in $(seq 600); do [ -S "$W.sock" ] && grep -q '"at_unix_ms"' "$W/health.json" 2> /dev/null && break; sleep 0.5; done
    "$B/gatewayd" --listen 127.0.0.1:0 --world "$W.sock" --tokens "$W/tokens" --build 1220 --entries "$W/entries" \
      > "$D/gw.log" 2>&1 &
    GP=$!
    for _ in $(seq 60); do grep -q '^listening' "$D/gw.log" && break; sleep 1; done
    ADDR=$(sed -n 's/^listening //p' "$D/gw.log" | head -1)
    node "$here/../../driver/loads.mjs" "${LOAD:-ladder-50-uneven}" --seed 1 --out "$D/schedule.txt" > /dev/null
    log "load ${LOAD:-ladder-50-uneven} on $ADDR: $(head -1 "$D/schedule.txt" | cut -c1-160)"
    mkdir -p "$D/driver"
    "$B/driver" --schedule "$D/schedule.txt" --dir "$D/driver" --tokens "$W/souls.tokens" --remote "ws://$ADDR" \
      > "$D/driver.out" 2>&1
    log "driver: $(grep -E '^Acts' "$D/driver.out" | head -1 | cut -c1-200)"
    grep -E "^heap.settled" "$D/load-world.log" | tail -1 | tee -a "$D/prod.log"
    kill "$GP"; kill "$WP"; wait "$WP" 2> /dev/null
    log "history: $(du -sh "$W" "$D/store" | cut -f1 | paste -sd/) (world folder/store); log $(du -sh "$W/log" 2> /dev/null | cut -f1)"
    touch "$D/load.done"
  fi
  STARTS=1 SETTLE=${SETTLE:-600} "$here/run.sh" "$B/worldd-count" "$F" w restart-count "$store"
  STARTS=1 SETTLE=${PSETTLE:-300} "$here/run.sh" "$B/worldd-profile" "$F" w restart-profile "$store"
  ;;
*) sed -n 2,13p "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
