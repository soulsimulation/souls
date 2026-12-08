#!/usr/bin/env bash
# A planned stop: the world's process ends, its data stays, no alert is sent (a stopped world is healthy).
# The alarm daemon is told before and after the stop (#6377): a world it holds asleep is then no longer asleep, so an
# intent at its gateway does not start it again. After too: a world that set its alarm between the first word and its
# end would be held asleep again. Best effort: a daemon that is not running holds no alarm to act on.
. "$(dirname "$0")/world-lib.sh"
world_arg "${1:-}" "stop the world's process; its data stays"
tell() { run "$LIB/supervisor" stopped "$WORLD" || echo "the alarm daemon was not told (not running?)"; }
tell
run systemctl stop "worldd@$WORLD"
tell
undo "bash v2/tools/ops/world-start.sh $WORLD"
