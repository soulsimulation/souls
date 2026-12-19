#!/usr/bin/env bash
set -euo pipefail
: "${SOULS_TEMP_ROOT:?set a private temporary root for this runner user}"
# A compiler-cache server outlives jobs: it must never inherit their TMPDIR.
mkdir -p "$SOULS_TEMP_ROOT/cache-tmp"
if command -v sccache >/dev/null; then
  TMPDIR="$SOULS_TEMP_ROOT/cache-tmp" sccache --start-server >/dev/null 2>&1 || true
fi
exec python3 "$(dirname "$0")/job-temp.py" --root "$SOULS_TEMP_ROOT" runner-start
