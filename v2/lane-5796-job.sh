#!/usr/bin/env bash
# #5796 lane job on the test farm (temporary: removed before the PR is ready). Run from the lane checkout's root.
# Writes only its own new folder under $FARM_DATA (logs, the Eden facts file), the lane's build folder and the
# checkout's node_modules. Prints each step's exit code and its test result lines.
set -u
out="$FARM_DATA/5796-seated-reach-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir "$out" || exit 2
echo "out: $out"
root="$(pwd)"
cd v2 || exit 2
step() {
  local name="$1"; shift
  "$@" > "$out/$name.log" 2>&1
  local code=$?
  echo "== $name exit $code"
  grep -E "^test result:|^test .* FAILED|^failures:|panicked at|^error" "$out/$name.log" | head -40
}
step fmt cargo fmt --check -p skills -p sim -p worldd
sed -n '1,80p' "$out/fmt.log"
step worldd cargo test -p worldd --tests --no-fail-fast
grep -E "^test result:" "$out/worldd.log" | cut -d. -f1-3 | sort | uniq -c
echo "== job end $(date -u +%H:%M:%SZ)"
