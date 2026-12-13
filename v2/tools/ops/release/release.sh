#!/usr/bin/env bash
# One release of Engine v2 is one commit (Engine v2 O18, #2811): built once, staged by hash, moved by canary, rolled
# back by a workflow. `.github/workflows/release-v2.yml` and `rollback-v2.yml` run it; docs: v2/docs/release.md.
#
# On the runner:
#   bash release.sh checks <sha>                       refuses `release.missing-check: <name>` for each check of
#                                                      v2/docs/release.md's list the head has not passed (gh api); the
#                                                      merge queue's green `ci` run at <sha> counts for its CI checks
#   bash release.sh bundle <out> <sha> <version> <cargo release dir> <page dist dir> <client dir> [<wasm pkg dir>]
#                                                      the artifacts, the tools and manifest.json (name, hash);
#                                                      client.tar is the served client: the `soul` release the pin
#                                                      names (<client dir>/release.json, `pin.mjs served`, K36b #6094;
#                                                      R17 #2818), each served file a `served` line of the manifest;
#                                                      <wasm pkg dir> is no longer read (the release carries its library);
#                                                      directoryd, origin.tar (install.sh origin) and units.tar (their
#                                                      unit files) are the directory and the viewers' origin;
#                                                      watch.tar (install.sh watch) the watcher's look (M10);
#                                                      mcp.tar (install.sh mcp) the chat-app connector (#6198),
#                                                      from the pinned client (#7361);
#                                                      proxy.tar the front door's files (v2/tools/ops/proxy:
#                                                      frontdoor-install.sh and what it reads, #6558, with the
#                                                      older name's souls-game.caddy, #4972);
#                                                      reseed/ holds Eden's reseed, its undo, content/kinds and
#                                                      Eden's stock with its libraries (reseed/stock, #4837); ops/
#                                                      the placement scripts (install.sh ops), for `placement`;
#                                                      templates/ the repository's own templates (worlds/templates/
#                                                      <name>/facts.json and entry.json: `empty`, E105)
#   bash release.sh publish <version> <sha> <date>     in a checkout of main: the tag, the GitHub Release and the
#                                                      changelog pull request, each only if it is not there yet
#   RELEASE_TARGET=<ssh target> bash release.sh remote stage <bundle>
#   RELEASE_TARGET=<ssh target> bash release.sh remote <command> [args]   runs this file's <command> on the machine
# On the machine (as root):
#   stage <bundle>                 each artifact to $WORLDS_ROOT/builds/<hash>/<name> if its bytes hash to the
#                                  manifest's; the release's record to $DATA/releases/<sha>/; then verify
#   verify <sha>                   the staged files' hashes against the manifest's, as a table
#   move <sha> [<canary world>|@eden]   the canary's pin by `deploy` (O7), then every other world's, then the gateway by
#                                  `gateway-upgrade` (O16), then the page, then the served client
#                                  ($LIB/client, which a world's address serves), then the directory (souls-directory)
#                                  and the viewers' origin (souls-origin), then the watcher's look (souls-watch-look,
#                                  $LIB/watch) where $ETC/watch.env says the operator installed it, each restarted once
#                                  on the release's program and unit and checked healthy, else put back on its previous
#                                  ones; last, after the mailbox check, the chat-app connector (souls-mcp, $LIB/mcp) the
#                                  same way, enabled once healthy, whose failure is `warn: release.mcp-unhealthy` (put
#                                  back, or stopped if it was never healthy here), never the release's stop; each step done
#                                  once per release. Before the deploys, `bodies worlds`; after the page, `bodies binding`
#                                  and `stream binding`; after the served client, `appearance binding`. Last of all, after the connector,
#                                  `front-door move`.
#                                  Just before each world's deploy, `entries stage` for that world: its deploy rehearses
#                                  the new build on them and swaps them in between the pin and the restart, so only the
#                                  new build reads them (supervisor deploy.rs); a failed deploy leaves none staged.
#                                  A world other than the canary whose rehearsal fails keeps its build and the other
#                                  worlds move; the move then refuses before the gateway, and a rerun deploys only it.
#                                  A world whose socket does not answer before the move (#7527) is left as it is, named
#                                  `left as it is: not serving before the move`, and news announces the release without it
#                                  So is one whose directory row is archiving or archived with no fence (#7677: an
#                                  archive that failed after the row changed): `deploy archived` gives the launch guard's
#                                  verdict, and the move names it `left as it is: its directory row is archived …`
#                                  And so is one in a restart loop (#7717): its supervisor's restart record holds
#                                  RELEASE_LOOP_EXITS (3) failed exits in the last RELEASE_LOOP_MIN (10) minutes, so a
#                                  probe's answer depends on the moment; it is named `left as it is: restarting in a loop`
#                                  A world asleep (#6586; its unit inactive, last exit 75) is not asked: every world but
#                                  the canary is deployed `--leave-asleep`, so a sleeper is pinned and given its entries
#                                  and not started (`MovedAsleep`, counted apart); its next wake runs the build. With no
#                                  canary named, the canary is the first awake world. The checks after the worlds (the
#                                  mailbox's, the origin's) ask awake worlds
#   entries plan|stage <sha> [<world>...]   each world's library entries (<world>/entries, which worldd reads at
#                                  start and a seed wrote once) brought up to this release's (reseed/kinds: content/kinds
#                                  at its commit) by this release's `worldd entries`, every world when none is named:
#                                  plan lists per world which entries change or are added, which is kept (its change
#                                  would not fit the world's state; the rest still go, #7412) and which world is refused
#                                  and why, changing nothing; stage writes them as <world>/entries.next, never entries/.
#                                  A refused world and a world with none keep theirs; a fork (its boot pins its entries)
#                                  takes added kinds only
#   bodies worlds <page.tar> [<world>...]   the page's body catalogue (assets/bodies/bodies.json) into each world's
#                                  folder (every world when none is named) that has none, or whose own it admits
#                                  every body of; a fork keeps its own (its boot pins it). worldd reads it at start
#   bodies binding                 each world of the launcher's cutover binding (SOULS_CUTOVER_BINDING, else
#                                  $ETC/cutover-binding.json, as the launcher finds it) that names no catalogue gets
#                                  bodiesDir $LIB/web/assets/bodies: its page draws the bodies Souls wear, served at
#                                  /w/<slug>/v2/bodies/ (the launcher reads the file again within a second)
#   stream binding                 the cutover binding's site-wide `streamOriginDefault` (#6530) set to the stream CDN
#                                  ($STREAM_CDN) when the file has none, so every world's page, bound or created, reads
#                                  its live stream there from its first load; `false` (stream-cdn-switch.mjs --default
#                                  off) is the owner's off switch and is kept, as is a world's own `v2StreamOrigin`
#   appearance binding <sha>      each world of the cutover binding bound to its canonical appearance (#6798): the
#                                  release's ops/appearance (install.sh appearance) over the world folder its route's stream names
#                                  (its facts.json, world.kinds and entries/) with the replica the page loads (the
#                                  binding's clientDir), the file in $DATA/appearance by its hash; the page's config then
#                                  names it (`v2Appearance`) and draws a held thing of the world's own from its entry.
#                                  move runs it after the served client; a world it cannot read keeps its binding
#   mailbox plan|apply|check       the owner's messages (R13): plan prints what apply would change (the mailbox key,
#                                  made once, 0600; `--mailbox-key` in directory.args; `--mailbox <directory>
#                                  --mailbox-key` in each gateway-<world>.env), apply changes it; check sends one
#                                  owner's message for a grant no Soul holds through each world's gateway and wants it
#                                  accepted. move applies before the gateways restart and checks after the directory.
#                                  A world stopped, fenced, left or asleep is not asked, save the move's canary
#                                  (RELEASE_CANARY) asleep; gateways here and none asked fails the check (#6586)
#   inbox plan|apply               words kept for an away Soul (#6535): plan prints each gateway-<world>.env without
#                                  `--inbox-dir` (the folder of its --tokens, plus inbox), apply adds it at the end;
#                                  move applies it after the mailbox, before the gateways restart
#   eden-alias plan|apply          the Eden alias in the world-authority map (#6199): created, unchanged, or a stale one
#                                  of Eden's replaced; one held by another world is refused. plan changes nothing;
#                                  move applies it after the mailbox and goes on when it is refused
#   front-door plan|move <sha>     the front door (#6558), from this release's proxy.tar: plan, read only, renders the
#                                  release's file (frontdoor-install.sh render) and compares it with the live one
#                                  ($CADDY_ETC/sites/soul-game.caddy): `front-door: same`, or `front-door: differs`
#                                  with the path families (front-paths.json) the live file lacks and how many world
#                                  lines differ, and a line for each older name's file (sites/souls-game.caddy, #4972)
#                                  not installed or not the release's, then, when they differ, the install's own checks run read only
#                                  (frontdoor-install.sh check, #7336): one that would refuse is `warn:
#                                  release.front-door: the install would refuse: <its line>`; then the one root
#                                  command that installs it; it never prints a line of
#                                  either file (the live one holds the machine's port and proxy ranges, and a run's log
#                                  is public). move unpacks proxy.tar
#                                  to $LIB/proxy unless it already holds that tar (its .artifact), then by
#                                  RELEASE_FRONT_DOOR: `compare` (the default, and what any other value does, with a
#                                  warning) compares as plan does and, when they differ, prints the one root command;
#                                  `install` runs that command, frontdoor-install.sh (it checks first, changes nothing
#                                  on a failed check and puts the file before back on a failed check after the write).
#                                  Its failure is `warn: release.front-door: <its last line>`, never the release's stop
#   rollback <to> <from> <world>...   `deploy rollback`: refuses unless each world is pinned to <from>, and a world on
#                                  a store generation (#4954) unless <to> reads it
#   reseed <sha> check|run [<label>]   Eden fresh on this release's build (reseed/reseed-eden.sh with this release's
#                                  world-aside and kinds); with <label>, resumes that reseed. check changes nothing
#   reseed-undo <label> check|run  undoes that reseed, with the undo the release it moved to carried
#   placement <sha> check|run      New world on this release's build ($ETC/placement.json; with none, nothing to do):
#                                  each template of the catalogue (a folder with a `template` file) and each of the
#                                  repository's the release carries (templates/, from its facts with the release's
#                                  kinds as its entries, E105) seeded, published
#                                  by the release's publish-template and dry-run forked by its worldd, in a folder
#                                  beside the catalogue; check stops there and changes nothing. run then, with
#                                  souls-host.service stopped (an operator's placement in flight waited for) and the directory down
#                                  when the catalogue it reads changes, renames into place the library's worldd and
#                                  ops/ (the previous: .worldd.prev, .ops.prev), the pin (.placement.json.prev) and each
#                                  template (templates/.aside/<name>), and starts them again; if a rename fails or the
#                                  directory is then unhealthy, all of it goes back. A failure before the renames
#                                  changes nothing: the previous templates stay
#   news <sha> <version> <link> <date>   one release entry in $DATA/news.jsonl, keyed by its link; refuses
#                                  `release.not-live` unless this release moved every world
# A refusal prints `refused: <name>: <why>` and exits 3; it changes nothing it has not already done.
set -euo pipefail

DATA=${RELEASE_DATA:-/var/lib/souls}
WORLDS_ROOT=${WORLDS_ROOT:-$DATA/worlds}
LIB=${RELEASE_LIB:-/usr/local/lib/souls}
ETC=${RELEASE_ETC:-/etc/souls}
UNITS=${RELEASE_UNITS:-/etc/systemd/system}
export WORLDS_ROOT
# The artifacts of a release, by their names under builds/<hash>/; worldd's hash is its build (O1, O7). directoryd,
# origin.tar and units.tar (souls-directory.service, souls-origin.service, souls-watch-look.service, souls-mcp.service,
# souls-host.service and souls-usage's service and timer: the placement step lays the last three) are the directory,
# the viewers' origin and the watcher's look (watch.tar, M10 #5490: its unit runs it as souls, which cannot read the
# production checkout, so each release refreshes this copy).
ARTIFACTS=(worldd gatewayd page.tar client.tar directoryd origin.tar units.tar watch.tar mcp.tar proxy.tar)
# The front door's files (#6558): proxy.tar, unpacked to $LIB/proxy by the move; Caddy's folder, whose
# sites/soul-game.caddy is the live front door; the routes table its world lines are made from.
FRONT_DOOR_FILES=(soul-game-moved.caddy moved-install.sh frontdoor-install.sh front-paths.json souls-game.caddy)
# The older names' files among them (#4972): each its own site, installed by frontdoor-install.sh as sites/<file>
FRONT_DOOR_OLD_NAMES=(souls-game.caddy)
CADDY_ETC=${RELEASE_CADDY_ETC:-/etc/caddy}
ROUTES_TABLE=${RELEASE_ROUTES:-$DATA/routes/worlds.json}
# The services the move restarts after the worlds and the gateway; the scratch machine runs none (scratch.sh). The
# look moves only where the operator installed it ($ETC/watch.env, v2/docs/runbook/alerts.md). mcp is the chat-app
# connector (souls-mcp.service, mcp.tar; v2/docs/runbook/mcp.md), moved last by mcp_move: its failure only warns.
SERVICES=${RELEASE_SERVICES-directory origin watch mcp}
# What moves them, carried with the release; world-aside sets a world's store objects aside for a reseed (0.133 R13);
# assets-check, the gateway's uploads checker (#1960), goes in beside the gateway when the gateway moves; store-copy is
# store-switch.sh's copy tool (v2/docs/runbook/store-switch.md), carried so the host need not build it; templates is
# publish-template, which `placement` republishes the catalogue's templates with.
TOOLS=(deploy gateway-upgrade world-aside assets-check store-copy templates)
# A reseed of Eden, carried under reseed/ with the kinds it seeds from (content/kinds at the release's commit) and its
# stock (reseed/stock: content/worlds/eden/stock.json and content/library/, #4837).
RESEED=(reseed-eden.sh reseed-eden-undo.sh)

die() {
  echo "release: $*" >&2
  exit 2
}
refuse() {
  echo "refused: $*"
  exit 3
}

# A file's hash as O1 names a build: the SHA-256 multihash, `1220` and 64 hex.
hash() {
  local s
  if command -v sha256sum > /dev/null; then s=$(sha256sum "$1"); else s=$(shasum -a 256 "$1"); fi
  echo "1220${s:0:64}"
}

# The manifest's artifacts, one `<name> <hash> <bytes>` line each (bundle writes one artifact per line).
entries() { sed -n 's/^{"name":"\([^"]*\)","hash":"\(1220[0-9a-f]\{64\}\)","bytes":\([0-9]*\)}.*/\1 \2 \3/p' "$1"; }
field() { sed -n "s/.*\"$2\":\"\\([^\"]*\\)\".*/\\1/p" "$1" | head -1; }
artifact() { entries "$1" | awk -v n="$2" '$1 == n {print $2}'; }

