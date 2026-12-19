#!/usr/bin/env bash
# CI's `v2-*` legs (.github/workflows/ci.yml, K15 #2637): checks the v2 Rust workspace on the toolchain
# v2/rust-toolchain.toml pins: format, Clippy with warnings as errors, tests, replica's WASM build, and the load tests
# that call it in Node and in a headless browser (K1, #2638). Later tasks add their steps to a leg here, not new jobs.
# Needs node and Chrome or Chromium (or $CHROME) on PATH, as ubuntu-latest has. Runs from any directory.
#
# CI runs it as parallel legs, one per runner: `ci.sh <leg>` with leg rust, sim, worldd, worldd-long, worldd-edit,
# worldd-nightly, worldd-slots, worldd-rack, wasm, client, facts-sim-0 to -1, facts-worldd-0 to -6 or facts-tools (ci-scope.mjs JOBS, the v2-* names; worldd-nightly, worldd-slots, worldd-rack and the facts legs only in
# the daily and manual full runs). No argument
# (or `all`) runs every leg in turn, the same checks as the legs together.
# `ci.sh quick` is the pre-push check, not a CI leg: format, no-kind-names and Clippy on the crates the branch changed,
# about a minute, so a three-second rule never costs a CI run (docs/testing.md#pre-push-quick-check).
# A leg builds what its own steps read: the WASM package (wasm_pkg) where a step loads it, the binaries the client
# tests start, and the Rust test that writes a file a later step reads (rules: rust leg; hatch: sim leg).
set -euo pipefail
leg=${1:-all}
case "$leg" in all | rust | sim | worldd | worldd-long | worldd-edit | worldd-nightly | worldd-slots | worldd-rack | wasm | client | facts-sim-[01] | facts-worldd-[0-6] | facts-tools | quick) ;; *) echo "ci.sh: unknown leg '$leg'" >&2; exit 2 ;; esac
cd "$(dirname "$0")/.."

step() {
  local name=$1 start=$SECONDS
  shift
  echo "::group::v2: $name"
  "$@"
  echo "::endgroup::"
  echo "v2: $name took $((SECONDS - start)) s"
}

# The pinned toolchain's components and WASM target, when the install left them out (no-ops otherwise).
step toolchain bash -c 'rustup component add rustfmt clippy && rustup target add wasm32-unknown-unknown'

