#!/usr/bin/env bash
# The steps under frontdoor-install.sh (beside this file), which is the one command the owner runs; this script is not
# run by hand on production. It installs a filled soul-game-moved.caddy (SRC: its @@WORLD_LINES@@ replaced by the lines
# below) as the live soul.game front door, or puts the file the last install replaced back:
#
#   bash moved-install.sh lines          # the line for every world in worlds.json, and whether its bootstrap moves
#   bash moved-install.sh render         # SRC with this host's launcher port and trusted proxies, to stdout; changes nothing
#   sudo bash moved-install.sh install   # check, back up, write, validate, reload, check through the front door; undoes itself on a failure
#   sudo bash moved-install.sh undo      # the file the last install replaced back, validated, reloaded
#   bash moved-install.sh stopped        # "<slug> <world>" for each line of SRC whose world the move left stopped on purpose
#   bash moved-install.sh unserved       # "<slug> <host:port>" for each other line of SRC whose gatewayd is not serving
#
# install, step by step; it stops with nothing changed at the first failed check:
#   1. reads today's launcher port and trusted_proxies from the first original file (/etc/caddy/soul-game.caddy.before-moved,
#      kept at the first install; the live file before that);
#   2. checks on loopback: the directory's pairing card; for each `import moved-world|moved-gateway <slug> <host:port>`
#      line, that worlds.json names the gateway http://<host:port> for that world, that the line's kind matches the
#      world's `canonical` (moved-world for a canonical world, moved-gateway for any other), that the gatewayd there
#      opens /v2/ws (101), and for a moved-world line that the viewers' origin gives the bootstrap; and the pairing card
#      file; when the file routes the chat-app connector (#6198), that it answers its card on loopback;
#      a world the move left stopped on purpose (its gatewayd's gateway-<world>.env in SOULS_ETC, and worldd@<world>
#      disabled, as release.sh `stopped` reads it) never blocks the install: its line is kept as it is, unchecked here
#      and after the reload, with `warn: frontdoor.world-stopped: <slug>: …`; likewise a world whose gatewayd is not
#      serving at all (nothing accepts a connection at its <host:port>, whatever its units say), with
#      `warn: frontdoor.gateway-not-serving: <slug>: …`; a gatewayd that is serving but does not open /v2/ws refuses;
#      and it loads each moved world's page config through the front door as it is now (window.__simConfig);
#   3. keeps the file it replaces (for this run; it becomes /etc/caddy/soul-game.caddy.before-last-install, the undo
#      point, only when the install succeeds), and the first original as
#      /etc/caddy/soul-game.caddy.before-moved (both outside sites/, so Caddy never imports them; the first original is
#      only read, for the launcher's port and trusted_proxies, and never put back);
#   4. writes the new file, runs `caddy validate`; on a failure puts the replaced file back and does not reload;
#   5. reloads Caddy, then through the front door: each moved world's /w/<slug>/v2/ws opens (101); a moved-world's
#      bootstrap comes from the new system and a moved-gateway's from the launcher; each page config that loaded
#      before still loads, for its own world; an unmoved world's path and / reach the launcher. On a failure it puts
#      the replaced file back and reloads again. With the connector routed, its card comes through the front door from
#      it, and a moved world's /mcp asked with no token gets its 401.
#
# Every path and address below has the production default; moved-standin.mjs overrides them to run this same script
# against a scratch Caddy on this machine. Fake minds and scratch folders only there; nothing here reads a secret.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="${SRC:-$here/soul-game-moved.caddy}"
ETC="${ETC:-/etc/caddy}"
LIVE="$ETC/sites/soul-game.caddy"
SAVED="${SAVED:-$ETC/soul-game.caddy.before-moved}"
PREVIOUS="${PREVIOUS:-$ETC/soul-game.caddy.before-last-install}"
KEEP="$PREVIOUS.this-run"   # the live file while one install or undo runs; it becomes PREVIOUS only when an install succeeds
CADDY="${CADDY:-caddy}"
RELOAD="${RELOAD:-systemctl reload caddy}"
SITE="${SITE:-https://soul.game}"
SITE_LINE="${SITE_LINE:-$SITE}"   # the installed site block's addresses
# Trust for the front-door checks: the system's, unless CURL_CA names a CA file (the stand-in's local CA)
CA=(); [ -n "${CURL_CA:-}" ] && CA=(--cacert "$CURL_CA")
DIRECTORY="${DIRECTORY:-localhost:7310}"
ORIGIN="${ORIGIN:-localhost:7320}"
MCP="${MCP:-localhost:7360}"   # the chat-app connector (souls-mcp.service, #6198), when the file routes to it
ROUTES="${ROUTES:-/var/lib/souls/routes/worlds.json}"
SOULS_ETC="${SOULS_ETC:-/etc/souls}"   # gateway-<world>.env: which world's gatewayd listens where
WEB="${WEB:-/srv/sim-worlds/production/apps/web/dist}"
POSTER="${POSTER:-/srv/sim-worlds/production/tools/world-launcher/deploy/caddy}"   # poster.html, the page while nothing answers (#6848)
# How this host reaches its own front door: https://soul.game through loopback, unless FRONT names another address.
FRONT="${FRONT:-}"
OLD_WORLD="${OLD_WORLD:-no-such-moved-world}"

