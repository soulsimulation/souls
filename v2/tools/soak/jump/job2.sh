#!/usr/bin/env bash
# World jump probe, job 2 (2 Dec), run from v2/ inside farm-exec after job 1: read the 2 Dec gateway soak's kept run
# folder (read only), take its Eden facts file (checked by its sha256), then the same soak (HOURS=2, 1,000 agents) on
# this commit's heap-count worldd with fine.mjs sampling every 10 s, all in this job's own folder.
set -u
O=$(dirname "$(dirname "$FARM_DATA")")/gateway-soak-20261202
J=$FARM_DATA/world-jump-20261202
R=$J/soak
echo "old $O job $J"
ls -la "$O"
cat "$O/declared.txt" "$O/hours.txt"
cut -c1-250 "$O/soak.log"
echo "== old minutes"
node tools/soak/jump/old.mjs "$O" 1 125
echo "== old worldd.log: $(wc -l < "$O/worldd.log") lines, $(wc -c < "$O/worldd.log") bytes; patterns (digits as #), top 40"
sed -E 's/[0-9]+/#/g' "$O/worldd.log" | cut -c1-160 | sort | uniq -c | sort -rn | head -40
echo "-- rare lines (pattern seen at most 3 times)"
awk '{ k = $0; gsub(/[0-9]+/, "#", k); k = substr(k, 1, 160); n[k]++; l[NR] = $0; p[NR] = k } END { for (i = 1; i <= NR; i++) if (n[p[i]] <= 3) print i ": " substr(l[i], 1, 250) }' "$O/worldd.log" | head -120
echo "== facts"
F=
for f in "$O"/*.json "$O"/*.facts* "$O"/facts* ../../../gateway-soak-20261202/src/.local/import-eden/*.json; do
  [ -f "$f" ] || continue
  s=$(sha256sum "$f" | cut -c1-64); echo "$s $f"
  case "$s" in c0e1bb2b*) F=$f ;; esac
done
[ -n "$F" ] || { echo "no facts file with sha c0e1bb2b in the old folder: stopping"; exit 3; }
mkdir -p "$J/bin-count" "$R"
cp "$F" "$J/facts.json"
cp "$J/bin/worldd-count" "$J/bin-count/worldd"
cp "$J/bin/gatewayd" "$J/bin/driver" "$J/bin-count/"
sha256sum "$J/facts.json" "$J/bin-count/"*
echo "== soak $(date -u +%FT%TZ)"
node tools/soak/jump/fine.mjs "$R" "$R/w" 10 &
FP=$!
HOURS=2 AGENTS=1000 SEED=1 WORLD_CPUS=36-46 DRIVER_CPUS=47 BIN=$J/bin-count bash tools/soak/soak.sh "$R" "$J/facts.json"
echo "soak exit $? $(date -u +%FT%TZ)"
kill "$FP"
node tools/soak/collect.mjs "$R" --from 1
node tools/soak/jump/fine-read.mjs "$R"
