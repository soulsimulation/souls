#!/usr/bin/env bash
# Temporary (#8754): the probe on the district with the card table in its hall.
set -uo pipefail
ls -la .local/facts/facts.json || exit 1
cd v2 && PROBE_FACTS=$PWD/../.local/facts/facts.json cargo test -q -p worldd --test probe_8754 -- --nocapture 2>&1
