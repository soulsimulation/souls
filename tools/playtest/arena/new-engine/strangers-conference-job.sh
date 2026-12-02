sha256sum "$0"
# WORK IN PROGRESS, removed before the pull request is ready: the one test-farm job of #5380's conference case.
# The independent conference case (#5380), one job: installs and builds, the one run (four fake minds with the unchanged
# policy, in a test world on this machine), then the judge result. Run by farm-exec in the lane checkout, as
# `bash tools/playtest/arena/new-engine/strangers-conference-job.sh`.
# WANT is the pushed head the run is of; the checkout is one commit after it, which adds only this file.
set -euo pipefail
set -C
WANT=5dd7bcc40ec9105487e852e8389204848cdb914f
JOB=tools/playtest/arena/new-engine/strangers-conference-job.sh
END=2026-12-02T20:30:00Z
D=$FARM_DATA/conf-land-5380
S=$PWD
R=$D/run
stop() { echo "STOP: $*"; exit 3; }
time_for() { [ $(($(date -u -d "$END" +%s) - $(date -u +%s))) -ge "$1" ] || stop "not enough time is left before the cut-off"; }

echo "== $(date -u) start"
[ "$FARM_LANE" = 5380-conf-land ] || stop "the lane is not 5380-conf-land"
[[ "$WANT" =~ ^[0-9a-f]{40}$ ]] || stop "the commit is not filled in"
[[ "$END" =~ ^2026-12-[0-9]{2}T[0-9]{2}:[0-9]{2}:00Z$ ]] || stop "the cut-off is not filled in"
[ "$(git rev-parse HEAD^)" = "$WANT" ] || stop "the checkout is not one commit after the wanted commit"
[ "$(git diff --name-only HEAD^ HEAD)" = "$JOB" ] || stop "the commit after the wanted one changes more than this job"
[ -z "$(git status --porcelain)" ] || stop "the checkout has changes"
[ ! -e "$D" ] || stop "the job folder is already there: this run is made once"
time_for 6600

echo "== farm jobs after getting a slot (lane names only)"
names=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d" " -f3 | sort | uniq -c)
echo "$names"
[ "$(echo "$names" | wc -l)" -le 4 ] || stop "more than 4 lanes have a job"
case "$names" in *" rel"*) stop "a release job is listed" ;; esac

echo "== settings that could change the run (names only)"
for name in $(compgen -e); do
  case "$name" in
    # The farm may set this one. Only engine-build.mjs reads it, and nothing here runs that.
    SOULS_ENGINE_BUILDS) echo "allowed: $name" ;;
    SOULS_* | WORLDD_* | DIRECTORY* | GATEWAYD_* | V2_* | ANTHROPIC_* | CLAUDE_* | ORIGIN_* | AGENTS_* | AUTH_* | CLERK_* | AWS_* | R2_* | S3_* | STREAM_* | SIM_* | \
      CI | CADDY | CADDY_* | NODE_OPTIONS | NODE_PATH | NODE_EXTRA_CA_CERTS | NOTIFY_SOCKET | RUSTFLAGS | CARGO_ENCODED_RUSTFLAGS | *_PROXY | *_proxy)
      stop "a setting is there that must not be: $name" ;;
  esac
done

mkdir "$D"
mkdir "$D/tmp" "$D/build" "$D/home"

# everything the tools keep goes in the job folder; the shared compiler cache is not used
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
[ "$(command -v cargo)" = "$T/bin/cargo" ] && [ "$(command -v rustc)" = "$T/bin/rustc" ] || stop "cargo or rustc is not 1.94.0 itself"
rustc --version
node --version
[ -n "$(command -v caddy)" ] || stop "no caddy"

# one build step: its whole output goes to its own log in the job folder, and only its name and exit are printed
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

echo "== what the run needs"
# With both V2_BIN and V2_REPLICA_PKG set, run.sh never starts engine-build.mjs.
export V2_BIN=$CARGO_TARGET_DIR/release V2_REPLICA_PKG=$PKG SOULS_REPLICA_PKG=$PKG V2_WEB=$S/v2/web/dist
for b in worldd gatewayd directoryd testworld assets-check; do [ -x "$V2_BIN/$b" ] || stop "no $b"; done
for f in "$PKG/replica.js" "$PKG/replica_bg.wasm" "$V2_WEB/index.html"; do [ -f "$f" ] || stop "a built file is missing"; done
[ -z "$(git status --porcelain)" ] || stop "the builds changed the checkout"
echo "all there"

