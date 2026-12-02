sha256sum "$0"
# WORK IN PROGRESS, removed before the pull request is ready: the one test-farm job of #5720.
# 1. Reads #5380's kept conference record (numbers only): how far each Soul's body was from the lecture.
# 2. Builds, then one run of the conference case with the stream taps fixed (four fake minds, unchanged policy).
# 3. The judge result; the record's breaks by their fixed words; each seat's look lines that list the lecture.
# 4. Reads every part of the run's public stream with the judge's own reader, and copies a few parts' bytes to
#    $D/fixture for the test's fixture (copies only, in this job's folder).
# Run by farm-exec in the lane checkout as `bash tools/playtest/arena/new-engine/conference-5720-job.sh`.
# WANT is the pushed head the run is of; the checkout is one commit after it, which adds only this file.
set -euo pipefail
set -C
WANT=51edc45f61f96cf82d3a534cbed04366de7e9ccd
JOB=tools/playtest/arena/new-engine/conference-5720-job.sh
D=$FARM_DATA/5720-judge-stream
OLD=$FARM_DATA/conf-land-5380/run
S=$PWD
R=$D/run
stop() { echo "STOP: $*"; exit 3; }

echo "== $(date -u) start"
[ "$FARM_LANE" = 5720-judge-stream ] || stop "the lane is not 5720-judge-stream"
[[ "$WANT" =~ ^[0-9a-f]{40}$ ]] || stop "the commit is not filled in"
[ "$(git rev-parse HEAD^)" = "$WANT" ] || stop "the checkout is not one commit after the wanted commit"
[ "$(git diff --name-only HEAD^ HEAD)" = "$JOB" ] || stop "the commit after the wanted one changes more than this job"
[ -z "$(git status --porcelain)" ] || stop "the checkout has changes"
[ ! -e "$D" ] || stop "the job folder is already there: this run is made once"
echo "the checkout's path goes through a link: $([ "$PWD" != "$(pwd -P)" ] && echo yes || echo no)"

echo "== farm jobs after getting a slot (lane names only)"
names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d" " -f3 | sort | uniq -c)
echo "$names"
# a job holding a slot shows 3 processes, one waiting for a slot shows 1 (READ from this list on 2 Dec)
[ "$(echo "$names" | awk '$1 >= 3' | wc -l)" -le 4 ] || stop "more than 4 lanes hold a slot"
case "$names" in *" rel"*) stop "a release job is listed" ;; esac

echo "== settings that could change the run (names only)"
for name in $(compgen -e); do
  case "$name" in
    SOULS_ENGINE_BUILDS) echo "allowed: $name" ;;
    SOULS_* | WORLDD_* | DIRECTORY* | GATEWAYD_* | V2_* | ANTHROPIC_* | CLAUDE_* | ORIGIN_* | AGENTS_* | AUTH_* | CLERK_* | AWS_* | R2_* | S3_* | STREAM_* | SIM_* | \
      CI | CADDY | CADDY_* | NODE_OPTIONS | NODE_PATH | NODE_EXTRA_CA_CERTS | NOTIFY_SOCKET | RUSTFLAGS | CARGO_ENCODED_RUSTFLAGS | *_PROXY | *_proxy)
      stop "a setting is there that must not be: $name" ;;
  esac
done

mkdir "$D"
mkdir "$D/tmp" "$D/build" "$D/home" "$D/fixture"

echo "== #5380's kept record: each Soul's body from the lecture (numbers only)"
if [ -f "$OLD/conference-record.json" ]; then
node --input-type=module - "$OLD/conference-record.json" <<"EOF"
import { readFileSync } from "node:fs";
const rec = JSON.parse(readFileSync(process.argv[2], "utf8"));
const rows = (Array.isArray(rec.rows) ? rec.rows : []).filter((r) => r && r.reading && r.reading.souls);
console.log("readings " + rows.length + ", with the lecture " + rows.filter((r) => r.reading.lecture).length);
const souls = Array.isArray(rec.souls) ? rec.souls : [];
souls.forEach((s, i) => {
  const m = rows.map((r) => r.reading.souls[s]).filter((b) => b && Number.isSafeInteger(b.awayUm)).map((b) => Math.round(b.awayUm / 1000));
  const own = rows.map((r) => r.reading.souls[s]).filter((b) => b && b.links !== null).length;
  console.log("soul " + (i + 1) + ": readings with a place " + m.length + ", first " + (m[0] ?? "none") + " mm, last " + (m.at(-1) ?? "none") + " mm, least " + (m.length ? Math.min(...m) : "none") + " mm, most " + (m.length ? Math.max(...m) : "none") + " mm; readings with its links read " + own);
});
EOF
else echo "not there"; fi

