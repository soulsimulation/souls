#!/usr/bin/env bash
# Release 0.157's front door, once, after the release has moved: reinstalls soul-game-moved.caddy (beside this file)
# with moved-install.sh, which adds two things the live soul.game file lacks: the chat-app connector's routes (#6236,
# souls-mcp.service on loopback 7360) and a moved world's /w/<slug>/v2/kinds (today it reaches the old server, which
# answers 404 `world.new-engine`). The owner runs it on the production host, as root, from the v0.157 release's copy
# of v2/tools/ops/proxy/:
#
#   sudo bash frontdoor-0157.sh
#
# It stops with nothing changed at the first of these that fails:
#   1. it runs as root;
#   2. the connector answers its card on loopback (GET <MCP>/.well-known/mcp/server.json);
#   3. Caddy's global options trust the CDN (`servers { trusted_proxies static … }` from cdn-trust.snippet, read from
#      `caddy adapt` of the live Caddyfile, so every server carries it): the connector counts its sign-in limits per
#      visitor from {client_ip}, which is the visitor only then. It never edits the Caddyfile; it says what is missing;
#   4. every `import moved-…` line of soul-game-moved.caddy is one `moved-install.sh lines` prints from worlds.json,
#      and the other way round; it prints each line that differs.
# Then `moved-install.sh install` (it checks, backs up, validates, reloads, checks again, and undoes itself on a
# failure), and through the front door: the connector's card answers 200, POST /w/<WORLD>/mcp with no token 401, and
# GET /w/<WORLD>/v2/kinds is the new system's (X-Souls-System v2), never `world.new-engine`. If one of these fails, the
# file the install replaced is put back and Caddy reloaded. The last line is OK, or what failed and whether anything
# changed.
#
# Every path and address has the production default (the same names as moved-install.sh); moved-standin.mjs overrides
# them to run this script against a scratch Caddy on its own machine, with fake minds and scratch folders. ROOT_UID
# is the user id step 1 wants (0; the stand-in, which is not root, gives its own). Nothing here reads a secret.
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
FRONT="${FRONT:-}"
WORLD="${WORLD:-eden}"
ROOT_UID="${ROOT_UID:-0}"

say() { echo "frontdoor-0157: $*"; }
unchanged() { say "FAILED: $*; nothing was changed"; exit 1; }
via() { # curl <args...> <path> through the front door (as moved-install.sh asks it)
  local path="${*: -1}"; set -- "${@:1:$#-1}"
  if [ -n "$FRONT" ]; then curl -s ${CA[@]+"${CA[@]}"} "$@" "$FRONT$path"
  else curl -s ${CA[@]+"${CA[@]}"} "$@" --resolve "${SITE#https://}:443:127.0.0.1" "$SITE$path"; fi
}
answer() { # [curl args...] <path> through the front door: "<status> <X-Souls-System or today> <world.new-engine or ->"
  via -D - --compressed --max-time 10 "$@" | tr -d '\r\000' | awk '
    NR==1 { s=$2 } !b && /^$/ { b=1; next } !b && tolower($1)=="x-souls-system:" { h=$2 } b && /world\.new-engine/ { n=1 }
    END { print (s ? s : "none")" "(h ? h : "today")" "(n ? "world.new-engine" : "-") }'
}

# 1. root
[ "$(id -u)" = "$ROOT_UID" ] || unchanged "run it as root: sudo bash $0"

# 2. the connector on loopback
curl -fsS --max-time 10 -o /dev/null "http://$MCP/.well-known/mcp/server.json" \
  || unchanged "the chat-app connector ($MCP) does not answer its card: wait for the release's move to finish, or rerun the same release's move (it retries only the connector; journalctl -u souls-mcp says why), then run this again"
say "the chat-app connector ($MCP) answers its card"

# 3. the CDN's trust in Caddy's global options, as Caddy reads it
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

# 4. the file's moved worlds against worlds.json
listed="$(bash "$here/moved-install.sh" lines)" || unchanged "moved-install.sh lines failed (above)"
imports() { sed -nE 's/^[[:space:]]*(import moved-(world|gateway) [^[:space:]]+ [0-9]+)[[:space:]]*$/\1/p' | sort; }
want="$(imports <<< "$listed")"; have="$(imports < "$SRC")"
if [ "$want" != "$have" ]; then
  while read -r l; do [ -n "$l" ] && say "only in worlds.json (moved-install.sh lines): $l"; done <<< "$(comm -23 <(echo "$want") <(echo "$have"))"
  while read -r l; do [ -n "$l" ] && say "only in $SRC: $l"; done <<< "$(comm -13 <(echo "$want") <(echo "$have"))"
  unchanged "the import moved-… lines of $SRC differ from moved-install.sh lines (above): make the file's lines match, then run this again"
fi
say "the file's $(wc -l <<< "$have" | tr -d ' ') import moved-… lines match moved-install.sh lines"

# 5. the install, then the front door
before="$(cksum < "$LIVE")"
say "moved-install.sh install (about a minute) …"
out="$(bash "$here/moved-install.sh" install 2>&1)"; rc=$?
printf '%s\n' "$out"
if [ "$rc" != 0 ]; then
  last="$(tail -1 <<< "$out")"
  if [ "$(cksum < "$LIVE")" != "$before" ]; then say "FAILED: moved-install.sh install: $last; $LIVE is NOT what it was before this run: check it"; exit 1; fi
  case "$out" in *"nothing changed"*) unchanged "moved-install.sh install: $last" ;; esac
  say "FAILED: moved-install.sh install: $last; it undid itself: the front door is the file it was before this run"; exit 1
fi
bad=""
r="$(answer "/.well-known/mcp/server.json")"; say "front door GET /.well-known/mcp/server.json: $r"
[ "${r%% *}" = 200 ] || bad="$bad, the connector's card is not 200 ($r)"
r="$(answer -X POST "/w/$WORLD/mcp")"; say "front door POST /w/$WORLD/mcp (no token): $r"
[ "${r%% *}" = 401 ] || bad="$bad, POST /w/$WORLD/mcp with no token is not 401 ($r)"
r="$(answer "/w/$WORLD/v2/kinds")"; say "front door GET /w/$WORLD/v2/kinds: $r"
case "$r" in *" v2 -") ;; *) bad="$bad, /w/$WORLD/v2/kinds is not the new system's ($r)" ;; esac
if [ -n "$bad" ]; then
  if cp -a "$PREVIOUS" "$LIVE" && "$CADDY" validate --config "$ETC/Caddyfile" --adapter caddyfile >/dev/null 2>&1 && $RELOAD; then
    say "FAILED: ${bad#, }; it was undone: $PREVIOUS is back at $LIVE and Caddy reloaded"
  else
    say "FAILED: ${bad#, }; the undo failed too: sudo cp -a $PREVIOUS $LIVE && sudo caddy validate --config $ETC/Caddyfile && sudo $RELOAD"
  fi
  exit 1
fi

# 6.
say "OK: the connector's card 200, POST /w/$WORLD/mcp 401, /w/$WORLD/v2/kinds from the new system; the file before this run is $PREVIOUS"