cat > "$D/report.mjs" <<"EOF"
// Checks and prints the judge result of one conference run. Everything printed is a number, true or false, or a name from
// the lists here: never an id, a reason, a refusal, an address or any other text from the run. It also judges the saved
// record again, and the results must be the same. A file the run saved before its last save, or after something failed, is
// never a result: it must be marked final, and the harness must have exited 0 with no world left running. Exit 0: there is a result, pass or not. Exit 4: there is none.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
const none = (why) => { console.log("NO RESULT: " + why); process.exit(4); };
const isMap = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const whole = (v) => Number.isSafeInteger(v) && v >= 0;
const count = (v) => (whole(v) ? v : "not shown");
const yes = (v) => (typeof v === "boolean" ? v : "not shown");
const from = (list, v, other = "other") => (typeof v === "string" && list.includes(v) ? v : other);
const RULES = ["started", "together", "stayed", "ended", "free"], RESULTS = ["met", "not met", "not shown"];
const STEPS = ["nobody seen", "in the world", "opened", "a speaker in place", "started", "a listener in place with the speaker",
  "two listeners together", "stayed", "the speaker stepped down", "everyone free after it", "not shown"];
const MOVES = ["souls:step-aside", "souls:walk-out", "souls:walked-out", "souls:restarted"];
const OTHERS = ["souls:make-way", "souls:shoulder-turn", "souls:reroute", "souls:order-ended"];
const KINDS = ["eden:hall_lecture_activity", "souls:conversation"];
const SEATS = ["ada", "bo", "cy", "di"];
const main = async () => {
  if (process.argv[5] !== "0") none("the harness exit code is not 0");
  if (process.argv[6] !== "0") none("a world was left running, or the count is missing");
  let r;
  try { r = JSON.parse(readFileSync(process.argv[2], "utf8")); } catch { none("the harness report is missing or could not be read"); }
  if (!isMap(r)) none("the harness report is not one");
  if (r.case !== "conference" || r.seats !== 4 || r.minutes !== 20 || r.late_s !== 120 || r.seed !== 1) none("the report is of another case or set-up");
  if (Object.hasOwn(r, "failed")) none("the harness says it failed");
  if (Object.hasOwn(r, "stopped")) none("the harness says it was stopped");
  if (r.final !== true) none("the report is not the last one the harness saves");
  const v = r.verdict;
  if (!isMap(v)) none("there is no verdict");
  if (v.case !== "conference" || Object.hasOwn(v, "wrongCase")) none("the verdict is of another case");
  if (!isMap(v.rules) || Object.keys(v.rules).sort().join() !== [...RULES].sort().join()) none("the verdict does not have the five rules");
  if (!RULES.every((k) => isMap(v.rules[k]) && RESULTS.includes(v.rules[k].result))) none("a rule has no readable result");
  const met = RULES.every((k) => v.rules[k].result === "met");
  if (typeof v.pass !== "boolean" || v.pass !== met) none("the pass does not match the rules");
  if (v.boundS !== 1320 || !whole(v.s)) none("the verdict does not say its time");
  if (!v.pass && v.s < v.boundS) none("the watch ended before its time and without a pass");
  if (!STEPS.includes(v.furthest)) none("the furthest step is not one");
  let kept, again;
  try { kept = JSON.parse(readFileSync(process.argv[3], "utf8")); } catch { none("the saved record is missing or could not be read"); }
  try { again = (await import(pathToFileURL(process.argv[4]).href)).judgeConference(kept); } catch { none("the saved record could not be judged"); }
  if (!RULES.every((k) => again.rules[k].result === v.rules[k].result) || again.pass !== v.pass || again.furthest !== v.furthest) none("the saved record does not give the same verdict");

  console.log("RESULT: " + (v.pass ? "PASS" : "not a pass") + ", after " + v.s + " s of " + v.boundS);
  console.log("the saved record, judged again: the same verdict");
  for (const k of RULES) console.log("rule " + k + ": " + v.rules[k].result);
  console.log("furthest step: " + v.furthest + "; speakers: " + count(v.speakers) + "; stream errors: " + (Object.hasOwn(r, "viewerErrors") ? count(r.viewerErrors) : 0));
  for (const t of Array.isArray(r.timeline) ? r.timeline.slice(0, 40) : []) console.log("at " + count(t?.s) + " s: " + from(STEPS, t?.furthest));
  const kinds = isMap(v.activities) ? Object.entries(v.activities) : null;
  console.log("kinds of activity: " + (kinds ? kinds.length : "not shown"));
  for (const [k, a] of (kinds ?? []).slice(0, 10)) console.log("activity " + from(KINDS, k) + ": most members " + count(a?.most) + ", started " + yes(a?.started));

  const m = isMap(v.moves) ? v.moves : {}, c = isMap(m.counts) ? m.counts : {};
  console.log("moves all read: " + yes(m.shown) + "; by the world: " + count(c.named) + "; with no event: " + count(c.unnamed) + ", jumps among them: " + count(c.jumps));
  const named = Array.isArray(m.named) ? m.named : [];
  for (const k of MOVES) console.log("move " + k + ": " + named.filter((x) => x?.event === k).length + " listed");
  for (const k of OTHERS) console.log("not a move, " + k + ": " + count(isMap(m.others) ? (Object.hasOwn(m.others, k) ? m.others[k] : 0) : null));
  const souls = new Map(), soul = (s) => { if (!souls.has(s)) souls.set(s, souls.size + 1); return souls.get(s); };
  const mm = (l) => (Array.isArray(l) && l.length === 3 && l.every(Number.isSafeInteger) ? l.join(",") : "not shown");
  for (const x of (Array.isArray(m.unnamed) ? m.unnamed : []).slice(0, 10)) {
    console.log("move with no event: body " + soul(x?.soul) + ", world time " + count(x?.at) + " us, moved mm " + mm(x?.movedMm) + ", jump mm " + mm(x?.jumpMm)
      + ", in its own act " + yes(x?.ownAct) + ", world event near " + yes(x?.worldEventNear) + ", frame changed " + yes(x?.frameChanged));
  }
  for (const [i, k] of SEATS.entries()) {
    const list = isMap(r.perSeat) && Object.hasOwn(r.perSeat, k) && Array.isArray(r.perSeat[k]?.refusals) ? r.perSeat[k].refusals : null;
    const times = list && list.every((x) => whole(x?.times)) ? list.reduce((n, x) => n + x.times, 0) : null;
    const unread = list ? (Object.hasOwn(r.perSeat[k], "unread") ? count(r.perSeat[k].unread) : 0) : "not shown";
    console.log("seat " + (i + 1) + ": refusals " + count(times) + ", of " + count(list?.length) + " sorts, other refusals " + count(list ? r.perSeat[k]["other refusals"] : null) + ", rows not read " + unread);
  }
};
// No error text is printed: it can quote what it choked on.
try { await main(); } catch { none("the report could not be checked"); }
EOF