export TMPDIR=$D/tmp XDG_CACHE_HOME=$D/cache XDG_DATA_HOME=$D/share XDG_STATE_HOME=$D/state XDG_CONFIG_HOME=$D/config
export COREPACK_HOME=$D/corepack COREPACK_ENABLE_DOWNLOAD_PROMPT=0
export npm_config_store_dir=$D/pnpm-store npm_config_cache=$D/npm-cache npm_config_update_notifier=false
export CARGO_HOME=$D/cargo RUSTC_WRAPPER=
export BRAIN_MODE=fake

echo "== toolchain, by its own binaries (no rustup)"
T=$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu
for f in rustc cargo; do [ -x "$T/bin/$f" ] || stop "1.94.0 has no $f"; done
grep -qx rust-std-wasm32-unknown-unknown "$T/lib/rustlib/components" || stop "1.94.0 has no wasm32"
export PATH=$T/bin:$PATH
rustc --version
node --version
[ -n "$(command -v caddy)" ] || stop "no caddy"

step() {
  local name=$1 code=0
  shift
  echo "== $(date -u) $name"
  "$@" > "$D/build/$name.log" 2>&1 || code=$?
  [ "$code" -eq 0 ] || stop "$name ended with $code (its log is kept and not printed)"
}
in_v2() { (cd v2 && "$@"); }
PKG=$S/v2/target/wasm-load/pkg
BINDGEN=$CARGO_TARGET_DIR/tools/bin/wasm-bindgen

step packages corepack pnpm install --frozen-lockfile --ignore-scripts
step programs in_v2 cargo build --release --locked -p worldd -p gatewayd -p directoryd -p testworld
step uploads-checker in_v2 cargo build --release --locked -p assets --bin assets-check
if [ ! -x "$BINDGEN" ]; then
  step wasm-bindgen cargo install wasm-bindgen-cli --version 0.2.130 --locked --target-dir "$CARGO_TARGET_DIR/wasm-bindgen-build" --root "$CARGO_TARGET_DIR/tools"
fi
[ "$("$BINDGEN" --version)" = "wasm-bindgen 0.2.130" ] || stop "wasm-bindgen is not 0.2.130"
step replica in_v2 cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
step replica-package "$BINDGEN" --target web --out-dir "$PKG" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/replica.wasm"
step page-packages npm --prefix v2/web ci --ignore-scripts --no-audit --no-fund
step page env V2_REPLICA_PKG="$PKG" npm --prefix v2/web run build

export V2_BIN=$CARGO_TARGET_DIR/release V2_REPLICA_PKG=$PKG SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
for b in worldd gatewayd directoryd testworld assets-check; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" "$PKG/replica_bg.wasm" "$V2_WEB/index.html"; do [ -f "$f" ] || stop "a built file is missing"; done
[ -z "$(git status --porcelain)" ] || stop "the builds changed the checkout"

# the previous lane's result check, unchanged (it prints numbers, true or false and fixed names only)
git show cd92be601a1bda328366bb276665507ab46720c7^:tools/playtest/arena/new-engine/strangers-conference-job.sh | awk '/^cat > "\$D\/report.mjs" <<"EOF"$/ {on=1; next} on && /^EOF$/ {exit} on {print}' > "$D/report.mjs"
[ -s "$D/report.mjs" ] || stop "the result check was not found"

echo "== $(date -u) load before the run"
cat /proc/loadavg
echo "== $(date -u) the one run"
rc=0
env HOME="$D/home" node tools/playtest/arena/new-engine/strangers.mjs --case conference --seats 4 --minutes 20 --late 120 --seed 1 --dir "$R" > "$D/strangers.log" 2>&1 || rc=$?
echo "== $(date -u) the harness ended with exit $rc (its log is kept and not read)"
cat /proc/loadavg

export LEFT_WORLD="$V2_BIN/worldd serve "
worlds=$(ps -eo args | awk "index(\$0, ENVIRON[\"LEFT_WORLD\"]) == 1 { w++ } END { print w + 0 }")
echo "== worlds of this lane's build left running: $worlds (nothing is stopped)"

echo "== the judge result"
result=0
node "$D/report.mjs" "$R/strangers.json" "$R/conference-record.json" "$S/tools/playtest/arena/new-engine/strangers-conference.mjs" "$rc" "$worlds" || result=$?