# Engine code names no kind (K3, #2667): the fixture kinds' names are in no Rust code under the crates' src/. Comment
# lines and lines that embed a fixture file (data) are set aside; tests and fixtures name kinds on purpose.
# Nor a library kind (E107, #5421): no quoted name starting `mars:` or `eden:`, and no quoted plain name of a
# construction kind (`"rack_bay"`, from `content/kinds/construction`), outside test files (`tests.rs`, `*_tests.rs`),
# `#[cfg(test)]` items and comment lines. The one exception is ENGINE_OWN: the structural and link kinds the import
# names (N1, #2649; `sim::ground::scene`, `sim::links`), which the engine is built on, not a library's kinds; the
# release canary's verb (`supervisor::deploy`); and `"carry"`, the format's word for how a need moves a thing
# (`replica::rules`' `moves`, `"by": "carry" | "push"`), which the carry activity's plain name shares.
ENGINE_OWN='"eden:(ground|floor|room|window|place|doorway|water|door|door_opened|stairs|ramp|ladder|describe)[@"]|"carry"'
library_kinds() {
  local plain
  plain=$(node -e 'const fs = require("fs"), d = process.argv[1];
    for (const f of fs.readdirSync(d)) console.log(JSON.parse(fs.readFileSync(`${d}/${f}`, "utf8")).kind.split(":")[1]);' \
    ../content/kinds/construction | paste -sd'|' -)
  find crates/*/src -name '*.rs' ! -name tests.rs ! -name '*_tests.rs' ! -path '*/tests/*' | sort |
    xargs awk -v pat="\"(mars|eden):|\"($plain)\"" -v own="$ENGINE_OWN" '
      FNR == 1 { skip = 0 }
      # A `#[cfg(test)]` item, as rustfmt lays it out: one line ending `;`, `,` (a field) or `}`, or a block closed by
      # the first line at the attribute'"'"'s own indent that starts with `}`, `)` or `]` and opens no new block (not
      # `) -> T {`). Braces in strings never count.
      /^[[:space:]]*#\[cfg\(test\)\]/ { match($0, /^[[:space:]]*/); ind = substr($0, 1, RLENGTH); skip = 1; begun = 0; next }
      skip && !begun {
        if (/^[[:space:]]*#\[/) next
        begun = 1
        if (/[;,}][[:space:]]*$/) skip = 0
        next
      }
      skip {
        if (index($0, ind) == 1 && substr($0, length(ind) + 1, 1) ~ /[]})]/ && !/\{[[:space:]]*$/) skip = 0
        next
      }
      /^[[:space:]]*\/\// || /include_str!/ { next }
      { l = $0; gsub(own, "", l) }
      l ~ pat { print FILENAME ":" FNR ":" $0; found = 1 }
      END { exit found }'
}
kind_names() {
  ! grep -rniEw --include="*.rs" "lamps?|seats?|cups?" crates/*/src |
    grep -vE "^[^:]+:[0-9]+:[[:space:]]*//" | grep -v "include_str!" || return 1
  library_kinds
}
no_kind_names() { step no-kind-names kind_names; }
rust_checks() {
step format cargo fmt --all --check
no_kind_names
step lints cargo clippy --workspace --all-targets --locked -- -D warnings
# replica's WASM-only code (the wasm-bindgen export) is linted on its own target too.
step lints-wasm cargo clippy -p replica --target wasm32-unknown-unknown --locked -- -D warnings
# The architecture's own rules (K14, #2648): a self-test on seeded violations, then the tree (v2/tools/arch/README.md).
step arch node tools/arch/check.mjs
# No document or skill names a path that is gone (V3, #4039): a self-test, then docs/ and .claude/ on X8's delete list.
step no-dead-paths node tools/ci/no-dead-paths.mjs
}
# `cargo test --workspace`, in five parts that run on five runners: sim's tests, worldd's tests in three parts, and
# every other package's. worldd's tests/edit_served.rs runs on its own leg (worldd-edit): on 29 Nov it took about
# 23 of worldd's 38 minutes. The files in WORLDD_LONG, about 16 minutes of tests on 7 Dec, run on worldd-long: with them
# the worldd leg's tests took 30 minutes on 7 Dec (three new files since 6 Dec, about 2.5 minutes) and, with the slot
# exits after them, the job passed its 45-minute limit (#6793). Together the three parts run every target
# `cargo test -p worldd` runs: the library, the binary, every file in tests/ (found by name, so a new one runs in the
# worldd leg with no edit here) and the doc tests.
WORLDD_LONG=(carry_served serve acts moves restart_crew_walk)
# The rest's doc tests run first, in their own cargo run (#6795): a test that builds a binary into this target folder
# (`cargo build -p worldd`, with another package set) rebuilds replica's rlib, which is a cdylib too and so has no hash
# in its file name; the doc tests of the same cargo run, after it, would then be handed that rlib and fail
# (E0463: can't find crate for `sim`). `--all-targets` is the rest: every target but the doc tests.
tests_rest() {
  step tests-doc cargo test --workspace --exclude sim --exclude worldd --locked --doc
  step tests cargo test --workspace --exclude sim --exclude worldd --locked --all-targets
}
tests_sim() { step tests-sim cargo test -p sim --locked; }
tests_worldd() {
  local f args=()
  for f in crates/worldd/tests/*.rs; do
    f=${f##*/}; f=${f%.rs}
    [[ $f == edit_served || " ${WORLDD_LONG[*]} " == *" $f "* ]] || args+=(--test "$f")
  done
  step tests-worldd cargo test -p worldd --locked --lib --bins "${args[@]}"
  step tests-worldd-doc cargo test -p worldd --locked --doc
}
# The tests that fill a disk (#8759): `#[ignore = "needs a small file system ..."]`, picked by that reason. Each fills a
# file system of its own, $WORLDD_SMALL_DISKS/<the test's name>, which ci.yml mounts (that needs sudo; no test does it).
# With none the tests did not run: a failure in CI, said elsewhere. Their output is printed, so the log shows each disk
# filled and the world's answer.
tests_worldd_disk() {
  local names n log
  names=$(grep -h -A3 '#\[ignore = "needs a small file system' crates/worldd/tests/host_faults.rs |
    sed -n 's/^.*fn \([a-z0-9_]*\)(.*$/\1/p')
  n=$(printf '%s\n' "$names" | grep -c . || true)
  [[ $n == "$(grep -c '#\[ignore = "needs a small file system' crates/worldd/tests/host_faults.rs)" && $n -gt 0 ]] ||
    { echo "v2: the full-disk tests' names were not all read" >&2; return 1; }
  if [[ -z ${WORLDD_SMALL_DISKS:-} && ${CI:-} != true ]]; then
    echo "v2: NOT RUN: the $n full-disk tests; WORLDD_SMALL_DISKS names no small file systems (ci.yml mounts them)"
    return 0
  fi
  log=$(mktemp)
  # shellcheck disable=SC2086 # one filter per name
  step tests-worldd-disk cargo test -p worldd --locked --test host_faults -- --ignored --exact --show-output $names |
    tee "$log"
  grep -q "^test result: ok\. $n passed; 0 failed; 0 ignored;" "$log" ||
    { echo "v2: not all $n full-disk tests ran and passed" >&2; return 1; }
  rm -f "$log"
}
tests_worldd_long() {
  local f args=()
  for f in "${WORLDD_LONG[@]}"; do
    [[ -f crates/worldd/tests/$f.rs ]] || { echo "v2: WORLDD_LONG names tests/$f.rs, which is gone" >&2; return 1; }
    args+=(--test "$f")
  done
  step tests-worldd-long cargo test -p worldd --locked "${args[@]}"
}
tests_worldd_edit() { step tests-worldd-edit cargo test -p worldd --locked --test edit_served; }
# The tests over about 5 minutes are `#[ignore = "nightly: ..."]` and run only in the daily full run (`full`, below),
# by name, on their own leg (worldd-nightly): on 2 Dec edit_served took 23 minutes and these three over 18 more, so in
# the worldd-edit job they ran into its 45-minute limit. `--include-ignored` would also run the tests ignored for a gap
# or a facts file CI lacks.
tests_worldd_nightly() {
  local attrs names
  # None marked is nothing to run (#7578 removed the last one); marked tests whose names are not read is a fault.
  attrs=$(cat crates/worldd/tests/edit_served.rs crates/worldd/tests/edit_served/*.rs | grep -c '#\[ignore = "nightly' || true)
  [[ $attrs -gt 0 ]] || { echo "v2: no edit_served test is marked nightly; nothing to run"; return 0; }
  names=$(grep -h -A3 '#\[ignore = "nightly' crates/worldd/tests/edit_served.rs crates/worldd/tests/edit_served/*.rs |
    sed -n 's/^.*fn \([a-z0-9_]*\)(.*$/\1/p')
  [[ $(printf '%s\n' "$names" | grep -c .) == "$attrs" ]] ||
    { echo "v2: $attrs edit_served tests marked nightly, but their names were not all read" >&2; return 1; }
  # shellcheck disable=SC2086 # one filter per name
  step tests-worldd-nightly cargo test -p worldd --locked --test edit_served -- --ignored $names
}
# The rack tests set aside from the blocking set (#6397): `#[ignore = "rack: ..."]`, picked by that reason as the nightly
# tests are by theirs, in the daily and manual full runs only, on a leg ci-ok does not count (worldd-rack; ci.yml lets
# it fail). It fails only when the build does: a failing test is reported, one line per test in the run's summary
# (passed, or failed with the panic's first line), and the leg ends green. The rack lane brings a test back to the
# blocking set by changing its reason back to `nightly:`.
tests_worldd_rack() {
  local names log line
  names=$(grep -h -A3 '#\[ignore = "rack' crates/worldd/tests/edit_served.rs crates/worldd/tests/edit_served/*.rs |
    sed -n 's/^.*fn \([a-z0-9_]*\)(.*$/\1/p')
  if [[ -z $names ]]; then
    line="worldd rack tests: none set aside"
    echo "v2: $line"; [[ -z ${GITHUB_STEP_SUMMARY:-} ]] || echo "$line" >>"$GITHUB_STEP_SUMMARY"
    return 0
  fi
  step tests-worldd-rack-build cargo test -p worldd --locked --test edit_served --no-run
  log=$(mktemp)
  # shellcheck disable=SC2086 # one filter per name
  step tests-worldd-rack bash -c 'cargo test -p worldd --locked --test edit_served --no-fail-fast -- --ignored "${@:2}" 2>&1 |
    tee "$1"' _ "$log" $names || true
  { echo "### worldd rack tests (reported, not blocking; #6397)"; echo; rack_results "$log" $names; } |
    tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
  rm -f "$log"
}
# One line per name from cargo's output in $1: passed; failed, with the panic's first line (the message after
# `panicked at <file>:<line>:<col>:`); or no result, when the run ended before the test did.
rack_results() {
  local log=$1 name
  shift
  for name in "$@"; do
    awk -v n="$name" '
      $0 ~ "^test (.*::)?" n " \\.\\.\\. ok$" { r = "passed" }
      $0 ~ "^test (.*::)?" n " \\.\\.\\. FAILED$" { r = "failed" }
      $0 ~ "^---- (.*::)?" n " stdout ----$" { inside = 1; next }
      inside && /^---- / { inside = 0 }
      inside && msg == "" && after { msg = $0 }
      inside && msg == "" && / panicked at / { after = 1; at = $0; sub(/.* panicked at /, "", at); sub(/:$/, "", at) }
      END {
        if (r == "failed") printf "- `%s`: failed: %s (%s)\n", n, (msg == "" ? "no panic message" : msg), at
        else if (r == "passed") printf "- `%s`: passed\n", n
        else printf "- `%s`: no result (the run ended before it did)\n", n
      }' "$log"
  done
}
# The served slot exits (#5669, #5695): each test a served world of its own, one at a time, about 14 minutes in all.
# Daily and manual full runs only, on a leg of its own (worldd-slots): on the worldd leg, after its 30 minutes of tests,
# they passed the job's 45-minute limit on 7 Dec (#6793); the nightly leg nears its own.
tests_worldd_slots() {
  step tests-worldd-slots cargo test -p worldd --locked --test slot_exits -- --ignored --test-threads=1
}

# The tests that read a world's exported facts file (#6365): every test ignored with a reason starting `needs ... facts`,
# chosen by that reason, never by a list, so a new one runs here with no edit. Daily full run only: two legs for sim and
# seven for worldd (facts-<crate>-<k>), each every second or seventh chosen test, and one for the tools' crates (facts-tools), so each leg keeps about 15 minutes
# under the 45-minute limit on a hosted runner (8 Dec: worldd's 84 tests took 24 to 31 minutes a leg in six, about 13 of
# them the cache and the release build). A measure or a timing over the same files starts its reason "a measure:" and is left out;
# a test that fails on its first run is set aside as `fails: #<issue>, <why>` until that issue is fixed.
# The three files the tests read by default, made by the repository's own export from the committed templates
# (v2/tools/import-eden/README.md); it imports the workspace's packages, so these legs run the pnpm install.
# Arguments go to Eden's export: worldd's tests/eden.rs refuses Eden's facts unless exported with Eden's map, so each
# thing names its entry (#6818); sim's Eden tests have not been checked on that export yet and keep the plain one.
export_facts() {
  (cd .. &&
    node v2/tools/import-eden/export/export.ts "$@" &&
    node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-camp.json \
      --map content/worlds/mars/map.json --out .local/import-eden/mars-camp.facts.json &&
    node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-two.json \
      --map content/worlds/mars/map.json --out .local/import-eden/mars-two.facts.json)
}
# A crate's folder: crates/<crate>, or tools/<crate> for the tools' crates.
crate_dir() { if [[ -d crates/$1 ]]; then echo "crates/$1"; else echo "tools/$1"; fi; }
# The test names under the crate's folder: the first `fn` after each matching attribute (the attribute can sit above
# `#[tokio::test]` or a doc line), one per attribute.
facts_names() {
  find "$(crate_dir "$1")" -name '*.rs' | sort | xargs awk '
    FNR == 1 { want = 0 }
    /#\[ignore = "needs [^"]*facts/ { want = 1; next }
    want && match($0, /fn [a-z0-9_]+\(/) { print substr($0, RSTART + 3, RLENGTH - 4); want = 0 }'
}
# A name is a substring filter (`eden` would pick every ignored test with eden in its name), so the tests run by their
# full paths, `--exact`: the crate's ignored tests as cargo lists them, those whose last segment is a chosen name. The
# attributes, the names, the paths and the tests cargo ran must all be the same count, or the step fails.
tests_facts() {
  local crate=$1 part=$2 attrs names n paths p log ran failed failing= dir set_aside aside line k of
  shift 2 # part: k/n, this leg runs the chosen tests k, k+n, ... in cargo's order (0/1: all); the rest: cargo's options
  k=${part%/*} of=${part#*/}
  attrs=$(grep -rE '#\[ignore = "needs [^"]*facts' "$(crate_dir "$crate")" | wc -l | tr -d ' ')
  names=$(facts_names "$crate")
  n=$(printf '%s\n' "$names" | grep -c . || true)
  local eden=()
  [[ $crate == sim ]] || eden=(--map content/worlds/eden/map.json)
  # One export a leg: the tools' crates run after worldd's part on its leg's (below).
  [[ -n ${facts_exported:-} ]] || { step export-facts export_facts ${eden[@]+"${eden[@]}"}; facts_exported=1; }
  paths=$(cargo test -p "$crate" "$@" --locked -- --ignored --list --format terse |
    sed -n 's/: test$//p' | awk 'NR == FNR { want[$0] = 1; next } { k = $0; sub(/.*::/, "", k) } want[k]' \
      <(printf '%s\n' "$names") -)
  p=$(printf '%s\n' "$paths" | grep -c . || true)
  echo "v2: facts-$crate: $attrs attributes, $n test names, $p tests listed by them"
  [[ $attrs == "$n" && $n == "$p" && $n -gt 0 ]] || { echo "v2: facts-$crate: the counts differ" >&2; return 1; }
  # A filter runs in every test binary, so two files' tests of one name (sim's a3_eden_routes_before_and_after) are one
  # filter: split the distinct filters, and expect as many tests as the listing has for this part's.
  local listed=$paths
  paths=$(printf '%s\n' "$paths" | awk '!seen[$0]++' | awk -v k="$k" -v of="$of" '(NR - 1) % of == k')
  n=$(printf '%s\n' "$listed" | awk 'NR == FNR { want[$0] = 1; next } want[$0]' <(printf '%s\n' "$paths") - | grep -c . || true)
  echo "v2: facts-$crate: part $part runs $n of them"
  # The tests with no default path read these (absolute: a test runs in its crate's folder): Eden, and the Mars campus.
  dir=$(cd .. && pwd)/.local/import-eden
  export COVER_FACTS=$dir/eden-2026.facts.json,$dir/mars-two.facts.json FACTS=$dir/eden-2026.facts.json \
    EDEN_FACTS=$dir/eden-2026.facts.json
  log=$(mktemp)
  # step returns its last echo's status, not cargo's: a failure is read from the log (a failed test, or fewer ran).
  # shellcheck disable=SC2086 # one filter per test
  step "tests-facts-$crate" bash -c 'set -o pipefail
    cargo test -p "$1" $3 --locked --no-fail-fast -- --ignored --exact ${@:4} 2>&1 | tee "$2"' _ "$crate" "$log" "$*" $paths ||
    failing=1
  read -r ran failed < <(sed -n 's/^test result: [a-zA-Z]*\. \([0-9]*\) passed; \([0-9]*\) failed;.*/\1 \2/p' "$log" |
    awk '{ s += $1 + $2; f += $2 } END { print s + 0, f + 0 }')
  [[ $failed == 0 ]] || failing=1
  rm -f "$log"
  # None set aside is a count of 0, not a failed grep.
  aside=$({ grep -rhE '#\[ignore = "fails: #[0-9]+' "$(crate_dir "$crate")" || true; } | wc -l | tr -d ' ')
  set_aside=$({ grep -rhoE '#\[ignore = "fails: #[0-9]+' "$(crate_dir "$crate")" || true; } | sed 's/.*#/#/' | sort -u | paste -sd, - | sed 's/,/, /g')
  line="facts tests ($crate, part $part): $ran ran, $aside set aside as failing${set_aside:+ (issues $set_aside)}"
  echo "v2: $line"
  [[ -z ${GITHUB_STEP_SUMMARY:-} ]] || echo "$line" >>"$GITHUB_STEP_SUMMARY"
  [[ -z $failing ]] || return 1
  [[ $ran == "$n" ]] || { echo "v2: facts-$crate: $n tests chosen, $ran ran" >&2; return 1; }
}

small_node() {
# The entries runner (tools/entry/v2, its own workspace over v2's crates; #7672): it builds, and its tests run with none
# skipped. A crate change that breaks it fails here; the kinds leg, which has no Rust, only skips them.
step entry-v2 bash -c 'set -o pipefail
  cargo build --release --manifest-path ../tools/entry/v2/Cargo.toml --target-dir target --locked --quiet &&
  node --test --test-reporter=tap ../tools/entry/v2-runner.test.mjs | tee target/entry-v2.tap &&
  if grep -E "^# skipped [1-9]" target/entry-v2.tap; then echo "v2: an entry-v2 runner test skipped" >&2; exit 1; fi'
# The viewer's origin (V2, #2711): its headers on a part, the pointer and a 404 (v2/docs/viewer-cache.md); the site's pages it serves (O23, #3324).
# The test files by name: Node 24 on CI reads a bare folder as one file, not as the tests inside it.
# processes.test.mjs: the origin's several processes on one port, which need SO_REUSEPORT (Linux, as here; #7684).
step origin-headers node --test tools/origin/origin.test.mjs tools/origin/agents.test.mjs tools/origin/machines.test.mjs tools/origin/site.test.mjs tools/origin/processes.test.mjs tools/ops/archive-world.test.mjs web/src/home/list.test.ts
# The shared engine build's key and its cargo check (#7626), which needs cargo (as here; #7684).
step engine-build node --test tools/dev/engine-build.test.mjs
step page-reuse node --test tools/dev/page-reuse.test.mjs
# One list of what goes where behind soul.game (#6338): both front-door files, the launcher's and the origin's copies held to it.
step front-paths node --test tools/ops/proxy/front-paths.test.mjs
# front-check.mjs's sign-in and domains points (#4972): soul.game is the sign-in home; the old domains redirect.
step front-check node --test tools/ops/front-check.test.mjs
# The install (O17, #2810): nothing it would write, and no unit, user or port it names, is today's system's.
# Every import of what it bundles resolves where it is installed, and the placement initializer runs as its own entry
# (it did not load, then deadlocked on its archive import; 26 Nov).
step install-apart bash -c 'bash tools/ops/install.sh check && node --test tools/ops/installed-imports.test.mjs tools/ops/place-created-world.test.mjs tools/ops/host-agent/host.test.mjs'
# The operators' own tools (#8840): the cut-over's, a world's gift, limits and seeded state, the watch's look token.
step ops-tools node --test tools/ops/cutover/eden-residents.test.mjs tools/ops/cutover/reseed-world.test.mjs \
  tools/ops/cutover/souls-state.test.mjs tools/ops/cutover/state.test.mjs tools/ops/give-world.test.mjs \
  tools/ops/health/usage-counts.test.mjs tools/ops/memory-bounds.test.mjs tools/ops/seed-captured-state.test.mjs \
  tools/ops/store-new-env.test.mjs tools/ops/test-soul.test.mjs tools/ops/watch/look-token.test.mjs \
  tools/ops/world-limits.test.mjs tools/origin/upgrade-refusal.test.mjs
# What a world costs (O11, #2721): the scripted hour, the sum check, a stopped world, the not-metered rule, the page.
step cost node --test tools/ops/cost/cost.test.mjs
# The cut-over's count of what a rollback leaves in the new system (X7, #2836).
step cutover-count node --test tools/ops/cutover/count.test.mjs
# The release head's checks (the merge queue's ci run counts) and the reseed a release carries (0.133 R13). The bundle's
# mcp.tar carries the client's modules with packages/ground's zod (#6198), so the bundle needs it installed.
step ops-release bash -c 'npm install --no-save --no-package-lock --no-audit --no-fund --prefix ../packages/ground zod@4.6.7 &&
  node --test tools/ops/release/release.test.mjs'
# The site owner's health page, usage table and history (O21, #3325); A2 runs the supervisor the tests above built.
}
ops_health() {
step ops-health bash -c 'cargo build -p supervisor --locked --quiet && node --test tools/ops/health/health.test.mjs'
# A template published from a seed forks with the same build's worldd (the catalogue New world creates from; 0.142), with
# the courses a seeded world has (a small world here; Eden where its facts are exported).
step templates-publish bash -c 'cargo build -p worldd -p templates --locked --quiet && node --test tools/templates/publish.test.mjs'
}
small_node2() {
# Imported Souls approved again per day (X15, #3322): counts only, no Soul or account id.
step ops-reapproved node --test tools/ops/reapproved.test.mjs
# The watcher (O15, #2808): one message per trouble and recovery, none for a deploy, a stop or a sleep; no look wakes a world.
# The watch's beat (#8104): one message when runs stop, one when they return, and what beat.sh lays and takes away.
# The canary (#6532) and the hourly check (#8113): two failures in a row make one message, recovery one.
# The outside check (#8112): a blocked stream pointer is one alert within 15 minutes and one recovery.
step ops-watch node --test tools/ops/watch/watch.test.mjs tools/ops/watch/beat.test.mjs tools/ops/watch/canary.test.mjs tools/ops/watch/door.test.mjs tools/ops/outside/check.test.mjs
# The log's sync table on this runner's disk (K4, #2668): one append and one sync per tick, 1,000 ticks, two repeats.
step log-sync cargo run -p log-crash --locked --quiet -- sync target/log-sync 1000 2
# The driver's loads (I10, #2693): the shared shapes imported, the stretch merged, every kind given a verb.
step driver-loads node --test tools/driver/loads.test.mjs
# Away at scale's bench (#5888): its owner-message schedules, arms, the stub's reading of the turn prompt, its table.
step away-scale node --test tools/bench/away-scale/away-scale.test.mjs
}

# The WASM build: one artifact (wasm-bindgen --target web) that Node loads with initSync and a page with init().
# The command's version is the wasm-bindgen crate's in Cargo.lock; it is installed under target/, which CI caches.
wasm_built=
wasm_pkg() {
[[ -z $wasm_built ]] || return 0
wasm_built=1
bindgen_version=$(sed -n '/^name = "wasm-bindgen"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
step wasm-bindgen-cli cargo install wasm-bindgen-cli --version "$bindgen_version" --locked --root target/tools --quiet
# `vectors` adds the test-only export the encoding-vectors step calls (T0, #2639).
step wasm-build cargo build -p replica --release --target wasm32-unknown-unknown --locked --features vectors
step wasm-bindgen target/tools/bin/wasm-bindgen --target web --out-dir target/wasm-load/pkg \
  target/wasm32-unknown-unknown/release/replica.wasm
}

wasm_loads() {
# The same exported function, natively, in Node and in a headless browser.
input=2638
native=$(cargo run -p wasm-load --locked --quiet -- "$input")
echo "native: load_probe($input) = $native"
step load-node node tools/wasm-load/node.mjs target/wasm-load/pkg "$input" "$native"
step load-browser node tools/wasm-load/browser.mjs target/wasm-load/pkg "$input" "$native"

# The encoding vectors (T0, #2639) through the same WASM build and the cborg library, in Node. The native build runs
# them in `cargo test` (crates/replica/tests/encoding.rs).
step encoding-vectors bash -c 'npm ci --prefix tools/encoding-vectors --no-audit --no-fund &&
  node tools/encoding-vectors/run.mjs target/wasm-load/pkg crates/replica/fixtures/encoding'

}
web_steps() {
step web-deps npm ci --prefix web --no-audit --no-fund
# #3871: every content kind's entry draws (web/kind-entries.test.ts, beside src/, so web-unit does not find it).
step web-kind-entries node --test web/kind-entries.test.ts
# B15: acquire only the released inputs and exercise the actual prepared artifact, after the locked page dependencies.
step body-presets bash -c 'node tools/import-body/prepare.mjs --out .local/ci-body-assets --test'
step body-import node --test tools/import-body/refresh-metadata.test.mjs tools/import-body/body-companion.test.ts
# The page's typecheck, the first half of its `npm run build` (install-v2, release-v2), after the links above (#1960).
step web-types bash -c 'cd web && npx tsc --noEmit -p .'
# Every page unit test, found by name (web/src/**/*.test.ts and *.test.mjs), so a new one runs here with no edit. A
# file that starts target/debug/worldd (the words path V1b #3361, a still world V5b, the sky live) times a served world
# on the wall clock, so those run one at a time after the rest; the rest run in parallel. Some read the replica WASM
# package (wasm_pkg, above). Named by file: Node 24 reads a bare folder as one file, not as the tests inside it.
web_tests() { find web/src \( -name "*.test.ts" -o -name "*.test.mjs" \) -not -path "*/node_modules/*" | sort; }
step web-unit node --test $(grep -L target/debug/worldd $(web_tests))
step web-served bash -c "cargo build -p worldd --locked --quiet && node --test --test-concurrency=1 $(grep -l target/debug/worldd $(web_tests) | tr '\n' ' ')"

}
wasm_goldens() {
# The ids goldens (T3, #2640): the same WASM build in Node gives fixtures/ids/goldens.txt exactly, as the native build
# does in `cargo test` (crates/replica/tests/ids.rs).
step ids-goldens node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.ids_goldens(), want = readFileSync("crates/replica/fixtures/ids/goldens.txt", "utf8");
  console.log(`${got}ids-goldens: WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} the file`);
  if (got !== want) process.exit(1);'
# The time goldens (T5, #2643), beat 1,000,000 at 130 a minute among them, the same way (crates/replica/tests/time.rs).
step time-goldens node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.time_goldens(), want = readFileSync("crates/replica/fixtures/time/goldens.txt", "utf8");
  console.log(`${got}time-goldens: WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} the file`);
  if (got !== want) process.exit(1);'
# The pose goldens (T4, #2644): the three fixtures and 1,000 hand-offs, the same way (crates/replica/tests/pose.rs).
step pose-goldens node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.pose_goldens(), want = readFileSync("crates/replica/fixtures/pose/goldens.txt", "utf8");
  console.log(`${got}pose-goldens: WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} the file`);
  if (got !== want) process.exit(1);'
# The effects goldens (T6, #2645): the seven generic changes' bytes and state hashes, the same way (tests/effects.rs).
step effects-goldens node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.effects_goldens(), want = readFileSync("crates/replica/fixtures/effects/goldens.txt", "utf8");
  console.log(`${got}effects-goldens: WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} the file`);
  if (got !== want) process.exit(1);'
# The intents goldens (T10, #2664): every kind of intent's envelope, the same way (crates/replica/tests/intents.rs).
step intents-goldens node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.intents_goldens(), want = readFileSync("crates/replica/fixtures/intents/goldens.txt", "utf8");
  console.log(`${got}intents-goldens: WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} the file`);
  if (got !== want) process.exit(1);'
# #8471: editCheck on a copy synced again between checks (a record replaced, a definition's entry arriving late, a node
# removed, the kinds text changed) gives what a fresh copy gives, and the verdict each change should give.
step edit-check-resyncs node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const rows = r.editCheckResyncs().trim().split("\n"), wrong = rows.filter((l) => !/ same ok$/.test(l));
  console.log(`edit-check-resyncs: WASM in Node ${process.version}, ${rows.length} checks, ${wrong.length} wrong`, wrong);
  if (wrong.length || rows.length !== 80) process.exit(1);'
# The malformed intents (I2, #2689): the WASM build refuses each by the registry name beside it, as the native build
# does in `cargo test` (crates/replica/tests/intent_decode.rs).
step intent-decode node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const rows = r.intent_decode_table().trim().split("\n"), wrong = rows.filter((l) => { const [, a, b] = l.split(" "); return a !== b; });
  console.log(`intent-decode: WASM in Node ${process.version}, ${rows.length} malformed intents, ${wrong.length} refused by another name`, wrong);
  if (wrong.length || rows.length < 60) process.exit(1);'
# The checker a client loads by hash (T10, #2664): replica for wasm32 with no wasm-bindgen exports, so no imports.
step checker-artifact bash -c 'CARGO_TARGET_DIR=target/checker cargo build -p replica --release \
    --target wasm32-unknown-unknown --locked --features checker &&
  CHECKER_WASM="$PWD/target/checker/wasm32-unknown-unknown/release/replica.wasm" \
    cargo test -p replica --test intents --locked the_built_checker_artifact_loads_by_its_hash -- --nocapture'
}
client_steps() {
# #6739: every client this leg drives is the one people are served, the `soul` release v2/client/release.json pins,
# fetched by hash through pin.mjs and unpacked as it unpacks for a person (client/test/compat/pinned/source.mjs); never
# an older copy (the one this repository carried is gone, #7364; its tests are soul's and run in its CI).
# The pinned client walks this checkout's world (#6399): the pinned release (and each one it lists as supported), from
# its served set in an empty folder, pairs, looks, finds, acts and answers its owner, in the shape its served skill.md
# gives, and gets words kept for it while it was stopped (#6535).
# #7175: on Eden's district, an owner's "sit on the bench by the pond" comes with a first meant act that is done. Its
# world is exported from the template, which reads packages/ground, generators and world-compiler: they find zod and
# each other in packages/node_modules, as for showcase-plans below (this leg runs no pnpm install).
# First of the client's steps: a world change that breaks the client people have fails here, by name.
step client-pinned-walk bash -c 'npm install --no-save --no-package-lock --no-audit --no-fund --prefix ../packages zod@4.6.7 &&
  mkdir -p ../packages/node_modules/@souls && ln -sfn ../../ground ../packages/node_modules/@souls/ground &&
  ln -sfn ../../generators ../packages/node_modules/@souls/generators &&
  cargo build -p directoryd -p gatewayd -p worldd -p testworld --locked --quiet &&
  node --test client/test/compat/pinned/walk.test.mjs client/test/compat/pinned/meant.test.mjs'
# Worlds on more than one machine (#6537): two loopback addresses stand in for two machines, each with a world, its
# gateway and its own origin, behind one front origin and one relay. First its port choice, with a forced draw (#8669).
step two-machines bash -c 'node --test tools/ops/tests/two-machines-ports.test.mjs && cargo build -p gatewayd -p worldd -p testworld --locked --quiet && bash tools/ops/tests/two-machines.sh target/debug target/wasm-load/pkg'
# A gateway reaches the directory from another machine (#6539): the directory at its machine's listed address answers
# a world on another machine (an owner's message, a creator's sign-in) and refuses an address the list does not name.
step directory-remote bash -c 'cargo build -p gatewayd -p worldd -p directoryd -p testworld --locked --quiet && bash tools/ops/tests/directory-remote.sh target/debug target/wasm-load/pkg'
# Forsake world (#5006) against the real directory, its machine's host agent and the gateway (#6591).
step forsake bash -c 'cargo build -p gatewayd -p worldd -p directoryd --bins --locked --quiet && node --test tools/ops/tests/forsake.test.mjs'
# The world's side of the served client (R17, #2818; K43): a machine's switch between served sets, and the pinned
# client on served worlds: a calendar item (E7), a climb onto a deck bay, a walk on open ground, and speech.
step client-served bash -c 'cargo build -p directoryd -p gatewayd -p worldd --locked --quiet &&
  node --test client/served/switch.test.mjs client/served/served.test.mjs client/served/safety.test.mjs client/served/calendar.test.mjs client/served/climb.test.mjs client/served/ground-walk.test.mjs client/served/speech.test.mjs'
# The owner's box (W10, #2802): the page's message reaches the waiting agent, the act's phases and the close come back
# to the owner's view socket alone, and the words are in no log, stream part or world file.
step web-owner-box node --test web/src/owner/box.e2e.ts
# A creator's terrain (G5, #2762): a landform's patches by today's packages/ground (zod is its one dependency; this job
# runs no pnpm install).
step creator-terrain bash -c 'npm install --no-save --no-package-lock --no-audit --no-fund --prefix ../packages/ground zod@4.6.7 &&
  node --test tools/terrain/*.test.ts'
# The Eden showcase plans on current Eden (#7058): Eden exported from its template, served, and every plan in
# worlds/patches/eden-2026-showcase-* applied by its creator; a refused op fails. The export reads packages/ground,
# generators and world-compiler, which find zod and each other in packages/node_modules (this leg runs no pnpm install).
# The world is a release build: a debug world checks an edit on Eden slower than the edit's 8 s.
step showcase-plans bash -c 'npm install --no-save --no-package-lock --no-audit --no-fund --prefix ../packages zod@4.6.7 &&
  mkdir -p ../packages/node_modules/@souls && ln -sfn ../../ground ../packages/node_modules/@souls/ground &&
  ln -sfn ../../generators ../packages/node_modules/@souls/generators &&
  cargo build --release -p gatewayd -p worldd --locked --quiet && node --test tools/import-eden/showcase/plans.test.mjs'
# A thing used together keeps its ground clear on Eden (#8374): nothing solid on a see-saw's or a chess table's
# footprint or where its members stand. Eden exported here, on the packages the step above linked.
step together-clear node --test tools/import-eden/export/together-clear.test.mjs
# The exporter's things and slots against the entries the engine numbers them by, and the two operators' tools that read
# Eden's things, on the same linked packages (#8840).
step export-with node --test tools/import-eden/export/with.test.ts tools/ops/fountain-rim-seats.test.mjs tools/ops/tennis-court-gate.test.mjs
# The standing sweep's plan step (#8468): a showcase plan's place, move and remove applied to a template's facts.
step standing-sweep-plans node --test tools/standing-sweep/plans.test.mjs
}
driver_served() {
# The driver on a served world (X7, #4015): N2's test world seeded with ten Souls (`worldd seed`), run by `worldd serve`
# behind its own gatewayd; the driver starts nothing and signs in the seeded Souls' tokens (`--remote`, `--tokens`) for
# a 60 s ladder-10-uneven, its says sent (`--speech`). Passes when every act is sent and answered (a receipt or a
# refusal by name), the says with receipts, with no error and no socket closed; the report's minutes are printed.
step driver-served bash -c 'set -euo pipefail
  cargo build -p gatewayd -p worldd -p testworld -p driver --locked --quiet
  # The folder goes only once worldd and gatewayd have ended (SIGKILL after 15 s): a stopping worldd still backs up its
  # stream for up to 8 s (R15, #4469), as v2/tools/teardown/stop.mjs does for the Node tests.
  stop() {
    local p x; p=$(jobs -p); kill $p 2>/dev/null || true
    for x in $p; do for _ in $(seq 150); do kill -0 "$x" 2>/dev/null || break; sleep 0.1; done; done
    kill -9 $p 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$d"
  }
  t=${CARGO_TARGET_DIR:-target}/debug d=$(mktemp -d); trap stop EXIT
  "$t"/testworld --out "$d" >/dev/null
  "$t"/worldd seed --facts "$d/testworld-s1-t0.facts.json" --dir "$d/w" --souls 10 --at -40,30 >/dev/null
  "$t"/worldd serve --dir "$d/w" --socket "$d/w.sock" >"$d/worldd.log" 2>&1 &
  for _ in $(seq 300); do grep -q "listening " "$d/worldd.log" && break; sleep 0.1; done
  "$t"/gatewayd --listen 127.0.0.1:0 --world "$d/w.sock" --tokens "$d/w/tokens" --build 1220 >"$d/g.out" 2>"$d/g.log" &
  for _ in $(seq 100); do grep -q "^listening " "$d/g.out" && break; sleep 0.1; done
  node tools/driver/loads.mjs ladder-10-uneven --seconds 60 --out "$d/schedule.txt"
  "$t"/driver --schedule "$d/schedule.txt" --dir "$d/run" --tokens "$d/w/souls.tokens" --speech \
    --remote "ws://$(sed -n "s/^listening //p" "$d/g.out")"
  node -e "const r = JSON.parse(require(\"fs\").readFileSync(process.argv[1], \"utf8\")), m = r.perMinute;
    const sum = (f) => m.reduce((s, x) => s + f(x), 0), n = (o) => Object.values(o).reduce((s, v) => s + v, 0);
    const answered = sum((x) => x.answered), receipts = sum((x) => x.receipts), errors = sum((x) => n(x.errors)), sent = r.all.sent;
    console.log(\`driver-served: \${sent} of \${r.intendedActs} acts sent, \${answered} answered (\${receipts} receipts), \${errors} errors, \${r.socketsClosed} sockets closed\`);
    if (r.world !== \"remote\" || sent !== r.intendedActs || !sent || answered !== sent || !receipts || errors || r.socketsClosed) process.exit(1);" "$d/run/report.json"'
}
replica_equal() {
# The replica (R1, #2684): T6's fixtures, the query cases and 100,000 effects generated from a seed, natively and the
# same WASM build in Node, with the same answer at every step; prints effects a second, the .wasm size and start time.
step replica-equal bash -c 'cargo run -p bench --release --bin replica-equal --locked --quiet -- target/replica-equal &&
  node tools/bench/replica-equal/node.mjs target/wasm-load/pkg target/replica-equal crates/replica/tests/queries.txt'
}
# Reads target/tmp/rules, which tests/rules.rs (tests_rest) writes.
rules_equal() {
# The form rules (R2, #2685): every case `cargo test` ran (tests/rules.rs: 10,000 generated, and the case files) through
# the same WASM build in Node, giving the native answers byte for byte.
step rules-equal node --input-type=module -e '
  import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url";
  const r = await import(pathToFileURL("target/wasm-load/pkg/replica.js").href);
  r.initSync({ module: readFileSync("target/wasm-load/pkg/replica_bg.wasm") });
  const got = r.rules_run(readFileSync("target/tmp/rules/run.json", "utf8")), want = readFileSync("target/tmp/rules/native.txt", "utf8");
  console.log(`rules-equal: ${want.split("\n").length - 1} cases, WASM in Node ${process.version}, ${got === want ? "equal to" : "DIFFERENT from"} native`);
  if (got !== want) process.exit(1);'
}
facts() {
# The fact sheet (V10, #2720): a 20 s recording's live and history sheets and one factsAt record, the same bytes
# from the same WASM build in Node as natively (tools/facts/wasm.mjs).
step facts-wasm bash -c 'cargo run -p facts --release --locked --quiet -- vectors target/facts-vectors &&
  node tools/facts/wasm.mjs target/wasm-load/pkg target/facts-vectors'
# R16's history against the sheet (R16b, #3480): a 120 s recording's event index, asked by place, thing and Soul.
step facts-history bash -c 'cargo run -p facts --release --locked --quiet -- record target/facts-history 120 &&
  cargo run -p facts --release --locked --quiet -- sheet target/facts-history history 0 120 target/facts-history/sheet &&
  node tools/facts/history.mjs target/facts-history target/facts-history/sheet 120'
}
# Reads target/tmp/hatch, which crates/sim/tests/hatch.rs (tests_sim) writes.
hatch() {
# The code hatch (F8, #2823): the world's 1,000 chess-move cases (crates/sim/tests/hatch.rs, in the tests step) through
# the same WASM build in Node, the daemon's runtime, and in a headless browser, each giving the world's table exactly.
step hatch-three-hosts bash -c 'node web/src/hatch/hatch.node.mjs && node web/src/hatch/hatch.browser.mjs'
}
# The daily full run on main (schedule) or V2_FULL=1 (ci.yml sets it on a manual run with no `pr`), never per change:
# the nightly tests (tests_worldd_nightly) and the speed bars.
full=
[[ "${GITHUB_EVENT_NAME:-}" == schedule || "${V2_FULL:-}" == 1 ]] && full=1
speed_bars() {
  # The speed bars: the wall-clock bounds the tests above print but do not assert (a loaded runner misses them with
  # no fault in the code), asserted here with V2_SPEED_BARS=1, Rust in release. Printed; a miss warns, never fails.
  # The client's own bars (reflex, command, daemon) are soul's, run in its CI (#6739).
  step speed-bars bash -c 'export V2_SPEED_BARS=1 &&
    cargo test --release --locked -p sim -p assets -p worldd -p gatewayd -- --include-ignored --nocapture \
      speed_bar a3_a4_a5_twenty_panics n19_a1_a2 a1_to_a5_ground_rebuilt a3_child_bounds a1_the_real_clock \
      c8_an_intent_with_no_answer ||
    echo "::warning::a speed bar was missed (see above)"'
}

# The pre-push check. Changed means against the merge base with V2_QUICK_BASE (default origin/main), plus uncommitted
# and untracked files. A change to the workspace's Cargo.toml, Cargo.lock, clippy.toml or toolchain lints everything.
# It lints the changed crates only: a crate whose dependents break is CI's catch, not this one's.
quick() {
  step format cargo fmt --all --check
  no_kind_names
  local base all= f d name seen=' ' args=()
  base=$(git merge-base HEAD "${V2_QUICK_BASE:-origin/main}" 2>/dev/null) || base=HEAD
  while IFS= read -r f; do
    [[ -n $f ]] || continue
    case "$f" in Cargo.toml | Cargo.lock | clippy.toml | rust-toolchain.toml) all=1; continue ;; esac
    d=$(dirname "$f")
    while [[ $d != . && ! -f $d/Cargo.toml ]]; do d=$(dirname "$d"); done
    [[ $d != . ]] || continue
    # A crate with its own workspace (a hatch's module) is not one of v2's packages.
    ! grep -q '^\[workspace\]' "$d/Cargo.toml" || continue
    name=$(sed -n 's/^name *= *"\(.*\)"$/\1/p' "$d/Cargo.toml" | head -n1)
    [[ -n $name && $seen != *" $name "* ]] || continue
    seen+="$name "; args+=(-p "$name")
  done < <({ git diff --name-only --relative "$base"; git ls-files --others --exclude-standard; } | sort -u)
  if [[ -n $all ]]; then step lints cargo clippy --workspace --all-targets --locked -- -D warnings
  elif ((${#args[@]})); then step lints cargo clippy "${args[@]}" --all-targets --locked -- -D warnings
  else echo "v2: no Rust crate changed since $(git rev-parse --short "$base"); Clippy skipped"; fi
}
if [[ $leg == quick ]]; then quick; exit 0; fi

# The legs. `all` keeps one order that satisfies every read above.
on() { [[ $leg == all || $leg == "$1" ]]; }
if on rust; then
  rust_checks; tests_rest; small_node; small_node2; wasm_pkg; rules_equal
fi
if on sim; then tests_sim; wasm_pkg; hatch; fi
if on worldd; then tests_worldd; tests_worldd_disk; fi
if on worldd-long; then tests_worldd_long; fi
if on worldd-edit; then tests_worldd_edit; fi
if on worldd-nightly && [[ -n $full ]]; then tests_worldd_nightly; fi
if on worldd-slots && [[ -n $full ]]; then tests_worldd_slots; fi
if on worldd-rack && [[ -n $full ]]; then tests_worldd_rack; fi
# Both in release (#6365): in a debug build on 48 cores sim's lib tests alone took 12 minutes and worldd's eden.rs 52.
for k in 0 1; do if on "facts-sim-$k" && [[ -n $full ]]; then tests_facts sim "$k/2" --release; fi; done
# The template publish test's Eden case, which needs Eden's facts (the client leg has none and skips it; #7684): here on
# the export the sim leg just made, and a skip fails the step.
if on facts-sim-0 && [[ -n $full ]]; then
  step templates-publish-eden bash -c 'set -o pipefail; export EDEN_FACTS=$(cd .. && pwd)/.local/import-eden/eden-2026.facts.json &&
    cargo build -p worldd -p templates --locked --quiet && node --test --test-reporter=tap tools/templates/publish.test.mjs |
    tee /dev/stderr | { ! grep -E "# SKIP( |$)|^# skipped [1-9]"; }'
fi
# The walk gate (#7805): every committed template's world, walked by the engine's own rules, against its baseline
# (tools/walk-gate/baseline), and the faults it plants; each template exported here, so a skip fails the step.
if on facts-sim-1 && [[ -n $full ]]; then
  step walk-gate bash -c 'set -o pipefail; cd .. && node --test --test-reporter=tap --test-concurrency=1 \
    v2/tools/walk-gate/walk-gate.test.mjs | tee /dev/stderr | { ! grep -E "# SKIP( |$)|^# skipped [1-9]"; }'
fi
for k in 0 1 2 3 4 5 6; do if on "facts-worldd-$k" && [[ -n $full ]]; then tests_facts worldd "$k/7" --release; fi; done
# The tools' crates' facts tests (#7684), each crate's all, on a leg of their own: after worldd's part on its last leg
# their builds took that leg past its 45-minute limit (#7648).
if on facts-tools && [[ -n $full ]]; then for c in templates import-world import-eden bench; do tests_facts "$c" 0/1 --release; done
  # an edited world's import by the runbook's command, with the crate built above (#8840)
  step import-world-runbook node --test tools/import-world/test/import-world.test.ts; fi
if on wasm; then wasm_pkg; wasm_loads; wasm_goldens; replica_equal; facts; fi
if on client; then
  wasm_pkg; ops_health; web_steps; client_steps; driver_served
  [[ -z $full ]] || speed_bars
fi