time_for 2700
echo "== $(date -u) load before the run"
cat /proc/loadavg
echo "== $(date -u) the one run"
rc=0
env HOME="$D/home" node tools/playtest/arena/new-engine/strangers.mjs --case conference --seats 4 --minutes 20 --late 120 --seed 1 --dir "$R" > "$D/strangers.log" 2>&1 || rc=$?
echo "== $(date -u) the harness ended with exit $rc (never a result by itself; what it printed is kept and not read)"
cat /proc/loadavg

echo "== left running (counts only; nothing is stopped)"
export LEFT_WORLD="$V2_BIN/worldd serve " LEFT_PROGRAM="$V2_BIN/" LEFT_RUN="$R/"
ps -eo args | awk "index(\$0, ENVIRON[\"LEFT_WORLD\"]) == 1 { w++ } index(\$0, ENVIRON[\"LEFT_PROGRAM\"]) == 1 { p++ } index(\$0, \"node\") && index(\$0, ENVIRON[\"LEFT_RUN\"]) { n++ } END { print \"worlds \" w + 0 \", programs of this lane \" p + 0 \", node processes naming this run \" n + 0 }"

worlds=$(ps -eo args | awk "index(\$0, ENVIRON[\"LEFT_WORLD\"]) == 1 { w++ } END { print w + 0 }")

echo "== the judge result (a harness exit that is not 0, or a world left running, makes it NO RESULT)"
result=0
node "$D/report.mjs" "$R/strangers.json" "$R/conference-record.json" "$S/tools/playtest/arena/new-engine/strangers-conference.mjs" "$rc" "$worlds" || result=$?

echo "== the link in /tmp (its name is read from this run front-door settings, and nothing is listed or removed)"
if [ -f "$R/world/Caddyfile" ] && found=$(grep -o -m 1 "/tmp/souls-w-[0-9a-f]\{8\}" "$R/world/Caddyfile"); then
  set -- $found
  if [ -L "$1" ]; then echo "LEFT: $1"; else echo "not left"; fi
else
  echo "not shown: no link name was found"
fi

echo "== checkout changes: $(git status --porcelain | wc -l)"
echo "== $(date -u) done (harness exit $rc, result check exit $result)"
[ "$rc" -eq 0 ] && [ "$result" -eq 0 ]