say() { echo "moved-install: $*"; }
validate() { "$CADDY" validate --config "$ETC/Caddyfile" --adapter caddyfile >/dev/null 2>&1 || "$CADDY" validate --config "$ETC/Caddyfile" --adapter caddyfile; }
via() { # curl <args...> <path> through the front door
  local path="${*: -1}"; set -- "${@:1:$#-1}"
  if [ -n "$FRONT" ]; then curl -s ${CA[@]+"${CA[@]}"} "$@" "$FRONT$path"
  else curl -s ${CA[@]+"${CA[@]}"} "$@" --resolve "${SITE#https://}:443:127.0.0.1" "$SITE$path"; fi
}
front() { # [curl args...] <path> (a GET unless the args say) through the front door; prints the status, then the X-Souls-System header's value
  via -o /dev/null -D - --max-time 10 "$@" | tr -d '\r' | awk 'NR==1{s=$2} tolower($1)=="x-souls-system:"{h=$2} END{print s" "(h?h:"today")}'
}
key() { openssl rand -base64 16; }   # a fresh Sec-WebSocket-Key for each request
upgrade() { # the status a WebSocket upgrade of <url> gets (101 when a socket opens); curl then waits, so it is cut at 3 s.
  # HTTP/1.1 always: over https curl would negotiate HTTP/2, where an Upgrade request is invalid (400, 24 Nov)
  curl -s ${CA[@]+"${CA[@]}"} --http1.1 -o /dev/null -w '%{http_code}' --max-time 3 -H 'Connection: Upgrade' -H 'Upgrade: websocket' \
    -H 'Sec-WebSocket-Version: 13' -H "Sec-WebSocket-Key: $(key)" "$@" || true
}
front_upgrade() { if [ -n "$FRONT" ]; then upgrade "$FRONT$1"; else upgrade --resolve "${SITE#https://}:443:127.0.0.1" "$SITE$1"; fi; }
route_of() { # "<gateway> <canonical true|false>" for world <slug> in worlds.json; nothing when it is not there or archived
  node -e 'const w=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8")).worlds?.[process.argv[2]]; if (w && !w.archived) console.log(`${w.gateway} ${w.canonical === true}`)' "$ROUTES" "$1"
}
page() { # the page config world <slug>'s page carries (what the browser opens it with): "ok" or why not
  via -H 'Accept: text/html' --max-time 15 "/w/$1/" | node -e '
    let s = ""; process.stdin.on("data", (d) => { s += d; }).on("end", () => {
      const m = /<script>window\.__simConfig=(\{.*?\})<\/script>/s.exec(s), w = process.argv[1];
      let c; try { c = m && JSON.parse(m[1]); } catch { c = null; }
      if (!c) return console.log("no page config");
      if (c.worldKey !== w || typeof c.worldId !== "string" || !c.worldId || c.worldPath !== `/w/${w}`) return console.log(`another world: ${c.worldKey} ${c.worldPath}`);
      console.log("ok");
    });' "$1"
}
stopped_at() { # <host:port>: the world whose gatewayd listens there on this machine, when the move left it stopped on
  # purpose (worldd@<world> disabled: release.sh `stopped`); nothing for a running world or one this machine does not run
  local f w
  for f in "$SOULS_ETC"/gateway-*.env; do
    [ -f "$f" ] && grep -qE -- "--listen[[:space:]]+${1//./\\.}([[:space:]\"']|$)" "$f" || continue
    w="${f##*/gateway-}"; w="${w%.env}"
    [ "$(systemctl is-enabled "worldd@$w.service" 2>/dev/null)" = disabled ] && echo "$w"
    return 0
  done
}
serving() { # <host:port>: whether anything accepts a connection there (curl's exit 7 is "could not connect")
  curl -s -o /dev/null --max-time 3 "http://$1/"; [ $? != 7 ]
}
lines_of() { sed -nE 's/^[[:space:]]*import moved-(world|gateway) ([a-z0-9][a-z0-9-]*) ([^[:space:]]+:[0-9]+)[[:space:]]*$/\1 \2 \3/p' "$SRC"; }
stopped_lines() { # "<slug> <world>" for each line of SRC whose world the move left stopped on purpose
  local kind w p id
  while read -r kind w p; do [ -n "$p" ] && id="$(stopped_at "$p")" && [ -n "$id" ] && echo "$w $id"; done <<< "$(lines_of)"
  return 0
}
unserved_lines() { # "<slug> <host:port>" for each line of SRC, not stopped on purpose, whose gatewayd is not serving
  local kind w p stopped; stopped="$(stopped_lines)"
  while read -r kind w p; do
    [ -n "$p" ] || continue
    awk -v w="$w" '$1 == w { f = 1 } END { exit !f }' <<< "$stopped" && continue
    serving "$p" || echo "$w $p"
  done <<< "$(lines_of)"
  return 0
}
restore() { cp -a "$1" "$LIVE" && say "$1 is back at $LIVE"; }
putback() { # after the write: KEEP back at LIVE, validated and reloaded; the last line says which, and exits 1
  if ! restore "$KEEP"; then say "FAILED: $1, and the file before could not be put back: Caddy may serve the new file on its next reload: sudo cp -a $KEEP $LIVE"; exit 1; fi
  if ! validate; then say "FAILED: $1; the file before is back but fails caddy validate: Caddy NOT reloaded; check $LIVE"; exit 1; fi
  if ! $RELOAD; then say "FAILED: $1; the file before is back at $LIVE, but its reload failed: Caddy still serves the new file"; exit 1; fi
  rm -f "$KEEP"; say "$1: the replaced file is back and reloaded"; exit 1
}
host_values() { # PORT and PROXIES, today's launcher's loopback port and trusted_proxies, from the original file (the live one before the first install)
  local from="$LIVE"; [ -f "$SAVED" ] && from="$SAVED"
  [ -f "$from" ] || { say "no live $LIVE: nothing changed"; return 1; }
  PORT="$(grep -m1 -o 'reverse_proxy 127\.0\.0\.1:[0-9][0-9]* {' "$from" | sed 's/.*:\([0-9]*\) {/\1/')"
  PROXIES="$(sed -n 's/^[[:space:]]*trusted_proxies[[:space:]]\{1,\}\(.*[^[:space:]]\)[[:space:]]*$/\1/p' "$from" | head -1)"
  [[ "$PORT" =~ ^[0-9]+$ ]] || { say "no launcher port (reverse_proxy 127.0.0.1:<port> {) in $from: nothing changed"; return 1; }
  [ -n "$PROXIES" ] || { say "no trusted_proxies in $from: nothing changed"; return 1; }
}
render() { # SRC as it is written to LIVE: this host's values go into directives only, never into the comments
  sed -e "/^[[:space:]]*#/!s|@@LAUNCHER_PORT@@|$PORT|g" -e "/^[[:space:]]*#/!s|@@TRUSTED_PROXIES@@|$PROXIES|g" \
      -e "/^[[:space:]]*#/!s|localhost:7310|$DIRECTORY|g" -e "/^[[:space:]]*#/!s|localhost:7320|$ORIGIN|g" -e "/^[[:space:]]*#/!s|localhost:7360|$MCP|g" \
      -e "s|/srv/sim-worlds/production/apps/web/dist|$WEB|g" -e "s|/srv/sim-worlds/production/tools/world-launcher/deploy/caddy|$POSTER|g" -e "s|^https://soul.game {|$SITE_LINE {|" "$SRC"
}

