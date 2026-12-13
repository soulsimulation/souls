#!/usr/bin/env bash
# #8105: under a real systemd, a world the kernel kills for memory three times within 30 minutes is held and stays
# stopped; a plain start (what a reboot does) leaves it held; world-start.sh brings it back; a world that crashes as often
# and one that is restarted as often are not held, and a neighbour's process never changes.
#
# Runs as an unprivileged user with a user systemd manager (systemd 254 or later, cgroup v2), on Linux: it installs the
# repo's worldd@.service as a user unit, unchanged, with a drop-in that says where the supervisor and the worlds are and
# a small memory cap. The worlds are stand-ins for worldd that say READY=1 and then leak, crash or run. Build first:
#   cargo build -p supervisor && O1_SUPERVISOR=<target>/debug/supervisor bash tools/ops/o1-hold.sh      (from v2/)
# Prints one row per check and exits non-zero when one misses. Nothing it prints names the machine.
set -euo pipefail
: "${O1_SUPERVISOR:?set O1_SUPERVISOR to a built supervisor}"
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UNITS=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
[ -e "$UNITS/worldd@.service" ] && { echo "o1-hold: a user worldd@.service is already installed; not touching it" >&2; exit 2; }
ROOT=$(mktemp -d "${TMPDIR:-/tmp}/o1-hold.XXXXXX")
export WORLDS_ROOT=$ROOT/worlds-root SOULS_LIB=$ROOT/lib
name() { printf '%s-%s-0' "$(printf "$1%.0s" $(seq 32))" "$(printf '0%.0s' $(seq 31))1"; }
LEAKS=$(name a) CRASHES=$(name b) RUNS=$(name c)
FAIL=0
user() { systemctl --user "$@"; }
prop() { user show -p "$2" --value "worldd@$1.service"; }

cleanup() {
  for w in "$LEAKS" "$CRASHES" "$RUNS"; do
    user stop "worldd@$w.service" 2> /dev/null || true
    user reset-failed "worldd@$w.service" 2> /dev/null || true
  done
  rm -rf "$UNITS/worldd@.service.d/o1-hold.conf" "$UNITS/worldd@.service" "$ROOT"
  rmdir "$UNITS/worldd@.service.d" 2> /dev/null || true
  user daemon-reload
}
trap cleanup EXIT

mkdir -p "$UNITS/worldd@.service.d" "$SOULS_LIB" "$ROOT/bin" "$WORLDS_ROOT/worlds"
install -m 755 "$O1_SUPERVISOR" "$SOULS_LIB/supervisor"
install -m 644 "$HERE/units/worldd@.service" "$UNITS/worldd@.service"
cat > "$UNITS/worldd@.service.d/o1-hold.conf" << CONF
[Service]
Environment=WORLDS_ROOT=$WORLDS_ROOT
EnvironmentFile=
ExecStart=
ExecStart=$SOULS_LIB/supervisor launch %i
ExecStartPost=
ExecStartPost=-$SOULS_LIB/supervisor ready %i
ExecStopPost=
ExecStopPost=-$SOULS_LIB/supervisor exited %i
MemoryMax=64M
CONF
# world-start.sh calls the system's systemctl: here, the user's.
printf '#!/bin/sh\nexec %s --user "$@"\n' "$(command -v systemctl)" > "$ROOT/bin/systemctl"
chmod 755 "$ROOT/bin/systemctl"

# The stand-in for worldd: ready, then what the file `does` in its state folder says.
cat > "$ROOT/worldd" << 'PY'
#!/usr/bin/env python3
import os, socket, sys, time
state = sys.argv[sys.argv.index("--dir") + 1]
say = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
to = os.environ["NOTIFY_SOCKET"]
to = "\0" + to[1:] if to[0] == "@" else to
say.sendto(b"READY=1", to)
kept = []
while True:
    say.sendto(b"WATCHDOG=1", to)
    time.sleep(0.2)
    does = open(os.path.join(state, "does")).read().strip()
    if does == "crash":
        sys.exit(1)
    if does == "leak":
        kept.append(bytearray(os.urandom(1 << 20)) * 16)
