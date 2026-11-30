# #5652: the second farm job script. Run with bash in the checkout's root: the name of its new output folder in
# $FARM_DATA, then, only for tries, the worlds to make (such as 4,5,6,7). With no worlds named, no world is made.
#
# Before and after its build it prints only each farm job's lane name. It checks the farm's pinned Rust 1.94.0, its list
# of components and that its cargo and rustc are there, and uses them, offline. It builds worldd's tests in the lane's
# own Cargo target folder. It runs the known answers that make no world, and then reads job 2's kept worlds (this
# issue's own, in $FARM_DATA/5652b: each one's facts.json, and its w folder's world.json, world.kinds, log, one view
# header, and entries), whose own known answers must hold first. It hashes world 3's log before and after. If worlds
# are named, it makes them, as the first script does, and then reads any of them whose log shows a holder moved. At its
# end it looks for a served world whose command names its output folder. It opens no lock file, no other lane's files
# and no seat, token, key or pairing file. It writes only in its own new output folder and the Cargo target folder.
set -u
stop() { echo "STOP: $1 ($(date -u +%FT%TZ))"; exit 3; }
who() {
  lanes=$(ps -eo args | grep "^bash bin/farm-exec " | cut -d' ' -f3 | sort | uniq -c)
  echo "lanes waiting or running:" $lanes
  echo "$lanes" | grep -q " 5652-out$" || stop "the list does not show this job itself"
  if echo "$lanes" | grep -q " rel0153"; then stop "a release job is here"; fi
  [ "$(echo "$lanes" | wc -l)" -le 4 ] || stop "more than 4 lanes have jobs, so one may be waiting"
}
echo "SLOT TAKEN $(date -u +%FT%TZ)"
who
git rev-parse HEAD
[ -z "$(git --no-optional-locks status --porcelain)" ] || stop "the checkout is not clean"

OUT="${FARM_DATA:?}/${1:?}"
WORLDS="${2:-}"
KEPT="$FARM_DATA/5652b"
mkdir "$OUT" || stop "the output folder is there already"
mkdir "$OUT/t" || stop "no temp folder"
[ "$(printf '%s' "$OUT/w1/w" | wc -c)" -le 48 ] || stop "a world's path would be too long"
export TMPDIR="$OUT/t" FRAME_OUT="$OUT"
TC="$HOME/.rustup/toolchains/1.94.0-x86_64-unknown-linux-gnu"
[ -x "$TC/bin/cargo" ] && [ -x "$TC/bin/rustc" ] || stop "the pinned toolchain is not complete"
grep -q "^rust-std-x86_64-unknown-linux-gnu$" "$TC/lib/rustlib/components" || stop "the toolchain has no rust-std"
export PATH="$TC/bin:$PATH" RUSTUP_AUTO_INSTALL=0 CARGO_NET_OFFLINE=true
[ "$(command -v cargo)" = "$TC/bin/cargo" ] || stop "cargo is not the toolchain's own"
command -v node > "$OUT/node.txt" || stop "there is no node"
cd v2 || stop "no v2"
cargo test --locked -p worldd --test edit_served --no-run > "$OUT/build.txt" 2>&1
built=$?
echo "== build exit $built ($(date -u +%FT%TZ))"
[ "$built" = 0 ] || { grep -E -A 14 "^error" "$OUT/build.txt" | head -c 12000; stop "the build failed"; }

ONTO=set_down_onto
LOOP=$ONTO::seated_loop
FRAME=$LOOP::frame_out
# one <name> <lines to show> <test> [--ignored]: one test in its own process. All its output is kept in a file.
one() {
  name=$1; show=$2; shift 2
  cargo test --locked -p worldd --test edit_served -- --exact "$@" --nocapture > "$OUT/$name.txt" 2>&1
  code=$?
  echo "== $name exit $code ($(date -u +%FT%TZ))"
  grep -E "^test result|panicked|NO RESULT|^assertion|^  (left|right)|$show" "$OUT/$name.txt" | cut -c 1-1500
  # A name that matches no test also exits 0.
  grep -q "^test result: ok. 1 passed; 0 failed; 0 ignored" "$OUT/$name.txt" || [ "$code" != 0 ] || code=4
  return $code
}

one k1 "NONE" "$LOOP::loop_0_out" || stop "a known answer failed"
one k2 "NONE" "$LOOP::loop_0_read_made_up" || stop "a known answer failed"
one k3 "NONE" "$ONTO::onto_0_move_reader" || stop "a known answer failed"
one k4 "NONE" "$ONTO::onto_0_unknown_move" || stop "a known answer failed"
one k5 "NONE" "$ONTO::onto_0_walk_outs" || stop "a known answer failed"
one k6 "NONE" "$ONTO::onto_0_live_out" || stop "a known answer failed"
one k7 "NONE" "$FRAME::frame_0_made_up" || stop "a known answer failed"
echo "before: w3 $(sha256sum < "$KEPT/w3/w/log")"
FRAME_KEPT="$KEPT" FRAME_KNOWN=1 one kept "KEPT KNOWN" "$FRAME::frame_2_read" --ignored
kept=$?
echo "after: w3 $(sha256sum < "$KEPT/w3/w/log")"
[ "$kept" = 0 ] || stop "a known answer failed on the kept worlds"
if [ -z "$WORLDS" ]; then echo "JOB END $(date -u +%FT%TZ), no world made"; exit 0; fi

who
FRAME_WORLDS="$WORLDS" one tries "CHECK:|TRY:|WALK:|RESULT:|BEGINS|ENDS:|REACHED|DIFFERENT|NOT MADE|STOP|HOLDER" "$FRAME::frame_1_tries" --ignored
tries=$?
FRAME_KEPT="$OUT" one read "THE MOVE|NO HOLDER|THE LOG'S END" "$FRAME::frame_2_read" --ignored
echo "reading this job's worlds: exit $?"
# Listed before the search starts, so the search is not in the list.
all=$(ps -eo pid,ppid,pgid,user,args)
echo "worlds of this job's folder still served: $(echo "$all" | grep -cF "serve --dir $OUT/")"
echo "$all" | grep -F "serve --dir $OUT/"
echo "JOB END $(date -u +%FT%TZ), tries exit $tries"
exit $tries