case "${1:-}" in
install)
  [ -f "$SRC" ] || { say "no $SRC: nothing changed"; exit 1; }
  [ -f "$LIVE" ] || { say "no live $LIVE: nothing changed"; exit 1; }
  [ -f "$ROUTES" ] || { say "no $ROUTES: nothing changed"; exit 1; }
  host_values || exit 1
  LINES="$(lines_of)"
  [ -n "$LINES" ] || { say "no 'import moved-world|moved-gateway <slug> <host:port>' line in $SRC: nothing changed"; exit 1; }
  say "launcher port $PORT, trusted proxies '$PROXIES', moved worlds: $(echo "$LINES" | cut -d' ' -f2 | tr '\n' ' ')"
  curl -fsS --max-time 10 -o /dev/null "http://$DIRECTORY/pair" || { say "the directory ($DIRECTORY) does not answer its pairing card: nothing changed"; exit 1; }
  ROUTES_MCP=0; grep -q '^[^#]*localhost:7360' "$SRC" && ROUTES_MCP=1
  if [ "$ROUTES_MCP" = 1 ]; then
    curl -fsS --max-time 10 -o /dev/null "http://$MCP/.well-known/mcp/server.json" \
      || { say "the chat-app connector ($MCP) does not answer its card (souls-mcp.service, moved by the release): nothing changed"; exit 1; }
    say "the chat-app connector ($MCP) answers its card"
  fi
  STOPPED="$(stopped_lines)"   # "<slug> <world>" lines: never checked, never blocking
  UNSERVED="$(unserved_lines)"  # "<slug> <host:port>" lines: nothing serves there; never checked, never blocking
  BEFORE=""
  while read -r kind w p; do
    id="$(awk -v w="$w" '$1 == w { print $2 }' <<< "$STOPPED")"
    if [ -n "$id" ]; then say "warn: frontdoor.world-stopped: $w: stopped on purpose (worldd@$id is disabled): its line is kept as it is and not checked"; continue; fi
    if awk -v w="$w" '$1 == w { f = 1 } END { exit !f }' <<< "$UNSERVED"; then
      say "warn: frontdoor.gateway-not-serving: $w: nothing accepts a connection at $p (its gatewayd is not running): its line is kept as it is and not checked"; continue
    fi
    read -r g canonical <<< "$(route_of "$w")"
    [ "$g" = "http://$p" ] \
      || { say "$w: the line says gatewayd at $p, but $ROUTES says '${g:-no such world}': fix the line (\`bash moved-install.sh lines\`); nothing changed"; exit 1; }
    want=gateway; [ "$canonical" = true ] && want=world
    [ "$kind" = "$want" ] || { say "$w: canonical is $canonical in $ROUTES, so its line is 'import moved-$want $w $p', not moved-$kind (\`bash moved-install.sh lines\`); nothing changed"; exit 1; }
    code="$(upgrade "http://$p/v2/ws")"
    [ "$code" = 101 ] || { say "$w: its gatewayd at $p does not open /v2/ws (got '$code', 101 expected): nothing changed"; exit 1; }
    if [ "$kind" = world ]; then
      curl -fsS --max-time 10 -H "Host: ${SITE#*://}" "http://$ORIGIN/w/$w/v1/bootstrap" | grep -q "\"gateway\":\"/w/$w/v2/ws\"" \
        || { say "$w: the viewers' origin ($ORIGIN) gives no bootstrap: nothing changed"; exit 1; }
    fi
    pg="$(page "$w")"; [ "$pg" = ok ] && BEFORE="$BEFORE $w"
    say "$w: gatewayd at $p opens /v2/ws (101); bootstrap $([ "$kind" = world ] && echo 'moves (canonical)' || echo 'stays on the launcher (not canonical)'); page config now: $pg"
  done <<< "$LINES"
  [ -f "$WEB/pair.html" ] || { say "no pairing card at $WEB/pair.html: nothing changed"; exit 1; }
  [ -f "$POSTER/poster.html" ] || { say "no back-in-a-moment page at $POSTER/poster.html: nothing changed"; exit 1; }
  cp -a "$LIVE" "$KEEP" || { say "could not save $LIVE: nothing changed"; exit 1; }
  if [ ! -f "$SAVED" ]; then cp -a "$LIVE" "$SAVED" || { rm -f "$KEEP"; say "could not save $LIVE: nothing changed"; exit 1; }; say "saved $LIVE as $SAVED (read for the launcher's port and trusted_proxies only)"; fi
  render > "$LIVE.new" && mv "$LIVE.new" "$LIVE" || { restore "$KEEP"; rm -f "$KEEP" "$LIVE.new"; say "could not write $LIVE: nothing changed, Caddy NOT reloaded"; exit 1; }
  if ! validate; then restore "$KEEP"; rm -f "$KEEP"; say "caddy validate failed: the replaced file is back, nothing changed, Caddy NOT reloaded"; exit 1; fi
  # a failed reload leaves Caddy on the old configuration: putting the file back is all that is needed
  $RELOAD || { restore "$KEEP"; rm -f "$KEEP"; say "the reload failed: the replaced file is back, nothing changed"; exit 1; }
  sleep 1
  bad=0
  while read -r kind w p; do
    awk -v w="$w" '$1 == w { f = 1 } END { exit !f }' <<< "$STOPPED$(printf '\n')$UNSERVED" && continue
    r="$(front_upgrade "/w/$w/v2/ws")"; say "front door /w/$w/v2/ws: $r"; [ "$r" = 101 ] || bad=1
    r="$(front "/w/$w/v1/bootstrap")"
    if [ "$kind" = world ]; then say "front door /w/$w/v1/bootstrap: $r"; [ "$r" = "200 v2" ] || bad=1
    else say "front door /w/$w/v1/bootstrap (not canonical): $r"; [ "${r#* }" = today ] || bad=1; fi
    pg="$(page "$w")"; say "front door /w/$w/ page config: $pg"
    case " $BEFORE " in *" $w "*) [ "$pg" = ok ] || bad=1 ;; *) [ "$pg" = ok ] || say "$w: its page did not load before this install either; not this file's doing" ;; esac
  done <<< "$LINES"
  r="$(front "/w/$OLD_WORLD/v1/bootstrap")"; say "front door /w/$OLD_WORLD/v1/bootstrap (not moved): $r"; [ "${r#* }" = today ] || bad=1
  r="$(front "/")"; say "front door /: $r"; [ "${r#* }" = today ] || bad=1
  if [ "$ROUTES_MCP" = 1 ]; then   # the connector's card, and a world's /mcp asked with no token: its 401, not the launcher
    r="$(front "/.well-known/mcp/server.json")"; say "front door /.well-known/mcp/server.json: $r"; [ "$r" = "200 v2" ] || bad=1
    w="$(head -1 <<< "$LINES" | cut -d' ' -f2)"
    r="$(front -X POST "/w/$w/mcp")"; say "front door POST /w/$w/mcp (no token): $r"; [ "$r" = "401 v2" ] || bad=1
  fi
  [ "$bad" = 1 ] && putback "the front door did not answer as it should"
  mv -f "$KEEP" "$PREVIOUS" || say "could not keep the replaced file as $PREVIOUS (it is $KEEP)"
  say "installed; the file it replaced is $PREVIOUS (undo: sudo bash $here/frontdoor-install.sh undo)"
  ;;
