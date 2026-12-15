#!/bin/bash
# All web unit tests, including TSX; browser walks are the separately owned GPU gate.
# With a leg number (`web-suite.sh <leg>`, CI's web-<leg> jobs, #8363) it runs only that leg's share of the same files and
# CPU checks, as .github/scripts/test-legs.mjs splits them; every leg together runs exactly what no argument runs.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
LEG="${1:-}"
files=()
while IFS= read -r file; do files+=("$file"); done < <(git ls-files apps/web/src apps/web/test | LC_ALL=C sort | { grep -E '\.test\.(ts|tsx|mjs|js)$' || true; })
# grep -E, not sed's \| alternation: BSD sed (macOS) reads \| literally and matched nothing (#6649).
[ "${#files[@]}" -gt 0 ] || { echo 'web-suite.sh: no web unit test files under apps/web/src or apps/web/test; refusing an empty run' >&2; exit 1; }
checks=()
while IFS= read -r check; do checks+=("$check"); done < <(node -e 'for (const f of require(process.argv[1]).cpu) console.log(f)' "$ROOT/tools/test-harness/web-checks.json")
if [ -n "$LEG" ]; then
  share="$(node .github/scripts/test-legs.mjs web "$LEG")"
  files=(); checks=()
  while IFS= read -r f; do
    case "$f" in
      apps/web/test/*.cpu.mjs) checks+=("${f#apps/web/test/}") ;;
      ?*) files+=("$f") ;;
    esac
  done <<< "$share"
  echo "web leg $LEG: ${#files[@]} test files, ${#checks[@]} CPU checks"
  [ "${#files[@]}" -gt 0 ] || { echo "web-suite.sh: web leg $LEG has no unit test files; refusing an empty run" >&2; exit 1; }
fi
reporters=(--test-reporter=tap)
if [ -n "${SUITE_COVERAGE_DIR:-}" ]; then
  reporters+=(--test-reporter="$ROOT/tools/test-harness/file-reporter.mjs" --test-reporter-destination=stdout --test-reporter-destination="$SUITE_COVERAGE_DIR/V4-web-files.jsonl")
fi
status=0
node --import="$ROOT/tools/test-harness/web-loader.mjs" --test "${reporters[@]}" --test-concurrency=1 "${files[@]}" || status=$?
# #6363: the CPU check scripts of apps/web/test (tools/test-harness/web-checks.json `cpu`), one at a time, with the same
# loader. A script fails on a non-zero exit or on a line that starts `skip:` (a check that cannot run is not a pass).
for check in ${checks[@]+"${checks[@]}"}; do
  out="$(mktemp)"
  if node --import="$ROOT/tools/test-harness/web-loader.mjs" "apps/web/test/$check" >"$out" 2>&1 && ! grep -q '^skip:' "$out"; then
    echo "web-check ok: $check"
  else
    cat "$out"; echo "web-check FAILED: $check" >&2; status=1
  fi
  rm -f "$out"
done
exit "$status"
