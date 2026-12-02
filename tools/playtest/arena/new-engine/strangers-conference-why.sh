sha256sum "$0"
# WORK IN PROGRESS, removed before the pull request is ready: reads why #5380's one conference run was judged as it was.
# Reads only that run's two saved files in this lane's job folder and prints, of each reason the judge gave, only the
# judge's own fixed words (anything else is printed as "other"), and of the record, counts and true or false. Writes,
# builds, starts and deletes nothing.
set -euo pipefail
R=$FARM_DATA/conf-land-5380/run
[ "$FARM_LANE" = 5380-conf-land ] || { echo "STOP: the lane is not 5380-conf-land"; exit 3; }
[ -f "$R/strangers.json" ] && [ -f "$R/conference-record.json" ] || { echo "STOP: the run's files are not there"; exit 3; }
node --input-type=module - "$R/strangers.json" "$R/conference-record.json" <<"EOF"
import { readFileSync } from "node:fs";
const FIXED = [
  "no entry that made a speaker was read", "nobody was ever the speaker", "no Soul to read",
  "fewer than two polls with the stream's pointer", "the stream's pointer was not read whole", "the world is asleep",
  "the newest part was not played", "the stream went on to another generation between the last two polls",
  "the newest part went back between the last two polls", "the pointer's world time did not move on between the last two polls",
  "what the stream shows did not move on between the last two polls", "the stream broke between the last readings",
  "the stream said nothing after an error", "a reading, or an activity's members, is missing", "the body, its place or its links",
  "in two polls and all between them", "no part was read", "a Soul's body was never read", "some of the stream was not read",
  "a place could not be worked out", "the record could not be read",
  "a missing part", "entries not read", "a whole new copy", "error", "a message not read",
];
const said = (s) => (typeof s !== "string" ? "not shown" : FIXED.includes(s) ? s : FIXED.includes(s.split(":")[0]) ? s.split(":")[0] + ": (a Soul)" : "other");
const r = JSON.parse(readFileSync(process.argv[2], "utf8")), rec = JSON.parse(readFileSync(process.argv[3], "utf8"));
for (const [k, x] of Object.entries(r.verdict?.rules ?? {})) console.log("rule " + k + ": " + said(x?.result) + " / " + said(x?.why));
for (const w of r.verdict?.moves?.why ?? []) console.log("moves not all read: " + said(w));
const rows = Array.isArray(rec.rows) ? rec.rows : [];
const n = (t) => rows.filter((x) => x?.t === t).length;
console.log("record rows: parts " + n("part") + ", polls " + n("poll") + ", breaks " + n("break"));
const whys = {};
for (const x of rows) if (x?.t === "break") whys[said(x.why)] = (whys[said(x.why)] ?? 0) + 1;
for (const [k, v] of Object.entries(whys)) console.log("break: " + k + " x" + v);
const readings = rows.filter((x) => x?.reading);
console.log("readings " + readings.length + ", with the lecture " + readings.filter((x) => x.reading.lecture).length + ", souls in the record " + (Array.isArray(rec.souls) ? rec.souls.length : "not shown"));
const polls = rows.filter((x) => x?.t === "poll").slice(-2).map((x) => x.stream);
for (const [i, s] of polls.entries()) {
  if (!s) { console.log("poll " + (i + 1) + " of the last two: no pointer"); continue; }
  console.log("poll " + (i + 1) + " of the last two: asleep " + (s.asleep === true) + ", newest played " + (s.played === s.newest && s.newest !== null) + ", newest is a number " + Number.isInteger(s.newest) + ", world time a number " + Number.isSafeInteger(s.world) + ", through a number " + Number.isSafeInteger(s.through) + ", generation a string " + (typeof s.generation === "string" && s.generation.length > 0));
}
if (polls.length === 2 && polls[0] && polls[1]) console.log("between them: same generation " + (polls[0].generation === polls[1].generation) + ", world moved on " + (polls[1].world > polls[0].world) + ", through moved on " + (polls[1].through > polls[0].through));
EOF
