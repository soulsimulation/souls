# #5658: reads one kept run's world log again through the checked reader (world-log.mjs), on the test farm, and prints
# its refusals (the fixed fields only, with a held-up crew's ids of what was in its way), its pass counts and each listed
# record (world-log.mjs EVENTS: time, node, who acted, its order's verb, its fields as ids, numbers and fixed names). It builds nothing, starts nothing and writes nothing.
#   bash tools/playtest/arena/new-engine/world-log-again-job.sh <run name>
set -euo pipefail
[[ "${1:-}" =~ ^[a-z0-9]{1,6}$ ]] || { echo "no run name"; exit 2; }
[ "${FARM_LANE:-}" = 5658-build ] || { echo "the lane is not 5658-build"; exit 3; }
node --input-type=module -e '
import { readFileSync } from "node:fs";
const { readWorldLog } = await import(process.argv[1] + "/tools/playtest/arena/new-engine/world-log.mjs");
const { namesInSource } = await import(process.argv[1] + "/tools/playtest/rack-bay/raise-check.mjs");
const w = readWorldLog(readFileSync(process.argv[2]), { codes: namesInSource() });
console.log("read:", w.read, w.why ?? "", "| by code:", JSON.stringify(w.byCode ?? null), "| passes:", JSON.stringify(w.passes ?? null));
for (const l of w.passes?.landings ?? []) console.log("landed-on", JSON.stringify(l));
for (const e of w.events ?? []) console.log("event", JSON.stringify(e));
for (const r of w.refusals ?? []) console.log(JSON.stringify(r));
' "$PWD" "$FARM_DATA/$1/r/world/world/world/log"
