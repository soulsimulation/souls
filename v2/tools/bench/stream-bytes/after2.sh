#!/bin/bash
# stream-bytes-t3 farm job, second after run: v2/tools/ci.sh's worldd leg (view_out's tests read packed contexts),
# then the bench at 25 Souls alone (job.sh with SIZES=25, arm after25), which crashed in the first after run.
#   bash v2/tools/bench/stream-bytes/after2.sh    from the farm lane checkout, inside a farm job
set -uo pipefail
test -n "${CARGO_TARGET_DIR:-}" && test -n "${FARM_DATA:-}" || exit 2
date -u
if [ ! -e v2/target ]; then ln -s "$CARGO_TARGET_DIR" v2/target; fi
log="$FARM_DATA/stream-bytes-t3-ci2-worldd.log"
bash v2/tools/ci.sh worldd > "$log" 2>&1
echo "ci worldd exit $? log=$log"
grep -E "^v2: .* took|^test result:|FAILED|panicked at" "$log" | tail -40
date -u
SIZES=25 bash v2/tools/bench/stream-bytes/job.sh after25 || echo "bench job exit $?"
date -u; echo "after2 done"
