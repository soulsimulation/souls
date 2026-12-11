#!/usr/bin/env bash
set -euo pipefail
exec python3 "$(dirname "$0")/job-temp.py" --root "${SOULS_TEMP_ROOT:?}" runner-end
