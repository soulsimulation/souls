# What a world's memory is, by owner

A world's memory, measured part by part (Memory M12, #5511; first measured in M4, #5484). Every memory change states
its effect with these tables: bytes in use at each start-up stage, and a heap profile read by owner (which part of the
world holds the bytes).

**A test box only, never production.** Both builds replace the world's allocator; the profile build is about a hundred
times slower, and its watchdog never ends a stalled clock. A release build has neither: the features are off by
default, so it keeps the system's allocator and does not link `dhat` (`cargo tree -p worldd -i dhat` finds nothing).

## Build

From `v2/`, two builds, one feature each (they cannot be combined; each installs its own allocator):

```sh
cargo build --release -p worldd --features heap-count
cp "${CARGO_TARGET_DIR:-target}/release/worldd" worldd-count
CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --release -p worldd --features heap-profile
cp "${CARGO_TARGET_DIR:-target}/release/worldd" worldd-profile
```

- `heap-count` (`src/heap.rs`): exact counters over the system's allocator. Each start-up stage prints a line
  `heap <stage> in_use_B= peak_since_B= blocks= total_alloc_B= rss_anon_kB= hwm_kB= threads=`, then a `settled+<n>s`
  line every 10 s after the world listens until `$WORLDD_HEAP_SETTLE`, then every 30 s.
- `heap-profile`: dhat records every allocation's stack and writes the profile `$WORLDD_HEAP_SETTLE` seconds after the
  world listens. Debug info (`CARGO_PROFILE_RELEASE_DEBUG=1`) gives the stacks their names.

## Run

`run.sh <worldd> <facts.json> <world> <label>` seeds the world once (no Souls), serves it alone, waits until it is at
rest, and prints its memory by map (`smaps.py`), its threads and the heap lines. Files go to `$OUT` (default
`.local/memory` in the repository). Seed with the count build (`SEED=worldd-count`); the profile build seeds slowly.

```sh
SEED=./worldd-count ./tools/bench/memory/run.sh ./worldd-count ../worlds/templates/empty/facts.json empty empty-count
SEED=./worldd-count ./tools/bench/memory/run.sh ./worldd-profile ../worlds/templates/empty/facts.json empty empty-profile
```

- A facts file is a world's content as `worldd seed --facts` reads it. The empty world's is
  `worlds/templates/empty/facts.json`; `v2/tools/import-eden/export/export.ts --template worlds/templates/<name>.json`
  writes one for another template (Eden 2026 by default).
- `SETTLE` (40 s): how long after listening it is measured. An Eden-content world under the profile build needs about
  `SETTLE=420` to come to rest. `STARTS=2` starts it twice and measures the second start. `ENTRIES` is the kind
  library (`content/kinds`).

## Read

- `owners.py <label>.dhat.json eb --rules owners.txt`: bytes in use when the profile was written, by owner, with the
  share of the total, then the largest sites no rule names (`(unassigned)`). `gb` gives the peak instead.
- Compare its total with the count build's `in_use_B` on its last `settled` line: the profile's sum should be within
  10 % of the counters (dhat counts the same bytes; the two runs differ only by what each start did). The readers'
  MB are 2^20 bytes, so divide `in_use_B` by 1,048,576 to compare: on the farm box the two agree within 1 %.
- `owners.txt`: one owner a line, `owner<TAB>regex [&& regex]`; the first rule whose every regex matches a frame of the
  stack wins, so the more specific rules come first. When a change moves code, an owner falls into `(unassigned)`:
  add or fix its rule so that every owner over 1 % of an Eden-content world is named and `(unassigned)` stays under 2 %.
- `owners.py <profile> eb` with no rules: by allocation site and by outer path, to write a new rule.
- `stacks.py <profile> eb 40 10`: the 40 largest stacks, 10 frames each.