# A4: every check v2/docs/release.md lists (between its release-checks markers) passed at <sha>: a run of that name
# concluded success there. 0.133 R13: for `ci-ok` and the v2 legs, so does the merge queue's `ci` run concluding
# success at <sha> (a queued commit lands on main as itself): a pull request enters the queue only with ci-ok green at
# its own head, which needs every v2 leg its paths select, and the queue's run checks that the combined code
# compiles. Main's own push run is often cancelled by the next merge, and runs no leg its paths do not select.
checks() {
  local sha=$1 doc=${RELEASE_DOC:-$(dirname "$0")/../../../docs/release.md} names passed n queued missing=()
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "checks <full 40-hex sha>"
  names=$(sed -n '/<!-- release-checks -->/,/<!-- \/release-checks -->/s/^- `\([^`]*\)`.*/\1/p' "$doc")
  [ -n "$names" ] || die "no checks listed in $doc"
  passed=$(gh api --paginate "repos/${GITHUB_REPOSITORY:?}/commits/$sha/check-runs?per_page=100" --jq \
    '.check_runs[] | select(.conclusion == "success") | .name' | sort -u)
  queued=$(gh api "repos/${GITHUB_REPOSITORY:?}/actions/runs?head_sha=$sha&event=merge_group&per_page=100" --jq \
    '[.workflow_runs[] | select(.name == "ci" and .conclusion == "success")] | length')
  if [ "${queued:-0}" -gt 0 ]; then
    echo "checks: the merge queue's ci run passed at ${sha:0:12}, so ci-ok and the v2 legs count as passed"
    passed=$(printf '%s\n' "$passed" "$(grep -xE 'ci-ok|v2-.+' <<< "$names")" | sort -u)
  fi
  while IFS= read -r n; do
    grep -qxF -- "$n" <<< "$passed" || missing+=("$n")
  done <<< "$names"
  if [ ${#missing[@]} -gt 0 ]; then
    for n in "${missing[@]}"; do echo "refused: release.missing-check: $n has not passed at ${sha:0:12}"; done
    exit 3
  fi
  echo "checks: every listed check passed at ${sha:0:12}: $(tr '\n' ' ' <<< "$names")"
}

bundle() {
  local out=$1 sha=$2 version=$3 bins=$4 page=$5 client=$6 pkg=${7:-$6/../target/wasm-load/pkg} a t lines=() served=()
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "bundle: the sha is the full 40 hex"
  # X2: the page folder is the body files (bodies.ts) or a page build
  [ -f "$page/index.html" ] || [ -f "$page/assets/bodies/bodies.json" ] || die "bundle: no page folder at $page"
  [ -f "$client/release.json" ] && [ -f "$client/pin.mjs" ] || die "bundle: no client pin (release.json, pin.mjs) at $client"
  rm -rf "$out"
  mkdir -p "$out/artifacts" "$out/bin"
  install -m 755 "$bins/worldd" "$out/artifacts/worldd"
  install -m 755 "$bins/gatewayd" "$out/artifacts/gatewayd"
  install -m 755 "$bins/directoryd" "$out/artifacts/directoryd"
  # The origin's files as the install puts them (install.sh origin), and the two services' unit files.
  bash "$(dirname "$0")/../install.sh" origin "$out/origin"
  COPYFILE_DISABLE=1 tar -C "$out/origin" -cf "$out/artifacts/origin.tar" .
  mkdir -p "$out/units"
  cp "$(dirname "$0")/../units/souls-directory.service" "$(dirname "$0")/../units/souls-origin.service" \
    "$(dirname "$0")/../units/souls-watch-look.service" "$(dirname "$0")/../units/souls-mcp.service" \
    "$(dirname "$0")/../units/souls-host.service" "$(dirname "$0")/../units/souls-usage.service" \
    "$(dirname "$0")/../units/souls-usage.timer" "$out/units/"
  COPYFILE_DISABLE=1 tar -C "$out/units" -cf "$out/artifacts/units.tar" .
  bash "$(dirname "$0")/../install.sh" watch "$out/watch"
  COPYFILE_DISABLE=1 tar -C "$out/watch" -cf "$out/artifacts/watch.tar" .
  mkdir -p "$out/proxy"
  for t in "${FRONT_DOOR_FILES[@]}"; do cp "$(dirname "$0")/../proxy/$t" "$out/proxy/$t"; done
  COPYFILE_DISABLE=1 tar -C "$out/proxy" -cf "$out/artifacts/proxy.tar" .
  rm -rf "$out/origin" "$out/units" "$out/watch" "$out/mcp" "$out/proxy"
  COPYFILE_DISABLE=1 tar -C "$page" -cf "$out/artifacts/page.tar" .
  # The served client (R17): the `soul` release the pin names (K36b #6094, $client/release.json), fetched and checked
  # by its hash, not built from this tree; its files by name, version, length and hash, as soul-client.json gives them.
  # Beside them, the pin's copy (release.json) naming this release: /v1/config's window and `world` (#6398).
  node "$client/pin.mjs" served --out "$out/served" --release "$version" > /dev/null || die "bundle: the pinned client (node $client/pin.mjs check)"
  local stamp
  stamp=$(node -p "require('$out/served/soul-client.json').version")
  COPYFILE_DISABLE=1 tar -C "$out/served" -cf "$out/artifacts/client.tar" .
  # The chat-app connector (#7361): that same served client, unpacked (install.sh mcp).
  bash "$(dirname "$0")/../install.sh" mcp "$out/mcp" "$pkg" "$version" "$out/served"
  COPYFILE_DISABLE=1 tar -C "$out/mcp" -cf "$out/artifacts/mcp.tar" .
  rm -rf "$out/mcp"
  for t in "$out"/served/*; do
    case ${t##*/} in soul-client.json | release.json) continue ;; esac
    served+=("$(printf '{"served":"%s","version":"%s","hash":"%s","bytes":%s}' "${t##*/}" "$stamp" "$(hash "$t")" "$(wc -c < "$t" | tr -d ' ')")")
  done
  rm -rf "$out/served"
  for t in "${TOOLS[@]}"; do install -m 755 "$bins/$t" "$out/bin/$t"; done
  install -m 755 "$0" "$out/release.sh"
  bash "$(dirname "$0")/../install.sh" ops "$out/ops"
  # `appearance binding`'s tool (#6798) beside the placement scripts, so stage and placement carry it with them.
  bash "$(dirname "$0")/../install.sh" appearance "$out/ops/appearance"
  mkdir -p "$out/reseed"
  for t in "${RESEED[@]}"; do install -m 755 "$(dirname "$0")/../cutover/$t" "$out/reseed/$t"; done
  cp -R "$(dirname "$0")/../../../../content/kinds" "$out/reseed/kinds"
  # Eden's stock and the libraries it draws (#4837), as a world folder keeps them: reseed-eden.sh seeds with them.
  mkdir -p "$out/reseed/stock/library"
  cp "$(dirname "$0")/../../../../content/worlds/eden/stock.json" "$out/reseed/stock/stock.json"
  cp "$(dirname "$0")/../../../../content/library/"*.json "$out/reseed/stock/library/"
  # The repository's own templates (E105, #5419): each worlds/templates/<name>/ holding a facts.json, with its entry
  # point, which `placement` seeds with the whole kind library (reseed/kinds) and publishes into the catalogue.
  mkdir -p "$out/templates"
  for t in "$(dirname "$0")"/../../../../worlds/templates/*/facts.json; do
    [ -f "$t" ] || continue
    mkdir -p "$out/templates/$(basename "$(dirname "$t")")"
    cp "$(dirname "$t")"/{facts,entry}.json "$out/templates/$(basename "$(dirname "$t")")/"
  done
  for a in "${ARTIFACTS[@]}"; do
    lines+=("$(printf '{"name":"%s","hash":"%s","bytes":%s}' "$a" "$(hash "$out/artifacts/$a")" "$(wc -c < "$out/artifacts/$a" | tr -d ' ')")")
  done
  # one artifact per line, as `entries` reads it
  {
    printf '{"commit":"%s","version":"%s","artifacts":[\n' "$sha" "$version"
    printf '%s\n' "${lines[@]}" | sed '$!s/$/,/'
    printf '],"served":[\n'
    printf '%s\n' "${served[@]}" | sed '$!s/$/,/'
    printf ']}\n'
  } > "$out/manifest.json"
  echo "bundle: ${#ARTIFACTS[@]} artifacts at ${sha:0:12}"
  entries "$out/manifest.json" | awk '{printf "  %-11s %s  %s bytes\n", $1, $2, $3}'
}

verify() {
  local rel=$DATA/releases/$1 name h n got bad=0
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $1"
  printf '| artifact | manifest hash | staged file | its hash | equal |\n|---|---|---|---|---|\n'
  while read -r name h n; do
    got=missing
    [ -f "$WORLDS_ROOT/builds/$h/$name" ] && got=$(hash "$WORLDS_ROOT/builds/$h/$name")
    printf '| %s | %s | builds/%s…/%s | %s | %s |\n' "$name" "$h" "${h:0:16}" "$name" "$got" "$([ "$got" = "$h" ] && echo yes || echo NO)"
    [ "$got" = "$h" ] || bad=1
  done < <(entries "$rel/manifest.json")
  [ "$bad" = 0 ] || refuse "release.staged-mismatch: a staged file is not what the manifest names"
}

stage() {
  local from=$1 sha name h n d rel
  [ -f "$from/manifest.json" ] || die "stage: $from is not a bundle"
  sha=$(field "$from/manifest.json" commit)
  [ "$(entries "$from/manifest.json" | wc -l | tr -d ' ')" = "${#ARTIFACTS[@]}" ] || refuse "release.manifest: not ${#ARTIFACTS[@]} artifacts"
  # Nothing is written unless every artifact's bytes are the manifest's.
  while read -r name h n; do
    [ "$(hash "$from/artifacts/$name")" = "$h" ] || refuse "release.hash-mismatch: $name is not $h"
  done < <(entries "$from/manifest.json")
  # A binary built against a newer system library than this machine's will not start: find out before any pin moves.
  "$from/artifacts/worldd" schemas > /dev/null 2>&1 || refuse "release.will-not-start: worldd schemas fails on this machine"
  while read -r name h n; do
    d=$WORLDS_ROOT/builds/$h
    if [ -f "$d/$name" ] && [ "$(hash "$d/$name")" = "$h" ]; then
      echo "stage: $name already at builds/${h:0:16}…"
      continue
    fi
    mkdir -p "$d"
    install -m 755 "$from/artifacts/$name" "$d/.$name.new"
    mv "$d/.$name.new" "$d/$name"
    echo "stage: $name to builds/${h:0:16}…"
  done < <(entries "$from/manifest.json")
  rel=$DATA/releases/$sha
  mkdir -p "$rel/bin" "$rel/moved"
  install -m 644 "$from/manifest.json" "$rel/manifest.json"
  install -m 755 "$from/release.sh" "$rel/release.sh"
  for n in "${TOOLS[@]}"; do install -m 755 "$from/bin/$n" "$rel/bin/$n"; done
  rm -rf "$rel/reseed" "$rel/ops" "$rel/templates"
  cp -R "$from/reseed" "$rel/reseed"
  cp -R "$from/ops" "$rel/ops"
  if [ -d "$from/templates" ]; then cp -R "$from/templates" "$rel/templates"; fi
  verify "$sha"
}

every_world() { find "$WORLDS_ROOT/worlds" -mindepth 1 -maxdepth 1 -type d 2> /dev/null | sed 's|.*/||' | sort; }
# A world whose worldd unit is disabled was stopped on purpose, its data kept (29 Nov: five test worlds, Gene's
# choice). So is a world being archived or archived (#7498): the archive's fence, $ETC/placement-data/archived/<world>,
# is set before its units stop, and both units test it before they start (worldd@.service, souls-gateway@.service), so
# a deploy's restart could only fail (0.163). A release leaves either stopped: it is not deployed (which restarts), its
# gateway is not upgraded, and it is not a world the release must move or announce.
archiving() { [ -e "$ETC/placement-data/archived/$1" ]; }
stopped() { archiving "$1" || [ "$(systemctl is-enabled "worldd@$1.service" 2> /dev/null)" = disabled ]; }
# What the move does with a world `stopped` holds for, in words: a fenced world may still run (the fence is set before its
# units stop), so it is left as it is, never said to be stopped.
why_stopped() {
  if archiving "$1"; then echo "left as it is: its archive fence is set (archived, or being archived), so it would not start again"
  else echo "stays stopped: worldd@$1 is disabled"; fi
}
worlds() {
  local w
  for w in $(every_world); do stopped "$w" || echo "$w"; done
}
# #7677: the launch guard reads the directory row too (supervisor `archive_guard`): an archive asked for marks the row
# before the host's archive runs, and one that then fails (#7582) leaves the world serving with no fence, which no
# restart on any build brings back (0.166). The move asks its own release's deploy for the guard's verdict
# (`deploy archived`, RELEASE_DEPLOY, set by the move) and leaves such a world as it is, recorded in `left/<world>`.
ARCHIVED_ROW_LEFT="left as it is: its directory row is archived or being archived, so it would not start again"
archived_row() {
  [ -n "${RELEASE_DEPLOY:-}" ] || return 1
  case $(SOULS_ARCHIVE_FENCES="$ETC/placement-data/archived" "$RELEASE_DEPLOY" archived "$1" 2> /dev/null) in archived*) return 0 ;; esac
  return 1
}
# A world that does not serve before the move (#7527) is dead on any build: 0.164's move deployed one, the canary watch
# saw it end while starting, pinned it back, and the old build did not serve either (`canary.not-serving`), so one dead
# world held every release. The move asks each world's socket first, as the canary watch does (supervisor deploy.rs
# `served_socket`: a placed world's under <root>/../run/, else its folder's own), for RELEASE_SERVING_S seconds; a world
# that never answers is left as it is (not deployed, its gateway not upgraded), named, and recorded in the release's
# `left/<world>` for the mailbox check and news. A world that served before and fails after still stops the release.
# RELEASE_PROBE_SERVING=0 skips the probe (a machine with no world programs, as the release tests' stand-ins).
NOT_SERVING="left as it is: not serving before the move (no answer on its socket), so a deploy could not prove the build"
served_socket() {
  if [ -d "$WORLDS_ROOT/../run" ]; then echo "$WORLDS_ROOT/../run/$1.sock"; else echo "$WORLDS_ROOT/worlds/$1/gateway.sock"; fi
}
# The socket is asked by its name from its folder: a world's path can be longer than a socket address allows.
SERVING_PROBE='const net = require("net"), path = require("path"), [sock, within] = process.argv.slice(1), end = Date.now() + Number(within) * 1000;
try { process.chdir(path.dirname(sock)); } catch { process.exit(1); }
const once = () => { const s = net.connect(path.basename(sock)); s.once("connect", () => { s.destroy(); process.exit(0); });
  s.once("error", () => { if (Date.now() >= end) process.exit(1); setTimeout(once, 250); }); };
once();'
# #7717: a world that serves and then dies, again and again (0.167: one killed by its memory cap about every 105 s since
# 6 Dec), answers a probe in one window and not in the next, so one run left it and the rerun deployed it. The
# supervisor's restart record (`health/<world>.log`, one `<ms> exit <what>` per failure, a planned stop is `stop`) says
# what one probe cannot: a world with RELEASE_LOOP_EXITS failed exits in the last RELEASE_LOOP_MIN minutes is left as it
# is, like a world not serving. `looping` prints its count and window.
LOOP_PROBE='const fs = require("fs"), [file, min, most] = process.argv.slice(1), since = Date.now() - Number(min) * 60000;
let text = ""; try { text = fs.readFileSync(file, "utf8"); } catch { process.exit(1); }
const n = text.split("\n").filter((l) => { const [t, what] = l.split(" "); return what === "exit" && Number(t) >= since; }).length;
if (n < Number(most)) process.exit(1);
console.log(`${n} failed exits in the last ${min} min`);'
looping() { node -e "$LOOP_PROBE" "$WORLDS_ROOT/health/$1.log" "${RELEASE_LOOP_MIN:-10}" "${RELEASE_LOOP_EXITS:-3}"; }
# A world asleep (O2, #6586): its unit inactive with last exit 75, as sleep-rollout.sh's `state` reads it. Its socket is
# closed, so it is not asked whether it serves: every world but the canary is deployed with `--leave-asleep`, which
# pins a sleeper and gives it its entries and starts nothing (`MovedAsleep`); its next wake runs the new build. The
# canary is restarted and watched asleep or not: a release must have seen the new build serve once.
asleep() {
  ! systemctl is-active --quiet "worldd@$1.service" 2> /dev/null \
    && [ "$(systemctl show -p ExecMainStatus --value "worldd@$1.service" 2> /dev/null)" = 75 ]
}
serving() {
  [ "${RELEASE_PROBE_SERVING:-1}" != 0 ] || return 0
  node -e "$SERVING_PROBE" "$(served_socket "$1")" "${RELEASE_SERVING_S:-10}"
}
# The directory's store for deploy's pins: the one worldd@'s launcher reads (#1960 B6). The install's drop-in gives
# worldd@ the secrets file after the unit's directory.env, so its store settings (only those) come from there and win,
# as systemd reads them (0.133 ST2: the store is set in secrets.env only).
directory_env() {
  local k v
  if [ -f "$ETC/directory.env" ]; then
    set -a
    # shellcheck disable=SC1091
    . "$ETC/directory.env"
    set +a
  fi
  if [ -r "$ETC/secrets.env" ]; then
    while IFS='=' read -r k v; do
      k=${k#export }
      case $k in
        DIRECTORY_STORE_* | AWS_ACCESS_KEY_ID | AWS_SECRET_ACCESS_KEY | AWS_DEFAULT_REGION)
          v=${v%\"} v=${v#\"} v=${v%\'} v=${v#\'}
          export "$k=$v"
          ;;
      esac
    done < "$ETC/secrets.env"
  fi
}

# The body catalogue (souls/bodies/1) a release's page carries (bodies.ts) is the one every world admits: a Soul's
# `wear` is refused by a world without it, and a page whose binding names none draws every body as a default person.
# ADMITS <old> <new>: exits 0 when <new> is a catalogue that admits every body <old> does (or <old> is none).
ADMITS='const fs = require("fs"), cat = (f) => { try { const c = JSON.parse(fs.readFileSync(f, "utf8")); return c && c.format === "souls/bodies/1" && Array.isArray(c.bodies) ? new Set(c.bodies.map((b) => b && b.hash)) : null; } catch { return null; } };
const [o, n] = process.argv.slice(1).map(cat); process.exit(n && (!o || [...o].every((h) => n.has(h))) ? 0 : 1);'
# BIND <binding> <dir>: bodiesDir <dir> on each world of the binding that names no catalogue (bodiesDir or v2Bodies).
BIND='const fs = require("fs"), [file, dir] = process.argv.slice(1), b = JSON.parse(fs.readFileSync(file, "utf8"));
const list = Array.isArray(b.worlds) ? b.worlds : [b], set = list.filter((w) => w && typeof w === "object" && !w.bodiesDir && !w.v2Bodies);
for (const w of set) w.bodiesDir = dir;
if (set.length) { const st = fs.statSync(file), tmp = `${file}.bodies.new`; fs.writeFileSync(tmp, JSON.stringify(b, null, 2) + "\n", { mode: st.mode & 0o777 });
  if (process.getuid() === 0) fs.chownSync(tmp, st.uid, st.gid); fs.renameSync(tmp, file); }
console.log(`bodies: the binding serves ${dir} for ${set.length ? set.map((w) => w.canonicalSlug).join(", ") : "no other world"}; ${list.length - set.length} already named a catalogue`);'

bodies_worlds() {
  local tarball=$1 tmp new f w
  shift
  # shellcheck disable=SC2046 # a world's name is one word
  if [ $# -eq 0 ]; then set -- $(worlds); fi
  tmp=$(mktemp -d)
  tar -xf "$tarball" -C "$tmp" ./assets/bodies/bodies.json 2> /dev/null || tar -xf "$tarball" -C "$tmp" assets/bodies/bodies.json 2> /dev/null || true
  new=$tmp/assets/bodies/bodies.json
  if ! node -e "$ADMITS" "$new" "$new"; then
    rm -rf "$tmp"
    echo "bodies: this release's page carries no body catalogue; every world keeps its own"
    return 0
  fi
  for w in "$@"; do
    f=$WORLDS_ROOT/worlds/$w
    if grep -q '"fork" *: *true' "$f/world.json" 2> /dev/null; then
      echo "bodies: $w keeps its own catalogue (a fork's boot pins it)"
    elif [ -f "$f/bodies.json" ] && cmp -s "$new" "$f/bodies.json"; then
      echo "bodies: $w has this release's catalogue"
    elif [ -f "$f/bodies.json" ] && ! node -e "$ADMITS" "$f/bodies.json" "$new"; then
      echo "bodies: $w keeps its own catalogue (this release's does not admit every body it does)"
    else
      install -m 644 "$new" "$f/.bodies.json.new"
      if [ "$(id -u)" = 0 ]; then chown --reference="$f/world.json" "$f/.bodies.json.new"; fi
      mv "$f/.bodies.json.new" "$f/bodies.json"
      echo "bodies: $w gets this release's catalogue (read when its deploy restarts it)"
    fi
  done
  rm -rf "$tmp"
}

# One world's `worldd entries <plan|stage>`, by this release's worldd on this release's kinds; its status (3: refused).
# A stage writes <world>/entries.next only; the world's deploy swaps it in (or a stage that finds nothing removes it).
entries_world() {
  local act=$1 rel=$2 w=$3 f=$WORLDS_ROOT/worlds/$3 bin out s=0
  bin=$WORLDS_ROOT/builds/$(artifact "$rel/manifest.json" worldd)/worldd
  if [ ! -d "$f/entries" ] || [ ! -d "$rel/reseed/kinds" ]; then
    [ "$act" != stage ] || rm -rf "$f/entries.next"
    if [ ! -d "$f/entries" ]; then echo "entries: $w: kept: no entries"; else echo "entries: $w: kept: this release carries no kinds (staged by an older release-v2)"; fi
    return 0
  fi
  out=$("$bin" entries "$act" --dir "$f" --kinds "$rel/reseed/kinds" 2>&1) || s=$?
  # the build's own lines (its rides, punts, stand points and header) are the world's start's to print, not this
  grep -E '^(entries|kept|refused|worldd entries)' <<< "$out" || true
  [ "$s" = 0 ] || [ "$s" = 3 ] || echo "entries: $w: not upgraded: worldd entries $act exited $s"
  return "$s"
}

# entries plan|stage <sha> [<world>...]: entries_world for each world; a refused or failed world never stops the rest.
library() {
  local act=${1:-} sha=${2:-} rel w
  { [ "$act" = plan ] || [ "$act" = stage ]; } && [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "entries plan|stage <sha> [<world>...]"
  rel=$DATA/releases/$sha
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $sha"
  shift 2
  # shellcheck disable=SC2046 # a world's name is one word
  if [ $# -eq 0 ]; then set -- $(worlds); fi
  for w in "$@"; do entries_world "$act" "$rel" "$w" || true; done
}

bodies_binding() {
  local file=${SOULS_CUTOVER_BINDING:-$ETC/cutover-binding.json} dir=$LIB/web/assets/bodies
  if [ ! -f "$file" ]; then
    echo "bodies: no cutover binding at $file"
  elif [ ! -f "$dir/bodies.json" ]; then
    echo "bodies: no catalogue at $dir; the binding is unchanged"
  else
    node -e "$BIND" "$file" "$dir" || echo "bodies: the binding at $file could not be read; it is unchanged"
  fi
}

# #6530: the stream CDN every world's page reads its live stream from (apps/web stream-cdn.ts accepts only this one).
STREAM_CDN=https://stream.soul.game
# STREAM_DEFAULT <binding> <origin>: the binding's top-level streamOriginDefault set to <origin> when it has none (a
# `false` there is the owner's off and stays); the file replaced whole, keeping its mode and owner.
STREAM_DEFAULT='const fs = require("fs"), [file, origin] = process.argv.slice(1), b = JSON.parse(fs.readFileSync(file, "utf8"));
if (!b || typeof b !== "object" || Array.isArray(b)) throw Error("not a binding");
if (b.streamOriginDefault === false) { console.log("stream: the binding keeps every world on its own origin (streamOriginDefault false: the owner switched it off)"); process.exit(0); }
if (b.streamOriginDefault !== undefined) { console.log(`stream: every world already reads its stream from ${b.streamOriginDefault}`); process.exit(0); }
b.streamOriginDefault = origin;
const st = fs.statSync(file), tmp = `${file}.stream.new`; fs.writeFileSync(tmp, JSON.stringify(b, null, 2) + "\n", { mode: st.mode & 0o777 });
if (process.getuid() === 0) fs.chownSync(tmp, st.uid, st.gid); fs.renameSync(tmp, file);
console.log(`stream: every world now reads its stream from ${origin}, but one switched off by name`);'

stream_binding() {
  local file=${SOULS_CUTOVER_BINDING:-$ETC/cutover-binding.json}
  if [ ! -f "$file" ]; then
    echo "stream: no cutover binding at $file"
  else
    node -e "$STREAM_DEFAULT" "$file" "$STREAM_CDN" || echo "stream: the binding at $file could not be read; it is unchanged"
  fi
}

# The tool in its folder (install.sh appearance: the repository's layout, run by Node's type stripping).
APPEARANCE_TOOL=tools/world-launcher/canonical-appearance.mjs
appearance_binding() {
  local sha=${1:-} rel file=${SOULS_CUTOVER_BINDING:-$ETC/cutover-binding.json}
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "appearance binding <sha>"
  rel=$DATA/releases/$sha
  if [ ! -f "$file" ]; then
    echo "appearance: no cutover binding at $file"
  elif [ ! -f "$rel/ops/appearance/$APPEARANCE_TOOL" ]; then
    echo "appearance: release ${sha:0:12} carries no $APPEARANCE_TOOL; the binding is unchanged"
  else
    node "$rel/ops/appearance/$APPEARANCE_TOOL" bind --binding "$file" --worlds "$WORLDS_ROOT/worlds" --out "$DATA/appearance" \
      || echo "appearance: the binding at $file could not be read; it is unchanged"
  fi
}

# The owner's messages (R13): every world's gateway reads them from the directory with the install's mailbox key
# (gatewayd --mailbox <directory> --mailbox-key <key>; directoryd --mailbox-key <key>). Without them a message sent
# from a Soul's card is refused `no-mailbox`. MAILBOX_CFG <etc> plan|apply [<uid> <gid>]: the key made once (0600, the
# services' user), `--mailbox-key` added to directory.args and both flags to each gateway-<world>.env, when missing;
# a flag already there is left as it is. One line per change (`would …` in a plan), then `changed:` and what changed:
# `directory` and the worlds whose gateway file changed. Nothing when there is no directory.args (no directory here).
MAILBOX_CFG='const fs = require("fs"), crypto = require("crypto"), path = require("path");
const [etc, mode, uid, gid] = process.argv.slice(1), apply = mode === "apply", key = path.join(etc, "mailbox.key"), changed = [];
const say = (what) => console.log(`mailbox: ${apply ? "" : "would "}${what}`);
const args = path.join(etc, "directory.args");
if (!fs.existsSync(args)) { console.log(`mailbox: no directory here (${args}); nothing to set`); console.log("changed:"); process.exit(0); }
const words = (v) => v.replace(/^(["\x27])(.*)\1$/, "$2").split(/\s+/).filter(Boolean);
const flag = (v, f) => { const w = words(v), i = w.indexOf(f); return i < 0 ? null : (w[i + 1] ?? ""); };
const add = (v, more) => { const q = /^(["\x27]).*\1$/.test(v) ? v[0] : ""; const inner = q ? v.slice(1, -1) : v; return q + (inner.trimEnd() + " " + more).trim() + q; };
// edit <file> <NAME> <fn(value) -> new value | null>: the line NAME=…, rewritten in place (same mode and owner)
const edit = (file, name, fn) => {
  const text = fs.readFileSync(file, "utf8"), re = new RegExp(`^(\\s*(?:export\\s+)?${name}=)(.*)$`, "m"), m = text.match(re);
  if (!m) { console.log(`mailbox: ${file} has no ${name} line; left as it is`); return false; }
  const next = fn(m[2]);
  if (next === null) return false;
  if (apply) {
    const st = fs.statSync(file), tmp = `${file}.mailbox.new`;
    fs.writeFileSync(tmp, text.replace(re, (_, k) => k + next), { mode: st.mode & 0o777 });
    if (process.getuid() === 0) fs.chownSync(tmp, st.uid, st.gid);
    fs.renameSync(tmp, file);
  }
  return true;
};
if (!fs.existsSync(key)) {
  say(`make ${key} (a new key, 0600)`);
  if (apply) {
    fs.writeFileSync(key, crypto.randomBytes(32).toString("hex"), { mode: 0o600, flag: "wx" });
    if (process.getuid() === 0 && uid) fs.chownSync(key, Number(uid), Number(gid));
  }
  changed.push("key");
}
const listen = flag(fs.readFileSync(args, "utf8").match(/^\s*(?:export\s+)?DIRECTORYD_ARGS=(.*)$/m)?.[1] ?? "", "--listen") || "127.0.0.1:7310";
if (edit(args, "DIRECTORYD_ARGS", (v) => flag(v, "--mailbox-key") !== null ? null : add(v, `--mailbox-key ${key}`))) {
  say(`add --mailbox-key ${key} to ${args}`); changed.push("directory");
}
for (const f of fs.readdirSync(etc).filter((f) => /^gateway-.+\.env$/.test(f)).sort()) {
  const file = path.join(etc, f), world = f.slice(8, -4);
  let more = "";
  if (edit(file, "GATEWAYD_ARGS", (v) => {
    more = [flag(v, "--mailbox") === null ? `--mailbox ${listen}` : "", flag(v, "--mailbox-key") === null ? `--mailbox-key ${key}` : ""].filter(Boolean).join(" ");
    return more ? add(v, more) : null;
  })) { say(`add ${more} to ${file}`); changed.push(world); }
}
if (!changed.length) console.log("mailbox: the key, the directory and every gateway already have it");
console.log(`changed: ${changed.join(" ")}`);'
# MAILBOX_PROBE <etc>: through each world's gateway (its gateway-<world>.env: --listen, --view-key), as an owner's page
# sends: a view token for a grant no Soul holds (minted with the install's view key, two minutes), then `put` one
# message for it. `accepted` is the directory's id for it: the gateway has its mailbox and the directory took its key.
# Nothing reads the message (no client signs in for that grant, no page holds it) and it expires unread. Exits 1
# unless every gateway accepted. MAILBOX_PROBE <etc> [<world> ...]: the worlds named after <etc> were stopped on purpose
# (worldd disabled): their gateways are not asked, as the move leaves them stopped.
MAILBOX_PROBE='const fs = require("fs"), crypto = require("crypto"), path = require("path");
const etc = process.argv[1], off = new Map(process.argv.slice(2).flatMap((w, i, a) => (i % 2 ? [] : [[w, a[i + 1]]]))), GRANT = `soul-${"f".repeat(32)}-0`;
const files = fs.readdirSync(etc).filter((f) => /^gateway-.+\.env$/.test(f)).sort();
const flag = (v, f) => { const w = v.replace(/^(["\x27])(.*)\1$/, "$2").split(/\s+/), i = w.indexOf(f); return i < 0 ? null : w[i + 1]; };
const cborText = (s) => { const b = Buffer.from(s); const h = b.length < 24 ? [0x60 + b.length] : b.length < 256 ? [0x78, b.length] : [0x79, b.length >> 8, b.length & 255]; return Buffer.concat([Buffer.from(h), b]); };
const probe = (world, listen, viewKey) => new Promise((done) => {
  const expires = Math.floor(Date.now() / 1000) + 120, body = `view.${expires}.${GRANT}`;
  const token = `${body}.${crypto.createHmac("sha256", Buffer.from(fs.readFileSync(viewKey, "utf8").trim(), "hex")).update(body).digest("hex")}`;
  const ws = new WebSocket(`ws://${listen}/v2/ws`); ws.binaryType = "arraybuffer";
  let step = 0, over = false;
  const end = (what) => { if (over) return; over = true; clearTimeout(t); try { ws.close(); } catch {} done(what); };
  const t = setTimeout(() => end("no-answer"), 10_000);
  ws.onopen = () => ws.send(Buffer.from([0xa2, 0x01, 0x02, 0x02, 0x40]));
  ws.onerror = () => end("not-reachable");
  ws.onmessage = (ev) => {
    if (typeof ev.data === "string") {
      if (!ev.data.startsWith("{\"sent\"")) return;
      const s = JSON.parse(ev.data).sent ?? {};
      return end(s.id ? `accepted ${s.id}` : `refused ${s.refused}`);
    }
    const text = Buffer.from(ev.data).toString("latin1");
    if (step === 0) { step = 1; return ws.send(Buffer.concat([Buffer.from([0xa1, 0x01]), cborText(token)])); }
    if (step === 1 && text.includes("view.started")) { step = 2; return ws.send(`put ${GRANT}\nrelease check: a message for no Soul; it expires unread`); }
    if (step === 1 && text.includes("refused")) return end("refused view-token");
  };
});
(async () => {
  let bad = 0, asked = 0;
  if (!files.length) console.log("mailbox: no gateway here to check");
  for (const f of files) {
    const world = f.slice(8, -4), v = fs.readFileSync(path.join(etc, f), "utf8").match(/^\s*(?:export\s+)?GATEWAYD_ARGS=(.*)$/m)?.[1] ?? "";
    if (off.has(world)) { console.log(`mailbox: ${world}: not asked, ${off.get(world)}`); continue; }
    asked++;
    const listen = flag(v, "--listen"), viewKey = flag(v, "--view-key");
    const got = !listen ? "refused no-listen" : !viewKey ? "refused no-view-key" : await probe(world, listen, viewKey);
    if (!got.startsWith("accepted")) bad++;
    console.log(`mailbox: ${world}: an owner send ${got.startsWith("accepted") ? `is ${got}` : `was not accepted (${got})`}`);
  }
  // #6586: gateways here and none asked is no check at all
  if (files.length && !asked) { console.log("mailbox: no gateway was asked: every world here was set aside"); bad++; }
  process.exit(bad ? 1 : 0);
})();'

# mailbox plan|apply|check: MAILBOX_CFG's plan or change (apply prints `changed:` last), or MAILBOX_PROBE's check.
mailbox() {
  local u='' g=''
  case ${1:-} in
    plan) node -e "$MAILBOX_CFG" "$ETC" plan ;;
    apply)
      if id "${RELEASE_ACCOUNT:-souls}" > /dev/null 2>&1; then
        u=$(id -u "${RELEASE_ACCOUNT:-souls}") g=$(id -g "${RELEASE_ACCOUNT:-souls}")
      fi
      node -e "$MAILBOX_CFG" "$ETC" apply "$u" "$g"
      ;;
    check)
      local f w off=()
      for f in "$ETC"/gateway-*.env; do
        [ -e "$f" ] || continue
        w=${f##*/gateway-}
        w=${w%.env}
        if archiving "$w"; then off+=("$w" "its archive fence is set (archived, or being archived)")
        elif [ -n "${LEFT:-}" ] && [ -f "$LEFT/$w" ]; then off+=("$w" "$(cat "$LEFT/$w")")
        elif stopped "$w"; then off+=("$w" "stopped on purpose (worldd@$w is disabled)")
        elif asleep "$w" && [ "$w" != "${RELEASE_CANARY:-}" ]; then off+=("$w" "asleep (#6586): the release asks an awake world"); fi
      done
      node -e "$MAILBOX_PROBE" "$ETC" ${off[@]+"${off[@]}"}
      ;;
    *) die "mailbox plan|apply|check" ;;
  esac
}

# Words kept for an away Soul (#6535): a world's gateway keeps the words said to a Soul whose owner's agent is closed
# (gatewayd --inbox-dir <dir>; 0600 files in a 0700 folder it makes) until that agent reads them. INBOX_CFG <etc>
# plan|apply: `--inbox-dir <the folder of its --tokens>/inbox` added at the end of each gateway-<world>.env that has no
# --inbox-dir (place-world.sh writes it last, so a placed world's file then reads as one it places); a file that has
# one is left as it is. One line per change (`would …` in a plan), then `changed:` and the worlds whose file changed.
INBOX_CFG='const fs = require("fs"), path = require("path");
const [etc, mode] = process.argv.slice(1), apply = mode === "apply", changed = [];
const flag = (v, f) => { const w = v.replace(/^(["\x27])(.*)\1$/, "$2").split(/\s+/).filter(Boolean), i = w.indexOf(f); return i < 0 ? null : (w[i + 1] ?? ""); };
const add = (v, more) => { const q = /^(["\x27]).*\1$/.test(v) ? v[0] : ""; const inner = q ? v.slice(1, -1) : v; return q + (inner.trimEnd() + " " + more).trim() + q; };
const files = fs.existsSync(etc) ? fs.readdirSync(etc).filter((f) => /^gateway-.+\.env$/.test(f)).sort() : [];
for (const f of files) {
  const file = path.join(etc, f), world = f.slice(8, -4), text = fs.readFileSync(file, "utf8");
  const re = /^(\s*(?:export\s+)?GATEWAYD_ARGS=)(.*)$/m, m = text.match(re);
  if (!m) { console.log(`inbox: ${file} has no GATEWAYD_ARGS line; left as it is`); continue; }
  if (flag(m[2], "--inbox-dir") !== null) continue;
  const tokens = flag(m[2], "--tokens");
  if (!tokens) { console.log(`inbox: ${file} has no --tokens; left as it is`); continue; }
  const more = `--inbox-dir ${path.join(path.dirname(tokens), "inbox")}`;
  console.log(`inbox: ${apply ? "" : "would "}add ${more} to ${file}`);
  if (apply) {
    const st = fs.statSync(file), tmp = `${file}.inbox.new`;
    fs.writeFileSync(tmp, text.replace(re, (_, k) => k + add(m[2], more)), { mode: st.mode & 0o777 });
    if (process.getuid() === 0) fs.chownSync(tmp, st.uid, st.gid);
    fs.renameSync(tmp, file);
  }
  changed.push(world);
}
if (!files.length) console.log("inbox: no gateway here");
else if (!changed.length) console.log("inbox: every gateway already has --inbox-dir");
console.log(`changed: ${changed.join(" ")}`);'

# inbox plan|apply: INBOX_CFG's plan or change (apply prints `changed:` last).
inbox() {
  case ${1:-} in
    plan | apply) node -e "$INBOX_CFG" "$ETC" "$1" ;;
    *) die "inbox plan|apply" ;;
  esac
}

bodies() {
  case ${1:-} in
    worlds) shift && [ $# -ge 1 ] || die "bodies worlds <page.tar> [<world>...]"; bodies_worlds "$@" ;;
    binding) bodies_binding ;;
    *) die "bodies worlds <page.tar> [<world>...] | bodies binding" ;;
  esac
}

appearance() {
  case ${1:-} in
    binding) shift && appearance_binding "$@" ;;
    *) die "appearance binding <sha>" ;;
  esac
}

stream() {
  case ${1:-} in
    binding) stream_binding ;;
    *) die "stream binding" ;;
  esac
}

# The Eden alias (#6199): the world-authority map's `aliases.<alias>` naming Eden, which register-world --alias writes
# once and then refuses to change (`authority-conflict`). EDEN_ALIAS <map> <eden> <alias> plan|apply prints one line,
# `eden-alias: <case>: …`, and a plan changes nothing: `created` (none was there), `unchanged` (it names Eden),
# `replaced` (stale: it named Eden by its placed instance or another alias of Eden, or nothing the map holds, which the
# directory reads as world-authority-invalid). It refuses (exit 3, the map unchanged) `held` (it names another world, or
# is a world's own name or instance), `no-eden` (Eden is not in the map: register-world puts it there), `invalid` and
# `io` (the write failed; its temporary file is removed).
# The directory reads the map on each request, so nothing restarts; the file is replaced whole, keeping its mode and owner.
EDEN_ALIAS='const fs = require("fs");
const [file, eden, alias, act] = process.argv.slice(1), apply = act === "apply";
const say = (what) => console.log(`eden-alias: ${what}`);
const no = (name, why) => { say(`${name}: ${why}; the map is unchanged`); process.exit(3); };
let map;
try { map = JSON.parse(fs.readFileSync(file, "utf8")); } catch (e) { no("invalid", `${file}: ${e.message}`); }
const isMap = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
if (!isMap(map) || map.format !== "souls/world-authority/1" || !isMap(map.worlds)) no("invalid", `${file} is not souls/world-authority/1`);
if (map.aliases !== undefined && !isMap(map.aliases)) no("invalid", "its aliases are not a map");
if (!isMap(map.worlds[eden]) || !map.worlds[eden].instance) no("no-eden", `${eden} is not in the map (register-world puts it there)`);
if (!/^[a-z0-9-]{1,80}$/.test(alias) || alias === eden) no("invalid", `${alias} cannot be an alias of ${eden}`);
// The world a key names: by its own name or placed instance, or through another alias.
const named = (key) => Object.keys(map.worlds).find((n) => n === key || map.worlds[n]?.instance === key);
const world = (key) => named(key) ?? (typeof map.aliases?.[key] === "string" ? named(map.aliases[key]) : undefined);
const own = named(alias);
if (own !== undefined) no("held", own === alias ? `${alias} is the world ${own}` : `${alias} is the instance of the world ${own}`);
const was = map.aliases?.[alias], held = typeof was === "string" ? world(was) : undefined;
if (was === eden) { say(`unchanged: ${alias} -> ${eden}`); process.exit(0); }
if (held !== undefined && held !== eden) no("held", `${alias} -> ${was}, the world ${held}`);
const how = was === undefined ? "created" : "replaced";
const why = was === undefined ? "" : ` (was ${JSON.stringify(was)}: ${held === eden ? `${eden} by another key` : "nothing the map holds"})`;
if (!apply) { say(`would be ${how}: ${alias} -> ${eden}${why}`); process.exit(0); }
map.aliases = { ...(map.aliases ?? {}), [alias]: eden };
const st = fs.statSync(file), tmp = `${file}.eden-alias.new`;
try {
  fs.writeFileSync(tmp, JSON.stringify(map) + "\n", { mode: st.mode & 0o7777 });
  fs.chmodSync(tmp, st.mode & 0o7777);
  const t = fs.statSync(tmp);
  if (t.uid !== st.uid || t.gid !== st.gid) fs.chownSync(tmp, st.uid, st.gid);
  fs.renameSync(tmp, file);
} catch (e) { fs.rmSync(tmp, { force: true }); no("io", `${file}: ${e.message}`); }
say(`${how}: ${alias} -> ${eden}${why}`);'

# eden-alias plan|apply: EDEN_ALIAS on the map the directory reads (DIRECTORYD_AUTHORITY_MAP in directory.env, else
# $ETC/placement-data/authority.json), Eden the world SLUG names in $ETC/cutover.env (else eden), the alias
# RELEASE_EDEN_ALIAS (else eden-2026, the cut-over's). No map here: nothing to set.
eden_alias() {
  local act=${1:-} map eden
  case $act in plan | apply) ;; *) die "eden-alias plan|apply" ;; esac
  # `|| true`: under pipefail a missing directory.env or cutover.env would end the caller here, silently
  map=${DIRECTORYD_AUTHORITY_MAP:-$(sed -n 's/^\(export \)\{0,1\}DIRECTORYD_AUTHORITY_MAP="\{0,1\}\([^"]*\)"\{0,1\}$/\2/p' "$ETC/directory.env" 2> /dev/null | tail -1 || true)}
  map=${map:-$ETC/placement-data/authority.json}
  [ -f "$map" ] || { echo "eden-alias: no world-authority map here ($map): nothing to set"; return 0; }
  eden=$(sed -n 's/^SLUG="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$ETC/cutover.env" 2> /dev/null | tail -1 || true)
  node -e "$EDEN_ALIAS" "$map" "${eden:-eden}" "${RELEASE_EDEN_ALIAS:-eden-2026}" "$act"
}

move() {
  local sha=$1 canary=${2:-} rel=$DATA/releases/$1 worldd gw page client w order=() all kept=() leave slept
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $sha"
  worldd=$(artifact "$rel/manifest.json" worldd) gw=$(artifact "$rel/manifest.json" gatewayd)
  page=$(artifact "$rel/manifest.json" page.tar) client=$(artifact "$rel/manifest.json" client.tar)
  all=$(worlds)
  for w in $(every_world); do ! stopped "$w" || echo "move: $w $(why_stopped "$w")"; done
  [ -n "$all" ] || refuse "release.no-worlds: nothing under $WORLDS_ROOT/worlds"
  # #7527: a world not serving now is left as it is; one this release already moved is not asked again
  LEFT=$rel/left
  rm -rf "$LEFT"
  mkdir -p "$LEFT"
  local serving_now="" loop
  # the directory's store, for the archive rows below and deploy's pins
  directory_env
  RELEASE_DEPLOY=$rel/bin/deploy
  while IFS= read -r w; do
    if [ -f "$rel/moved/$w" ]; then serving_now+="$w"$'\n'
    elif archived_row "$w"; then echo "$ARCHIVED_ROW_LEFT" > "$LEFT/$w"; echo "move: $w $ARCHIVED_ROW_LEFT"
    elif loop=$(looping "$w"); then
      echo "left as it is: restarting in a loop ($loop), so a deploy could not prove the build" > "$LEFT/$w"
      echo "move: $w $(cat "$LEFT/$w")"
    elif asleep "$w"; then serving_now+="$w"$'\n'; echo "move: $w is asleep: it is moved asleep unless it is the canary"
    elif serving "$w"; then serving_now+="$w"$'\n'
    else echo "$NOT_SERVING" > "$LEFT/$w"; echo "move: $w $NOT_SERVING"; fi
  done <<< "$all"
  all=${serving_now%$'\n'}
  [ -n "$all" ] || refuse "release.no-worlds: no world serves before the move"
  # @eden: Eden's world (the cut-over's, $ETC/cutover.env), the canary of a release that reseeded it (0.133 R13)
  if [ "$canary" = @eden ]; then
    canary=$(sed -n 's/^WORLD="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' "$ETC/cutover.env" 2> /dev/null)
    [ -n "$canary" ] || refuse "release.no-such-world: no Eden world in $ETC/cutover.env"
  fi
  # with none named, the first awake world: a sleeping canary is woken to be watched
  if [ -z "$canary" ]; then
    for w in $all; do asleep "$w" || { canary=$w; break; }; done
  fi
  canary=${canary:-$(head -1 <<< "$all")}
  # the mailbox check asks the canary even asleep: it is the one world a release may wake (#6586)
  RELEASE_CANARY=$canary
  [ ! -f "$LEFT/$canary" ] || refuse "release.canary-not-serving: $canary does not serve before the move; name another canary"
  grep -qxF -- "$canary" <<< "$all" || refuse "release.no-such-world: $canary"
  order=("$canary")
  while IFS= read -r w; do [ "$w" = "$canary" ] || order+=("$w"); done <<< "$all"
  echo "move: ${sha:0:12}: worldd ${worldd:0:16}…, canary $canary, then ${#order[@]} worlds in all"
  # each world's catalogue before its deploy, which restarts it: worldd reads bodies.json at start
  bodies_worlds "$WORLDS_ROOT/builds/$page/page.tar" "${order[@]}"
  for w in "${order[@]}"; do
    if [ -f "$rel/moved/$w" ]; then
      echo "move: $w already moved by this release"
      continue
    fi
    # an archive asked for while the move ran fences the world: its deploy could only fail, so it is left (#7498)
    if archiving "$w"; then
      echo "move: $w $(why_stopped "$w") (set during the move)"
      continue
    fi
    if archived_row "$w"; then
      echo "$ARCHIVED_ROW_LEFT" > "$LEFT/$w"
      echo "move: $w $ARCHIVED_ROW_LEFT (set during the move)"
      continue
    fi
    # its entries staged just before its deploy, which rehearses the new build on them and swaps them in at its
    # restart; a refused or failed stage stages none, and the world deploys on its own entries
    entries_world stage "$rel" "$w" || true
    echo "move: deploy $w$([ "$w" = "$canary" ] && echo ' (the canary)')"
    leave=--leave-asleep
    [ "$w" != "$canary" ] || leave=
    # deploy's last line is how it ended (supervisor deploy.rs `Ended`); `MovedAsleep` is a sleeper pinned, not started
    if "$rel/bin/deploy" "$w" "$worldd" --window-s "${RELEASE_WINDOW_S:-60}" $leave | tee "$rel/deploy.out"; then
      if [ "$(tail -n 1 "$rel/deploy.out")" = MovedAsleep ]; then echo asleep > "$rel/moved/$w"; else touch "$rel/moved/$w"; fi
    else
      # never left for a later deploy to take
      rm -rf "$WORLDS_ROOT/worlds/$w/entries.next"
      # A world other than the canary whose rehearsal failed was never pinned or restarted: it keeps its build and
      # serves, and the other worlds move. Any other failure, and the canary's, stops the move here.
      if [ "$w" != "$canary" ] && grep -q '^NotDeployed { why: "rehearsal\.' <(tail -n 1 "$rel/deploy.out"); then
        echo "move: $w keeps its build: its rehearsal failed; the other worlds move"
        kept+=("$w")
        continue
      fi
      refuse "release.deploy-failed: $w (worlds after it keep their build; worlds before it keep this one)"
    fi
  done
  # Every world moved before the gateway, the page and the services do: a rerun moves those that kept their build.
  [ ${#kept[@]} -eq 0 ] || refuse "release.deploy-failed: ${kept[*]} kept their build (rehearsal failed); every other world moved"
  slept=$(for w in "${order[@]}"; do [ "$(cat "$rel/moved/$w" 2> /dev/null)" != asleep ] || echo "$w"; done)
  [ -z "$slept" ] || echo "move: $(wc -l <<< "$slept" | tr -d ' ') moved asleep (pinned, not started; each takes the build at its next wake): $(echo $slept)"
  # The owner's messages (R13): the key and the flags, when missing, before the gateways and the directory restart on
  # the release below and read them. A rerun of a release whose gateways or directory had moved restarts what changed.
  local mb changed
  mb=$(mailbox apply) || refuse "release.mailbox-config: $(tail -1 <<< "$mb")"
  grep -v '^changed:' <<< "$mb" || true
  changed=$(sed -n 's/^changed: *//p' <<< "$mb")
  # Words kept for an away Soul (#6535): --inbox-dir, when missing, read by the same restarts.
  local ib inboxed
  ib=$(inbox apply) || refuse "release.inbox-config: $(tail -1 <<< "$ib")"
  grep -v '^changed:' <<< "$ib" || true
  inboxed=$(sed -n 's/^changed: *//p' <<< "$ib")
  # The Eden alias (#6199): set or repaired on every move; one held by another world stays and the move goes on.
  eden_alias apply || echo "move: the Eden alias stays as it is (above)"
  if [ -f "$rel/moved/gateway" ]; then
    echo "move: the gateway already moved by this release"
    for w in $changed; do
      case $w in key | directory) ;; *) stopped "$w" || { echo "move: souls-gateway@$w restarts for its mailbox"; systemctl restart "souls-gateway@$w" || true; } ;; esac
    done
    for w in $inboxed; do
      case " $changed " in *" $w "*) continue ;; esac
      stopped "$w" || { echo "move: souls-gateway@$w restarts for its kept inbox"; systemctl restart "souls-gateway@$w" || true; }
    done
  else
    echo "move: gateway-upgrade to ${gw:0:16}…"
    install -m 755 "$rel/bin/assets-check" "$LIB/.assets-check.new" && mv "$LIB/.assets-check.new" "$LIB/assets-check"
    # a world fenced during the move keeps its gateway: the fence refuses its start too (#7498)
    local up=()
    for w in "${order[@]}"; do archiving "$w" || [ -f "$LEFT/$w" ] || up+=("$w"); done
    "$rel/bin/gateway-upgrade" "$WORLDS_ROOT/builds/$gw/gatewayd" ${up[@]+"${up[@]}"} --lib "$LIB" || refuse "release.gateway-failed"
    touch "$rel/moved/gateway"
  fi
  if [ -f "$rel/moved/page" ]; then
    echo "move: the page already moved by this release"
  else
    rm -rf "$LIB/.web.new" "$LIB/.web.old"
    mkdir -p "$LIB/.web.new"
    tar -xf "$WORLDS_ROOT/builds/$page/page.tar" -C "$LIB/.web.new"
    if [ -d "$LIB/web" ]; then mv "$LIB/web" "$LIB/.web.old"; fi
    mv "$LIB/.web.new" "$LIB/web"
    rm -rf "$LIB/.web.old"
    touch "$rel/moved/page"
    echo "move: the page is ${page:0:16}… ($LIB/web)"
  fi
  bodies_binding
  stream_binding
  if [ -f "$rel/moved/client" ]; then
    echo "move: the served client already moved by this release"
  else
    rm -rf "$LIB/.client.new" "$LIB/.client.old"
    mkdir -p "$LIB/.client.new"
    tar -xf "$WORLDS_ROOT/builds/$client/client.tar" -C "$LIB/.client.new"
    if [ -d "$LIB/client" ]; then mv "$LIB/client" "$LIB/.client.old"; fi
    mv "$LIB/.client.new" "$LIB/client"
    rm -rf "$LIB/.client.old"
    touch "$rel/moved/client"
    echo "move: the served client is ${client:0:16}… ($LIB/client)"
  fi
  appearance_binding "$sha"
  # Last, once the worlds and the gateway are on the release: the directory, then the viewers' origin. Each restart is
  # a blip of a second or two; the page tries again.
  local s
  if [ -f "$rel/moved/directory" ] && grep -qw directory <<< "$changed"; then
    echo "move: souls-directory.service restarts for its mailbox key"
    systemctl restart souls-directory.service || true
  fi
  for s in $SERVICES; do
    case $s in
      directory)
        service "$rel" directory souls-directory.service directoryd 401 -X POST "$(directory_url)/v1/account/session"
        ;;
      origin)
        service "$rel" origin souls-origin.service origin.tar 200 \
          "${RELEASE_ORIGIN_URL:-http://localhost:7320}$(stream_path $(for w in "${order[@]}"; do asleep "$w" || echo "$w"; done) "${order[@]}")"
        ;;
      watch)
        # Its token is set (the runbook makes one), so a look asked without it answers 401: up, and still guarded.
        if [ -f "$ETC/watch.env" ]; then
          service "$rel" watch souls-watch-look.service watch.tar 401 "${RELEASE_WATCH_URL:-http://127.0.0.1:8091}/ops/watch"
        else
          echo "move: no $ETC/watch.env: the watcher's look is not installed on this machine"
        fi
        ;;
    esac
  done
  # After the restarts: an owner's send through each world's gateway must be accepted, not refused `no-mailbox`.
  if [ -f "$ETC/directory.args" ] && grep -qw directory <<< " $SERVICES "; then
    local seen
    seen=$(mailbox check) || { echo "$seen"; refuse "release.mailbox-unreachable: an owner's send was not accepted"; }
    echo "$seen"
  fi
  # Last of all, the chat-app connector: its failure is a warning, never the release's stop (mcp_move).
  if grep -qw mcp <<< " $SERVICES "; then mcp_move "$rel"; fi
  # Then the front door (#6558): compared, or installed when the owner said so; a failure only warns.
  front_door_move "$rel"
  echo "moved: ${sha:0:12} is live on ${#order[@]} worlds$([ -z "$slept" ] || echo " ($(wc -l <<< "$slept" | tr -d ' ') of them asleep, at their next wake)"), their gateways, the page, the served client$([ -z "$SERVICES" ] || echo ', the directory and the origin')"
}

# The directory's address, from directory.args' --listen. `|| true`: under pipefail a missing directory.args would end
# the caller here, silently (#4954).
directory_url() {
  local l
  l=$(sed -n 's/.*--listen[ =]\([^ "]*\).*/\1/p' "$ETC/directory.args" 2> /dev/null | head -1 || true)
  echo "${RELEASE_DIRECTORY_URL:-http://${l:-127.0.0.1:7310}}"
}

# The first of these worlds' streams the origin serves (place-world.sh links /w/<world>/views), as its pointer's path;
# with none, the origin's own feed.
stream_path() {
  local w s
  for w in "$@"; do
    s=$(sed -n 's/.*"stream": *"\([^"]*\)".*/\1/p' "$WORLDS_ROOT/worlds/$w/views/world.json" 2> /dev/null | head -1)
    if [ -n "$s" ]; then
      echo "/w/$w/${s%/}/pointer"
      return
    fi
  done
  echo /v1/feed
}

# The HTTP status a request gets (000 with no answer), asked every half second for RELEASE_HEALTH_S (30) seconds until
# it is <want>; prints the last one when it never was.
answers() {
  local want=$1 end=$((SECONDS + ${RELEASE_HEALTH_S:-30})) got
  shift
  while :; do
    got=$(curl -s -o /dev/null -m 2 -w '%{http_code}' "$@" 2> /dev/null || true)
    [ "$got" = "$want" ] && return 0
    if [ "$SECONDS" -ge "$end" ]; then
      echo "${got:-000}"
      return 1
    fi
    sleep 0.5
  done
}

# service <release> <name> <unit> <artifact> <want> <request...>: the release's program ($LIB/directoryd, or the folder
# $LIB/origin from origin.tar) and its unit file (from units.tar, then a daemon-reload) go in beside the old ones and
# are renamed over them, the unit is restarted once, and the request must get <want>. If it does not, the previous
# program and unit go back, the unit is restarted on them, and the release stops: `release.<name>-unhealthy`.
# mcp_move <release>: the chat-app connector (souls-mcp.service, mcp.tar; v2/docs/runbook/mcp.md), after everything
# else has moved. Moved by `service` in a subshell whose failure ends `warn: release.mcp-unhealthy: …` (the connector
# put back on a previous copy that answers, else stopped), so an unhealthy connector never stops the release: the
# worlds, the page, the services and the steps after the move go on. Enabled at boot once it answered its card. A
# rerun of the move retries it (`service` skips what moved).
mcp_move() {
  local rel=$1 status
  # why it did not move, for the front door's install (front_door_move), which asks the connector first
  rm -f "$rel/mcp.warned"
  set +e
  (
    set -e
    warned() {
      echo "warn: $*"
      echo "$*" > "$rel/mcp.warned"
      exit 4
    }
    SERVICE_REFUSE=warned service "$rel" mcp souls-mcp.service mcp.tar 200 "${RELEASE_MCP_URL:-http://127.0.0.1:7360}/.well-known/mcp/server.json"
  )
  status=$?
  set -e
  case $status in
    0) ;;
    4)
      echo "move: the chat-app connector did not move (warning above); the rest of the release stands. Retry: rerun this move once it is fixed (v2/docs/runbook/mcp.md)"
      return 0
      ;;
    *)
      echo "warn: release.mcp-failed: its move ended with status $status (above); the rest of the release stands"
      echo "release.mcp-failed: its move ended with status $status" > "$rel/mcp.warned"
      return 0
      ;;
  esac
  if [ -f "$rel/moved/mcp" ] && ! systemctl is-enabled souls-mcp.service > /dev/null 2>&1; then
    systemctl enable --quiet souls-mcp.service || echo "warn: release.mcp-not-enabled: souls-mcp.service answers but systemctl enable failed: it will not start at boot"
  fi
}

# The front door (#6558). frontdoor <proxy dir> <args...>: that folder's frontdoor-install.sh on its own file (SRC),
# with this machine's Caddy folder and routes table (ETC there is Caddy's folder; this file's $ETC is its SOULS_ETC, the gateways' files).
frontdoor() {
  local d=$1
  shift
  SRC=$d/soul-game-moved.caddy ETC=$CADDY_ETC ROUTES=$ROUTES_TABLE SOULS_ETC=$ETC bash "$d/frontdoor-install.sh" "$@"
}
# A front-door script's line with its addresses hidden: a run's log is public, the machine's names, addresses, ports and
# proxy ranges are not. IPv4 and IPv6 addresses (with a port or a range); this machine's own names; a URL's host; a
# name with a port; a dotted name of three parts or more, or one under a private suffix (.local, .lan, .internal, .home).
hidden() {
  local n e=(-e 's#[0-9]{1,3}(\.[0-9]{1,3}){3}(/[0-9]{1,2})?(:[0-9]+)?#<address>#g'
    -e 's#\[?[0-9A-Fa-f]{0,4}(:[0-9A-Fa-f]{0,4}){2,7}\]?(%[A-Za-z0-9]+)?(:[0-9]+)?(/[0-9]{1,3})?#<address>#g')
  for n in $(hostname -f 2> /dev/null || true) $(hostname 2> /dev/null || true) $(hostname -s 2> /dev/null || true); do
    if [ ${#n} -ge 3 ] && [ "$n" != localhost ] && [[ $n =~ ^[A-Za-z0-9.-]+$ ]]; then
      e+=(-e "s#(^|[^A-Za-z0-9.-])${n//./\\.}([^A-Za-z0-9-]|\$)#\\1<host>\\2#g")
    fi
  done
  sed -E "${e[@]}" -e 's#([a-z][a-z0-9+.-]*://)[A-Za-z0-9._-]+(:[0-9]+)?#\1<host>#g' -e 's#localhost:[0-9]+#localhost:<port>#g' \
    -e 's#[A-Za-z][A-Za-z0-9.-]*:[0-9]+#<host>:<port>#g' -e 's#[A-Za-z0-9-]+(\.[A-Za-z0-9-]+){2,}#<host>#g' \
    -e 's#[A-Za-z0-9-]+\.(local|lan|internal|home|localdomain)([^A-Za-z0-9-]|$)#<host>\2#g'
}
# FRONT_DOOR_CMP <front-paths.json> <the release's file> <the live file>: one line, `front-door: differs: …`, naming
# each family of front-paths.json with the paths the release's file routes and the live one does not, and how many
# world lines (`import moved-world|moved-gateway …`) one has and the other not. Only names and counts: never a line.
FRONT_DOOR_CMP='
const fs = require("fs");
const [paths, rendered, live] = process.argv.slice(1).map((f) => fs.readFileSync(f, "utf8"));
const P = JSON.parse(paths);
// the directives only: a comment names paths it does not route
const code = (t) => t.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n");
// the alternatives of a top-level (a|b|c) group, split where the brackets are balanced
const alternatives = (g) => {
  const out = []; let depth = 0, cur = "";
  for (const ch of g) { if ("([{".includes(ch)) depth++; if (")]}".includes(ch)) depth--; if (ch === "|" && depth === 0) { out.push(cur); cur = ""; } else cur += ch; }
  return [...out, cur];
};
const read = (t) => {
  const c = code(t), words = new Set(c.split(/\s+/)), gateway = new Set();
  for (const m of c.matchAll(/\/v2\/\((.*)\)\$/g)) for (const a of alternatives(m[1])) gateway.add(a);
  const has = (family, p) => family === "gateway" ? gateway.has(p) : family === "connector" ? c.includes(p)
    : p.startsWith("/w/<slug>/") ? c.includes(p.slice("/w/<slug>".length)) : words.has(p);
  return { has, worlds: new Set(c.split("\n").map((l) => l.trim()).filter((l) => /^import moved-(world|gateway) [a-z0-9]/.test(l))) };
};
const R = read(rendered), L = read(live), lacks = [];
for (const [family, list] of [["gateway", P.gateway.paths],
  ["directory", [...P.directory.agent, ...P.directory.worlds.paths, ...P.directory.site["soul-game-moved.caddy"]]],
  ["connector", [P.connector.pattern]], ["origin", P.origin.paths]]) {
  const missing = list.filter((p) => R.has(family, p) && !L.has(family, p));
  if (missing.length) lacks.push(family === "connector" ? "connector" : `${family} (${missing.join(" ")})`);
}
const n = [...R.worlds].filter((l) => !L.worlds.has(l)).length + [...L.worlds].filter((l) => !R.worlds.has(l)).length;
// #7079: folders the live file serves files from that the release'"'"'s does not, which go at install; a /mars-assets
// rule among them is named, since the release'"'"'s file leaves /mars-assets to the blobs folder and the launcher
const roots = (t) => new Set([...code(t).matchAll(/^\s*root\s+(?:\*\s+)?(\/\S+)/gm)].map((m) => m[1]));
const mars = (t) => /\/mars-assets\b/.test(code(t));
const RR = roots(rendered), extra = [...roots(live)].filter((r) => !RR.has(r)).length;
const goes = extra ? `; the live file serves ${extra} folder${extra === 1 ? "" : "s"} the release'"'"'s does not${mars(live) && !mars(rendered) ? ", with a /mars-assets rule" : ""} (gone at install)` : "";
console.log(`front-door: differs: the live file lacks ${lacks.length ? lacks.join(", ") : "no path family"}; ${n} world line${n === 1 ? "" : "s"} differ${n === 1 ? "s" : ""}${goes}`);'
# FRONT_DOOR_MARS <Caddy folder> <the live file>: one line for each other Caddy file whose rules serve /mars-assets from
# a folder no release writes (#7079), which installing the front door does not change. Only the file's name under the
# Caddy folder and a count: never a line or a folder. The release writes the blobs folder (activate.sh's blobs-follow),
# the live release and the install's library.
FRONT_DOOR_MARS='
const fs = require("fs"), path = require("path");
const [etc, live] = process.argv.slice(1);
const ours = /^\/(srv\/sim-blobs|srv\/sim-worlds\/production|usr\/local\/lib\/souls)(\/|$)/;
const files = (d) => { try { return fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? files(path.join(d, e.name)) : e.isFile() ? [path.join(d, e.name)] : []); } catch { return []; } };
for (const f of files(etc).sort()) {
  if (path.resolve(f) === path.resolve(live) || /\.before-/.test(path.basename(f))) continue;
  let t; try { t = fs.readFileSync(f, "utf8"); } catch { continue; }
  const c = t.split("\n").filter((l) => !/^\s*#/.test(l)).join("\n");
  if (!/\/mars-assets\b/.test(c)) continue;
  const n = new Set([...c.matchAll(/^\s*root\s+(?:\*\s+)?(\/\S+)/gm)].map((m) => m[1]).filter((r) => !ours.test(r))).size;
  if (n) console.log(`front-door: ${path.relative(etc, f)} also serves /mars-assets from ${n} folder${n === 1 ? "" : "s"} no release writes: installing the front door does not change it`);
}'
# front_door_compare <proxy dir>: the release's file (rendered from that folder) against the live one, one line.
# Returns 0 same, 1 differs, 2 could not compare, 3 no front door on this machine.
front_door_compare() {
  local d=$1 live=$CADDY_ETC/sites/soul-game.caddy tmp out rc=0
  if [ ! -f "$live" ]; then
    echo "front-door: no live front door here ($live): nothing to compare"
    return 3
  fi
  tmp=$(mktemp -d)
  if ! out=$(frontdoor "$d" render "$tmp/rendered" 2>&1); then
    # the line that says what failed, not frontdoor-install's `(above)`
    echo "front-door: unknown: the release's file did not render: $(grep -v '(above)' <<< "$out" | head -1 | hidden)"
    rm -rf "$tmp"
    return 2
  fi
  if ! cmp -s "$tmp/rendered" "$live"; then
    node -e "$FRONT_DOOR_CMP" "$d/front-paths.json" "$tmp/rendered" "$live" || echo "front-door: differs (its path families could not be read)"
    rc=1
  fi
  # the older names' files (#4972), by name only; a release staged before them carries none
  for f in "${FRONT_DOOR_OLD_NAMES[@]}"; do
    [ -f "$d/$f" ] && ! cmp -s "$d/$f" "$CADDY_ETC/sites/$f" || continue
    echo "front-door: differs: sites/$f is $([ -f "$CADDY_ETC/sites/$f" ] && echo "not this release's" || echo "not installed")"
    rc=1
  done
  [ "$rc" = 1 ] || echo "front-door: same"
  node -e "$FRONT_DOOR_MARS" "$CADDY_ETC" "$live" || true
  rm -rf "$tmp"
  return $rc
}
# front_door_checks <proxy dir>: the install's own checks, read only (`frontdoor-install.sh check`, #7336): nothing when
# they pass; when one would refuse, the line the install would refuse with (its addresses hidden), as a warning. A
# release whose script has no check mode says its checks were not run.
front_door_checks() {
  local d=$1 out
  if ! grep -q '^install | check)' "$d/frontdoor-install.sh"; then
    echo "front-door: this release's frontdoor-install.sh has no check mode: the install's checks were not run"
    return 0
  fi
  out=$(frontdoor "$d" check 2>&1) && return 0
  echo "warn: release.front-door: the install would refuse: $(tail -1 <<< "$out" | hidden)"
}
# The one root command that installs the release's front door, from where its move puts it.
front_door_command() { echo "front-door: to install it, as root, once this release's move is done: sudo bash $LIB/proxy/frontdoor-install.sh"; }
# front-door plan|move <sha>: plan compares, read only, from the release's staged proxy.tar (not a checkout); move is
# the move's last step (front_door_move). A plan that cannot compare exits 1.
front_door() {
  local act=${1:-} sha=${2:-} rel h tmp rc=0
  case $act in plan | move) ;; *) die "front-door plan|move <sha>" ;; esac
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || die "front-door $act <full 40-hex sha>"
  rel=$DATA/releases/$sha
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $sha"
  if [ "$act" = move ]; then
    front_door_move "$rel"
    return 0
  fi
  h=$(artifact "$rel/manifest.json" proxy.tar)
  if [ -z "$h" ]; then
    echo "front-door: release ${sha:0:12} carries no proxy.tar (staged by an older release.sh): nothing to compare"
    return 0
  fi
  tmp=$(mktemp -d)
  if ! tar --no-same-owner -xf "$WORLDS_ROOT/builds/$h/proxy.tar" -C "$tmp"; then
    rm -rf "$tmp"
    echo "front-door: unknown: the release's proxy.tar did not unpack (above)"
    return 1
  fi
  front_door_compare "$tmp" || rc=$?
  [ "$rc" != 1 ] || front_door_checks "$tmp"
  rm -rf "$tmp"
  [ "$rc" != 1 ] || front_door_command
  [ "$rc" != 2 ]
}
# front_door_move <release>: after the connector, the release's proxy.tar unpacked to $LIB/proxy (unless that folder
# already holds it: its .artifact is the tar's hash, so a rerun of an older release's move puts its own files back),
# then by RELEASE_FRONT_DOOR: `compare` (the default) compares and, when the files differ, prints the one
# root command that installs it; `install` runs it (moved/front-door once it ended OK or unchanged). In a subshell, as
# mcp_move: any failure is `warn: release.front-door: …`, never the release's stop. The worlds have moved by then, and
# today's launcher relays a world's agent paths through a stale front door (#6553).
front_door_move() {
  local rel=$1 status
  set +e
  (
    set -e
    front_door_step "$rel"
  )
  status=$?
  set -e
  [ "$status" = 0 ] || echo "warn: release.front-door: its step ended with status $status (above); the rest of the release stands"
  return 0
}
front_door_step() {
  local rel=$1 mode=${RELEASE_FRONT_DOOR:-compare} h out rc=0 last
  h=$(artifact "$rel/manifest.json" proxy.tar)
  if [ -z "$h" ]; then
    echo "move: release ${rel##*/} carries no proxy.tar (staged by an older release.sh): the front door is not compared"
    return 0
  fi
  if [ "$(cat "$LIB/proxy/.artifact" 2> /dev/null)" = "$h" ]; then
    echo "move: the front door's files are already this release's"
  else
    rm -rf "$LIB/.proxy.new" "$LIB/.proxy.old"
    mkdir -p "$LIB/.proxy.new"
    tar --no-same-owner -xf "$WORLDS_ROOT/builds/$h/proxy.tar" -C "$LIB/.proxy.new"
    echo "$h" > "$LIB/.proxy.new/.artifact"
    if [ -d "$LIB/proxy" ]; then mv "$LIB/proxy" "$LIB/.proxy.old"; fi
    mv "$LIB/.proxy.new" "$LIB/proxy"
    rm -rf "$LIB/.proxy.old"
    echo "move: the front door's files are ${h:0:16}… ($LIB/proxy)"
  fi
  if [ -f "$rel/moved/front-door" ]; then
    echo "move: the front door already installed by this release"
    return 0
  fi
  case $mode in
    compare)
      front_door_compare "$LIB/proxy" || rc=$?
      [ "$rc" != 1 ] || front_door_command
      return 0
      ;;
    install) ;;
    *)
      echo "warn: release.front-door: RELEASE_FRONT_DOOR is '$mode', not install or compare: compared, nothing installed"
      front_door_compare "$LIB/proxy" || rc=$?
      [ "$rc" != 1 ] || front_door_command
      return 0
      ;;
  esac
  # Its install asks the connector on loopback first and stops, changing nothing, when it does not answer: say why.
  if [ -f "$rel/mcp.warned" ]; then
    echo "warn: release.front-door: the chat-app connector did not move ($(head -1 "$rel/mcp.warned" | hidden)), and the front door's install asks it first: nothing changed. Retry: rerun this move once the connector answers"
    return 0
  fi
  echo "move: the front door: frontdoor-install.sh (about a minute) …"
  out=$(frontdoor "$LIB/proxy" 2>&1) || rc=$?
  (
    umask 077
    printf '%s\n' "$out" > "$rel/front-door.out"
  )
  # only its last line: the others name this machine's addresses
  last=$(tail -1 <<< "$out" | hidden)
  if [ "$rc" = 0 ]; then
    touch "$rel/moved/front-door"
    echo "move: the front door: ${last#frontdoor-install: }"
  else
    echo "warn: release.front-door: ${last#frontdoor-install: }"
    echo "move: the front door is not this release's (above; its whole output is $rel/front-door.out); the rest of the release stands. Retry: rerun this move"
  fi
}

# A service the release installs itself (SELF_INSTALLED) and finds not enabled has never been healthy here: on a
# failure its previous program and unit go back and it is stopped, never restarted on a copy that never passed.
# $SERVICE_REFUSE (default refuse) is how a failure ends: the connector's move ends it as a warning (mcp_move).
SELF_INSTALLED=(mcp)
service() {
  local rel=$1 name=$2 unit=$3 a=$4 want=$5 h prog new prev changed=0 got again healthy_before=1 fail=${SERVICE_REFUSE:-refuse}
  shift 5
  if [ -f "$rel/moved/$name" ]; then
    echo "move: $unit already moved by this release"
    return 0
  fi
  h=$(artifact "$rel/manifest.json" "$a")
  if [ -z "$h" ]; then
    echo "move: release ${rel##*/} carries no $a (staged by an older release.sh): $unit not moved"
    return 0
  fi
  prog=$LIB/${a%.tar} new=$LIB/.${a%.tar}.new prev=$LIB/.${a%.tar}.prev
  rm -rf "$new" "$prev" "$rel/units" "$rel/prev/$unit"
  if [ "$a" = "${a%.tar}" ]; then
    install -m 755 "$WORLDS_ROOT/builds/$h/$a" "$new"
  else
    mkdir -p "$new"
    tar --no-same-owner -xf "$WORLDS_ROOT/builds/$h/$a" -C "$new"
  fi
  mkdir -p "$rel/units" "$rel/prev"
  tar --no-same-owner -xf "$WORLDS_ROOT/builds/$(artifact "$rel/manifest.json" units.tar)/units.tar" -C "$rel/units"
  if ! cmp -s "$rel/units/$unit" "$UNITS/$unit"; then
    if [ -f "$UNITS/$unit" ]; then cp -p "$UNITS/$unit" "$rel/prev/$unit"; fi
    install -m 644 "$rel/units/$unit" "$UNITS/.$unit.new"
    mv "$UNITS/.$unit.new" "$UNITS/$unit"
    systemctl daemon-reload
    changed=1
  fi
  if [ -d "$new" ]; then
    if [ -e "$prog" ]; then mv "$prog" "$prev"; fi
  elif [ -e "$prog" ]; then
    cp -p "$prog" "$prev"
  fi
  if [[ " ${SELF_INSTALLED[*]} " == *" $name "* ]] && ! systemctl is-enabled "$unit" > /dev/null 2>&1; then healthy_before=0; fi
  mv "$new" "$prog"
  echo "move: $unit restarts on ${h:0:16}…$([ "$changed" = 0 ] || echo ' with its new unit file')"
  systemctl restart "$unit" || true
  if got=$(answers "$want" "$@"); then
    rm -rf "$prev"
    touch "$rel/moved/$name"
    echo "move: $unit answers $want on ${h:0:16}…"
    return 0
  fi
  echo "move: $unit answered $got, not $want: back to its previous program and unit"
  if [ -e "$prev" ]; then
    if [ -d "$prev" ]; then rm -rf "$prog"; fi
    mv "$prev" "$prog"
  fi
  if [ -f "$rel/prev/$unit" ]; then
    install -m 644 "$rel/prev/$unit" "$UNITS/.$unit.new"
    mv "$UNITS/.$unit.new" "$UNITS/$unit"
    systemctl daemon-reload
  fi
  # never healthy here (or nothing to go back to): stopped, not left failing or restarted on a copy that never passed
  if [ "$healthy_before" = 0 ] || [ ! -e "$prog" ] || [ ! -e "$UNITS/$unit" ]; then
    systemctl stop "$unit" || true
    "$fail" "release.$name-unhealthy: $unit answered $got, not $want, on ${h:0:16}…, and was never healthy here: stopped"
  fi
  systemctl restart "$unit" || true
  if again=$(answers "$want" "$@"); then
    "$fail" "release.$name-unhealthy: $unit answered $got, not $want, on ${h:0:16}…; back on its previous program it answers $want"
  fi
  "$fail" "release.$name-unhealthy: $unit answered $got, not $want, on ${h:0:16}…; back on its previous program it answers $again"
}

rollback() {
  local to=$1 from=$2 w rel status=0
  shift 2
  [ $# -gt 0 ] || die "rollback <to> <from> <world>..."
  [ "$to" != "$from" ] || refuse "rollback.same: to and from are one build"
  # The release that brought <from> carries the deploy tool that knows its schemas.
  rel=$(grep -l "\"name\":\"worldd\",\"hash\":\"$from\"" "$DATA"/releases/*/manifest.json 2> /dev/null | head -1 || true)
  [ -n "$rel" ] || refuse "rollback.from-unknown: no staged release has worldd $from"
  rel=$(dirname "$rel")
  [ -f "$WORLDS_ROOT/builds/$to/worldd" ] || refuse "rollback.to-missing: $to is not on this machine"
  directory_env
  for w in "$@"; do
    echo "rollback: $w to ${to:0:16}… from ${from:0:16}…"
    # A world on a store generation (a rebuild's, #4954) runs only a build that reads it: one from before would claim
    # the old world's record, take its shipping over and stop on a restart gap at every start.
    if [ -f "$WORLDS_ROOT/worlds/$w/generation" ] && ! grep -qa 'generation-bad: ' "$WORLDS_ROOT/builds/$to/worldd"; then
      echo "refused: rollback.generation: $w is on store generation g/$(tr -d '[:space:]' < "$WORLDS_ROOT/worlds/$w/generation")/, which ${to:0:16}… cannot read (a build from before #4954)"
      status=3
      continue
    fi
    # a sleeper is pinned back and stays asleep (#6586)
    if "$rel/bin/deploy" rollback "$w" "$to" --from "$from" --leave-asleep; then
      rm -f "$rel/moved/$w"
    else
      status=3
    fi
  done
  return $status
}

# 0.133 R13: Eden's reseed as a release step, by the scripts, world-aside and kinds this release staged. The script
# finds this release's world-aside and kinds itself (reseed-eden.sh); `check` reads and prints, changing nothing.
reseed() {
  local sha=$1 act=${2:-} label=${3:-} rel=$DATA/releases/$1
  [[ $sha =~ ^[0-9a-f]{40}$ ]] && { [ "$act" = check ] || [ "$act" = run ]; } || die "reseed <sha> check|run [<label>]"
  [ -f "$rel/reseed/reseed-eden.sh" ] || refuse "release.no-reseed: release ${sha:0:12} carries no reseed (staged by an older release-v2)"
  if [ -n "$label" ]; then
    bash "$rel/reseed/reseed-eden.sh" "$sha" resume "$label" "$act"
  else
    bash "$rel/reseed/reseed-eden.sh" "$sha" "$act"
  fi
}

# Undoes the reseed <label>, with the undo of the release the reseed moved Eden to (its receipt's `new` build).
reseed_undo() {
  local label=$1 act=${2:-} receipt new rel
  [[ $label =~ ^[0-9]{8}T[0-9]{6}Z$ ]] && { [ "$act" = check ] || [ "$act" = run ]; } || die "reseed-undo <label> check|run"
  # `|| true`: under pipefail a probe that finds nothing would end the script before its refusal says why (#4954).
  receipt=$(ls "$WORLDS_ROOT"/aside/*-"$label".reseed 2> /dev/null | head -1 || true)
  [ -f "$receipt" ] || refuse "release.no-reseed: no reseed receipt for $label"
  new=$(sed -n 's/^new=//p' "$receipt")
  rel=$(grep -l "\"name\":\"worldd\",\"hash\":\"$new\"" "$DATA"/releases/*/manifest.json 2> /dev/null | head -1 || true)
  [ -n "$rel" ] && [ -f "$(dirname "$rel")/reseed/reseed-eden-undo.sh" ] || refuse "release.no-reseed: no staged release carries the undo for $label"
  RESEED_TOOL=${RESEED_TOOL:-$(dirname "$rel")/bin/world-aside} bash "$(dirname "$rel")/reseed/reseed-eden-undo.sh" "$label" "$act"
}

# New world (#5047, #5051). The placement initializer (souls-place.service) forks a template of the catalogue with the
# library's worldd, which must hash to placement.json's `build`, and worldd forks only a template published on its own
# build. So after each release's move: every template republished on its build and dry-run forked (check stops there),
# then the library's worldd and ops/, the pin and the templates renamed into place, and the directory, which reads the
# catalogue (each template's name, lineage and zone) only at its start, restarted when that changed.
DRY_RUN_THROUGH=dddddddddddddddddddddddddddddddd:1
SWAPPED=()
conf() { node -e 'process.stdout.write(String(JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"))[process.argv[2]] ?? ""))' "$1" "$2"; }
# PIN <placement.json> <build> <out>: the file with `build` set, written to <out> with the file's mode and owner.
PIN='const fs = require("fs"), [file, build, out] = process.argv.slice(1), c = JSON.parse(fs.readFileSync(file, "utf8"));
const st = fs.statSync(file); c.build = build; fs.writeFileSync(out, JSON.stringify(c) + "\n"); fs.chmodSync(out, st.mode & 0o777);
if (process.getuid() === 0) fs.chownSync(out, st.uid, st.gid);'
# The catalogue as the directory reads it at its start: each folder with a `template` file, dot-names too, by name and
# that file's hash.
catalogue() (
  shopt -s dotglob nullglob
  for t in "$1"/*/; do
    if [ -f "$t/template" ]; then echo "$(basename "$t") $(hash "$t/template")"; fi
  done
)
# The repository's templates a staged release carries (bundle: worlds/templates/<name>/facts.json), one name a line.
repository() (
  shopt -s nullglob
  for t in "$1"/templates/*/facts.json; do
    basename "$(dirname "$t")"
  done
)
# swap <new> <live> <prev>: the previous <live> kept as <prev> (replacing an older one), then <new> renamed to <live>,
# over a file in one rename, so it is never missing. Returns 1 at the first failure, with what it did recorded.
swap() {
  rm -rf "$3" || return 1
  if [ -d "$2" ]; then
    mv "$2" "$3" || return 1
  elif [ -e "$2" ]; then
    cp -p "$2" "$3" || return 1
  fi
  SWAPPED+=("$2" "$3")
  mv -f "$1" "$2"
}
# Every swap undone, last first: each <prev> back as its <live>, or a <live> that had none removed.
unswap() {
  local i live prev
  for ((i = ${#SWAPPED[@]} - 2; i >= 0; i -= 2)); do
    live=${SWAPPED[i]} prev=${SWAPPED[i + 1]}
    if [ -d "$prev" ]; then
      rm -rf "$live" && mv "$prev" "$live" || true
    elif [ -e "$prev" ]; then
      mv -f "$prev" "$live" || true
    else
      rm -rf "$live"
    fi
  done
  SWAPPED=()
}
# quiet <unit>: stopped when it runs, and started again by resume. resume: every unit quiet stopped, last first.
STOPPED=()
quiet() { systemctl is-active --quiet "$1" 2> /dev/null && systemctl stop "$1" && STOPPED+=("$1"); }
# A host agent placement() reset (REVIVED) must still be up once started: one failing again names itself.
REVIVED=
resume() {
  local i
  for ((i = ${#STOPPED[@]} - 1; i >= 0; i--)); do systemctl start "${STOPPED[i]}" || true; done
  STOPPED=()
  if [ -n "$REVIVED" ] && ! systemctl is-active --quiet souls-host.service; then
    echo "placement: warning: souls-host.service is not active after its reset: New world is still not placing (journalctl -u souls-host.service)"
  fi
  REVIVED=
}
# put <new> <live> <prev>: swap, or every rename back, every stopped unit started and the release stopped.
put() { swap "$@" || {
  unswap
  resume
  refuse "release.placement-swap: $2 not renamed into place; every rename is back"
}; }

# republish <name> <template> <work> <worldd> <publish-template>: the template seeded again from what it carries (its
# facts, entries, moves, entry point and body catalogue), published as <work>/out/<name> and dry-run forked, all by
# this release's programs.
republish() {
  local name=$1 src=$2 work=$3 w=$4 pub=$5 at=0,0 out opt=()
  [ -f "$src/facts.json" ] || refuse "release.template-unreadable: $name has no facts.json"
  [ ! -d "$src/hatches" ] || refuse "release.template-hatches: $name carries code hatches, which publish-template does not carry"
  mkdir -p "$work/support"
  if [ -f "$src/moves.json" ]; then cp "$src/moves.json" "$work/support/"; fi
  if [ -d "$src/entries" ]; then opt+=(--entries "$src/entries"); fi
  if [ -f "$src/bodies.json" ]; then opt+=(--bodies "$src/bodies.json"); fi
  # entry.json is [x, z] in mm; seed takes metres and truncates, so half a millimetre outward keeps each exact
  if [ -f "$src/entry.json" ]; then
    at=$(node -e 'const [x, z] = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")), m = (v) => (v + Math.sign(v) / 2) / 1000; process.stdout.write(`${m(x)},${m(z)}`)' "$src/entry.json") ||
      refuse "release.template-unreadable: $name's entry.json"
  fi
  out=$("$w" seed --facts "$src/facts.json" --souls 0 --at "$at" --dir "$work/support" ${opt[@]+"${opt[@]}"} 2>&1) ||
    refuse "release.template-seed: $name: $(tail -1 <<< "$out")"
  if [ -f "$src/entry.json" ] && [ "$(tr -d ' \n' < "$src/entry.json")" != "$(tr -d ' \n' < "$work/support/entry.json")" ]; then
    refuse "release.template-entry: $name's entry point would change"
  fi
  out=$("$pub" "$src/facts.json" "$work/out" --name "$name" --support "$work/support" 2>&1) ||
    refuse "release.template-publish: $name: $(tail -1 <<< "$out")"
  [ -f "$work/out/$name/template" ] || refuse "release.template-publish: $name: publish-template made no $name (one from before #5047 takes no --name)"
  out=$("$w" fork --from "$work/out/$name/ckpt" --template "$work/out/$name" --to "$work/fork" --through "$DRY_RUN_THROUGH" 2>&1) ||
    refuse "release.template-fork: $name: $(tail -1 <<< "$out")"
  echo "placement: $name republished and dry-run forked: $(grep -m1 '^fork:' <<< "$out" || tail -1 <<< "$out")"
}

placement() {
  local sha=${1:-} act=${2:-} cfg=$ETC/placement.json rel lib tpl pin h w next was now names own t s dir= plan=()
  [[ $sha =~ ^[0-9a-f]{40}$ ]] && { [ "$act" = check ] || [ "$act" = run ]; } || die "placement <sha> check|run"
  rel=$DATA/releases/$sha
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $sha"
  if [ ! -f "$cfg" ]; then
    echo "placement: no $cfg: this machine makes no new worlds"
    return 0
  fi
  if [ "$act" = run ] && [ -f "$rel/moved/placement" ]; then
    echo "placement: already done by this release"
    return 0
  fi
  [ -x "$rel/bin/templates" ] && [ -d "$rel/ops" ] || refuse "release.no-placement: release ${sha:0:12} carries no publish-template or ops/ (staged by an older release-v2)"
  lib=$(conf "$cfg" library) tpl=$(conf "$cfg" templates) pin=$(conf "$cfg" build)
  [ -n "$lib" ] && [ -n "$tpl" ] || refuse "release.placement-config: $cfg names no library or templates"
  # The directory reaches this machine's worlds only through its host agent (#6591), which takes a call only with its key.
  [ -f "$ETC/host.key" ] || refuse "release.host-agent-missing: no $ETC/host.key: the directory reaches no world here (install.sh apply makes it)"
  h=$(artifact "$rel/manifest.json" worldd) w=$WORLDS_ROOT/builds/$h/worldd
  # Made beside the catalogue, never in it (the directory would list a stray folder there), on its disk: each swap
  # below is a rename. Whatever is left of it, or of a new file not renamed into place, goes when this ends.
  next=$(dirname "$tpl")/.templates.next
  # shellcheck disable=SC2064 # these paths, now
  trap "rm -rf '$next' '$lib/.worldd.new' '$lib/.ops.new' '$ETC/.placement.json.new'" EXIT
  rm -rf "$next"
  mkdir -p "$next"
  was=$(catalogue "$tpl")
  # The catalogue's templates, and the repository's own the release carries (E105: `empty`), which are made again from
  # the repository each release, with the release's whole kind library as their entries, whether or not one is there.
  own=$(repository "$rel")
  names=$({ awk '{print $1}' <<< "$was"; printf '%s\n' $own; } | awk 'NF' | sort -u | paste -sd ' ' -)
  echo "placement: ${sha:0:12}: worldd ${h:0:16}…, templates: ${names:-none}${own:+ (from the repository: $(paste -sd ' ' - <<< "$own"))}"
  for t in $names; do
    [[ $t != .* ]] || refuse "release.placement-stray: $tpl/$t is listed by the directory as a template no release can name: move it out"
  done
  for t in $own; do
    [[ $t =~ ^[a-z0-9][a-z0-9-]*$ ]] || refuse "release.template-unreadable: the repository's template '$t' is not a name the directory lists"
  done
  for t in $names; do
    if [ -f "$rel/templates/$t/facts.json" ]; then
      # its facts and entry point as the repository has them, its entries the release's kinds (reseed/kinds)
      [ -d "$rel/reseed/kinds" ] || refuse "release.template-unreadable: $t: this release carries no kinds"
      mkdir -p "$next/$t/source"
      cp "$rel/templates/$t/"*.json "$next/$t/source/"
      cp -R "$rel/reseed/kinds" "$next/$t/source/entries"
      republish "$t" "$next/$t/source" "$next/$t" "$w" "$rel/bin/templates"
    else
      republish "$t" "$tpl/$t" "$next/$t" "$w" "$rel/bin/templates"
    fi
  done
  cmp -s "$w" "$lib/worldd" || plan+=("the library's worldd")
  diff -rq "$rel/ops" "$lib/ops" > /dev/null 2>&1 || plan+=("its ops/")
  [ "$pin" = "$h" ] || plan+=("the pin (was ${pin:0:16}…)")
  for t in $names; do plan+=("$t"); done
  if [ "$act" = check ]; then
    echo "placement: run would rename into place: ${plan[*]:-nothing}; check only, nothing changed"
    return 0
  fi
  # Everything made and checked first.
  if ! cmp -s "$w" "$lib/worldd"; then install -m 755 "$w" "$lib/.worldd.new"; fi
  if ! diff -rq "$rel/ops" "$lib/ops" > /dev/null 2>&1; then
    rm -rf "$lib/.ops.new"
    cp -R "$rel/ops" "$lib/.ops.new"
    chmod -R u=rwX,go=rX "$lib/.ops.new"
  fi
  if [ "$pin" != "$h" ]; then node -e "$PIN" "$cfg" "$h" "$ETC/.placement.json.new"; fi
  for t in $names; do chmod -R u=rwX,go=rX "$next/$t/out/$t"; done
  now=$(for t in $names; do echo "$t $(hash "$next/$t/out/$t/template")"; done)
  # Then the renames, back to back, with nothing creating: no placement starts, one already placing finishes (a template
  # renamed under its fork would leave that world half made), and the directory, which takes a create under the lineage
  # it read at its start, is down until it reads the new catalogue (a create under the old lineage is refused for good).
  # The host agent (#6591) places the directory's creates and runs the library's ops/: stopped for the renames, so it
  # takes no request meanwhile and starts again on the new ones.
  # The release's host agent unit (units.tar) is laid first, so the stop below waits for a placement in flight
  # (KillMode=mixed, TimeoutStopSec) on a machine installed before it; the previous one is kept in the release's prev/.
  mkdir -p "$rel/units" "$rel/prev"
  tar --no-same-owner -xf "$WORLDS_ROOT/builds/$(artifact "$rel/manifest.json" units.tar)/units.tar" -C "$rel/units"
  if [ -f "$rel/units/souls-host.service" ] && ! cmp -s "$rel/units/souls-host.service" "$UNITS/souls-host.service"; then
    if [ -f "$UNITS/souls-host.service" ]; then cp -p "$UNITS/souls-host.service" "$rel/prev/souls-host.service"; fi
    install -m 644 "$rel/units/souls-host.service" "$UNITS/.souls-host.service.new"
    mv "$UNITS/.souls-host.service.new" "$UNITS/souls-host.service"
    systemctl daemon-reload
    echo "placement: souls-host.service's unit is the release's"
  fi
  # The day's usage counts (#8161): its two units as the release carries them, and its timer enabled and started, so
  # each release keeps the daily file running (its scripts come with ops/, renamed in below). A failure only warns.
  local laid=()
  for t in souls-usage.service souls-usage.timer; do
    if [ -f "$rel/units/$t" ] && ! cmp -s "$rel/units/$t" "$UNITS/$t"; then
      if install -m 644 "$rel/units/$t" "$UNITS/.$t.new" && mv "$UNITS/.$t.new" "$UNITS/$t"; then laid+=("$t"); else echo "warn: release.usage-unit: $t not laid"; fi
    fi
  done
  if [ ${#laid[@]} -gt 0 ]; then
    systemctl daemon-reload || true
    echo "placement: ${laid[*]}: the release's units"
  fi
  if [ -f "$UNITS/souls-usage.timer" ] && ! systemctl is-active --quiet souls-usage.timer 2> /dev/null; then
    systemctl enable --now --quiet souls-usage.timer && echo "placement: souls-usage.timer enabled and started" \
      || echo "warn: release.usage-timer: souls-usage.timer did not start (journalctl -u souls-usage.timer)"
  fi
  # A host agent that was never started is started now; one that does not come up stops the release, nothing renamed.
  if ! systemctl is-active --quiet souls-host.service 2> /dev/null && ! systemctl is-failed --quiet souls-host.service 2> /dev/null; then
    echo "placement: souls-host.service was not running: enabled and started"
    systemctl enable --now souls-host.service || true
    systemctl is-active --quiet souls-host.service 2> /dev/null \
      || refuse "release.host-agent-missing: souls-host.service does not start (journalctl -u souls-host.service); nothing renamed"
  fi
  quiet souls-host.service || true
  # A host agent failed by systemd's start limit is cleared here and started again with the others, so each release
  # leaves New world placing.
  if systemctl is-failed --quiet souls-host.service 2> /dev/null; then
    echo "placement: souls-host.service had failed (New world was not placing): reset, started again with the others"
    systemctl reset-failed souls-host.service || true
    STOPPED+=(souls-host.service)
    REVIVED=1
  fi
  s=$((SECONDS + ${RELEASE_PLACE_WAIT_S:-300}))
  while systemctl is-active --quiet souls-place.service 2> /dev/null; do
    if [ "$SECONDS" -ge "$s" ]; then
      resume
      refuse "release.placement-busy: souls-place.service was still placing a world after ${RELEASE_PLACE_WAIT_S:-300} s; nothing renamed"
    fi
    sleep 1
  done
  if [ "$now" != "$was" ] && grep -qw directory <<< " $SERVICES " && quiet souls-directory.service; then dir=1; fi
  [ ${#STOPPED[@]} = 0 ] || echo "placement: ${STOPPED[*]} stopped for the renames"
  mkdir -p "$tpl/.aside"
  if [ -f "$lib/.worldd.new" ]; then put "$lib/.worldd.new" "$lib/worldd" "$lib/.worldd.prev"; fi
  if [ -d "$lib/.ops.new" ]; then put "$lib/.ops.new" "$lib/ops" "$lib/.ops.prev"; fi
  if [ -f "$ETC/.placement.json.new" ]; then put "$ETC/.placement.json.new" "$cfg" "$ETC/.placement.json.prev"; fi
  for t in $names; do put "$next/$t/out/$t" "$tpl/$t" "$tpl/.aside/$t"; done
  resume
  echo "placement: renamed into place: ${plan[*]:-nothing}"
  if [ "$now" = "$was" ]; then
    echo "placement: the catalogue the directory reads is unchanged: not restarted"
  elif [ -z "$dir" ]; then
    echo "placement: no directory runs here: none to restart"
  elif ! s=$(answers 401 -X POST "$(directory_url)/v1/account/session"); then
    echo "placement: souls-directory.service answered $s, not 401: the previous worldd, ops/, pin and templates go back"
    unswap
    systemctl restart souls-directory.service || true
    refuse "release.placement-directory-unhealthy: souls-directory.service answered $s, not 401, on the republished catalogue; the previous one is back"
  else
    echo "placement: souls-directory.service reads the new catalogue and answers 401"
  fi
  touch "$rel/moved/placement"
  echo "placement: new worlds are made on ${h:0:16}…"
}

news() {
  local sha=$1 version=$2 link=$3 date=$4 rel=$DATA/releases/$1 w f=$DATA/news.jsonl
  [ -f "$rel/manifest.json" ] || refuse "release.not-staged: $sha"
  # Only what is live is announced: every world this release moved and none rolled back.
  # A world the move left as it is, not serving before it (#7527), is named, and the release is announced without it.
  for w in $(worlds); do
    [ ! -f "$rel/moved/$w" ] || continue
    if [ -f "$rel/left/$w" ]; then echo "news: $w $(cat "$rel/left/$w")"; continue; fi
    refuse "release.not-live: $w is not on ${sha:0:12}"
  done
  if [ -f "$f" ] && grep -qF "\"link\":\"$link\"" "$f"; then
    echo "news: already has $link"
    return 0
  fi
  { [ ! -f "$f" ] || cat "$f"; printf '{"kind":"release","version":"%s","commit":"%s","date":"%s","link":"%s"}\n' "$version" "$sha" "$date" "$link"; } > "$f.new"
  mv "$f.new" "$f"
  echo "news: one entry, $link"
}

# In a checkout of main whose origin is the repository: each of the three only when it is not there yet.
publish() {
  local version=$1 sha=$2 date=$3 tag=v$1 at shipped f tmp branch compile
  compile=${RELEASE_COMPILE:-$(dirname "$0")/../../../../tools/changelog/compile.mjs}
  git fetch -q origin main "+refs/tags/$tag:refs/tags/$tag" 2> /dev/null || git fetch -q origin main
  at=$(git rev-parse -q --verify "refs/tags/$tag^{commit}" || true)
  if [ -n "$at" ] && [ "$at" != "$sha" ]; then refuse "release.tag-elsewhere: $tag is at ${at:0:12}, not ${sha:0:12}"; fi
  if [ -n "$at" ]; then
    echo "publish: tag $tag already at ${sha:0:12}"
  else
    git tag -a "$tag" "$sha" -m "Souls $version"
    git push -q origin "$tag"
    echo "publish: tagged $tag at ${sha:0:12}"
  fi
  branch=release/changelog-$version
  # Read whole, not piped into grep -q: under pipefail git show, cut off when grep stops at the first match, would fail
  # the test and the changelog would be opened again (#4954).
  if grep -q "^## $version " <<< "$(git show origin/main:CHANGELOG.md 2> /dev/null || true)"; then
    echo "publish: CHANGELOG.md on main already has $version"
  elif [ -n "$(git ls-remote --heads origin "$branch")" ]; then
    echo "publish: the changelog's branch $branch is already there"
  else
    shipped=$(git ls-tree --name-only "$sha" changes/ | grep -vE '^changes/(README|_template)\.md$' | grep -E '\.md$' || true)
    tmp=$(mktemp -d)
    mkdir -p "$tmp/changes"
    for f in $shipped; do git show "$sha:$f" > "$tmp/$f"; done
    git show origin/main:CHANGELOG.md > "$tmp/CHANGELOG.md" 2> /dev/null || true
    node "$compile" --root "$tmp" --version "$version" --date "$date" --notes "$tmp/notes.md" > /dev/null
    git checkout -q -B "$branch" origin/main
    cp "$tmp/CHANGELOG.md" CHANGELOG.md
    for f in $shipped; do git rm -q --ignore-unmatch "$f"; done
    git add CHANGELOG.md
    git commit -q -m "release: changelog for $version" -m "Folds the shipped changes/ fragments into CHANGELOG.md ($tag at ${sha:0:12})."
    git push -q -u origin "$branch"
    echo "publish: the changelog's section for $version on $branch"
    if [ "${RELEASE_GH:-1}" = 1 ]; then
      gh release view "$tag" > /dev/null 2>&1 || gh release create "$tag" --verify-tag --title "Souls $version" --notes-file "$tmp/notes.md"
      GH_TOKEN=${PR_TOKEN:-${GH_TOKEN:-}} gh pr create --base main --head "$branch" --label no-changelog \
        --title "release: changelog for $version" --body "Folds the fragments shipped in $tag (${sha:0:12}) into CHANGELOG.md. Created by release-v2.yml."
    fi
    rm -rf "$tmp"
  fi
}

remote() {
  local target=${RELEASE_TARGET:?set RELEASE_TARGET to the machine} cmd
  local ssh=${RELEASE_SSH:-ssh -o BatchMode=yes -o ConnectTimeout=20}
  if [ "$1" = stage ]; then
    [ -f "$2/manifest.json" ] || die "remote stage <bundle>"
    cmd="set -e; d=\$(mktemp -d); trap 'rm -rf \"\$d\"' EXIT; tar -xzf - -C \"\$d\"; bash \"\$d/release.sh\" stage \"\$d\""
    # shellcheck disable=SC2086 # RELEASE_SSH is a command with its options
    COPYFILE_DISABLE=1 tar -C "$2" -czf - . | $ssh "$target" "$cmd"
  else
    # this file, fed to bash on the machine; the front door's choice (#6558) goes with it
    local with=
    if [ -n "${RELEASE_FRONT_DOOR:-}" ]; then
      case $RELEASE_FRONT_DOOR in
        install | compare) with="RELEASE_FRONT_DOOR=$RELEASE_FRONT_DOOR " ;;
        # a mistyped choice never stops the move before anything moves: it compares, and says so
        *)
          echo "warn: release.front-door: RELEASE_FRONT_DOOR is '$RELEASE_FRONT_DOOR', not install or compare: compare" >&2
          with="RELEASE_FRONT_DOOR=compare "
          ;;
      esac
    fi
    # shellcheck disable=SC2086
    $ssh "$target" "${with}bash -s -- $(printf '%q ' "$@")" < "$0"
  fi
}

main() {
  local cmd=${1:-}
  shift || true
  case $cmd in
    checks | bundle | stage | verify | move | bodies | appearance | stream | mailbox | inbox | rollback | reseed | placement | news | publish | remote) "$cmd" "$@" ;;
    reseed-undo) reseed_undo "$@" ;;
    front-door) front_door "$@" ;;
    eden-alias) eden_alias "$@" ;;
    entries) library "$@" ;;
    *) die "checks|bundle|publish|remote|stage|verify|move|bodies|appearance|stream|mailbox|inbox|eden-alias|front-door|entries|rollback|reseed|reseed-undo|placement|news (see the top of this file)" ;;
  esac
}

main "$@"
