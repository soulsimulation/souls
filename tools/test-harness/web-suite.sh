#!/bin/bash
# All web unit tests, including TSX; browser walks are the separately owned GPU gate.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
files=()
while IFS= read -r file; do files+=("$file"); done < <(git ls-files apps/web/src apps/web/test | LC_ALL=C sort | { grep -E '\.test\.(ts|tsx|mjs|js)$' || true; })
# grep -E, not sed's \| alternation: BSD sed (macOS) reads \| literally and matched nothing (#6649).
[ "${#files[@]}" -gt 0 ] || { echo 'web-suite.sh: no web unit test files under apps/web/src or apps/web/test; refusing an empty run' >&2; exit 1; }
reporters=(--test-reporter=tap)
if [ -n "${SUITE_COVERAGE_DIR:-}" ]; then
  reporters+=(--test-reporter="$ROOT/tools/test-harness/file-reporter.mjs" --test-reporter-destination=stdout --test-reporter-destination="$SUITE_COVERAGE_DIR/V4-web-files.jsonl")
fi
exec node --import="$ROOT/tools/test-harness/web-loader.mjs" --test "${reporters[@]}" --test-concurrency=1 "${files[@]}"
