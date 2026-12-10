#!/usr/bin/env bash
# Installs soul.game's front door: soul-game-moved.caddy (beside this file), its @@WORLD_LINES@@ line filled from the
# routes table (/var/lib/souls/routes/worlds.json, one line per world that is not archived, as `moved-install.sh lines`
# prints them). The one command for it; the owner, or a release's move, runs it on the production host, as root, from a
# copy of v2/tools/ops/proxy/ (a checkout or the live release):
#
#   sudo bash frontdoor-install.sh               # check, install, check through the front door; undoes itself on a failure
#   sudo bash frontdoor-install.sh undo          # the file the last install replaced back, validated, reloaded
#   bash frontdoor-install.sh render <out>       # the file an install would write, at <out>; changes nothing
#   bash frontdoor-install.sh check              # checks 2 to 4 below, read only: the line an install would refuse
#                                                # with, or that it would go on; never root, never a write (#7336)
#
# install stops with nothing changed at the first of these that fails:
#   1. it runs as root;
#   2. the file renders: the routes table gives its lines, and the first original file (moved-install.sh) the
#      launcher's port and trusted_proxies.
#      When the rendered file is byte for byte the live one, it says `unchanged` and stops: no write, no reload;
#   3. the chat-app connector answers its card on loopback (GET <MCP>/.well-known/mcp/server.json);
#   4. Caddy's global options trust the CDN (`servers { trusted_proxies static … }` from cdn-trust.snippet, read from
#      `caddy adapt` of the live Caddyfile, so every server carries it): the connector and the directory count their
#      limits per visitor from {client_ip}, which is the visitor only then. It never edits the Caddyfile; it says what
#      is missing.
# Then `moved-install.sh install` (it checks the directory's pairing card and each world's gatewayd on loopback, backs
# up, validates, reloads, checks again, and undoes itself on a failure), and through the front door: for every world in
# the table, /w/<world>/v2/ws opens (101) and /w/<world>/v2/kinds is the new system's (X-Souls-System v2), never
# today's launcher's `world.new-engine`; once, the connector's card is 200, POST /w/<WORLD>/mcp with no token is 401,
# /v1/agent/feedback and /v1/agent/reports are the directory's (v2), and / and /w/<WORLD>/ are the launcher's
# (X-Souls-System today) and refuse framing (X-Frame-Options SAMEORIGIN or DENY). If one of these fails, the file the
# install replaced is put back and Caddy reloaded, and the undo point stays the one before this run. The last line is
# OK, unchanged, or what failed and whether anything changed.
#
# Every path and address has the production default (the same names as moved-install.sh); moved-standin.mjs overrides
# them to run this script against a scratch Caddy on its own machine, with fake minds and scratch folders. ROOT_UID
# is the user id step 1 wants (0; the stand-in, which is not root, gives its own). WORLD is the world the one-off
# checks ask (the table's first). Nothing here reads a secret.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="${SRC:-$here/soul-game-moved.caddy}"
ETC="${ETC:-/etc/caddy}"
LIVE="$ETC/sites/soul-game.caddy"
PREVIOUS="${PREVIOUS:-$ETC/soul-game.caddy.before-last-install}"
CADDY="${CADDY:-caddy}"
RELOAD="${RELOAD:-systemctl reload caddy}"
SITE="${SITE:-https://soul.game}"
CA=(); [ -n "${CURL_CA:-}" ] && CA=(--cacert "$CURL_CA")
MCP="${MCP:-localhost:7360}"
ROUTES="${ROUTES:-/var/lib/souls/routes/worlds.json}"
FRONT="${FRONT:-}"
WORLD="${WORLD:-}"
ROOT_UID="${ROOT_UID:-0}"
export PREVIOUS

