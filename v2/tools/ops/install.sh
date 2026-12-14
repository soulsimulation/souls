#!/usr/bin/env bash
# Installs Engine v2's programs beside today's system on one Linux machine (Engine v2 O17, #2810). Runbook:
# v2/docs/runbook/install.md.
#
#   bash install.sh plan --from <bundle>        prints what apply would change, and changes nothing (the default)
#   bash install.sh apply --from <bundle>       as root: makes it so; a second run changes nothing
#   bash install.sh uninstall                   as root: removes what apply made, and only that
#   bash install.sh check                       the test: nothing it writes is today's system's (a repo checkout)
#   bash install.sh bundle <out> <cargo release dir> <page dist dir> [<templates> [<served client>]]
#                                               puts a bundle together (the workflow)
#   bash install.sh origin <out>                the origin's files alone (release.sh bundle's origin.tar)
#   bash install.sh ops <out>                   the placement scripts alone, as $LIB/ops holds them (release.sh bundle)
#   bash install.sh watch <out>                 the watcher's look alone, as $LIB/watch holds it (release.sh bundle's
#                                               watch.tar; v2/docs/runbook/alerts.md)
#   bash install.sh mcp <out> <wasm pkg dir> <version> <served client>   the chat-app connector alone, as $LIB/mcp
#                                               holds it, from the pinned client release's served set (pin.mjs served)
#                                               (release.sh bundle's mcp.tar; v2/docs/runbook/mcp.md)
#   bash install.sh appearance <out>            release.sh `appearance binding`'s tool alone, as a release's
#                                               ops/appearance holds it (release.sh bundle; needs zod in packages/ground)
#   INSTALL_TARGET=<ssh target> bash install.sh remote <plan|apply|uninstall> <bundle>
#                                               runs it on another machine through `$INSTALL_SSH <target> <command>`
#
# What it makes: the unprivileged user souls; the programs in /usr/local/lib/souls (supervisor, worldd, gatewayd and
# its uploads checker assets-check,
# directoryd, register-world, deploy, gateway-upgrade, import-world, publish-template, the origin and the page's files); data in
# /var/lib/souls; settings in /etc/souls (751), the secrets file root-owned; the units souls.slice, worldd@ (with its drop-in), souls-gateway@,
# souls-directory, souls-origin, souls-agents, souls-alarms (with its drop-in), souls-cost (a service and its timer),
# and souls-usage (a service and its timer: the day's usage roll-up and counts file, #8161).
# One owner for each unit (#7304): souls-mcp (the chat-app connector) and souls-watch-look are the release's alone,
# laid and started by each release (release.sh mcp_move, watch_move); this install never lays them. A unit both lay
# (souls-directory, souls-origin, souls-host) that a release laid before any install is adopted only when its bytes are
# this bundle's (recorded as the install's); any other copy is refused, as anything else not its own is.
# Carried over from today's installer: idempotent, and it starts, enables and restarts nothing but the alarm daemon
# (souls-alarms, O2 #2731), which it enables and starts: it wakes only a world it holds asleep (its acknowledged
# alarm, until the world says awake or an operator says stopped, #6377), and with none it waits; and the cost meter's
# timer (souls-cost.timer, #6588), which samples each world's use each minute and starts nothing else; the usage
# timer (souls-usage.timer, #8161), which once a day writes the usage roll-up and counts and starts nothing else; and the host
# agent (souls-host, #6538), the only way the directory places a world or writes its files (#6591): it runs a
# placement only when the directory asks. Uninstall stops and disables all four. It never reads or
# writes today's units, users, data, proxy, DNS or firewall: it refuses, changing nothing, when anything it would
# make is already there and not its own (install.state records what it made).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)

R=${INSTALL_ROOT:-} # plan only: a folder standing in for / (the check plans into an empty one)
ACCOUNT=souls
LIB=/usr/local/lib/souls
DATA=/var/lib/souls
ETC=/etc/souls
UNITS=/etc/systemd/system
STATE=$ETC/install.state
PROGRAMS=(supervisor worldd gatewayd assets-check directoryd register-world deploy gateway-upgrade import-world publish-template)
# A program's cargo binary: the `templates` crate's is installed as publish-template, since $LIB/templates is the
# catalogue it writes (W3b's placement.json `templates`).
built() { if [ "$1" = publish-template ]; then echo templates; else echo "$1"; fi; }
UNIT_FILES=(souls.slice worldd@.service souls-gateway@.service souls-directory.service souls-origin.service souls-agents.service souls-place.service souls-host.service souls-alarms.service souls-cost.service souls-cost.timer souls-usage.service souls-usage.timer)
DROPIN=$UNITS/worldd@.service.d
ALARMS_DROPIN=$UNITS/souls-alarms.service.d
ALARMS=souls-alarms.service
COST_TIMER=souls-cost.timer
USAGE_TIMER=souls-usage.timer
HOST=souls-host.service
# Everything it may make, and so everything it may remove: the user, three folders it owns whole, its units.
OWNED=("user $ACCOUNT" "tree $LIB" "tree $DATA" "tree $ETC" "tree $DROPIN" "tree $ALARMS_DROPIN")
for u in "${UNIT_FILES[@]}"; do OWNED+=("file $UNITS/$u"); done

die() {
  echo "install: $*" >&2
  exit 2
}

MODE=plan
CHANGES=0
UNITS_CHANGED=0
# One change: printed as `would <what>` in a plan, `did <what>` when applied.
act() {
  local what=$1
  shift
  CHANGES=$((CHANGES + 1))
  if [ "$MODE" = plan ]; then
    echo "would $what"
  else
    "$@"
    echo "did $what"
  fi
}

has_user() { [ -z "$R" ] && id -u "$ACCOUNT" > /dev/null 2>&1; }
owned_exists() {
  case $1 in
    user\ *) has_user ;;
    *) [ -e "$R${1#* }" ] ;;
  esac
}
recorded() { [ -f "$R$STATE" ] && grep -qxF "$1" "$R$STATE"; }
record() { [ "$MODE" = plan ] || recorded "$1" || echo "$1" >> "$STATE"; }

