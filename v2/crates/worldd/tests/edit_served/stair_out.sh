#!/usr/bin/env bash
# #5647's farm job: bash v2/crates/worldd/tests/edit_served/stair_out.sh <ground|cases> <the kept world's log>
# Reads the kept log, and nothing else of the kept world. Makes one new folder, $FARM_DATA/5647-ed-<step> (one that
# exists is an error), with its own copy of the log, its worlds and its output. Deletes nothing.
set -euo pipefail
step=$1
kept=$2
stop() { echo "STOP: $1"; exit 3; }
date -u
# Who is here, once this job has its slot: the lane names only.
lanes=$(ps -eo args | grep "^bash bin/farm-exec " | awk '{print $3}' | sort -u)
held=$(cat "$HOME"/souls-farm/locks/slot*/job)
echo "lanes waiting or running:" $lanes
echo "slots held: $(echo "$held" | awk '{print $1}' | tr '\n' ' ')"
echo "$lanes" | grep -q "^5647-ed$" || stop "the list does not show this job itself"
if echo "$lanes" | grep -q "^rel0153"; then stop "a release job is here"; fi
[ "$(echo "$held" | wc -l)" -le 4 ] || stop "more than 4 jobs hold slots"
# Nothing is installed or downloaded: the pinned Rust and its parts, read from its own files before any cargo command.
channel=$(sed -n 's/^channel = "\(.*\)"$/\1/p' v2/rust-toolchain.toml)
rust="$HOME/.rustup/toolchains/$channel-x86_64-unknown-linux-gnu"
[ -x "$rust/bin/cargo" ] || stop "Rust $channel is not installed"
for part in rustfmt clippy rust-std-wasm32-unknown-unknown; do
  grep -q "^$part" "$rust/lib/rustlib/components" || stop "Rust $channel has no $part"
done
export RUSTUP_AUTO_INSTALL=0 CARGO_NET_OFFLINE=true
out="${FARM_DATA:?}/5647-ed-$step"
mkdir "$out"
echo "commit $(git rev-parse HEAD); folder $out"
before=$(sha256sum < "$kept")
cp "$kept" "$out/log"
copy=$(sha256sum < "$out/log")
after=$(sha256sum < "$kept")
echo "the kept log: $(stat -c %s "$kept") bytes, $before; after the copy: $after"
echo "the copy:     $(stat -c %s "$out/log") bytes, $copy"
[ "$before" = "$copy" ] && [ "$before" = "$after" ]

export STAIR_OUT_LOG="$out/log" STAIR_OUT_DIR="$out" SERVED_ECHO=1
cd v2
cargo test -p worldd --release --test edit_served --no-run
date -u
run() {
  cargo test -p worldd --release --test edit_served -- "$@" --nocapture --test-threads=1 2>&1 | tee -a "$out/output.txt"
}
m=step_out::stair_out::stair_out
failed=0
case "$step" in
  ground)
    run --exact step_out::step_out_the_body_the_world_moved_is_the_one_its_entry_is_on "${m}_its_own_arithmetic_has_known_answers"
    run --ignored --exact "${m}_the_ground_and_the_lines"
    ;;
  cases)
    run --exact "${m}_its_own_arithmetic_has_known_answers"
    for t in "$m"_the_line_alone "$m"_b_by_another_way "$m"_c_one_plain_walk "$m"_a_make_way_then_again; do
      date -u
      if run --ignored --exact "$t"; then echo "$t: the test passed"; else echo "$t: the test failed"; failed=1; fi
    done
    ;;
  *) echo "no such step: $step"; exit 2 ;;
esac
date -u
echo "the kept log at the end: $(sha256sum < "$kept")"
[ "$before" = "$(sha256sum < "$kept")" ]
exit "$failed"