say() { echo "frontdoor-install: $*"; }
unchanged() { say "FAILED: $*; nothing was changed"; exit 1; }
via() { # curl <args...> <path> through the front door (as moved-install.sh asks it)
  local path="${*: -1}"; set -- "${@:1:$#-1}"
  if [ -n "$FRONT" ]; then curl -s ${CA[@]+"${CA[@]}"} "$@" "$FRONT$path"
  else curl -s ${CA[@]+"${CA[@]}"} "$@" --resolve "${SITE#https://}:443:127.0.0.1" "$SITE$path"; fi
}
answer() { # [curl args...] <path> through the front door:
  # "<status> <X-Souls-System or none> <world.new-engine or -> <X-Frame-Options or ->"
  via -D - --compressed --max-time 10 "$@" | tr -d '\r\000' | awk '
    NR==1 { s=$2 } !b && /^$/ { b=1; next } !b && tolower($1)=="x-souls-system:" { h=$2 } !b && tolower($1)=="x-frame-options:" { f=$2 }
    b && /world\.new-engine/ { n=1 }
    END { print (s ? s : "none")" "(h ? h : "none")" "(n ? "world.new-engine" : "-")" "(f ? f : "-") }'
}
upgrade() { # the status a WebSocket upgrade of <path> through the front door gets (101 when a socket opens), over HTTP/1.1
  local k; k="$(openssl rand -base64 16)"
  local args=(--http1.1 -o /dev/null -w '%{http_code}' --max-time 3 -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H "Sec-WebSocket-Key: $k")
  if [ -n "$FRONT" ]; then curl -s ${CA[@]+"${CA[@]}"} "${args[@]}" "$FRONT$1" || true
  else curl -s ${CA[@]+"${CA[@]}"} "${args[@]}" --resolve "${SITE#https://}:443:127.0.0.1" "$SITE$1" || true; fi
}
worlds() { # the worlds the rendered file has a line for, one slug per line (the table as it was read once)
  sed -nE 's/^[[:space:]]*import moved-(world|gateway) ([a-z0-9][a-z0-9-]*) [^[:space:]]+[[:space:]]*$/\2/p' "$work/lines"
}
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
rendered() { # the file an install would write, at $work/rendered; its filled source at $work/filled
  [ -f "$SRC" ] || { say "no $SRC"; return 1; }
  [ -f "$ROUTES" ] || { say "no routes table $ROUTES"; return 1; }
  [ "$(grep -c '^[[:space:]]*@@WORLD_LINES@@[[:space:]]*$' "$SRC")" = 1 ] || { say "$SRC has no single @@WORLD_LINES@@ line"; return 1; }
  bash "$here/moved-install.sh" lines > "$work/lines" || { say "moved-install.sh lines failed (above)"; return 1; }
  awk -v lines="$work/lines" '/^[[:space:]]*@@WORLD_LINES@@[[:space:]]*$/ { while ((getline l < lines) > 0) print l; next } { print }' "$SRC" > "$work/filled" || return 1
  SRC="$work/filled" bash "$here/moved-install.sh" render > "$work/rendered" || { cat "$work/rendered"; return 1; }
}

case "${1:-install}" in
render)
  [ -n "${2:-}" ] || { echo "usage: frontdoor-install.sh render <out>" >&2; exit 2; }
  rendered || { say "FAILED: could not render the file (above)"; exit 1; }
  cp "$work/rendered" "$2" && say "rendered $(grep -cE '^[[:space:]]*import moved-(world|gateway) [a-z]' "$work/rendered") world lines into $2"
  exit $?
  ;;
undo)
  [ "$(id -u)" = "$ROOT_UID" ] || unchanged "run it as root: sudo bash $0 undo"
  out="$(bash "$here/moved-install.sh" undo 2>&1)"; rc=$?
  printf '%s\n' "$out"
  [ "$rc" = 0 ] || { last="$(tail -1 <<< "$out")"; say "FAILED: ${last#moved-install: }"; exit 1; }
  say "undone: the file the last install replaced is back at $LIVE, and Caddy reloaded"
  exit 0
  ;;
install | check) ;;
*) echo "usage: frontdoor-install.sh [install] | undo | render <out> | check" >&2; exit 2 ;;
esac
mode="${1:-install}"

# 1. root (a check reads only, and the install it stands for runs under sudo)
[ "$mode" = check ] || [ "$(id -u)" = "$ROOT_UID" ] || unchanged "run it as root: sudo bash $0"