render)
  [ -f "$SRC" ] || { say "no $SRC: nothing changed"; exit 1; }
  host_values || exit 1
  render
  ;;
unserved)
  [ -f "$SRC" ] || { say "no $SRC"; exit 1; }
  unserved_lines
  ;;
stopped)
  [ -f "$SRC" ] || { say "no $SRC"; exit 1; }
  stopped_lines
  ;;
undo)
  [ -f "$PREVIOUS" ] || { say "no $PREVIOUS (no install has replaced a file): nothing to undo, nothing changed"; exit 1; }
  [ -f "$LIVE" ] || { say "no live $LIVE: nothing changed"; exit 1; }
  cmp -s "$PREVIOUS" "$LIVE" && { say "$LIVE is already $PREVIOUS: nothing to undo, nothing changed"; exit 1; }
  cp -a "$LIVE" "$KEEP" || { say "could not save $LIVE: nothing changed"; exit 1; }
  cp -a "$PREVIOUS" "$LIVE" || { restore "$KEEP"; rm -f "$KEEP"; say "could not write $LIVE: nothing changed"; exit 1; }
  if ! validate; then restore "$KEEP"; rm -f "$KEEP"; say "caddy validate failed on $PREVIOUS: the live file is back as it was, nothing changed, Caddy NOT reloaded"; exit 1; fi
  if ! $RELOAD; then restore "$KEEP"; rm -f "$KEEP"; say "the reload failed: the live file is back as it was, nothing changed"; exit 1; fi
  rm -f "$KEEP"; say "undone: $PREVIOUS is back at $LIVE; Caddy reloaded"
  ;;
lines)
  node -e 'for (const [w, e] of Object.entries(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).worlds ?? {})) {
    if (e.archived) continue;
    let u = null; try { u = new URL(e.gateway); } catch {}
    // the same shapes install reads back: a slug, and http://<host>:<port> with nothing else
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(w) || !u || u.protocol !== "http:" || !u.port || e.gateway !== u.origin) { console.error(`moved-install: ${w}: no line: its gateway ${JSON.stringify(e.gateway)} is not http://<host>:<port>, or its name is not a slug`); process.exit(1); }
    const host = u.host, c = e.canonical === true;
    console.log(`  # ${w}: bootstrap ${c ? "moves (canonical)" : "stays on the launcher (not canonical)"}\n  import moved-${c ? "world" : "gateway"} ${w} ${host}`);
  }' "$ROUTES"
  ;;
*) echo "usage: moved-install.sh install|undo|lines|render|stopped|unserved" >&2; exit 2 ;;
esac
