sha256sum "$0"
# WORK IN PROGRESS, removed before the pull request is ready: reads #5720's one conference run (made by
# conference-5720-job.sh in this lane's job folder) and prints (1) each rule's reason, with every id written as <id>,
# and (2) a few of its public stream's parts, each as its number and its bytes in base64, for the test's fixture.
# Every part is first read with the judge's own reader. Writes, builds, starts and deletes nothing.
set -euo pipefail
R=$FARM_DATA/5720-judge-stream/run
[ "$FARM_LANE" = 5720-judge-stream ] || { echo "STOP: the lane is not 5720-judge-stream"; exit 3; }
[ -f "$R/strangers.json" ] && [ -f "$R/world/world/views/world.json" ] || { echo "STOP: the run's files are not there"; exit 3; }
node --input-type=module - "$R" "$PWD" <<"EOF"
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
const [R, S] = process.argv.slice(2);
const mask = (s) => String(s).replace(/[0-9a-f]{16,}(-[0-9]+)?/g, "<id>").replace(/\/[^\s,)]+/g, "<path>").slice(0, 400);
const v = JSON.parse(readFileSync(join(R, "strangers.json"), "utf8")).verdict;
for (const [k, x] of Object.entries(v.rules)) console.log("WHY " + k + ": " + x.result + " / " + mask(x.why));
const views = join(R, "world/world/views"), stream = JSON.parse(readFileSync(join(views, "world.json"), "utf8")).stream;
// the stream's path is the world folder's (READ from the first try of this script on 2 Dec: it starts with views/)
const top = join(views, "..", String(stream)), g = join(top, "g");
console.log("stream folder there: " + statSync(top, { throwIfNoEntry: false })?.isDirectory() + ", g there: " + statSync(g, { throwIfNoEntry: false })?.isDirectory());
const parts = (d) => readdirSync(d).filter((f) => /^[0-9]+$/.test(f)).map(Number).sort((a, b) => a - b);
const gens = readdirSync(g).map((n) => join(g, n)).filter((p) => statSync(p).isDirectory()).sort((a, b) => parts(b).length - parts(a).length);
console.log("generations " + gens.length + ", parts in the largest " + (gens[0] ? parts(gens[0]).length : 0));
const { partReader } = await import(pathToFileURL(join(S, "tools/playtest/arena/new-engine/strangers-conference.mjs")).href);
const entriesOf = await partReader(), d = gens[0], first = {}, chosen = new Set(parts(d).slice(0, 4));
let bad = 0, entries = 0;
for (const k of parts(d)) {
  let rows;
  try { rows = entriesOf(readFileSync(join(d, String(k)))); } catch { bad++; continue; }
  entries += rows.length;
  for (const r of rows) for (const h of ["links", "unlinks", "sets", "poses", "events"]) if (r[h].length && first[h] === undefined) { first[h] = k; chosen.add(k); }
}
console.log("parts read " + (parts(d).length - bad) + ", not read " + bad + ", entries " + entries + ", first part with each: " + JSON.stringify(first));
for (const k of [...chosen].sort((a, b) => a - b)) console.log("PART " + k + " " + readFileSync(join(d, String(k))).toString("base64"));
EOF