# Refuses, changing nothing, when something it would make is already there and not recorded as its own. A unit a
# release laid before any install (#7304) is adopted when its bytes are the bundle's `<from>/units/<unit>`: the unit
# loop records it, and writes nothing.
preflight() {
  local from=$1 item foreign=()
  for item in "${OWNED[@]}"; do
    owned_exists "$item" && ! recorded "$item" || continue
    case $item in
      "file $UNITS/"*)
        if cmp -s "$from/units/${item##*/}" "$R${item#file }"; then
          echo "install: adopting ${item#file } (byte-identical to this bundle's, laid by a release)"
          continue
        fi
        ;;
    esac
    foreign+=("$item")
  done
  if [ ${#foreign[@]} -gt 0 ]; then
    printf 'install: already there and not made by this install: %s\n' "${foreign[@]}" >&2
    echo "install: refusing; nothing changed" >&2
    exit 3
  fi
}

perms() { stat -c '%a %U %G' "$1"; }

ensure_user() {
  has_user && return 0
  act "user $ACCOUNT" useradd --system --user-group --home-dir "$DATA" --no-create-home --shell /usr/sbin/nologin "$ACCOUNT"
}

# ensure_dir <path> <mode> <owner> <group> [owned item to record]
ensure_dir() {
  local p=$1 m=$2 o=$3 g=$4
  if [ ! -d "$R$p" ]; then
    act "dir $p $m $o:$g" install -d -m "$m" -o "$o" -g "$g" "$p"
  elif [ "$(perms "$R$p")" != "$m $o $g" ]; then
    act "perms $p $m $o:$g" bash -c 'chown "$1" "$2" && chmod "$3" "$2"' _ "$o:$g" "$p" "$m"
  fi
  if [ $# -gt 4 ]; then record "$5"; fi
}

# ensure_file <source> <path> <mode> <owner> <group>: the source's bytes, mode and owner, written only when they differ.
ensure_file() {
  local s=$1 p=$2 m=$3 o=$4 g=$5
  [ -f "$s" ] || die "the bundle has no $s"
  if [ -f "$R$p" ] && cmp -s "$s" "$R$p" && [ "$(perms "$R$p")" = "$m $o $g" ]; then return 0; fi
  act "file $p $m $o:$g" install -m "$m" -o "$o" -g "$g" "$s" "$p"
  case $p in "$UNITS"/*) UNITS_CHANGED=1 ;; esac
}

# ensure_once <path> <mode> <owner> <group> <text>: written when absent, never overwritten (the owner edits it).
ensure_once() {
  local p=$1 m=$2 o=$3 g=$4 text=$5
  [ -e "$R$p" ] && return 0
  act "file $p $m $o:$g (once)" bash -c 'umask 077; printf "%s\n" "$1" > "$2" && chown "$3" "$2" && chmod "$4" "$2"' _ "$text" "$p" "$o:$g" "$m"
}

# ensure_key <path>: 64 random hex digits, root:souls 640, written when absent and never overwritten. The view key
# (V13b): the directory signs a signed-in page's view tokens with it and every world's gateway checks them, so all of
# them name this one file (directory.args, gateway-<world>.env). Without it the page's sign-in gets no view token.
ensure_key() {
  local p=$1
  [ -e "$R$p" ] && return 0
  act "file $p 640 root:$ACCOUNT (once, a new key)" bash -c 'umask 077; od -An -tx1 -N32 /dev/urandom | tr -d " \n" > "$1" && chown "root:$2" "$1" && chmod 640 "$1"' _ "$p" "$ACCOUNT"
}

# ensure_tree <source dir> <path>: every file of the source, root-owned and world-readable; files the source lacks go.
ensure_tree() {
  local src=$1 dst=$2 f rel
  [ -d "$src" ] || die "the bundle has no $src"
  ensure_dir "$dst" 755 root root
  while IFS= read -r rel; do
    ensure_dir "$dst/$rel" 755 root root
  done < <(cd "$src" && find . -mindepth 1 -type d | sed 's|^\./||' | sort)
  while IFS= read -r rel; do
    ensure_file "$src/$rel" "$dst/$rel" 644 root root
  done < <(cd "$src" && find . -type f | sed 's|^\./||' | sort)
  [ -d "$R$dst" ] || return 0
  while IFS= read -r rel; do
    [ -e "$src/$rel" ] || act "remove $dst/$rel" rm -rf "$dst/$rel"
  done < <(cd "$R$dst" && find . -mindepth 1 | sed 's|^\./||' | sort -r)
}

DIRECTORY_PORT=7310 # on loopback; the origin's, 7320, and the agents' relay's, 7330, are in their units
# The directory's arguments, written once. It listens on this machine's IPv4 loopback address, as localhost resolves
# (directoryd takes an address, not a name).
directory_args() {
  local lo
  lo=$(getent ahostsv4 localhost 2> /dev/null | awk 'NR == 1 {print $1}') || true
  if [ -z "$lo" ]; then
    [ "$MODE" = plan ] || die "localhost has no IPv4 address"
    lo='<loopback>'
  fi
  cat << EOF
# Arguments for souls-directory.service (directoryd; v2/crates/directoryd/src/accounts/start.rs). Written once by
# the install, never overwritten. Add the sign-in provider (--issuer <https origin> --parties <origin,...>) before
# starting it; only the configured origin mounts sign-in (docs/operations/auth.md).
DIRECTORYD_ARGS=--listen $lo:$DIRECTORY_PORT --public-url https://soul.game --store $DATA/directory --view-key $ETC/view.key --mailbox-key $ETC/mailbox.key
EOF
}
SECRETS="# Secrets for Engine v2's programs, KEY=value lines (root only; systemd reads it before a unit drops to souls)."

install_all() {
  local from=$1 p u args
  [ -d "$from" ] || die "--from <bundle> is a folder (bash install.sh bundle makes one)"
  args=$(directory_args)
  from=$(cd "$from" && pwd)
  # The record's folder first, then the user recorded before it is made, so a run that stops anywhere leaves nothing
  # unrecorded. The folder's group is the user's, so it is root's until the user exists.
  # 751: today's launcher (simworlds, no Souls group) reads its cut-over fence's binding,
  # /etc/souls/cutover-binding.json (v2/docs/cutover.md), through this folder; it can list nothing here. Every
  # file keeps its own mode, and every folder below stays 750 or tighter.
  local group=root
  if has_user; then group=$ACCOUNT; fi
  ensure_dir "$ETC" 751 root "$group" "tree $ETC"
  record "user $ACCOUNT"
  ensure_user
  if [ "$MODE" = apply ] || [ -d "$R$ETC" ]; then
    ensure_dir "$ETC" 751 root "$ACCOUNT"
  else
    act "perms $ETC 751 root:$ACCOUNT" true
  fi
  ensure_dir "$LIB" 755 root root "tree $LIB"
  for p in "${PROGRAMS[@]}"; do ensure_file "$from/bin/$p" "$LIB/$p" 755 root root; done
  ensure_tree "$from/origin" "$LIB/origin"
  ensure_tree "$from/web" "$LIB/web"
  ensure_tree "$from/ops" "$LIB/ops"
  ensure_dir "$LIB/templates" 755 root root
  if [ -d "$from/templates" ]; then ensure_tree "$from/templates" "$LIB/templates"; fi
  # The served client (R17; the cut-over fence's clientDir), placed once and whole: release-v2's move replaces it
  # later, so an install never puts back an older one.
  if [ -f "$from/client/soul-client.json" ] && [ ! -e "$R$LIB/client" ]; then
    act "client $LIB/client (once; a release's move replaces it)" bash -c 'set -e; rm -rf "$2.install"; cp -R "$1" "$2.install"
      chown -R root:root "$2.install"; find "$2.install" -type d -exec chmod 755 {} +; find "$2.install" -type f -exec chmod 644 {} +
      mv "$2.install" "$2"' _ "$from/client" "$LIB/client"
  fi
  # 751: today's launcher (simworlds, no Souls group) reaches the route file its cut-over fence reads
  # (/etc/souls/cutover-binding.json `routesFile`, v2/docs/cutover.md); it can list nothing here, and every store
  # below stays 750.
  ensure_dir "$DATA" 751 "$ACCOUNT" "$ACCOUNT" "tree $DATA"
  for p in worlds directory views; do ensure_dir "$DATA/$p" 750 "$ACCOUNT" "$ACCOUNT"; done
  # The views' links by world name (place-world.sh: views/w/<name>/{views,history}): the account's, since a placement
  # runs as it and makes each world's folder here (a root-owned views/w refused Mars Lab's, 26 Nov).
  ensure_dir "$DATA/views/w" 755 "$ACCOUNT" "$ACCOUNT"
  # The world route file (placement, the cut-over and the origin write or read it): Souls-owned, so a root-run
  # cut-over write never leaves a folder the placement child cannot lock.
  ensure_dir "$DATA/routes" 755 "$ACCOUNT" "$ACCOUNT"
  # Each world's baked models (/w/<slug>/models/ at the front door), placed by the runbook's bake step: root-owned and
  # world-readable for Caddy, and outside $LIB/web, whose mirror removes what the bundle lacks.
  ensure_dir "$DATA/models" 755 root root
  ensure_dir "$DATA/worlds/directory" 750 "$ACCOUNT" "$ACCOUNT"
  ensure_dir "$DATA/worlds/worlds" 750 "$ACCOUNT" "$ACCOUNT"
  ensure_dir "$DATA/directory/placement-backup" 750 "$ACCOUNT" "$ACCOUNT"
  ensure_dir "$ETC/placement-data" 750 root "$ACCOUNT"
  ensure_dir "$ETC/placement-data/archived" 750 root "$ACCOUNT"
  ensure_dir "$ETC/placement-data/archives" 750 root "$ACCOUNT"
  ensure_dir "$ETC/placement-data/requests" 770 root "$ACCOUNT"
  ensure_dir "$ETC/placement-data/status" 750 root "$ACCOUNT"
  ensure_dir "$ETC/placement-data/attempts" 700 root root
  ensure_once "$ETC/placement-data/authority.json" 640 root "$ACCOUNT" '{"format":"souls/world-authority/1","worldsRoot":"/var/lib/souls/worlds","worlds":{}}'
  local build
  build=$(node -e 'const f=require("node:fs"),c=require("node:crypto");process.stdout.write("1220"+c.createHash("sha256").update(f.readFileSync(process.argv[1])).digest("hex"))' "$from/bin/worldd")
  ensure_once "$ETC/placement.json" 640 root "$ACCOUNT" "{\"format\":\"souls/placement/1\",\"build\":\"$build\",\"worldsRoot\":\"$DATA/worlds\",\"templates\":\"$LIB/templates\",\"library\":\"$LIB\",\"placement\":\"$ETC/placement-data\",\"backup\":\"$DATA/directory/placement-backup\",\"directory\":\"http://localhost:$DIRECTORY_PORT\",\"originUpstream\":\"http://localhost:7320\",\"worldRoutes\":\"$DATA/routes/worlds.json\",\"routesOut\":\"/var/lib/souls-routes\",\"portFirst\":7500,\"portLast\":7999}"
  ensure_key "$ETC/view.key"
  # The mailbox key (R13): the gateways' bearer for the directory's /v1/mailbox/*, so an owner's message from the page
  # reaches the Soul's client; without it every send is refused `no-mailbox`.
  ensure_key "$ETC/mailbox.key"
  # The host key (#6538): what the directory sends the host agent (souls-host) with each call; the same bytes on the
  # directory's machine and on every world machine (copying it there is the install on every machine's, #6541).
  ensure_key "$ETC/host.key"
  ensure_once "$ETC/directory.args" 640 root "$ACCOUNT" "$args"
  ensure_once "$ETC/origin.env" 640 root "$ACCOUNT" "# Browser provider: AUTH_PROVIDER=clerk, CLERK_PUBLISHABLE_KEY, CLERK_ISSUER_URL.
# Optional CLERK_SATELLITE_DOMAIN and CLERK_SIGN_IN_URL. Never put secrets or tokens here.
# Private ops settings: SIM_SITE_OWNERS, SOULS_OPS_PUBLIC_ORIGIN, CLERK_AUTHORIZED_PARTIES.
# Match the provider and application origin configured for souls-directory.
# Serving processes on the origin's port: ORIGIN_PROCESSES (default: the cores less ORIGIN_RESERVE_CORES, 2).
SOULS_OPS_DIRECTORY=http://127.0.0.1:$DIRECTORY_PORT"
  ensure_once "$ETC/secrets.env" 600 root root "$SECRETS"
  for u in "${UNIT_FILES[@]}"; do
    record "file $UNITS/$u"
    ensure_file "$from/units/$u" "$UNITS/$u" 644 root root
  done
  ensure_dir "$DROPIN" 755 root root "tree $DROPIN"
  ensure_file "$from/units/worldd-install.conf" "$DROPIN/10-install.conf" 644 root root
  # The alarm daemon runs as root (it starts worlds) in the group souls, its socket group-writable, so a world and its
  # gateway, both the user souls, can reach it.
  ensure_dir "$ALARMS_DROPIN" 755 root root "tree $ALARMS_DROPIN"
  ensure_file "$from/units/alarms-install.conf" "$ALARMS_DROPIN/10-install.conf" 644 root root
  # Per-world limits: each world units/world-limits.json lists and this machine has placed gets
  # worldd@<world>.service.d/limits.conf (world-limits.mjs; a world not listed keeps the unit's own).
  local l limits
  limits=$(node "$from/ops/world-limits.mjs" plan --config "$from/units/world-limits.json" --root "$R")
  if [ -n "$limits" ]; then
    [ "$MODE" = plan ] || node "$from/ops/world-limits.mjs" apply --config "$from/units/world-limits.json" > /dev/null
    while IFS= read -r l; do act "$l" true; done <<< "$limits"
    UNITS_CHANGED=1
  fi
  if [ "$UNITS_CHANGED" = 1 ]; then act "systemctl daemon-reload" systemctl daemon-reload; fi
  # The one unit it starts (see the top): enabled at boot, started now, restarted when its unit or drop-in changed.
  if [ -n "$R" ] || ! systemctl is-enabled --quiet "$ALARMS" 2> /dev/null; then
    act "enable $ALARMS" systemctl enable --quiet "$ALARMS"
  fi
  if [ -n "$R" ] || ! systemctl is-active --quiet "$ALARMS"; then
    act "start $ALARMS" systemctl start "$ALARMS"
  elif [ "$UNITS_CHANGED" = 1 ]; then
    act "restart $ALARMS" systemctl restart "$ALARMS"
  fi
  # The cost meter's timer (#6588), beside it: a sample each minute, reading files and the units' state only. A
  # changed unit is read at the next minute's start after the daemon-reload; nothing to restart.
  if [ -n "$R" ] || ! systemctl is-enabled --quiet "$COST_TIMER" 2> /dev/null; then
    act "enable $COST_TIMER" systemctl enable --quiet "$COST_TIMER"
  fi
  if [ -n "$R" ] || ! systemctl is-active --quiet "$COST_TIMER"; then
    act "start $COST_TIMER" systemctl start "$COST_TIMER"
  fi
  # The usage timer (#8161): once a day, the roll-up and the counts file under $DATA; nothing to restart either.
  if [ -n "$R" ] || ! systemctl is-enabled --quiet "$USAGE_TIMER" 2> /dev/null; then
    act "enable $USAGE_TIMER" systemctl enable --quiet "$USAGE_TIMER"
  fi
  if [ -n "$R" ] || ! systemctl is-active --quiet "$USAGE_TIMER"; then
    act "start $USAGE_TIMER" systemctl start "$USAGE_TIMER"
  fi
  # The host agent (#6591): the directory places worlds and writes their files only through it. The path unit it
  # replaces (souls-place.path, which watched an inbox the directory wrote) is stopped and removed, so the two never
  # both take requests.
  if [ -z "$R" ] && [ -f "$UNITS/souls-place.path" ]; then
    act "disable souls-place.path" systemctl disable --now --quiet souls-place.path
    act "remove $UNITS/souls-place.path" rm -f "$UNITS/souls-place.path"
  fi
  if [ -n "$R" ] || ! systemctl is-enabled --quiet "$HOST" 2> /dev/null; then
    act "enable $HOST" systemctl enable --quiet "$HOST"
  fi
  if [ -n "$R" ] || ! systemctl is-active --quiet "$HOST"; then
    act "start $HOST" systemctl start "$HOST"
  elif [ "$UNITS_CHANGED" = 1 ]; then
    act "restart $HOST" systemctl restart "$HOST"
  fi
}

# The machine: Linux with systemd 254 or later (worldd@ uses RestartSteps) and cgroup v2; node for the origin.
machine() {
  local v
  [ "$(uname -s)" = Linux ] || die "needs Linux"
  v=$(systemctl --version 2> /dev/null | awk 'NR == 1 {print $2}')
  [ "${v:-0}" -ge 254 ] 2> /dev/null || die "needs systemd 254 or later, found ${v:-none}"
  [ "$(stat -fc %T /sys/fs/cgroup)" = cgroup2fs ] || die "needs cgroup v2"
  command -v node > /dev/null || echo "install: warning: no node on PATH; souls-origin needs it" >&2
  # Below 22.12 the origin runs one process: its port cannot be shared (listen reusePort).
  node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||(a===22&&b>=12)?0:1)' 2> /dev/null \
    || echo "install: warning: node older than 22.12; souls-origin will run one process" >&2
}

# Refuses unless every unit of the install is inactive or failed (not running, starting, stopping or reloading) and
# none is enabled, its instances included.
units_quiet() {
  local busy enabled
  # (souls.slice is left out here: a slice stays active after its last unit stops, and runs nothing itself)
  busy=$(systemctl list-units --all --no-legend --plain 'worldd@*' 'souls-*' 2> /dev/null |
    awk '$3 != "inactive" && $3 != "failed" {print $1 " (" $3 ")"}')
  enabled=$({
    systemctl list-unit-files --no-legend --plain 'worldd@*' 'souls-*' 'souls.slice' 2> /dev/null |
      awk '$2 ~ /^(enabled|linked|alias)/ {print $1}'
    find /etc/systemd/system /run/systemd/system -path '*.wants/*' \( -name 'worldd@*' -o -name 'souls-*' \) 2> /dev/null |
      sed 's|.*/||'
  } | sort -u)
  [ -z "$busy" ] || die "not stopped, stop them first; nothing changed: $(echo "$busy" | tr '\n' ' ')"
  [ -z "$enabled" ] || die "enabled, disable them first; nothing changed: $(echo "$enabled" | tr '\n' ' ')"
}

