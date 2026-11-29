#!/usr/bin/env bash
# Runs the camera reel on another machine (one with idle cores and a GPU) and brings the results back:
#
#   tools/camera-reel/remote.sh <name> <run.mjs arguments…>
#   tools/camera-reel/remote.sh tuning-old --set tuning --variants old
#
# 1. pushes this checkout's HEAD to its branch on origin (commit first: only committed work runs there);
# 2. there: fetches that commit into the machine's clone, builds what changed (remote-setup.sh) and runs
#    `run.mjs --out <folder>/runs/<name> --jobs <jobs> <arguments>` detached, so a dropped connection loses nothing
#    (this follows its log and picks it up again; run the same command again to re-attach to a run still going);
# 3. streams the run back to .local/camera-reel/runs/<name>/ without the raw frames and the worlds' data: camera logs,
#    takes' records, aligned clips, side-by-sides, scene.json, report.json, run.log.
#
# The machine is named outside git, in .local/camera-reel/remote.env (or the environment):
#   REEL_SSH   the ssh command that reaches it, e.g. "ssh -p 2222 me@buildbox"            (required)
#   REEL_DIR   its folder for the reel, holding a clone of this repository at src/         (default camera-reel)
#   REEL_ENV   a file there sourced first: PATH for Node 22, cargo, caddy                  (default $REEL_DIR/env.sh)
#   REEL_CPUS  a taskset list the build, worlds and browsers are pinned to                 (default: not pinned)
#   REEL_JOBS  worlds at once                                                              (default 3)
#   REEL_SKIP  more names left there when streaming back, e.g. "aligned" (50 MB a take)    (default: none)
set -euo pipefail
root=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
[ -f "$root/.local/camera-reel/remote.env" ] && . "$root/.local/camera-reel/remote.env"
: "${REEL_SSH:?set REEL_SSH (see the top of this file)}"
dir=${REEL_DIR:-camera-reel} jobs=${REEL_JOBS:-3}
name=${1:?usage: remote.sh <name> <run.mjs arguments…>}; shift
[[ $name =~ ^[A-Za-z0-9._-]+$ ]] || { echo "name: letters, digits, . _ -"; exit 2; }
sha=$(git -C "$root" rev-parse HEAD) branch=$(git -C "$root" symbolic-ref --short HEAD)
git -C "$root" diff --quiet HEAD -- || echo "remote.sh: uncommitted changes stay here; $sha runs there" >&2
git -C "$root" push --quiet origin "HEAD:refs/heads/$branch"
args=$(printf ' %q' "$@") pin=${REEL_CPUS:+taskset -c $REEL_CPUS}
$REEL_SSH "bash -s" <<REMOTE
set -euo pipefail
. "${REEL_ENV:-$dir/env.sh}"
cd "$dir" && run="\$PWD/runs/$name"
if [ -f "\$run/pid" ] && kill -0 "\$(cat "\$run/pid")" 2>/dev/null; then echo "remote.sh: $name is still running; following it"; exit 0; fi
rm -rf "\$run" && mkdir -p "\$run"
cd src && git fetch --quiet origin "$branch" && git checkout --quiet --detach "$sha"
cat > "\$run/job.sh" <<JOB
set -uo pipefail
./tools/camera-reel/remote-setup.sh || { echo 1 > "\$run/exit"; exit 1; }
V2_BIN="\\\$PWD/v2/target/release" node tools/camera-reel/run.mjs --out "\$run" --jobs $jobs$args
echo \\\$? > "\$run/exit"
JOB
nohup setsid $pin bash "\$run/job.sh" > "\$run/run.log" 2>&1 < /dev/null &
echo \$! > "\$run/pid"
REMOTE
# follow the log to the run's end; a dropped connection is picked up again
until $REEL_SSH "test -f $dir/runs/$name/exit"; do
  $REEL_SSH "tail -n +1 --pid=\$(cat $dir/runs/$name/pid) -f $dir/runs/$name/run.log" || sleep 20
done
code=$($REEL_SSH "cat $dir/runs/$name/exit")
out="$root/.local/camera-reel/runs/$name"
skip=; for x in ${REEL_SKIP:-}; do skip+=" --exclude=$x"; done
mkdir -p "$out"
$REEL_SSH "tar -C $dir/runs/$name --exclude='*.frames' --exclude=_worlds --exclude=pid --exclude=job.sh$skip -cf - ." | tar -xf - -C "$out"
echo "remote.sh: $name ended $code; results in .local/camera-reel/runs/$name/ (the raw frames stay there, in $dir/runs/$name)"
exit "$code"