# 2. the file, from the routes table; nothing to do when it is the live one
rendered || unchanged "could not render the file (above)"
WORLDS="$(worlds)"
# the worlds the move left stopped on purpose (worldd disabled), and those whose gatewayd is not serving at all: their
# lines stay, and nothing here or in moved-install.sh checks them, so they never block the install; a gatewayd that is
# serving but does not answer as it should still refuses
STOPPED="$(SRC="$work/filled" bash "$here/moved-install.sh" stopped | cut -d' ' -f1)"
UNSERVED="$(SRC="$work/filled" bash "$here/moved-install.sh" unserved | cut -d' ' -f1)"
RUNNING="$(grep -vxF -f <(printf '%s\n%s\n' "$STOPPED" "$UNSERVED" | grep .) <<< "$WORLDS" || true)"
[ -n "$WORLD" ] || WORLD="$(head -1 <<< "${RUNNING:-$WORLDS}")"
say "the routes table's worlds: $(tr '\n' ' ' <<< "$WORLDS")"
if cmp -s "$work/rendered" "$LIVE"; then
  say "unchanged: $LIVE is already the file this would install; Caddy not reloaded"
  exit 0
fi

# 3. the connector on loopback
curl -fsS --max-time 10 -o /dev/null "http://$MCP/.well-known/mcp/server.json" \
  || unchanged "the chat-app connector ($MCP) does not answer its card: wait for the release's move to finish, or rerun the same release's move (it retries only the connector; journalctl -u souls-mcp says why), then run this again"
say "the chat-app connector ($MCP) answers its card"

# 4. the CDN's trust in Caddy's global options, as Caddy reads it
if ! adapted="$("$CADDY" adapt --config "$ETC/Caddyfile" --adapter caddyfile 2>/dev/null)"; then
  "$CADDY" adapt --config "$ETC/Caddyfile" --adapter caddyfile >/dev/null
  unchanged "caddy adapt could not read $ETC/Caddyfile (above)"
fi
untrusted="$(node -e '
  let s = ""; process.stdin.on("data", (d) => { s += d; }).on("end", () => {
    const servers = Object.entries(JSON.parse(s).apps?.http?.servers ?? {});
    const bad = servers.filter(([, v]) => !(v.trusted_proxies?.source === "static" && v.trusted_proxies.ranges?.length > 0));
    console.log(servers.length ? bad.map(([n, v]) => `${n} (${(v.listen ?? []).join(" ")})`).join(", ") : "no server at all");
  });' <<< "$adapted")"
if [ -n "$untrusted" ]; then
  say "Caddy's servers without the CDN's trusted_proxies: $untrusted"
  say "the missing line, inside the global options block (the { … } at the very top) of $ETC/Caddyfile:"
  say "	import cdn-trust.snippet"
  say "with $ETC/cdn-trust.snippet copied from the release's tools/world-launcher/deploy/caddy/cdn-trust.snippet (docs/operations/cdn.md, step 1)"
  unchanged "Caddy's global options do not trust the CDN (servers { trusted_proxies … } from cdn-trust.snippet): add the line above, then run this again"
fi
say "Caddy's global options trust the CDN (trusted_proxies static on every server)"
if [ "$mode" = check ]; then
  say "OK: checks 2 to 4 pass; an install would write the file and check it through the front door"
  exit 0
fi

# 5. the install, then the front door
before="$(cksum < "$LIVE")"
# the undo point before this run: an install that succeeds and then fails the checks below must not lose it
[ -f "$PREVIOUS" ] && cp -a "$PREVIOUS" "$work/previous"
say "moved-install.sh install (about a minute) …"
out="$(SRC="$work/filled" bash "$here/moved-install.sh" install 2>&1)"; rc=$?
printf '%s\n' "$out"
if [ "$rc" != 0 ]; then
  last="$(tail -1 <<< "$out")"
  if [ "$(cksum < "$LIVE")" != "$before" ]; then say "FAILED: moved-install.sh install: $last; $LIVE is NOT what it was before this run: check it"; exit 1; fi
  case "$last" in *"FAILED"*) say "FAILED: moved-install.sh install: ${last#moved-install: }"; exit 1 ;; *"nothing changed"*) unchanged "moved-install.sh install: $last" ;; esac
  say "FAILED: moved-install.sh install: $last; it undid itself: the front door is the file it was before this run"; exit 1