# Removes what the record lists. A data folder that holds files is kept, and with it what it needs to be used again:
# the user and group that own it, /etc/souls (the record, secrets.env, directory.args, gateway-*.env), so a later
# apply takes them back as its own. Removing the data is a production delete, the owner's to do by hand.
uninstall() {
  local item keep=0
  # The alarm daemon is the install's own to stop (it started it); every other unit is the operator's.
  if recorded "file $UNITS/$ALARMS"; then
    if systemctl is-active --quiet "$ALARMS"; then act "stop $ALARMS" systemctl stop "$ALARMS"; fi
    if systemctl is-enabled --quiet "$ALARMS" 2> /dev/null; then act "disable $ALARMS" systemctl disable --quiet "$ALARMS"; fi
  fi
  if recorded "file $UNITS/$COST_TIMER"; then
    if systemctl is-active --quiet "$COST_TIMER"; then act "stop $COST_TIMER" systemctl stop "$COST_TIMER"; fi
    if systemctl is-enabled --quiet "$COST_TIMER" 2> /dev/null; then act "disable $COST_TIMER" systemctl disable --quiet "$COST_TIMER"; fi
  fi
  if recorded "file $UNITS/$USAGE_TIMER"; then
    if systemctl is-active --quiet "$USAGE_TIMER"; then act "stop $USAGE_TIMER" systemctl stop "$USAGE_TIMER"; fi
    if systemctl is-enabled --quiet "$USAGE_TIMER" 2> /dev/null; then act "disable $USAGE_TIMER" systemctl disable --quiet "$USAGE_TIMER"; fi
  fi
  if recorded "file $UNITS/$HOST"; then
    if systemctl is-active --quiet "$HOST"; then act "stop $HOST" systemctl stop "$HOST"; fi
    if systemctl is-enabled --quiet "$HOST" 2> /dev/null; then act "disable $HOST" systemctl disable --quiet "$HOST"; fi
  fi
  units_quiet
  [ -f "$STATE" ] || {
    echo "nothing installed (no $STATE)"
    exit 0
  }
  if recorded "tree $DATA" && [ -n "$(find "$DATA" -type f -print -quit 2> /dev/null)" ]; then keep=1; fi
  for item in "${OWNED[@]}"; do
    recorded "$item" || continue
    case $item in
      tree\ "$DATA" | tree\ "$ETC" | user\ *) if [ "$keep" = 1 ]; then continue; fi ;;
    esac
    case $item in
      file\ *) act "remove ${item#file }" rm -f "${item#file }" ;;
      tree\ "$ETC") ;; # last: it holds the record
      tree\ *) act "remove ${item#tree }" rm -rf "${item#tree }" ;;
      user\ *) if has_user; then act "user $ACCOUNT removed" userdel "$ACCOUNT"; fi ;;
    esac
    if [ "$keep" = 1 ]; then
      act "unrecord $item" bash -c 'grep -vxF "$1" "$2" > "$2.new"; mv "$2.new" "$2"' _ "$item" "$STATE"
    fi
  done
  if [ "$keep" = 1 ]; then
    echo "kept $DATA: it holds data; kept the user $ACCOUNT and $ETC with it (apply takes them back)"
  else
    if recorded "user $ACCOUNT" && getent group "$ACCOUNT" > /dev/null; then act "group $ACCOUNT removed" groupdel "$ACCOUNT"; fi
    act "remove $ETC" rm -rf "$ETC"
  fi
  act "systemctl daemon-reload" systemctl daemon-reload
}