PY
build=$("$SOULS_LIB/supervisor" hash "$ROOT/worldd")
mkdir -p "$WORLDS_ROOT/builds/$build"
install -m 755 "$ROOT/worldd" "$WORLDS_ROOT/builds/$build/worldd"
for pair in "$LEAKS leak" "$CRASHES crash" "$RUNS run"; do
  mkdir -p "$WORLDS_ROOT/worlds/${pair% *}"
  echo "${pair#* }" > "$WORLDS_ROOT/worlds/${pair% *}/does"
  "$SOULS_LIB/supervisor" pin "${pair% *}" "$build"
done
user daemon-reload

record() { cat "$WORLDS_ROOT/health/$1.log" 2> /dev/null || true; }
count() { record "$1" | grep -cE "^[0-9]+ $2" || true; }
state() { "$SOULS_LIB/supervisor" health "$1" | sed -n 's/.*"state":"\([^"]*\)".*/\1/p'; }
unit() { echo "$(prop "$1" ActiveState) $(prop "$1" ExecMainStatus)"; }
until_() { local n=0; until eval "$1"; do n=$((n + 1)); [ "$n" -lt "$2" ] || return 1; sleep 0.5; done; }
check() { if [ "$2" = "$3" ]; then echo "pass | $1 | $2"; else echo "MISS | $1 | $2, not $3"; FAIL=1; fi; }

user start "worldd@$RUNS.service"
user start "worldd@$CRASHES.service" "worldd@$LEAKS.service" || true
until_ '[ "$(state "$LEAKS")" = held ]' 120 || true
check "killed for memory, by the unit's own result" "$(count "$LEAKS" 'exit oom-kill ')" 3
check "then held: the unit and its exit" "$(unit "$LEAKS")" "failed 76"
check "its reason" "$("$SOULS_LIB/supervisor" health "$LEAKS" | sed -n 's/.*"last_exit":"\([^"]*\)".*/\1/p')" \
  "held: oom-kill: killed for memory 3 times within 30 min"
starts=$(count "$LEAKS" start)
sleep 35   # longer than the unit's longest restart delay, 29 s
check "35 s on: no other start" "$(count "$LEAKS" start)" "$starts"
user reset-failed "worldd@$LEAKS.service"
user start "worldd@$LEAKS.service" 2> /dev/null || true
until_ '[ "$(prop "$LEAKS" ActiveState)" = failed ]' 20 || true
check "a plain start, as at a reboot: refused, held" "$(unit "$LEAKS") $(state "$LEAKS")" "failed 76 held"
for _ in 1 2 3 4; do user restart "worldd@$RUNS.service"; done
check "a world restarted four times by hand" "$(state "$RUNS") $(count "$RUNS" 'exit ')" "running 0"
pid=$(prop "$RUNS" MainPID)
crashes=$(count "$CRASHES" 'exit exit-code ')
check "a world that crashed three times or more is tried again" \
  "$([ "$crashes" -ge 3 ] && [ "$(state "$CRASHES")" != held ] && echo yes || echo "no, $crashes crashes")" yes
echo run > "$WORLDS_ROOT/worlds/$LEAKS/does"
PATH=$ROOT/bin:$PATH bash "$HERE/world-start.sh" "$LEAKS" > "$ROOT/said"
check "world-start.sh lets it go and it serves" "$(unit "$LEAKS") $(state "$LEAKS")" "active 0 running"
echo leak > "$WORLDS_ROOT/worlds/$LEAKS/does"
until_ '[ "$(state "$LEAKS")" = held ]' 120 || true
check "still leaking: held again after three more kills" "$(count "$LEAKS" 'exit oom-kill ') $(state "$LEAKS")" "6 held"
check "the neighbour's process through the second hold" "$(prop "$RUNS" MainPID)" "$pid"
exit $FAIL
