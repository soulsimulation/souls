# A world restarting

Engine v2 O1 (#2730). Each world is its own process, `worldd@<world>.service`, with its own limits and its own
pinned build, restarted alone and for ever. `<world>` is `<lineage hex>-<zone scope hex>-<zone counter>`.

## How a world runs

- **The unit** is `v2/tools/ops/units/worldd@.service`. `Type=notify`: while it loads, the world says
  `EXTEND_TIMEOUT_USEC=30000000` at each load stage and while it applies its log (at most ten a second), so a long
  load runs as long as it makes progress, and a load with no progress for 30 s (`TimeoutStartSec`) is ended
  (`Result=timeout`) and restarted. Never raise `TimeoutStartSec` or add an override for a slow world: read its
  `start-up: <stage> at <ms>` lines in the journal for the stage that went 30 s without progress (#4013;
  `v2/tools/ops/x5-start-progress.sh` runs both cases under the unit). The world says READY=1 once it ticks, then
  WATCHDOG=1 twice a second while its clock is not wedged. No word for 5 s ends it: a process frozen whole. K7's own
  watchdog inside says a stall (no tick for 0.5 s) in the journal (`watchdog: stalled`) and in `health.json`
  (`stalled`: `now_ms` while it lasts, `ended`, `longest_ms`), and the world runs on: a busy host's pause never
  restarts a world. A world still loading owes no tick, so its start is no stall: one over 0.5 s is said once
  (`worldd: the clock began after N ms of loading`). Only a clock with no tick for 15 s, or that long in loading, is
  wedged: exit 86, `tick-stalled`, and a restart. The auditor's fault lines (`worldd: audit: Fault { … }`) are
  printed on their own thread, so a slow journal never holds
  the clock on them; lines its queue has no room for are dropped and said (`worldd: audit: N fault lines dropped`),
  and `health.json`'s `audit` counts passes, slices cut at 2 ms, and lines queued, printed and dropped. A fault that
  stands is one line a pass for each fault name, the first found, ending `(N <name> this pass; also on <two more
  nodes>)` when there were more (souls#7956). Timers a checkpoint carried on nodes since gone are cleared once as
  the world starts, one line each: `worldd: timer-orphan-cleared: timer <id> on <node>, a node not in the zone, …`.
- **A sunk body** (#5916). After each tick the world checks that no body on the open ground stands below what it
  stands on (the terrain, or the top of ground cover or of a low box): one more than 10 mm below is named once in
  the journal (`worldd: walk.body-sunk: <body> at (x, y, z) µm, <n> µm below what it stands on`) and counted in
  `health.json`'s `sunk` (`now`, `total`). Nothing moves it: it is an engine fault to report with the world's facts.
- **A slow edit** (#5216). A creator's edit is checked off the clock on one thread: its check, its plan with the
  build safety rule, and the walkers' maps. `health.json`'s `edit_check` has the last edit's time by stage
  (`last_us`: `basis`, `check`, `town`, `plan`, `places`, `maps`), the longest check, and the ground it was prepared
  from (`last_ground`: the squares of the open ground cut again and the buildings read again). An edit whose change
  cannot be cut alone has the whole open ground built again, seconds at Eden's size: `whole` counts them and says
  why the last one was (a water, a place's outline or ground cover changed, the ground itself, a building
  that cannot be read alone, which includes one that shares steps with more than 64 others). The thread takes at most 8 edits at once (`waiting` of `most`); one sent
  past that is refused `edit.checker-busy` at once and sent again by its sender (`refused_busy`). Nothing to do for
  one slow edit; a `whole.count` that keeps growing names the kind of edit to make cheaper.
- **Was it planned?** [alerts.md](alerts.md#unplanned-restarts) says which restarts count as unplanned, what message
  each sends, and the read-only command that counts them since a release, with the reasons (#5640).
- **Exit 87, `disk-failed`.** The world's log or text store failed to write (`worldd: disk-failed: <reason>` in the
  journal), so it stopped rather than run on without a record of what happened. It restarts from its log, as after
  any exit. If it keeps coming back, check the disk (free space, read-only mount, errors) and the text store's
  folder. A record over the size limit (`record-size`) also exits 87: read the journal line for the reason before
  blaming the disk.
- **A low disk** (`disk.low`, #2806 follow-up). Before the disk is full: under `WORLDD_DISK_LOW_BYTES` (1 GiB) or
  `WORLDD_DISK_LOW_PCT` (5 %) free, the world says `worldd: disk.low: …` once, with what it sheds, and `health.json`
  has `"disk":{"state":"low",…}`; `disk.low cleared` once it is back past both by a tenth. Nothing is refused. With
  a store, the compactor gives back the log's bytes the store holds once 1 MiB has passed every reader; with none,
  nothing is shed and the line says so. What to do: [operations](../../../docs/operations.md) (low disk).
- **A full disk** (O10, #2806). The running world exits 87 at the first write the disk refuses; nothing unwritten
  was acknowledged. Its restart waits for room before it writes anything: `worldd: disk.full: <free> bytes free under
  the world, <need> to start (<short> short); the start waits for room` (`need` is 4 MiB and the largest checkpoint's
  size; stdout has `start-up: disk.full, waiting for room`), says the shortfall again each 10 s on stderr and stdout,
  and says progress to systemd meanwhile, so the unit never loops on it and the world is restarted once. The wait has
  no bound. Within half a second of room coming back it says `worldd: disk.full cleared` and starts; its time owed is
  paid at its first ticks, exactly. While it waits it does not listen: its gateway keeps intents and sends them once
  it does, or answers one `act.timed-out` at its deadline (`world.restarting` for a sync). Free space; nothing else is
  needed.
- **A clock that steps** (O10, #2806). A running world reads the wall clock once and then the steady clock, so a
  step moves nothing; the watchdog says it within a second (`worldd: clock.stepped: the machine's clock moved <ms>
  ms while the world ran …`) and `health.json` has `"clock":{"state":"stepped","ahead_ms":<ms>}` (how far the
  world's clock is ahead of the machine's; `steady` under a second). A restart that finds the machine's clock behind
  its last logged tick (the clock went back while it was down) once ticked nothing until the clock came round, and
  its watchdog ended it every 15 s (`tick-stalled`): now it says `worldd: clock.stepped: the machine's clock is <ms>
  ms behind the last logged tick …` and goes on from that tick, ahead of the machine's clock by the step. World time
  never goes back. The watchdog, the public stream and the sleep watch read the world's clock too, so a step never
  makes viewers late or a world sleep with a change due. A step forward
  while down is caught up exactly at the start, back to back (120 s took about 3 s in the test world). Nothing is
  needed; the offset closes at the world's next sleep longer than it.
- **A store that does not answer at the start** (R17). No read of the store ends a world's start. The claim and
  shipping, the history archive's open (its header, bundle index and public history) and the creator's record are
  read on their own threads after the world listens, each tried after 1, 2, 4 … s, then every 60 s, until the store
  answers. The journal says `worldd: <shipping | the archive | the creator's record> waits for the store: <fault>; try
  <n> unanswered, the next in <ms> ms`, and `health.json` has `"shipping"`, `"archive"` and `"creator"`, each
  `{"state":"degraded","fault":…,"tries":…,"next_try_ms":…}` while it waits and `current` once answered. The log on
  the disk is the truth: shipping catches up from it once the store answers, and the compactor keeps the whole log
  until it has. The archive writes nothing until the claim is held. While the creator's record waits, no one is the
  creator and edits are refused; its first try (two reads) holds the start for at most about 10 s. Only a fork's
  archive base is read before listening, tried the same way. A refusal of another kind (not `store-unreachable`) of
  the claim or of an unforked world's archive open (`restart-gap`, another writer's claim, a record that does not
  decode) ends the process by name, `worldd serve: <refusal>`, as before; the unit restarts it and a deploy's canary
  fails `canary.exited`.
- **A degraded public stream** (R12). When the public stream cannot recover from the store (refused or out of reach
  after its patient tries), the world does not exit: it serves its Souls with no viewers (no `views/world.json`) and
  tries again after 1, 2, 4 … s, then every 60 s, until the store answers. The journal says `worldd: the public
  stream is degraded, no viewers: <fault>; try <n> refused, the next in <ms> ms` at each try, and `health.json` has
  `"stream":{"state":"degraded","fault":…,"tries":…,"next_try_ms":…}` (`serving` once it recovers). Fix the store or
  the fault named; no restart is needed. A degraded world does not sleep, and the records it makes meanwhile wait
  for the stream as below. A stream that ends after serving (a local fault, such as the disk) says
  `"state":"stopped"` with its fault; a restart starts it again.
- **A public stream behind the world.** The stream writes each half second of the world as a part on its own thread:
  the part's files (its recovery objects, the chain's head, the part and its words, the pointer) are written, synced
  together with one wait on the disk, then named, each after the files it names (until late November 2026, four waits
  a part one after another; on a disk shared with other writers that put the stream minutes behind). When that is slower than the world makes records (a disk busy under other
  writers, a recovery that takes minutes, a degraded stream), viewers see the world late, and the records wait for
  the stream: up to 64 MiB of them and one record more in memory, the rest in the log on the disk, where every record already is and
  which the compactor keeps until the stream has published it. The stream reads them from there, in order, once it
  has taken those in memory. Being behind by any time costs at most that memory, and nothing is dropped.
  `health.json` has `"stream_queue":{"queued":<records>,"queued_bytes":<bytes>,"in_log":<records>}`: `in_log` that
  stays above 0 is a stream behind the world. `"stream_behind_ms":<ms>` is how far: the wall time now less the one at
  which the newest world time the pointer names fell (about 0.4 to 1.1 s for a world that keeps up: a part is half a
  second, written 0.1 s after its end; a world clock stepped ahead of the machine's, `clock` in `health.json`, adds
  its step). `"stream_io":{"parts":…,"part_syncs":…,"part_waits":…,"syncs":…,"waits":…,
  "bytes":…}` counts what the stream wrote and synced since the start (from December 2026 on the part writer's
  thread, `stream-files`, beside the stream's: it writes, syncs and names each part's files, the pointer, a new
  generation's baseline and seed, in the order the stream's thread cut them, while that thread cuts the next part;
  `"stream_files":{"queued":<steps>,"queued_bytes":<bytes>,"done":<steps>,"busy_ms":<ms>}` is what waits for it, at
  most 64 steps, and the wall time it has spent; old generations' folders are removed on the `stream-cleanup` thread;
  what the compactor may drop and what the pointer names are only what that thread has named): one wait a part, at most eight files
  synced (a part that starts a new generation, one in 240, writes its pointer after the generation's baseline,
  a few more; a part whose words had a removal applied while it was cut writes them, then the pointer, on their own:
  three). A part whose write is refused stops the stream (`stream-write`, `"state":"stopped"`); a restart recovers it
  from the disk, and removes the temporary files a write killed midway left. One wait is still the disk's time: at
  1,000 agents on a disk shared with heavy build writes (27 Nov 2026, about 2.5 GB a minute) it took about 0.2 s a
  part and the stream fell up to five minutes behind at the start of the load; on a disk the builds did not write
  to it kept within 1.3 s (p99), bound by the stream thread's processor time, not the disk. From 28 Nov 2026 a part
  takes about 0.36 s of that thread at 1,000 agents in even load (1.05 s before): it reads its records' sequences, the
  words' references and its deltas in place. On a disk others wrote up to 10 GB a minute to, the stream kept up within
  1.4 s at p90 and 12.8 s at p99 (117.6 s before), its worst moments in the minutes of heaviest writes.
  `STREAM_PROFILE=1` prints each stage's time, bytes, syncs and waits every 10 s to the journal, and in
  `structural-by` how many cuts were published by rows (`rows`) and why the others were worked out whole (`whole:…`).
  Before this (November 2026) every waiting record was held in memory: at 1,000 agents on a busy disk that was
  about 2 GB an hour.
- **A store that stalls after the stream serves** (R15). Viewers read the stream from the machine's disk. Each part,
  its words, its recovery objects and the chain's head are written there first: the parts under `views/`, the recovery
  chain in the spool `<world>/stream-backup/` (never served, because it holds the world's records). The store gets
  them from the backup thread, behind the stream, so a stall or refusal delays only the backup. The journal says
  `worldd: the public stream's backup is behind, viewers unaffected: <fault>; pass <n> refused, <k> objects wait, the
  next in <ms> ms`. `health.json` has `"stream_backup":{"state":"degraded",…,"behind":<k>}` while `stream` stays
  `serving`. The backup tries again after 1, 2, 4 … s, then every 60 s, for ever, and says `caught up` once the store
  holds the spool's head; a refused pass that put objects first waits 1 s again, since the store is answering. Nothing is dropped: the spool holds what the store lacks, bounded only by the disk, as the
  log is (`behind_bytes` says how much). Each object the store holds moves to `stream-backup/kept/` at once, so a
  refused pass resumes where it stopped and never sends the spool again, and a restart, even after a SIGKILL,
  recovers the chain from this disk (the spool's head, its objects and `kept/`) and serves viewers without waiting on
  the store, with the exact bytes they were shown; only a chain the machine did not write (no `stream-backup/`) is
  read from the store, and what it reads is kept. Do not delete `stream-backup/` on a running machine. A stop
  (SIGTERM) and a sleep give the backup up to 8 s and 3 s to catch up first. A stop also first writes the history's
  open window to the archive store (#5731). After the backup's drain it waits at most 2 s for that, within the stop's
  9.5 s, so an archiver that never opened or has stopped on an error costs the full 2 s. The journal then says
  `worldd: the history's last window is written before the stop`, or `… is not written before the stop`.
- **Old stream pieces left in the store** (#4954). Generations before the previous one are deleted from the store by
  their own thread (`stream-cleanup`, its own store client), handed over at the first rollover or restart at least 10
  minutes after they close, and deleted only once the store holds the current chain's head (a backup pass begun after
  the last rollover has finished current), so never while `stream_backup` is behind or fenced. A refused delete is
  tried again after its own back-off, 1, 2, 4 … s, then at least every 60 s, for ever, while the rest go on. A
  generation's record goes after its objects and every older generation's, so a restart still finds what waits. A copy
  whose delete was under way at a stop is in `stream-backup/deleting/`; the start queues it for the store again. The
  journal says `worldd: the stream's clean-up was refused, viewers unaffected: <fault>; …`. `health.json` has
  `"stream_cleanup":{"generations":n,"waiting":n,"retrying":n,"deleted":n,"refused":n}`: generations not read yet
  (about a thousand objects each), deletes in line, those retrying, and the deletes the store answered. A `waiting`
  that only grows means the store refuses every delete; `generations` that only grows means the backup is not
  current. Nothing else waits on either. Before 0.139 one refused delete switched the clean-up off until the world
  restarted.
- **A store that stalls after the archive opens.** A running history archiver never stops on a store that does not
  answer: the write (or read) it is on is tried again after 1, 2, 4 … s, then every 60 s, until the store answers,
  and the parts that come meanwhile wait in order: up to 64 MiB of them in memory, the rest in the log on the disk,
  which the compactor keeps until they are archived and which the archiver reads on from once the store answers. An
  outage of any length costs at most that memory, and nothing is dropped. The journal says `worldd: the archive is
  behind, the world goes on: <fault>; try <n> unanswered, the next in <ms> ms`, then `the archive caught up`.
  `health.json` has `"archive":{"state":"behind","fault":…,"tries":…,"next_try_ms":…,"queued":<parts>,
  "queued_bytes":<bytes>,"in_log":<records>}` (`current` once answered; the counts are in every state, `in_log` the
  records left in the log for it). A write whose answer was lost is read back: these bytes there are this write's. A refusal of another kind ends the archiver with `"state":"stopped"` and its fault; a restart
  starts it again from the log.
- **A world's writes wait for their answer by their size.** A write's body is sent once the connection's buffer holds
  it, so a large object's tail may still be on the wire while the answer is awaited: a world's store waits 5 s for a
  write's answer, plus 1 s per MiB sent. A small write that is not answered is still found within 5 s.
- **A read the store holds is sent again at 2 s.** The offsite bucket holds about one authenticated request in a
  hundred past 5 s, one request at a time, while the link itself answers in a tenth of a second (measured 25 Nov
  2026). A world's or the directory's read (an object, its head, a listing page) whose answer has not begun after
  2 s is sent once more on another connection, with the rest of its 5 s. A store that answers neither is still found
  within 5 s.
- **A move to a new machine needs `stream_backup` current, or the spool copied with the world's folder.** A world
  that recovers from the store alone (no `stream-backup/`) cuts no part where the store's chain ends. Its first cut,
  once the world has moved past the recovered cursor, starts a new generation whose baseline holds those records, so
  it does not cut a part again at an address viewers may hold. If the store was behind, the parts it lacked are a gap
  in the stream's history. One case is left: a generation's address is its baseline's digest, and the stream is
  deterministic, so if the old machine's lost tail rolled over at the very cursor the new machine first moves to, the
  two generations' addresses match. Salting the address with the takeover epoch would fix that; it is a format change,
  follow-up R16.
- **`"stream_backup":{"state":"fenced"}`** means the store's chain head is another writer's: an older instance of
  this world still running beside a newer one (on this machine or another). The fenced one never writes over it
  and stops backing up for good; its viewers are unaffected. Stop the instance that should not be running. If the
  fenced one is the one that should run (the other is gone for good), unfence it: stop it, remove its confirmed and
  tried heads, and start it; its backup learns the store's head again and writes over it. Use the planned-stop
  wrapper so the gateway cannot wake the world while the spool is being repaired.

  ```sh
  bash v2/tools/ops/world-stop.sh <world>
  ```

  With the world stopped, remove the files named `head.confirmed` and `head.tried` from that world's
  `stream-backup/` folder. Then start it again.

  ```sh
  bash v2/tools/ops/world-start.sh <world>
  ```

  A spool with no confirmed head, or one written for another store (the stream's store moved to another bucket), is
  learned again the same way by itself; a store whose head is gone gets this writer's.
- **The launcher** (`supervisor launch <world>`, the unit's `ExecStart`) reads the world's pinned build from its
  directory record (W8). The store is the directory's: `DIRECTORY_STORE_URL` (or `DIRECTORY_STORE_*`) in
  `/etc/souls/secrets.env`, which the install's drop-in gives every worldd@, or the folder `$WORLDS_ROOT/directory` on a
  machine without one. W3b's placement and archive read the same store through `supervisor directory-get`. When the store is out of reach it uses this machine's cached
  copy (`$WORLDS_ROOT/cache/<world>`), so an unreachable store holds no world down. It checks that
  `$WORLDS_ROOT/builds/<hash>/worldd` hashes to the pin (SHA-256 of the file, `1220` in front), and runs it as
  `worldd serve --dir $WORLDS_ROOT/worlds/<world>`, the world folder `worldd seed` made and `place-world.sh` placed (C1).
- **Limits per world** go in `/etc/systemd/system/worldd@<world>.service.d/limits.conf`. Never write it by hand: to
  set a world's cap, add its slug to `v2/tools/ops/units/world-limits.json` (`"eden": { "memory_max": "4G",
  "memory_low": "2G", "start_within_s": 600 }`) and install a build (`install.sh apply`), which writes the file for each listed world placed
  on the machine (`world-limits.mjs`, slug to instance through the world-authority map) and runs `systemctl
  daemon-reload`; the cap applies at the world's next start, or at once with `memory-bounds.sh apply` (below). A
  world not listed keeps the unit's `MemoryMax=2G`. Each world's own `MemoryMax` is what ends a world that overruns, so
  only that world is killed and restarted; `souls.slice`'s 24 GB (14 GB until 24 Nov, 18 GB until 29 Nov) is a backstop sized never to be reached (24 Nov: a 3 GB
  slice cap ended Eden when a fourth world started), and its `MemoryLow` of 2 GB lets Eden's own `MemoryLow` count. To
  put the slice and the limits on a machine live, restarting nothing: `sudo bash v2/tools/ops/memory-bounds.sh apply`
  (it backs up what it replaces and prints the undo, `memory-bounds.sh undo <backup>`); `memory-bounds.sh check` reads
  the effective values back from systemd and the cgroup files. `start_within_s` is how long `deploy` waits for the world to
  serve (30 s when not listed). Once a build with this and #4069 is installed on production, the hand-added drop-ins
  `worldd@<Eden>.service.d/40-memory.conf` and `30-start-timeout.conf` can be removed (`systemctl daemon-reload`
  after): `limits.conf` carries Eden's 4 GB (it sorts after `40-memory.conf`, so it already wins), and worldd's start-up progress replaces the raised start timeout.
  There is never a `CPUQuota`: it throttles the clock and slows world time. `MemoryHigh` stays `infinity`: below the
  limit with no swap it throttles a leaking world to a crawl that never reaches the limit (one leak run with
  `MemoryHigh` at 75 % of the limit: no exit in 10 s, the neighbours' tick 99th percentile up 11 and 18 %), a world held slow instead of restarted.
  A world past `MemoryMax` is ended by the kernel (`oom-kill`) and restarted, or held after the third time in 30 minutes (#8105); file cache from log writes is reclaimed
  before that and never ends a world.
  A world runs with two allocator arenas (`MALLOC_ARENA_MAX=2` in `worldd@.service`), and 30 s after it first
  listens it gives back, once, the memory its start-up freed; its log says `memory: start-up memory given back:
  anonymous <before> MB before, <after> MB after, in <n> ms` (M2, #5482). Before this an idle world held about twice
  what it used. Since M3 (#5483) a world's allocator is jemalloc, which gives back a page left free for about ten
  seconds on its own background threads, busy or idle, so the two above and the give-back after a backlog of ticks that
  waited for the disk (`answers::TRIM`) no longer matter (glibc keeps only what C code allocates); `health.json` has `"memory":{"in_use_bytes":<n>,"held_bytes":<n>}`: held well above in use is memory
  kept, in use growing is a leak. A release does not install `worldd@.service` (its move ships only the directory's and the origin's
  units): the install does (`install-v2.yml` apply, [install](install.md)), and a world takes the unit's environment at
  its next start.

## The machine is full

Every placed world stays in memory, so the directory asks the machine before it makes a new one (#5491,
`v2/crates/directoryd/src/worlds/list/fit.rs`). At each new create it reads its own slice's live numbers
(`memory.stat` `anon`, `memory.max`, `pids.current`, `pids.max`) and refuses the create when
`anon × 5/4 + (pending + 1) × new_bytes × 5/4 + reserve` is over `memory.max`, or `pids.current + (pending + 1) × 45`
is over `pids.max`; `pending` is every account's creates still being placed. Site owners are held to it too. A file
that cannot be read, or a cap of `max`, is not checked. The directory's start log names the numbers it read, or
`fit: not readable, creates are not checked`.

With more than one machine (#6540), the machines fill in the machines list's order: a new world goes to the first
machine marked accepting that has room by the same rule, `pending` counting that machine's own creates still being
placed; another machine's numbers come from its host agent's `facts`, and a machine whose agent does not answer is
passed over. Its machine is written once, at placement, in the world's row and the map of placed worlds, and a world on
another machine gets its route on this one (this machine's host agent's `route`: that machine's name, its gateway at
that machine's listed address), so it is reached at the one address. Only when no machine has room is the create
refused.

- **The maker** reads one line on the page: `Every machine is full. Try again later.` (`world-limit-machine`, a 429).
- **The owner** is told by the watcher's `full` trouble (#6378), not by this refusal: a machine full while another has
  room says new worlds go to the next machine; every machine full says to add a machine.
- **What to do:** add a machine to the machines list, or archive a world nobody uses, which frees its memory; more room comes from the scaling plan
  ([scaling](../../../docs/architecture/scaling.md)), not from raising these numbers. The guard stops a crash; it is
  not the plan for more worlds.
- **Settings** (the directory's environment): `DIRECTORYD_FIT_NEW_BYTES` (a new world, default 1 GiB),
  `DIRECTORYD_FIT_RESERVE_BYTES` (kept free, default 2 GiB), `DIRECTORYD_SLICE` (the slice's folder, default
  `/sys/fs/cgroup/souls.slice`).

## Held only when no retry can help

There is no start limit (`StartLimitIntervalSec=0`) and no breaker. Every failure is retried, the delay growing from
100 ms over 10 restarts to 29 s and staying there, for ever. A pin naming a build that is not on the machine fails
`build.missing` (exit 78) and is retried like any other failure: put the build on the machine
(`$WORLDS_ROOT/builds/<hash>/worldd`) and the world serves at its next try, within 29 s. A planned stop or restart
(`systemctl restart`) is no failure.

There are two exceptions. The first (#7783) is a launch that no retry can fix. The directory may answer that it holds no record of the
world (`pin.missing: record-missing`), or the world's archive guard may refuse it (archived, or a bad local fence).
Either way the launcher writes `exit held: <reason>` and exits 76, and the unit does not restart it
(`RestartPreventExitStatus=75 76`). The world is `held`, and the watcher's look lists it as trouble with that reason.
Before #7783 such worlds looped every 29 s for ever. Bring one back by fixing the reason, for example by pinning it
(`supervisor pin`) or restoring its record, then `bash v2/tools/ops/world-start.sh <world>`. A store that is out of
reach with no cached copy is still `pin.missing` (exit 77) and is retried.

The second (#8105) is a world the kernel killed for memory three times within 30 minutes. It would take memory and
processor time from every other world for as long as it looped, so its next launch is refused the same way:
`exit held: oom-kill: killed for memory 3 times within 30 min`, exit 76, state `held`.

- **What counts:** only an end systemd itself gives as the unit's result `oom-kill`. A crash, a wedged clock, a stop
  that ran out of time, a release's restart and a planned stop never count, and each world is judged by its own record
  alone. A kill because the whole `souls.slice` was full has the same result and counts too.
- **It lasts:** the hold is in the world's restart record on disk, so it outlives a reboot, a release and a plain
  `systemctl start`: each of those runs the launcher once, which exits 76 again and starts no world.
- **It is told:** the kills as they come, then the hold once, with its reason; the daily message names the world and why
  until it is let go.
- **Let it go:** `bash v2/tools/ops/world-start.sh <world>`. It clears the hold (`supervisor unhold <world>`, the line
  `unheld` in the record) and starts the world; its kills are counted afresh, so one that still leaks is held again
  after three more. On a machine without these scripts: `supervisor unhold <world>`, then `systemctl start worldd@<world>`. A release leaves a held world on the build it had (`left as it is: not serving before the move`):
  to bring it back on a newer build, pin that build first (`supervisor pin <world> <hash>`).

`v2/tools/ops/o1-hold.sh` runs all of this under a real systemd, as an unprivileged user on Linux.

## The health record

A world that cannot start writes nothing, so the supervisor keeps its own, in `$WORLDS_ROOT/health/`:
`<world>.log` (the restart record: `start`, `ready`, `exit <what>`, `stop`, `unheld`, with times in ms) and `<world>.json`.

```text
bash v2/tools/ops/world-health.sh <world>
```

It runs `/usr/local/lib/souls/supervisor health <world>` with `WORLDS_ROOT=/var/lib/souls/worlds`; without a world's
name, `supervisor health` prints every world's record. A planned stop and start: `bash v2/tools/ops/world-stop.sh
<world>`, `bash v2/tools/ops/world-start.sh <world>`.

`state` is `running`, `starting`, `restarting`, `stopped`, `held` (refused for good, not restarted, #7783, #8105), or
`restart-loop`: started five times in five minutes and not serving. `count` is its starts in the last five minutes, `failures` its failures since it last served,
`last_exit` how it last ended (`build.missing`, `build.mismatch`, `pin.missing`, `tick-stalled`, `oom-kill`,
`watchdog`, ...) and `next_try` when the next start is due (ms; systemd's own timer decides, this is its schedule).
Turning `restart-loop` into a message to a person is O15's.

| last exit | what to do |
|---|---|
| `build.missing` | the pinned build is not on this machine: stage it (O18), or pin one that is (O7) |
| `build.mismatch` | `builds/<hash>/worldd` is not that build: put the right file there |
| `pin.missing` | the store out of reach and no cached copy: retried until the store answers |
| `held: …` | refused for good, not restarted (#7783): no record of the world in the directory, or it is archived; fix that, then start it |
| `held: oom-kill: …` | killed for memory three times within 30 minutes, not restarted (#8105): find what grew, then `world-start.sh` lets it go |
| `oom-kill` | the world passed its `MemoryMax`: read its last lines in `journalctl -u worldd@<world>` |
| `tick-stalled`, `watchdog` | the clock was wedged, no tick for 15 s: K7's record of the stalled tick is in the journal |

A world is served under its own header, `<world>/header` (K16), the one its log names, never one the build rebuilds;
`header.kinds` beside it keeps each pinned kind's owner. When a build pins a kind at another revision, the start's
`header:` line in `journalctl -u worldd@<world>` lists each kind taken at the world's revision, those the world cannot
make until it is reseeded, and those with no definition here. A start that refuses its header says why:

| refusal | what to do |
|---|---|
| `header-missing` | no `header` file, and the log names another header than this build's: restore the folder's `header` and `header.kinds` from its backup, or reseed the world |
| `header-mismatch` | the `header` file is not the header the log names: restore it from the backup (never hand-edit it), or reseed |
| `world-identity-mismatch` | the `header` (or the folder) is another world's: the folder holds files of two worlds; restore it from this world's backup |

## The runs (O1's proof)

`v2/tools/ops/o1-leak.sh`, `o1-builds.sh` and `o1-crashloop.sh`, as root on a disposable Linux machine with cgroup v2
and systemd 254 or later, never one that runs worlds. Build first (`cargo build --release -p worldd -p supervisor`
and `cargo build -p worldd`), then `O1_BIN=<the cargo target folder> bash v2/tools/ops/o1-leak.sh`. Each prints a
table, two repeats, and exits non-zero when a row misses its bar.