# A2: plans into an empty folder and checks that nothing it would make, and no unit, user or port it names, is one
# today's installer or units name (read from tools/world-launcher/deploy, so this file names none of them).
check() {
  local today=$HERE/../../../tools/world-launcher/deploy ours theirs bad=0 o t
  [ -f "$today/install.sh" ] || die "check runs in a repo checkout (no $today/install.sh)"
  tmp=$(mktemp -d) # global: the EXIT trap reads it
  trap 'rm -rf "$tmp"' EXIT
  mkdir -p "$tmp/root" "$tmp/bins" "$tmp/page"
  for p in "${PROGRAMS[@]}"; do printf '%s\n' "$p" > "$tmp/bins/$(built "$p")"; done
  echo '<!doctype html>' > "$tmp/page/index.html"
  mkdir -p "$tmp/client" && echo '{}' > "$tmp/client/soul-client.json"
  bundle "$tmp/b" "$tmp/bins" "$tmp/page" "" "$tmp/client" > "$tmp/bundle"
  INSTALL_ROOT=$tmp/root bash "$0" plan --from "$tmp/b" > "$tmp/plan"
  grep -qxF "would client $LIB/client (once; a release's move replaces it)" "$tmp/plan" || die "check: the served client missing from plan"
  grep -qxF "would file $ETC/view.key 640 root:$ACCOUNT (once, a new key)" "$tmp/plan" || die "check: the view key missing from plan"
  grep -qxF "would file $ETC/mailbox.key 640 root:$ACCOUNT (once, a new key)" "$tmp/plan" || die "check: the mailbox key missing from plan"
  # The host agent (#6538, #6591): its unit, its key and its own two files beside the placement's, enabled and started;
  # the path unit it replaced is in no plan.
  for l in "file $UNITS/souls-host.service 644 root:root" "file $ETC/host.key 640 root:$ACCOUNT (once, a new key)" \
    "file $LIB/ops/host-agent/host.mjs 644 root:root" "file $LIB/ops/machine-facts.sh 644 root:root" \
    "enable $HOST" "start $HOST"; do
    grep -qxF "would $l" "$tmp/plan" || die "check: the host agent's '$l' missing from plan"
  done
  ! grep -q "souls-place.path" "$tmp/plan" || die "check: the plan names souls-place.path"
  grep -qxF "would dir $DATA/views/w 755 $ACCOUNT:$ACCOUNT" "$tmp/plan" || die "check: views/w is not the account's in the plan"
  # The cost meter (#6588): both units, the meter beside the ops scripts, and its timer enabled and started.
  for l in "file $UNITS/souls-cost.service 644 root:root" "file $UNITS/$COST_TIMER 644 root:root" "file $LIB/ops/cost/cost.mjs 644 root:root" \
    "enable $COST_TIMER" "start $COST_TIMER"; do
    grep -q "^would $l" "$tmp/plan" || die "check: the cost meter's '$l' missing from plan"
  done
  # The usage counts (#8161): both units, the two scripts beside the ops scripts, and its timer enabled and started.
  for l in "file $UNITS/souls-usage.service 644 root:root" "file $UNITS/$USAGE_TIMER 644 root:root" \
    "file $LIB/ops/health/usage.mjs 644 root:root" "file $LIB/ops/health/usage-counts.mjs 644 root:root" \
    "enable $USAGE_TIMER" "start $USAGE_TIMER"; do
    grep -q "^would $l" "$tmp/plan" || die "check: the usage counts' '$l' missing from plan"
  done
  cp -R "$tmp/root" "$tmp/placed"
  mkdir -p "$tmp/placed$LIB/client" "$tmp/placed$ETC"
  printf '%s\n' "${OWNED[@]}" > "$tmp/placed$STATE"
  INSTALL_ROOT=$tmp/placed bash "$0" plan --from "$tmp/b" > "$tmp/plan2" || die "check: the plan over a placed client refused"
  ! grep -q "^would client" "$tmp/plan2" || die "check: an install would replace a placed client"
  # #7304: a released machine: installed before souls-mcp and souls-host were the install's to record, then released,
  # so the release laid souls-mcp.service (and souls-watch-look.service) and souls-host.service with no install
  # record. The plan goes past preflight: souls-mcp is never the install's (no line names it), souls-host is adopted
  # since its bytes are the bundle's. A souls-host.service with other bytes is refused, naming it, nothing changed.
  cp -R "$tmp/placed" "$tmp/released"
  grep -vxF "file $UNITS/$HOST" "$tmp/placed$STATE" > "$tmp/released$STATE"
  mkdir -p "$tmp/released$UNITS"
  for u in souls-mcp.service souls-watch-look.service "$HOST"; do cp "$HERE/units/$u" "$tmp/released$UNITS/$u"; done
  INSTALL_ROOT=$tmp/released bash "$0" plan --from "$tmp/b" > "$tmp/plan3" 2> "$tmp/plan3.err" ||
    die "check: the plan on a released machine refused: $(cat "$tmp/plan3.err")"
  ! grep -q "souls-mcp\|souls-watch-look" "$tmp/plan3" || die "check: the install plans the release's own units"
  grep -qxF "install: adopting $UNITS/$HOST (byte-identical to this bundle's, laid by a release)" "$tmp/plan3" ||
    die "check: the release's identical souls-host.service is not adopted"
  echo '# another copy' >> "$tmp/released$UNITS/$HOST"
  ! INSTALL_ROOT=$tmp/released bash "$0" plan --from "$tmp/b" > /dev/null 2> "$tmp/plan4.err" ||
    die "check: a differing release-laid unit was taken over"
  grep -qxF "install: already there and not made by this install: file $UNITS/$HOST" "$tmp/plan4.err" ||
    die "check: a differing release-laid unit is not named in the refusal"
  echo "check: a released machine: the release's units are not the install's; an identical shared unit is adopted, another refused"
  grep -qxF "would dir $ETC 751 root:root" "$tmp/plan" && grep -qxF "would perms $ETC 751 root:$ACCOUNT" "$tmp/plan" ||
    die "check: a fresh install does not make $ETC 751"
  (
    # A re-install over a 750 $ETC, with the user and root ownership simulated: it puts back 751, then changes nothing.
    R=$tmp/etc
    mkdir -p "$R$ETC" && chmod 750 "$R$ETC"
    printf '%s\n' "${OWNED[@]}" > "$R$STATE"
    has_user() { true; }
    perms() { echo "$(stat -c %a "$1" 2> /dev/null || stat -f %Lp "$1") root $ACCOUNT"; }
    install_all "$tmp/b" > "$tmp/etc.plan"
    grep -qxF "would perms $ETC 751 root:$ACCOUNT" "$tmp/etc.plan" || die "check: a re-install leaves $ETC at 750"
    chmod 751 "$R$ETC"
    install_all "$tmp/b" > "$tmp/etc.plan2"
    ! grep -qE "^would (dir|perms) $ETC " "$tmp/etc.plan2" || die "check: a re-install changes a 751 $ETC"
  )
  echo "check: $ETC is 751 after a fresh install and after a re-install over 750"
  for p in import-world publish-template; do
    cmp -s "$tmp/bins/$(built "$p")" "$tmp/b/bin/$p" || die "check: $p missing or changed in bundle"
    [ -n "$(find "$tmp/b/bin/$p" -prune -perm 755)" ] || die "check: $p bundle mode is not 755"
    grep -qxF "would file $LIB/$p 755 root:root" "$tmp/plan" || die "check: $p missing from plan"
  done
  (
    # Exercise the same file comparison as apply, entirely under the fixture root. Root ownership is simulated;
    # bytes and modes are real. Plan mode ensures even a regression cannot write to the machine installation.
    R=$tmp/root
    mkdir -p "$R$LIB" "$R$ETC"
    printf '%s\n' "${OWNED[@]}" > "$R$STATE"
    recorded "tree $LIB" || die "check: programs are not owned by the installation record"
    preflight "$tmp/b"
    perms() {
      if [ -n "$(find "$1" -prune -perm 755)" ]; then echo '755 root root'; else echo '644 root root'; fi
    }
    for p in import-world; do
      CHANGES=0
      ensure_file "$tmp/b/bin/$p" "$LIB/$p" 755 root root > "$tmp/missing"
      [ "$CHANGES" = 1 ] || die "check: missing $p was not planned"
      install -m 755 "$tmp/b/bin/$p" "$R$LIB/$p"
      CHANGES=0
      ensure_file "$tmp/b/bin/$p" "$LIB/$p" 755 root root
      [ "$CHANGES" = 0 ] || die "check: identical $p is not inert"
      printf 'changed\n' >> "$R$LIB/$p"
      ensure_file "$tmp/b/bin/$p" "$LIB/$p" 755 root root > "$tmp/changed"
      [ "$CHANGES" = 1 ] || die "check: changed $p was not planned"
      install -m 644 "$tmp/b/bin/$p" "$R$LIB/$p"
      CHANGES=0
      ensure_file "$tmp/b/bin/$p" "$LIB/$p" 755 root root > "$tmp/mode"
      [ "$CHANGES" = 1 ] || die "check: $p mode was not repaired"
    done
  )
  echo 'check: the importer bundled at 755, recorded, planned, inert for identical bytes and repaired for changed bytes or mode'
  ours=$tmp/ours theirs=$tmp/theirs
  {
    awk '$1 == "would" && $2 ~ /^(dir|file)$/ {print "path " $3} $1 == "would" && $2 == "user" {print "user " $3}' "$tmp/plan"
    for u in "${UNIT_FILES[@]}"; do echo "unit ${u%%.*}"; done
    echo "unit ${DROPIN##*/}" | sed 's/\.service\.d$//'
    echo "port $DIRECTORY_PORT"
    cat "$HERE"/units/* | grep -oE '[0-9]{4,5} localhost' | grep -oE '[0-9]{4,5}' | sed 's/^/port /'
  } | sort -u > "$ours"
  local files=("$today"/*.sh "$today"/*.service "$today"/*.timer "$today"/*.socket "$today"/caddy/*)
  {
    cat "${files[@]}" 2> /dev/null | grep -oE '/(srv|opt|etc|var|home|usr|run)/[A-Za-z0-9@._/-]*[A-Za-z0-9]' | sed 's/^/path /'
    cat "${files[@]}" 2> /dev/null | grep -oE 'useradd [^;&|]*' | awk '{print "user " $NF}'
    cat "${files[@]}" 2> /dev/null | grep -oE '(User|Group)=[a-z][a-z0-9_-]*' | cut -d= -f2 | sed 's/^/user /'
    cat "${files[@]}" 2> /dev/null | grep -oE -- '-o [a-z][a-z0-9_-]* -g' | awk '{print "user " $2}'
    for f in "$today"/*.service "$today"/*.timer "$today"/*.socket; do t=${f##*/}; echo "unit ${t%%.*}"; done
    cat "${files[@]}" 2> /dev/null | grep -oE '[a-z][a-z0-9-]*@?\.(service|timer|socket|slice)' | sed 's/\..*//; s/^/unit /'
    cat "${files[@]}" 2> /dev/null | grep -oE -- '--port [0-9]+|:[0-9]{4,5}([^0-9]|$)' | grep -oE '[0-9]{4,5}' | sed 's/^/port /'
    cat "${files[@]}" 2> /dev/null | grep -oE -- '--range [0-9]+-[0-9]+' | while read -r _ r; do seq "${r%-*}" "${r#*-}"; done | sed 's/^/port /'
  } | sort -u > "$theirs"
  # The folders both systems share and neither owns; anything else of theirs is owned whole by them.
  local shared=' / /etc /etc/systemd /etc/systemd/system /usr /usr/local /usr/local/lib /var /var/lib /var/tmp /run /tmp /home /srv /opt '
  while read -r kind o; do
    while read -r tkind t; do
      [ "$kind" = "$tkind" ] || continue
      if [ "$o" = "$t" ]; then bad=1; echo "check: shared $kind: $o" >&2; fi
      if [ "$kind" = path ] && [[ $shared != *" $t "* ]] && [[ $o == "$t"/* ]]; then bad=1; echo "check: $o is inside $t" >&2; fi
    done < "$theirs"
  done < "$ours"
  [ "$(grep -c '' "$ours")" -gt 10 ] && [ "$(grep -c '' "$theirs")" -gt 10 ] || die "check found too little to compare"
  echo "check: $(grep -c '' "$ours") paths, users, units and ports of this install against $(grep -c '' "$theirs") of today's system: $([ $bad = 0 ] && echo none shared || echo SHARED)"
  return $bad
}

# The origin's files, as the install and a release's move (v2/tools/ops/release/release.sh) put them in $LIB/origin.
origin_files() {
  local out=${1:?origin <out>}
  rm -rf "$out"
  mkdir -p "$out"
  cp "$HERE/../origin/origin.mjs" "$HERE/../origin/cache.mjs" "$HERE/../origin/site.mjs" "$HERE/../origin/ops.mjs" "$HERE/../origin/owner-auth.mjs" "$HERE/../origin/world-routes.mjs" "$HERE/../origin/upgrade-refusal.mjs" "$HERE/../origin/agents.mjs" "$HERE/../../client/served/serve.mjs" "$out/"
  cp "$HERE/../../../tools/world-launcher/owner-overview-data.mjs" "$out/"
  cp "$HERE/../../../tools/world-launcher/world-machines.mjs" "$out/"
}

# The placement and archive scripts (and give-world.mjs, an operator's, docs/operations.md), as the install and each release (release.sh placement) put them in $LIB/ops.
ops_files() {
  local out=${1:?ops <out>}
  rm -rf "$out"
  mkdir -p "$out/proxy"
  # is-main.mjs is tools/lib's, kept beside the scripts: their import of it resolves where they are installed ($LIB/ops).
  cp "$HERE/place-created-world.mjs" "$HERE/archive-world.mjs" "$HERE/place-world.sh" "$HERE/world-limits.mjs" "$HERE/is-main.mjs" "$HERE/give-world.mjs" "$out/"
  # The host agent (souls-host.service, #6538) beside the placement it calls, and the facts line it reads.
  mkdir -p "$out/host-agent"
  cp "$HERE/host-agent/host.mjs" "$out/host-agent/"
  cp "$HERE/machine-facts.sh" "$out/"
  cp "$HERE/proxy/route-config.mjs" "$HERE/proxy/routes.mjs" "$out/proxy/"
  # The cost meter (#6588), which souls-cost.service runs as $LIB/ops/cost/cost.mjs; it imports ../is-main.mjs.
  mkdir -p "$out/cost"
  cp "$HERE/cost/cost.mjs" "$HERE/cost/prices.json" "$out/cost/"
  # The day's usage roll-up and counts (#8161), which souls-usage.service runs from $LIB/ops/health; they import ../is-main.mjs.
  mkdir -p "$out/health"
  cp "$HERE/health/usage.mjs" "$HERE/health/usage-counts.mjs" "$out/health/"
}

# The watcher's look and what it imports, in the ops folder's own layout so its relative imports hold, as each release
# (release.sh move, from watch.tar) puts them in $LIB/watch: souls-watch-look.service runs $LIB/watch/watch/look.mjs.
watch_files() {
  local out=${1:?watch <out>}
  rm -rf "$out"
  mkdir -p "$out/watch" "$out/health" "$out/cost"
  cp "$HERE/is-main.mjs" "$out/"
  cp "$HERE/watch/look.mjs" "$out/watch/"
  # The watch timer (#8104): carried beside the look; beat.sh, run once by the operator, lays its units and starts them.
  mkdir -p "$out/units"
  cp "$HERE/watch/beat.mjs" "$HERE/watch/beat.sh" "$HERE/watch/watch.mjs" "$out/watch/"
  cp "$HERE"/units/souls-watch-ask.* "$HERE"/units/souls-watch-hear.* "$out/units/"
  cp "$HERE/health/read.mjs" "$out/health/"
  # Yesterday's dollars (#6588): the look prices the meter's day file with the meter's own code and prices.
  cp "$HERE/cost/cost.mjs" "$HERE/cost/prices.json" "$out/cost/"
}

# The chat-app connector (K31, #6082; deployed by #6198), as each release (release.sh move, from mcp.tar) puts it in
# $LIB/mcp for souls-mcp.service: app/ is the client the worlds serve (#7361), the `soul` release v2/client/release.json
# pins, from the served set the bundle fetched and checked by its hash (pin.mjs served), unpacked as it unpacks for a
# person and as pinnedClient (v2/client/test/compat/pinned/source.mjs) unpacks it: its own soul.mjs, run in an empty
# home, writes bin/client/<version>-<digest>/ (src/, its node_modules/ and tools/), copied whole, so
# app/src/mcp/server.mjs and the daemons it starts run as they do for a person; pkg/ the daemon's library (replica's
# wasm-bindgen package); ops/proxy/mcp-worlds.mjs writes the connector's worlds from the placement's record, with what
# it imports beside it as in the repository (ops/is-main.mjs, and origin/world-routes.mjs with world-machines.mjs, the
# one check of a route's gateway, #6537), so the connector's tree needs no other tree;
# version.env the release's version, for the connector's card.
mcp_files() {
  local usage="mcp <out> <wasm pkg dir> <version> <served client>"
  local out=${1:?$usage} pkg=${2:?$usage} version=${3:?$usage} served=${4:?$usage} home client root
  [ -f "$pkg/replica.js" ] || die "mcp: no replica package (replica.js) at $pkg"
  [[ $version =~ ^[0-9]+\.[0-9]+(\.[0-9]+)?$ ]] || die "mcp: the version is x.y or x.y.z"
  [ -f "$served/soul.mjs" ] && [ -f "$served/soul-client.json" ] || die "mcp: no served client (soul.mjs, soul-client.json) at $served"
  served=$(cd "$served" && pwd)
  client=$(node -p "require('$served/soul-client.json').version")
  rm -rf "$out"
  mkdir -p "$out/pkg" "$out/ops/proxy" "$out/origin"
  home=$(mktemp -d)
  env -i PATH="$PATH" SOULS_HOME="$home/.souls" HOME="$home" node "$served/soul.mjs" version > /dev/null \
    || { rm -rf "$home"; die "mcp: the served client $client did not unpack"; }
  root=$(find "$home/.souls/bin/client" -mindepth 1 -maxdepth 1 -type d -name "$client-*" | head -n 1)
  [ -n "$root" ] && [ -f "$root/src/mcp/server.mjs" ] || { rm -rf "$home"; die "mcp: the served client $client has no src/mcp/server.mjs"; }
  cp -R "$root" "$out/app"
  rm -rf "$home"
  cp "$pkg"/replica* "$out/pkg/"
  cp "$HERE/is-main.mjs" "$out/ops/"
  cp "$HERE/proxy/mcp-worlds.mjs" "$out/ops/proxy/"
  cp "$HERE/../origin/world-routes.mjs" "$HERE/../../../tools/world-launcher/world-machines.mjs" "$out/origin/"
  printf 'MCP_VERSION=%s\n' "$version" > "$out/version.env"
  # The client unpacks a person's home private (its folders 0700); the release unpacks mcp.tar as root, and the unit
  # runs as souls, which then could not read app/ and never answered (0.159's move: 000). Readable by all, written by none.
  chmod -R a+rX,go-w "$out"
}

# release.sh `appearance binding`'s tool (#6798), as each release (release.sh bundle, into ops/appearance) carries it:
# tools/world-launcher/canonical-appearance.mjs and every file it imports (the world compiler's sources), in the
# repository's layout, run by Node's own type stripping as in a checkout, since the host keeps no checkout of the
# release it moves to. The workspace packages it names (@souls/ground, @souls/generators) are node_modules/@souls/<name>
# links to their packages/ folders, as pnpm links them (Node strips no types under node_modules), and zod is vendored
# from packages/ground, where the release run's `pnpm install --filter @souls/ground` puts it; without it this stops.
appearance_files() {
  local out=${1:?appearance <out>}
  rm -rf "$out"
  mkdir -p "$out"
  APPEARANCE_BUILD="$HERE/vendored.mjs" APPEARANCE_REPO="$(cd "$HERE/../../.." && pwd)" APPEARANCE_OUT="$(cd "$out" && pwd)" node --input-type=module -e '
    import { mkdirSync, readFileSync, writeFileSync, existsSync, symlinkSync } from "node:fs";
    import { dirname, join, relative, resolve } from "node:path";
    const { APPEARANCE_BUILD: build, APPEARANCE_REPO: repo, APPEARANCE_OUT: out } = process.env;
    const { vendored } = await import(build);
    const ws = { "@souls/ground": "packages/ground", "@souls/generators": "packages/generators" };
    const files = new Set(["tools/world-launcher/canonical-appearance.mjs"]), todo = [...files], named = new Map();
    const add = (f) => { if (!files.has(f)) { files.add(f); if (/\.(mjs|ts)$/.test(f)) todo.push(f); } };
    while (todo.length) {
      const f = todo.pop(), text = readFileSync(join(repo, f), "utf8");
      for (const m of text.matchAll(/(?:\bfrom|\bimport)\s*\(?\s*["\x27](\.\.?\/[^"\x27]+)["\x27]/g)) {
        const dep = relative(repo, resolve(repo, dirname(f), m[1]));
        if (existsSync(join(repo, dep))) add(dep);
      }
      for (const m of text.matchAll(/^\s*(?:import|export)\b[^"\x27]*?\bfrom\s*["\x27]([^"\x27.\/][^"\x27]*)["\x27]|\bimport\(\s*["\x27]([^"\x27.\/][^"\x27]*)["\x27]\s*\)/gm)) {
        const spec = m[1] ?? m[2];
        if (spec.startsWith("node:")) continue;
        const name = spec.startsWith("@") ? spec.split("/").slice(0, 2).join("/") : spec.split("/")[0];
        if (ws[name]) {
          const pkg = JSON.parse(readFileSync(join(repo, ws[name], "package.json"), "utf8")), entry = pkg.exports?.["." + spec.slice(name.length)];
          if (typeof entry !== "string") throw Error(`appearance: ${f} imports ${spec}, which ${name} does not export`);
          add(join(ws[name], "package.json")); add(join(ws[name], entry));
        } else if (!named.has(name)) named.set(name, f);
      }
    }
    for (const f of files) { mkdirSync(dirname(join(out, f)), { recursive: true }); writeFileSync(join(out, f), readFileSync(join(repo, f))); }
    for (const [name, dir] of Object.entries(ws)) {
      if (!files.has(join(dir, "package.json"))) continue;
      mkdirSync(join(out, "node_modules", dirname(name)), { recursive: true });
      symlinkSync(relative(join(out, "node_modules", dirname(name)), join(out, dir)), join(out, "node_modules", name));
    }
    for (const [name, from] of named) {
      if (name !== "zod") throw Error(`appearance: ${from} imports ${name}, which this payload does not carry`);
      for (const [f, t] of Object.entries(vendored(name, "packages/ground/package.json", { strict: true }))) { mkdirSync(dirname(join(out, f)), { recursive: true }); writeFileSync(join(out, f), t); }
    }
    console.log(`appearance: ${files.size} files and ${named.size} vendored package(s) in ${out}`);
  ' || die "appearance: the binding tool could not be put together"
}

bundle() {
  local out=$1 bins=$2 page=$3 p
  [ -d "$page" ] || die "no page build at $page"
  mkdir -p "$out/bin" "$out/units"
  for p in "${PROGRAMS[@]}"; do install -m 755 "$bins/$(built "$p")" "$out/bin/$p"; done
  rm -rf "$out/web"
  origin_files "$out/origin"
  cp -R "$page" "$out/web"
  ops_files "$out/ops"
  if [ -n "${4:-}" ]; then cp -R "$4" "$out/templates"; fi
  rm -rf "$out/client"
  if [ -n "${5:-}" ]; then
    [ -f "$5/soul-client.json" ] || die "no served client at $5 (node v2/client/pin.mjs served --out <dir>)"
    cp -R "$5" "$out/client"
  fi
  cp "$HERE"/units/* "$out/units/"
  install -m 755 "$0" "$out/install.sh"
  echo "bundle: $(cd "$out" && find . -type f | wc -l | tr -d ' ') files in $out"
}

remote() {
  local action=$1 from=$2 target=${INSTALL_TARGET:?set INSTALL_TARGET to the machine to install on} cmd
  case $action in plan | apply | uninstall) ;; *) die "remote plan|apply|uninstall <bundle>" ;; esac
  [ -f "$from/install.sh" ] || die "$from is not a bundle"
  cmd="set -e; d=\$(mktemp -d); trap 'rm -rf \"\$d\"' EXIT; tar -xzf - -C \"\$d\"; bash \"\$d/install.sh\" $action --from \"\$d\""
  [ "$action" != uninstall ] || cmd="set -e; d=\$(mktemp -d); trap 'rm -rf \"\$d\"' EXIT; tar -xzf - -C \"\$d\"; bash \"\$d/install.sh\" uninstall"
  # shellcheck disable=SC2086 # INSTALL_SSH is a command with its options
  COPYFILE_DISABLE=1 tar -C "$from" -czf - . | ${INSTALL_SSH:-ssh -o BatchMode=yes -o ConnectTimeout=20} "$target" "$cmd"
}

main() {
  local cmd=${1:-plan} from=""
  shift || true
  while [ $# -gt 0 ]; do
    case $1 in
      --from)
        from=${2:-}
        shift
        ;;
      *) break ;;
    esac
    shift
  done
  case $cmd in
    plan)
      MODE=plan
      [ -n "$R" ] || machine
      preflight "${from:?plan --from <bundle>}"
      install_all "$from"
      [ "$CHANGES" -gt 0 ] && echo "plan: $CHANGES changes; nothing changed" || echo "plan: nothing to change"
      ;;
    apply)
      [ -z "$R" ] || die "INSTALL_ROOT is for plans only"
      [ "$(id -u)" = 0 ] || die "apply runs as root"
      MODE=apply
      machine
      preflight "${from:?apply --from <bundle>}"
      install_all "$from"
      echo "applied: $CHANGES changes (nothing started but $ALARMS, $COST_TIMER, $USAGE_TIMER and $HOST)"
      ;;
    uninstall)
      [ -z "$R" ] || die "INSTALL_ROOT is for plans only"
      [ "$(id -u)" = 0 ] || die "uninstall runs as root"
      MODE=apply
      uninstall
      echo "uninstalled: $CHANGES changes"
      ;;
    check) check ;;
    bundle) bundle "$@" ;;
    origin) origin_files "$@" ;;
    ops) ops_files "$@" ;;
    watch) watch_files "$@" ;;
    mcp) mcp_files "$@" ;;
    appearance) appearance_files "$@" ;;
    remote) remote "$@" ;;
    *) die "plan|apply|uninstall|check|bundle|origin|ops|watch|mcp|appearance|remote (see the top of $0)" ;;
  esac
}

main "$@"
