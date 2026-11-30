# The world-log reader's known answers (world-log-known.mjs) as one short job on the test farm. No install, build, world
# or write: the reader needs only node. Its one argument is the commit it must be run at.
set -euo pipefail
NAMES=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
echo "jobs, by name, at $(date -u +%FT%TZ):"
echo "$NAMES"
case "$NAMES" in *rel0153*) echo "a release job is there: this job ends" && exit 7 ;; esac
[ "$(echo "$NAMES" | wc -l)" -le 4 ] || { echo "more than four jobs: this job ends" && exit 8; }
test "$(git rev-parse HEAD)" = "$1"
node --test tools/playtest/arena/new-engine/world-log.test.mjs
node tools/playtest/arena/new-engine/world-log-known.mjs
echo "done at $(date -u +%FT%TZ)"
