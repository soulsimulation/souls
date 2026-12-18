# Durability, one writer, and the directory

Engine v2 T11 (#2665), contract T11 in [TRUNK.md](TRUNK.md). It fixes when an effect counts as durable (twice), how
one writer per zone is enforced, and what the directory records. Code: `v2/crates/replica/src/durability.rs`, all of
it fakes in memory. Fixture: `v2/crates/replica/fixtures/durability/record.diag`. Checks:
`crates/replica/tests/durability.rs`. The real log, shipping and directory (K4, O3, W8), checkpoints (K5) and pinning
and rolling builds (O1, O7) are not here.

## Durable twice

1. **An effect is durable twice:** on the machine's disk, and off the machine. Acts are acknowledged at the first.
   The off-machine mark, in the world's directory record (rule 9), names the last sequence stored off the machine.
2. **What cannot be undone waits for the second.** That is travel between worlds, and anything the owner names later
   (the final audit's ruling on TRUNK's "anything with stakes"). A swap of things or amounts has no stakes and is
   acknowledged at the first point.
3. **What a takeover loses, exactly:** acts acknowledged on a writer's disk after the mark, when another claim takes
   the zone over at the mark (rule 5). That holds for a writer that died and for one that only paused past its
   lease, and those acts stay lost if the old disk comes back, since the new claim holds those sequences (rule 8). A
   process that restarts has lost its token, so it claims again and loses the same. The window is at most what a
   writer acknowledges between ships, within its lease; shipping often keeps it small, and what cannot be undone is
   never in it.

## One writer per zone

4. **One writer per zone, by an epoch:** a number in the zone's directory record that only grows. A world has one
   zone today.
5. **A claim is a conditional write.** A writer reads the record and writes it back with a new takeover, `[epoch,
   from, machine, token]`: the next epoch, the mark plus one, its machine, and a token, on condition that the record
   is the version it read. The token is 16 bytes the claimant draws from the operating system's random source at each
   claim, like a T3 scope, never from the world's random numbers (the fake reads `/dev/urandom`; only servers claim).
   The token names the claim; the machine is only where it runs, so two processes on one machine, or one machine
   claiming again, are two claims. Of two writers that start at once, the store lets exactly one through; the other
   is refused (`precondition-failed`, HTTP 412). A machine that claims again keeps nothing on its disk at or after its
   new takeover. A world serves before its claim is held (R17, 0.133): a start whose store does not answer listens
   at once and claims on its shipping thread, tried with back-off until the store answers. The records it writes
   meanwhile wait on its disk and are shipped under that claim, its history archive writes nothing until the claim is
   held, and acts with stakes (rule 2) stay fenced, since the mark cannot move before it. Any refusal of the claim
   other than a store out of reach (`restart-gap`, another writer's claim, a record that does not decode) still ends
   the start by name.
6. **A lease is for liveness, never for safety.** It is elapsed time on the writer's own machine, never a comparison
   of clocks across machines, counted from when its last renewing write was sent. A writer renews by moving the mark,
   or, with nothing new, by rewriting the record (a heartbeat, which changes its bytes: rule 10). Past its lease it
   acknowledges nothing. Another machine claims only after the record's version has not changed for a lease; the
   claim itself is what makes it safe.
7. **The store refuses a stale writer's record write.** The stores are asked for only two conditions, which S3 and R2
   both offer atomically: create if absent (`If-None-Match: *`) and replace if unchanged (`If-Match`). There is no
   plain write. A create whose answer is a 5xx or never comes is read back: the same bytes there count as created,
   other bytes as the condition failing, and a store that cannot be read stays out of reach (#4014). A writer whose claim was taken, a paused one that resumes included, may still write to its own disk,
   and the store accepts the parts it creates under its own claim's token, but its move of the mark is refused: it
   writes the record on condition of the version it read, and only while the claim in force there carries its token.
   So it acknowledges nothing that waits for the mark, and readers ignore its parts (rule 8). A writer refused because
   another field changed between its read and its write (a build pinned) reads again and retries while its claim is
   still in force.
8. **Parts are named `part/<lineage>/<zone>/<epoch>/<token>/<sequence>`, and created only:** the token in hex, the
   numbers as 20 digits, and no machine name, so no name a machine chooses can break a key. Only the claim that drew
   a token makes parts under it, so a name already there under one's own token, holding the same bytes, is one's own
   earlier ship, retried; a create refused for any other reason (the same name with other bytes) stops the ship
   (`part-exists`). The record keeps every takeover since the last checkpoint. K5 trims them there, and must keep
   the takeover in force at the checkpoint's sequence and every one after it. A reader keeps a part only if its claim
   (epoch and token) is the one in force at its sequence (the last takeover at or before it) and it is at or before
   the mark; any other is ignored by name, `superseded-epoch` or `past-the-mark`. A key under the zone's prefix that
   is not a part's name is named in the reader's result (`unreadable`), never skipped. A disk refuses a write of an
   epoch lower than one it has seen (`epoch-stale`). Other S3-compatible stores must be tested for both conditions
   before use.

## The directory

9. **A world's directory record** is the object `world/<lineage>/<zone>`, `{1: lineage, 2: zone, 3: where it runs,
   4: epoch, 5: takeovers, 6: off-machine mark, 7: when it must wake, 8: pinned build, 9: writes}`:
   - **where it runs:** the machine, by a name (never a host or an address in anything published);
   - **its epoch,** with 3 and 4 repeating the last takeover (`record-inconsistent` otherwise);
   - **the takeovers:** `[[epoch, from, machine, token], ...]` since the last checkpoint;
   - **the off-machine mark;**
   - **when it must wake:** real time in microseconds since 1970, left out while it is awake;
   - **its pinned build:** the hash of the build that runs it, which a client's checker is loaded by (T10 rule 13);
   - **its writes:** how many times the record has been written, one more at every write.

   A fork keeps its parent's ids (T3), so the lineage is in every key: a fork's record and parts sit beside its
   parent's. The zone is in every key whole, its scope in hex and its counter.
10. **Every field changes only by a conditional write on the version read,** the pinned build and the wake included,
    so a build change and a claim cannot both win: the loser reads again. A record is created once. A real store's
    version is an ETag, a hash of the content; that serves because every write adds one to field 9, so no write
    leaves the bytes as they were, a heartbeat included, and no version repeats.
11. **Per Soul, the directory records where it is:** `soul/<soul>`, `{1: soul, 2: lineage of its world, 3: zone,
    5: writes}`, or `{1: soul, 4: transfer, 5: writes}` while it is in transit (X9), changed the same way, and only
    from where it is, when a Soul travels (T1). 5 counts the writes, as field 9 does for a world (rule 10).
12. **The directory's truth is a few small objects in the object store,** each written conditionally; machines keep
    a cached copy; there is no other database. W8 (#2729) builds it: `v2/crates/directoryd/src/directory` (claim,
    alarm, pinned build, a Soul's place and the claim holder's ship, each decided by the store, never the cache; a
    real S3-compatible store client) and the records in `v2/crates/replica/src/directory`.
13. **Checkpoints are taken by amount of log,** so restart time does not grow with the world. K5 builds them in
    `v2/crates/sim/src/checkpoint/`: one file per checkpoint, the last two kept; the hashes in
    `v2/crates/replica/src/tree/seal.rs`. Trimming the takeovers (rule 8) waits for the real directory (W8). Each
    checkpoint also keeps the log's durable place and the writer's minter (K4b), so a restart opens the log from
    there and mints no id twice. A served world (#3837) restarts its towns and views from the newest checkpoint too,
    and compacts its log (`sim::log` rule 9, `v2/crates/worldd/src/compactor.rs`): once the oldest checkpoint kept,
    the public stream's published parts and, with a store, the shipper's mark and the archive's closed objects have
    all passed 64 MiB of it, those bytes become a hole in the file (the same offsets after it) and `log.cut` names
    where it is read from. The log's copy off the machine (O3) and the archive stay the world's whole history.
    **A checkpoint is read whole or not at all** (#5211, after live Eden lost its terrain to a build that skipped a
    key it did not know): a record that holds a key the build does not read is refused by name, in the tree's
    records (`checkpoint-record`: a node, an audience, a link, a timer, a flight, a big field), in the root record
    (`checkpoint-root-bad`) and in a served world's carry, the part of its restart kept in the seed
    (`checkpoint-carry`). The restart then uses the checkpoint before and the log after it, or stops with
    `checkpoint-none-good`; it never starts from a checkpoint read in part. So a new key in any of these is a change
    of format, and putting back a build from before it has two outcomes. While a checkpoint from before the key is
    still kept (the last two are), the older build starts from that one and the log, and its next checkpoint
    replaces the newer build's: what the key held is kept only as far as the older checkpoint and the log hold it
    (true of a record written another way, not of new state). Once both kept checkpoints hold the key, the older
    build stops by name and the way out is forward. A node's fields are data and are carried whole whatever their
    numbers; the log's records keep the fields a build does not know (`effects.md`) and are never written again.

**Step 0, the paused writer as a timeline** (`a2_...`): a holds epoch 1, writes 0 to 2 and ships them (mark 2); a
pauses past its lease; b claims epoch 2 from sequence 3, writes 3 and ships it (mark 3); a resumes and writes 3 to its
own disk, unacknowledged; a ships, and the store refuses the mark (`precondition-failed`); a reader keeps epoch 1's 0
to 2 and epoch 2's 3, and ignores epoch 1's 3 as `superseded-epoch`; c then claims epoch 3, and the reader keeps and
ignores the same. The modelled store refuses the stale writer.

## What a served world syncs, and when

14. **The clock thread never waits for a disk** (#4134; `v2/crates/worldd/src/answers.rs`). Each sync is on a
    thread of its own, and the first point of rule 1 is reached in this order:
    - **Words** (K16's text store, `log.text/`): the clock queues an intent's words and goes on with the reference;
      the store's writer thread appends and syncs what has queued, once per batch.
    - **The tick's records** (the log): the answers thread first waits until every word the tick queued is on the
      disk, then appends the tick's input record and part, and the log's writer thread syncs them, once per batch.
      So the log never holds a reference to words a crash would lose.
    - **The answers** leave only after both. The tick's parts reach the views and the follower once its words are
      on the disk. A failed sync of either file is final (`sim::log` rule 6): nothing more is answered, and a world
      process ends with `disk-failed` (exit 87, `answers::EXIT_DISK_FAILED`), so its unit starts it again from its
      log rather than leave a world that ticks and answers nothing. A start whose disk has no room waits for it,
      `disk.full`, rather than exit at its first write and be restarted into the same full disk (O10, #2806); after
      300 s it is refused by name and its unit starts it again.
    - **Checkpoints** are written and synced by their own writer thread (rule 13), each from a tick whose records
      are all on the disk.

    A tick never waits for a sync, so a busy disk delays answers, never the world. A tick's words read as
    `text-unknown` until they are on the disk; the directory's word for a Soul (W11b) waits, a tick at a time, for
    the words queued when that Soul was first put off, its own birth's name among them. A lockstep run waits for
    every queued word before each tick, so whether such a Soul waits or is taken is the same in every run.

15. **What a sync waits for is the disk's, measured (#4973).** Answers wait for both syncs (rule 14), so another
    process's writes on the same disk can hold them. On the shared build machine's root disk (a consumer NVMe drive
    without power-loss protection, 85 % full), 600 MB written by another process and written back by the kernel 30 s
    later held 20 syncs a second of 2 KiB each for seconds whatever the way of syncing: an append and `fdatasync`
    4.5 s, a write into room already written and synced (no journal commit) 3.7 s, `O_DSYNC` 3.7 s,
    `O_DIRECT | O_DSYNC` (one FUA write, no cache flush) 2.3 s, against 14 to 37 ms without it. On the machine's other
    disk (SATA, with power-loss protection) the same four kept under 120 ms, the 600 MB written on that disk included.
    The stall is the disk's queue, not the log's way of syncing; a world's folder belongs on a disk with power-loss
    protection, or on one of its own. `v2/tools/bench/stage2a/rung.sh` with `INJECT=<MB>` measures it on answers.

## What would quietly break this

- **A lock or a lease alone.** A paused holder wakes and writes; only the store's check of the version stops it.
- **A plain write to the record,** for the build, the wake or the mark. It can undo a claim made in between.
- **Only the latest takeover in the record.** A third claim would bring a stale writer's parts back into history.
- **A key without the lineage.** A fork's record and parts would collide with its parent's.
- **A claim known by its machine.** A second process on the same machine that ignores its refusal passes the check,
  and both acknowledge travel at one sequence. Only a token drawn per claim tells them apart.
- **A part taken as one's own because its name exists,** with other bytes, or a part name without its claim's token.
  Two writers' parts would mix, and travel would be acknowledged on another writer's part.
- **A free-form name in a part's key.** A machine named with a `/` makes its parts unreadable; a reader that skips
  such keys loses history silently.
- **A record write conditional on an older version than the one it read from,** or a checkpoint that trims the
  takeover in force at its sequence. The first is refused needlessly; the second lets a stale writer's parts back
  into history.
- **A heartbeat that writes back the bytes it read.** A real store's ETag would not change, and a waiting machine
  would take over a healthy writer every lease, losing what it acknowledged after the mark.
- **Comparing clocks across machines** for a lease, or counting it from the reply. A stale writer acknowledges late.
- **Acknowledging travel at the disk.** A dead machine loses a Soul between worlds.
- **A store that ignores the conditions.** Test each S3-compatible store; one that accepts a stale `If-Match` lets
  two writers write. `cargo run -p directoryd --example store-check -- --env-file <unit's settings>` checks the
  store a unit uses on one scratch key under `diag/`. R2 matches `If-Match` only on the bare ETag, without quotes.
- **Checkpoints by time rather than by amount of log.** A busy world's restart grows without bound.
