# SMOKE: NOT A RESULT. smoke-diagnose.mjs as one short job on the test farm. No install, build, world or write. Its one
# argument is the commit it must be run at. Every line it prints is marked.
set -euo pipefail
MARK="SMOKE: NOT A RESULT"
diagnose() {
  local names
  names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
  echo "jobs, by name, at $(date -u +%FT%TZ):"
  echo "$names"
  case "$names" in *rel0153*) echo "a release job is there: this job ends" && exit 7 ;; esac
  [ "$(echo "$names" | wc -l)" -le 4 ] || { echo "more than four jobs: this job ends" && exit 8; }
  test "$(git rev-parse HEAD)" = "$1"
  node tools/playtest/arena/new-engine/smoke-diagnose.mjs
  echo "done at $(date -u +%FT%TZ)"
}
diagnose "$@" 2>&1 | awk -v mark="$MARK" '{ print mark " | " $0; fflush() }'