fi
bad=""
while read -r w; do
  [ -n "$w" ] || continue
  r="$(upgrade "/w/$w/v2/ws")"; say "front door /w/$w/v2/ws: $r"
  [ "$r" = 101 ] || bad="$bad, /w/$w/v2/ws does not open ($r)"
  r="$(answer "/w/$w/v2/kinds")"; say "front door GET /w/$w/v2/kinds: $r"
  case "$r" in *" v2 - "*) ;; *) bad="$bad, /w/$w/v2/kinds is not the new system's ($r)" ;; esac
done <<< "$RUNNING"
r="$(answer "/.well-known/mcp/server.json")"; say "front door GET /.well-known/mcp/server.json: $r"
[ "${r%% *}" = 200 ] || bad="$bad, the connector's card is not 200 ($r)"
r="$(answer -X POST "/w/$WORLD/mcp")"; say "front door POST /w/$WORLD/mcp (no token): $r"
[ "${r%% *}" = 401 ] || bad="$bad, POST /w/$WORLD/mcp with no token is not 401 ($r)"
for p in /v1/agent/feedback /v1/agent/reports; do
  r="$(answer "$p")"; say "front door GET $p: $r"
  read -r code sys _ <<< "$r"
  [ "$sys" = v2 ] && [ "$code" -lt 500 ] 2>/dev/null || bad="$bad, $p is not the directory's ($r)"
done
for p in / "/w/$WORLD/"; do
  r="$(answer -H 'Accept: text/html' "$p")"; say "front door GET $p: $r"
  case "$r" in *" today "*" SAMEORIGIN" | *" today "*" DENY") ;; *) bad="$bad, $p is not the launcher's with X-Frame-Options ($r)" ;; esac
done
if [ -n "$bad" ]; then
  if ! cp -a "$PREVIOUS" "$LIVE"; then
    say "FAILED: ${bad#, }; the file before could not be put back: sudo cp -a $PREVIOUS $LIVE && sudo caddy validate --config $ETC/Caddyfile && sudo $RELOAD"
  elif ! "$CADDY" validate --config "$ETC/Caddyfile" --adapter caddyfile >/dev/null 2>&1; then
    say "FAILED: ${bad#, }; the file before is back at $LIVE but fails caddy validate: Caddy NOT reloaded, it still serves the new file"
  elif ! $RELOAD; then
    say "FAILED: ${bad#, }; the file before is back at $LIVE but its reload failed: Caddy still serves the new file"
  else
    # the undo point is again the one before this run
    if [ -f "$work/previous" ]; then cp -a "$work/previous" "$PREVIOUS"; else rm -f "$PREVIOUS"; fi
    say "FAILED: ${bad#, }; it was undone: the file before this run is back at $LIVE and Caddy reloaded"
  fi
  exit 1
fi

# 6.
[ -z "$STOPPED" ] || say "warn: frontdoor.world-stopped: not checked, stopped on purpose (worldd disabled): $(tr '\n' ' ' <<< "$STOPPED")"
[ -z "$UNSERVED" ] || say "warn: frontdoor.gateway-not-serving: not checked, nothing serves at their gatewayd's address: $(tr '\n' ' ' <<< "$UNSERVED")"
say "OK: $(grep -c . <<< "$RUNNING") worlds' /v2/ws and /v2/kinds$([ -z "$STOPPED" ] || echo " ($(grep -c . <<< "$STOPPED") stopped on purpose, not checked: $(tr '\n' ' ' <<< "$STOPPED" | sed 's/ $//'))"), the connector, the directory's agent paths and the launcher through the front door; the file before this run is $PREVIOUS (undo: sudo bash $here/frontdoor-install.sh undo)"
