#!/usr/bin/env bash
# World jump probe, job 1 (2 Dec), run from v2/ inside farm-exec: read the 2 Dec gateway soak's kept run folder
# (read only), then build release worldd, gatewayd and driver, and a heap-count worldd, into this job's own folder.
set -u
echo "FARM_DATA=$FARM_DATA"
echo "CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
O=$FARM_DATA/gateway-soak-20261202
J=$FARM_DATA/world-jump-20261202
echo "== old soak folder: $O"
ls -la "$O"
ls -la "$O/w"
cat "$O/declared.txt" "$O/hours.txt"
cut -c1-250 "$O/soak.log"
echo "== old minutes"
node tools/soak/jump/old.mjs "$O" 1 125
echo "== old worldd.log: $(wc -l < "$O/worldd.log") lines, $(wc -c < "$O/worldd.log") bytes"
echo "-- patterns (digits as #), top 50"
sed -E 's/[0-9]+/#/g' "$O/worldd.log" | cut -c1-160 | sort | uniq -c | sort -rn | head -50
echo "-- lines whose pattern is seen at most 3 times"
sed -E 's/[0-9]+/#/g' "$O/worldd.log" | cut -c1-160 | sort | uniq -c | awk '$1 <= 3' | wc -l
awk '{ k = $0; gsub(/[0-9]+/, "#", k); k = substr(k, 1, 160); n[k]++; l[NR] = $0; p[NR] = k } END { for (i = 1; i <= NR; i++) if (n[p[i]] <= 3) print i ": " substr(l[i], 1, 250) }' "$O/worldd.log" | head -120
echo "== facts candidates"
for f in "$O"/*.json "$O"/*facts*; do [ -f "$f" ] && sha256sum "$f"; done
echo "== build"
mkdir -p "$J/bin"
cargo build --locked --release -p worldd -p gatewayd -p driver || exit 1
cp "$CARGO_TARGET_DIR/release/worldd" "$CARGO_TARGET_DIR/release/gatewayd" "$CARGO_TARGET_DIR/release/driver" "$J/bin/"
cargo build --locked --release -p worldd --features heap-count || exit 1
cp "$CARGO_TARGET_DIR/release/worldd" "$J/bin/worldd-count"
ls -la "$J/bin"
sha256sum "$J/bin/"*
echo "commit $(git rev-parse HEAD)"
