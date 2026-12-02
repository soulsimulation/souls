#!/usr/bin/env bash
# World jump probe, job 3 (2 Dec), run from v2/ inside farm-exec: reads only. Job 2's fine samples over FROM..TO
# minutes, its world log's rare lines, and the 2 Dec gateway soak's kept run folder (its minutes over the same window).
set -u
O=$(dirname "$(dirname "$FARM_DATA")")/gateway-soak-20261202
R=$FARM_DATA/world-jump-20261202/soak
echo "== job 2 window ${FROM:?}..${TO:?}"
node tools/soak/jump/fine-window.mjs "$R" "$FROM" "$TO"
echo "== job 2 worldd.log: $(wc -l < "$R/worldd.log") lines; rare lines"
awk '{ k = $0; gsub(/[0-9]+/, "#", k); k = substr(k, 1, 160); n[k]++; l[NR] = $0; p[NR] = k } END { for (i = 1; i <= NR; i++) if (n[p[i]] <= 3) print i ": " substr(l[i], 1, 250) }' "$R/worldd.log" | head -60
echo "== old run folder"
ls -la "$O/run"
for f in "$O/run"/*/minutes.jsonl "$O/run"/minutes.jsonl; do
  [ -f "$f" ] || continue
  echo "-- $f"
  node tools/soak/jump/old.mjs "$(dirname "$f")" "$FROM" "$TO"
done
