#!/usr/bin/env bash
# Start a world's process; it runs its pinned build and catches up the ticks it owes. A world held for being killed for
# memory (#8105) is let go first: a plain `systemctl start` leaves it held.
. "$(dirname "$0")/world-lib.sh"
world_arg "${1:-}" "start the world's process on its pinned build"
run "$LIB/supervisor" unhold "$WORLD" || echo "no hold was let go (an older supervisor, or its record was not written)"
run systemctl start "worldd@$WORLD"
undo "bash v2/tools/ops/world-stop.sh $WORLD"