echo "== the record's breaks, the seats' look lines, every part read (numbers and fixed words only)"
node --input-type=module - "$R" "$S" "$D/fixture" <<"EOF"
import { readFileSync, readdirSync, statSync, copyFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
const [R, S, F] = process.argv.slice(2);
const FIXED = ["a missing part", "entries not read", "a whole new copy", "error", "a message not read"];
try {
  const rec = JSON.parse(readFileSync(join(R, "conference-record.json"), "utf8")), rows = rec.rows ?? [];
  const n = (t) => rows.filter((x) => x?.t === t).length, whys = {};
  for (const x of rows) if (x?.t === "break") { const w = FIXED.includes(x.why) ? x.why : "other"; whys[w] = (whys[w] ?? 0) + 1; }
  console.log("record rows: parts " + n("part") + ", polls " + n("poll") + ", breaks " + n("break") + " " + JSON.stringify(whys));
  console.log("part rows with entries " + rows.filter((x) => x?.t === "part" && x.entries.length).length + ", entries " + rows.filter((x) => x?.t === "part").reduce((s, x) => s + x.entries.length, 0));
  const read = rows.filter((x) => x?.reading?.souls).map((x) => Object.values(x.reading.souls));
  console.log("readings with every body's links read " + read.filter((b) => b.every((y) => y && y.links !== null)).length + " of " + read.length);
} catch { console.log("the record could not be read"); }
for (const k of ["ada", "bo", "cy", "di"]) {
  try {
    const turns = readFileSync(join(R, "seats", k, "policy.jsonl"), "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)).filter((t) => t.turn > 0);
    const lines = (t) => (Array.isArray(t.to_join) ? t.to_join : []).map((l) => (typeof l === "string" ? l : l?.line ?? l?.text ?? ""));
    const lecture = turns.filter((t) => lines(t).some((l) => /hall lecture/.test(l)));
    const m = lecture.flatMap((t) => lines(t).filter((l) => /hall lecture/.test(l)).map((l) => Number((/, ([0-9.]+) m\b/.exec(l) ?? [])[1]))).filter(Number.isFinite);
    console.log("seat " + k + ": turns " + turns.length + ", looks listing the lecture " + lecture.length + ", its metres least " + (m.length ? Math.min(...m) : "none") + " most " + (m.length ? Math.max(...m) : "none")
      + ", joins sent " + turns.filter((t) => /^join /.test(t.command ?? "")).length + ", leaves sent " + turns.filter((t) => /^leave /.test(t.command ?? "")).length);
  } catch { console.log("seat " + k + ": not read"); }
}
// every part of the run's public stream, by the judge's own reader; the generation with the most parts
const gens = [];
const walk = (dir, depth) => { if (depth > 8) return; for (const e of readdirSync(dir, { withFileTypes: true })) { if (!e.isDirectory()) continue; const p = join(dir, e.name); if (/^[0-9a-f]{64}$/.test(e.name) && dir.endsWith("/g")) gens.push(p); else walk(p, depth + 1); } };
walk(join(R, "world"), 0);
const parts = (g) => readdirSync(g).filter((f) => /^[0-9]+$/.test(f)).map(Number).sort((a, b) => a - b);
gens.sort((a, b) => parts(b).length - parts(a).length);
console.log("generations " + gens.length + ", parts in the largest " + (gens[0] ? parts(gens[0]).length : 0));
if (gens[0]) {
  const { partReader } = await import(pathToFileURL(join(S, "tools/playtest/arena/new-engine/strangers-conference.mjs")).href);
  const entriesOf = await partReader(), g = gens[0], kinds = {};
  let bad = 0, entries = 0;
  const chosen = new Set(parts(g).slice(0, 4));
  for (const k of parts(g)) {
    let rows;
    try { rows = entriesOf(readFileSync(join(g, String(k)))); } catch { bad++; continue; }
    entries += rows.length;
    for (const r of rows) {
      const has = [r.links.length && "link", r.unlinks.length && "unlink", r.sets.length && "set", r.poses.length && "pose", r.events.length && "event"].filter(Boolean);
      for (const h of has) if (!kinds[h]) { kinds[h] = k; chosen.add(k); }
    }
  }
  console.log("parts read " + (parts(g).length - bad) + ", not read " + bad + ", entries " + entries + ", first part with each: " + JSON.stringify(kinds));
  for (const k of [...chosen].sort((a, b) => a - b).slice(0, 16)) copyFileSync(join(g, String(k)), join(F, String(k)));
  console.log("copied to the fixture folder: " + [...chosen].sort((a, b) => a - b).slice(0, 16).join(" ") + "; bytes " + readdirSync(F).reduce((s, f) => s + statSync(join(F, f)).size, 0));
}
EOF

echo "== checkout changes: $(git status --porcelain | wc -l)"
echo "== $(date -u) done (harness exit $rc, result check exit $result)"
echo "fixture folder: $D/fixture"
