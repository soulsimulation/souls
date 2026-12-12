# Restoring a world from the archive alone

Engine v2 O12 (#2807), contract T11 ([durability.md](../durability.md) rules 1, 3, 5, 7 and 8). A world outlives its
machine with nothing but the bucket and the directory: another machine holding only the build and the bucket's
credentials serves it again, in seconds, with at most 10 s of acknowledged acts lost. Code: `restore_world` in
`v2/tools/ops/src/world.rs` (the command), `v2/tools/ops/src/restore.rs` (`ops restore`, one run of the drill) and
`v2/tools/ops/o12-restore.sh` (the four runs). It reads what O3 ships ([log-shipping.md](log-shipping.md)).

**Step 0, the premise.** The directory is objects in the same bucket (W8), not a service on the lost machine, and the
build and the bucket's credentials come from the deploy, not from the lost machine's disk. A key kept only on the host
opens nothing.

Not here: noticing the loss and failing over unasked; pointing the world's public name at the new machine (the
owner's step, outside the restore's time); what is not in the log (accounts, token hashes, uploads: O20).

## The one command

Two commands, one for each kind of world:

- **A placed world** (one `worldd serve` runs: Eden, a created world): `bash v2/tools/ops/world-restore.sh <slug> --to
  <data root>` (`--help` prints its use), which runs `ops world-restore <instance> --to <folder> --from <support>
  --store <store>` (`v2/tools/ops/src/world_restore.rs`, #6590). It writes the world's folder and starts nothing.
- **The drill's world** (O9's scripted `ops world`, below): `ops world target <data folder> <bucket> <t0> <machine>
  --restore`, which the drill runs for you; steps 1 to 5 below are its.

### A placed world

`ops world-restore` is read-only on the bucket (every write is refused by the tool itself, so a read-only key is
enough) and claims nothing:

1. **Fetch** as below (the directory record, the pointer, one checkpoint, the pieces after it), under the world's store
   generation (`--generation`, else the support folder's `generation` file, else the label the world's own stores
   last shipped: #6752).
2. **Check** the checkpoint as a served world's start reads it (its hashes and its seed), and that it names its place in
   the log at or before its record (the log's durable place when it was sealed, which may trail it: #7041).
3. **Write** `checkpoints/ckpt-<record>` and `log` in the shape the compactor leaves: the header, a hole to the place
   the log is kept from, then the records from there to the last shipped, at the offsets the lost log had, with
   `log.cut` naming the place and the archive's part number there. It is kept from where the compactor would have
   kept it: a fork's from the checkpoint's place (its archive numbers by record); any other world's from the part its
   archive's closed objects reach in the store, or the checkpoint's place if that is earlier, so the archive resumes
   with no gap (`archive-gap` would stop it, and the compactor with it); at the start the world brings its public
   history to that part from the archive's closed objects (#6761). An archive whose next part is past the shipped
   pieces' last is refused (`restore-archive-ahead`, naming both): the world would number new parts the archive
   already holds. The operator first checks the generation: rerun with `--generation` set to the label the world
   last shipped under (the store's newest for this world). If that is the label, the store lost records the archive
   holds; do not delete or move archive objects to get past it: file an issue with the refusal line and keep the
   store as it is (#7641). That reads the pieces from record 0, the one read
   beyond step 1, and it grows with the world's age; every record's place is worked out as the writer made it, and the
   checkpoint's must come out exactly. The log is read back by its own reader. With no checkpoint shipped, the whole
   log from record 0. A refused restore takes away what it wrote.
4. **`header`** from the pieces, and the world's own stores (`log.text/`, `tokens`, `tokens.souls`) by O20's restore
   from `$SOULS_BACKUP_URL`'s bucket (else the world's store), with the key `$SOULS_BACKUP_KEY_FILE` names.
5. **The support files** the release's bundle gives (`world.json`, `facts.json`, `entries/`, `boot`, `moves.json`,
   `bodies.json`, the stock, `hatches/`, ...) from `--from`: for a created world the wrapper makes it by `worldd fork`
   of its template under its lineage and creator, with the build the directory pins (it refuses another); for an
   imported world it is a seed of the same facts on its build, given as `--instance` and `--support`. The world's own
   `facts.json` and `world.json` are among its stores (#7797), shipped by its shipper when it is placed or reseeded:
   step 4 brings them back from the bucket and the support folder's copies are used only when the bucket holds none.
   So an imported world (Eden) needs nothing from the lost machine: run `ops world-restore <instance> --to <scratch>`
   once with no `--from` to get its `facts.json` from the bucket, seed those facts on its build as the release's
   reseed does (`worldd seed --facts <scratch>/facts.json ...`) for the support, and restore with it.

**Who claims is decided by how the folder is started.** `worldd serve --dir <folder>` with no store is a drill copy: it
claims nothing, ships nothing, and production's world is untouched. Started by its unit with the store, it takes the
next epoch as any restart does (`shipping::take_over`), and the store then refuses the old writer (`claim-taken`).
Lost and not restored: the gateway's `receipts/` (usage counts) and its kept inbox (words kept 24 hours); `history/`
and `views/` are rebuilt by the world; the gateway's `uploads/` is not shipped off the machine yet (#6590's
inventory). Check: `cargo test -p ops --test world_restore` (a served world killed, its folder deleted, restored: the
same state hash, a new act answered, nothing written to the store, and the old writer refused once it is taken over).

1. **Fetch:** the directory record, the checkpoint pointer, one checkpoint and the pieces after it, not a world's
   whole life (`shipping::fetch`; each piece's CRC checked, a gap refused). Restore time depends on the checkpoint
   gap, not the world's age, except when the pointer is a fenced writer's (#7696): it is skipped and every piece is
   read from record 0.
2. **Check:** the checkpoint's records against their hashes and its tree against its root record's state hashes (K5;
   a checkpoint that fails is refused, never passed over), then the pieces replayed on it.
3. **Raise the epoch:** W8's claim, from the record's mark plus one. From here a returning old writer's record write
   is refused by the store (`claim-taken`), and readers ignore its later pieces (`superseded-epoch`).
4. **Ship again what the claim took over:** the fetched records from the claim's start (or from the piece the pointer
   resumes in, if later) are shipped under the new claim, the last one waiting for the mark, so a reader starting at
   the pointer finds them and the mark moves past them.
5. **Start:** an empty log at the next record, the clock at the tick after the last one a record names, every owed
   tick run back to back to reach now ([time.md](../time.md) rule 11). It prints `restored <records> <bytes fetched>
   <fetch ms> <check ms> <claim ms> <checkpoint hashes equal> <state hash>`, then `claimed` and `serving`; the
   gateway points at the new epoch and releases what it held.

## The drill

```sh
bash v2/tools/ops/o12-restore.sh     # four runs: even load twice, uneven load twice
```

Machine-a serves the scripted world (1,000 bodies, 9,000 things) under the agents through the gate and ships its log
(O3). At a random second from 30 to 60 it is killed (SIGKILL) and its data folder deleted; the clock starts. Machine-b
runs the one command. The clock stops at the first new act acknowledged. Then a returning machine-a is played three
ways: its directory record write on the version it last read, the gateway pointed back at its epoch, and an intent
stamped with its epoch sent to machine-b. Two processes on one machine stand in for two machines over one bucket, a
folder store with a lock (O9's): the drill touches no host, bucket or service. A real scratch bucket instead: never
production's bucket or keys.

The bars, declared before the run: serving within 10 minutes of the loss; at most 10 s of acknowledged acts missing,
counted; the shipped checkpoint's state hashes equal to its root record's; a returning A refused by its epoch, all
three ways. `cargo test -p ops` also checks that the restored state hash equals the lost writer's own at the last
shipped version.

## The first measurement (19 Nov 2026, a laptop, the folder store)

| load | kill at (s) | fetch (s) | check (s) | claim (s) | first new act after the loss (s) | bytes fetched | records restored | acts acked, lost | lost window (s) | checkpoint hashes | archive (bytes) | a returning A | bar |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| even | 39.06 | 0.17 | 0.23 | 0.05 | 0.57 | 4,583,554 | 867 | 6,070, 18 | 0.20 | equal | 13,198,130 | refused three ways | met |
| even | 33.01 | 0.17 | 0.20 | 0.00 | 0.46 | 4,402,441 | 670 | 5,373, 376 | 3.95 | equal | 12,829,463 | refused three ways | met |
| uneven | 40.01 | 0.31 | 0.61 | 0.00 | 0.96 | 4,135,995 | 780 | 2,573, 43 | 0.89 | equal | 8,090,373 | refused three ways | met |
| uneven | 57.01 | 0.41 | 0.45 | 3.67 | 4.68 | 4,217,914 | 943 | 3,326, 286 | 7.50 | equal | 8,265,575 | refused three ways | met |

Bytes fetched are one checkpoint and the pieces after it, about the same in every run whatever the kill second: what
a restore reads does not grow with the world's age. The first new viewer file is not measured: the scripted world
writes no viewer stream.

## What would quietly break this

- **A restore that walks every piece from record 0:** its time grows with the world's age.
- **Claiming without shipping again what the claim took over:** the claim starts at the mark, which O3 moves only for
  an act that cannot be undone, so a reader at the pointer finds no piece under the new epoch and the restored
  history stops there.
- **A gateway that points at whatever serves last:** a returning A would take intents again. It points only up.
- **Credentials or the directory kept only on the world's machine:** the restore has nothing to read.
