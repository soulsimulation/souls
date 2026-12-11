# Sleep and wake

Engine v2 O2 (#2731). A quiet world leaves the machine and is back, time exact, before its next due change or an
intent. That is what lets many quiet worlds share one machine. World time never stops: a sleeping world is not
paused, it has no work until its next due change, and on waking it catches up to now exactly (K9's jump) and commits
each due change at its due time.

## Going to sleep

`worldd serve --sleep <alarm socket>` (the launcher passes `--sleep $WORLDS_ROOT/alarms.sock` only with
`SOULS_SLEEP=1` in the unit's environment, off by default and turned on per world by `sleep-rollout.sh` below; 0.133 S3b,
`worldd/src/sleep.rs`) reads its clock each second: **still** (no intent queued or open, no act forming or checking,
no body moving for an intent or for the wind-down) and its **next due time**, the earliest over its due lists (the
sky's light, day and weather, the bodies' moves and wind-down, the activities and boats, the loose things' ends, the
forms' timers: a bell's fade, a planter's next stage). A form's timer pending when the world sleeps or restarts goes
back on its list from the timers the tree holds, at the first tick (#3991), and fires in a world with no bodies too;
its form's needs are decided when it fires, and one refused is written on its thing as `souls:timer-refused`. Still for 60 s on end, with nothing due
within 60 s (`supervisor::sleep::may_sleep`), it sleeps. A world its alarm started (the daemon answers its `awake`
with `alarm <due>`) stays up until the due change it was woken for commits (a crowd's front is woken minutes early),
then is still for only 2 s after its last due change; anything not still after its start (an intent in hand, a body
moving) puts the full 60 s back (#5487). After the shipped wait below, it sleeps only if it is as it was read before
that wait: still, the same next due time, no new records. Agents' sockets live in the gateway and keep no world awake.
The order is fixed:

1. its copy off the machine current (#5487): every log record landed in the bucket and no act unshipped (O3's
   `shipping::Mark`), and the public stream's backup holding its spool's head, waited for up to 30 s; past that the
   world stays up, says `worldd: staying awake: unshipped: <why>` once, and tries again at its next quiet spell;
2. its log durable to the last record (a woken world resumes from its newest checkpoint and the records after it, as
   after any restart);
3. its alarm, a real time (its next due change) or `none` (nothing due: only an intent wakes it), sent to the
   machine's alarm daemon, which writes it to the directory and answers `ok`;
4. the public stream's pointer: still until that due time (S4w, `PublicWriter::sleep`; refused `stream-sleep` when
   what it published is not the world's still state, and then the world stays up);
5. exit 75. `worldd@.service` neither restarts it (`RestartPreventExitStatus=75`) nor counts it a failure
   (`SuccessExitStatus=75`).

An alarm not acknowledged (no daemon, the store out of reach) is no sleep: the world stays up and waits another quiet
minute, so no wake is ever missed. A world whose alarm was acknowledged and that then stayed up (its stream refused)
says `awake` again, so the daemon no longer holds it asleep.

The supervisor writes a sleep in the restart record as `asleep` (exit 75), not `stop`: the health record's state is
then `asleep`, and the watcher's look shows the world asleep and counts its next start as a wake, not an unplanned
restart.

## The alarm daemon

`souls-alarms.service` runs `supervisor alarms`, one per machine, on `$WORLDS_ROOT/alarms.sock`. It is the one
writer of the machine's alarm record, `alarms/$SOULS_MACHINE` (default `local`) in the directory: one line per
sleeping world, `<world> <due µs from the Unix epoch>` or `<world> none`.

**It starts only a world it knows is asleep (#6377).** A world is asleep from the alarm the daemon acknowledged until
the world says `awake`, or an operator says `stopped <world>`: its line in the record. `awake` and `stopped` remove
the line at once in memory; the record is written at the daemon's next idle second, so a crowd waking costs one
write, and a write that fails is tried again. `wake <world>` for a world with no line is answered `no not-asleep` and
starts nothing. So a world an operator stops stays stopped while agents at its gateway send intents:
`world-stop.sh` sends `stopped` first (`supervisor stopped <world>`; best effort, a daemon that is not running holds
no line), then stops the unit, and `world-start.sh` starts it again. Any other script that stops a world and leaves
its gateway up must send `stopped` too, or a wake between its stop and its start starts the world. A stale line for
a world that is up does no harm: starting a running unit does nothing, and its next `awake` removes it.

The install (`install.sh apply`, [install.md](install.md)) puts the unit and its drop-in in place, enables it and
starts it. The drop-in keeps the daemon root (it starts `worldd@` units) in the group souls with `UMask=0007`, so its
socket is group-writable and a world or a gateway running as souls can reach it.

- **At start** it reads the record and arms every alarm, overdue first. A daemon killed, or a machine rebooted, loses
  no alarm: an alarm that came due while it was down is fired at once.
- **Early:** a world is started at its due time less the longest wake measured lately and a quarter more (the
  daemon's start to the world's `awake`; a world its unit started says how long its own start took, `awake <world>
  <µs>`, so its first alarm is early enough too; at least 0.5 s), at least 5 s before the world four places after
  it in the queue of due times, and never after a world due later than it (#5487).
- **A few at a time (#5487):** at most four alarm starts are in flight; a start's place is freed by its world's
  `awake`, or 5 s after it. A start peaks near twice a world's settled memory, and four Eden villages starting is
  about 4 GB. Twenty worlds due in one second are woken about 20 s early, in five calls, each up before its due
  change; worlds due at uneven times each take a free place at once. A world woken early waits; it never commits
  early.
- **Not while going down (#5487):** a world is going down for 20 s after its alarm is accepted (its last word to the
  public stream, up to 5 s, and its unit's stop, up to 10 s). A world still going down is a unit still up, and
  `systemctl start` leaves that as it is, so a start then would be lost. An alarm the plan would wake within 20 s is
  refused (`no wake-near`) and the world stays up, asking again later: a crowd's front, and a world whose next due
  change is seconds after the one it was woken for, stay up rather than sleep for a moment. Alarms set later can
  move a world's wake earlier; the daemon holds a world back until its 20 s are up, which is never later than the
  wake it was accepted with.
- **A start with no `awake` within 30 s is made again (#5487):** the first was lost, or the unit is still starting and
  the second start leaves it as it is. A start measured over 30 s is not counted in the lead, so one lost start
  answered hours later never sets it.
- **`awake` is answered** `alarm <due>` when the daemon's alarm made this start (the due time it was woken for), else
  `asked` (an intent's start, a unit's, or one a restarted daemon does not know): only `alarm <due>` shortens the
  world's quiet spell, and only once that due change has committed.
- **By an intent:** the gateway, started with `--wake $WORLDS_ROOT/alarms.sock --world-name <world>`, holds an
  intent for a world that is away and asks the daemon, once, to wake it (`wake <world>`; only a world asleep is
  started); the intent goes when the world is reachable. A sync request asks the same wake (only an agent sends one, and a Soul's client syncs before
  its first intent, so a Soul arriving at a sleeping world would otherwise wait forever); it is still answered
  `world.restarting`, and the client asks again a few seconds later, when the world is up. A viewer reaches the
  daemon only through the origin's `watched` (below), never by a request of its own.
- **Lazy when nobody could see (#6531):** a world nobody is connected to and nobody has watched for ten minutes is
  not started when its alarm comes due. Two lines say who could see it, kept in the daemon's memory only:
  `agents <world> <n>` from its gateway (at its start, and each time its grants with an open socket go between none
  and some), and `watched <world>` from the viewers' origin when it serves the world's stream pointer (at most once a
  minute a world in each origin process; the origin's unit names the socket, `ORIGIN_ALARMS`). An alarm is lazy when
  the gateway said `agents 0` and neither that nor a `watched` came in the last ten minutes. A lazy alarm past due is
  started at once when an agent connects (`agents` above 0) or a viewer looks (`watched`), as an alarm start, four
  at a time like any other; an intent's `wake` starts it too. The world then runs every owed tick, each due change at
  its due world time, before it answers: world time stays exact, only the wall clock is late, and only where nobody
  could see. A world with an agent connected, or watched in the last ten minutes, is woken before its due change as
  above. A daemon restarted has heard no `agents`, so every alarm is eager until the gateways next say so, which is
  safe. The look and the canary read files and the gateway, never the stream pointer, so they do not count as
  watching; a crawler reading pointers does, bounded by the four-at-a-time starts.
- **What a visitor sees** of a lazy world: the still picture the stream's pointer kept when it slept (the sky and
  everything as they were), then, a few seconds after the first look (its start and the owed ticks), the world as it
  is now, its owed changes committed at their world times while it caught up, and movement from there.
- **Waking** is `systemctl start --no-block worldd@<world>.service` (a world already running is left as it is), or
  with `$SUPERVISOR_WAKE` set, that program run with the world's name.
- **Idle**, it blocks on its queue and reads the wall clock again at least once a second, so a stepped clock moves an
  alarm by at most a second. The world's sleep watch reads the world's own clock (O10), so a step never makes it
  sleep with a change due; its alarm is its next due world time, which the machine's clock reaches then. A world
  running ahead after `clock.stepped` (`world-restarting.md`) rejoins the machine's clock when it wakes from a
  sleep longer than the step; an intent wakes it at once.

```text
WORLDS_ROOT=/var/lib/souls/worlds /usr/local/lib/souls/supervisor wake <world>   # wake one asleep now
WORLDS_ROOT=/var/lib/souls/worlds /usr/local/lib/souls/supervisor stopped <world> # an operator stops it: not asleep
cat /var/lib/souls/worlds/directory/alarms/local                                  # the alarms (folder store)
```

## Turning it on, one world at a time

`v2/tools/ops/sleep-rollout.sh`, as root on the host, from the release's checkout. Sleep is on for a world when its unit
has `SOULS_SLEEP=1` (the drop-in `worldd@<world>.service.d/60-sleep.conf`) and its gateway has `--wake`; worlds
placed before 0.133 have neither, and a world with the first and not the second could never be woken by an intent, so
the script sets both or neither. `<world>` is the placed instance or its slug in the authority map.

```sh
bash v2/tools/ops/sleep-rollout.sh plan release-probe        # every world's state, and what apply would change
bash v2/tools/ops/sleep-rollout.sh apply release-probe       # sleep on for that world alone
bash v2/tools/ops/sleep-rollout.sh check                     # exit 1 when a world is half set, down and not asleep,
                                                             # or has sleep on without a healthy alarm daemon
bash v2/tools/ops/sleep-rollout.sh undo release-probe        # always on again
```

- **apply** installs the alarm daemon when it is not installed: given `--from` and the release's bundle after the
  world, it runs that bundle's `install.sh apply` (once a machine), else it stops there, changing nothing. Then it refuses, changing nothing, unless the daemon is healthy: active, not restarting, its socket group-writable and
  answering. It backs up the world's gateway settings under `/etc/souls/sleep-rollout/<world>/<time>/`, writes the
  drop-in, adds `--wake <alarm socket> --world-name <world>` to `GATEWAYD_ARGS`, and restarts the gateway, then the
  world (it resumes from its checkpoint and catches up), checking each stays up. A failed step puts the settings back
  and restarts both. Run again, it changes nothing.
- **undo** puts the last backup back, removes the drop-in and restarts both: a sleeping world is started. The alarm
  daemon stays (other worlds may sleep), and an alarm it holds for that world is harmless.
- **Order on production:** after the release that carries it, `release-probe` first, then `check` and one wake timed
  (a test Soul's intent while it sleeps, [test-souls.md](test-souls.md)); then the other worlds one at a time.
- **New worlds** (#6586): a machine whose placement config (`/etc/souls/placement.json`, the file
  `DIRECTORYD_PLACEMENT_CONFIG` names) says `"sleep": true` places each new world with `place-world.sh --sleep`, which
  writes the same `60-sleep.conf` before the world's first start (its gateway always has `--wake`), so it sleeps from
  its first quiet spell. Absent or false (the default), placement is as before. Such a world has no backup for `undo`:
  to keep it awake, remove the drop-in and restart it.
- **Releases** leave a sleeping world asleep: every world but the canary is deployed `--leave-asleep`, pinned to the new
  build and given its entries, and not started; its next wake runs them ([deploy-and-roll-back.md](deploy-and-roll-back.md)).
- **The local run:** `v2/tools/ops/tests/sleep-rollout-e2e.sh` (header lists its builds) runs plan, a refused apply,
  apply, check and undo on two local worlds, with imported Eden as the one that sleeps. Measured on a laptop (24 Nov
  2026): Eden slept 56 s after its restart; a test Soul's say while it slept was answered with a receipt in 1.87 s;
  world time less wall time moved 0.6 ms (the pointer's millisecond anchor) across the sleep and wake.

## The runs

`v2/crates/supervisor/runs/sleep-and-wake.sh`, as root on a disposable Linux machine with systemd 254 or later and
cgroup v2 (never one that runs worlds), with `O1_BIN` a cargo target folder holding `release/supervisor` and
`release/examples/sleeper` (`cargo build --release -p supervisor --examples --bin supervisor`). The world is the
stand-in `examples/sleeper.rs` (a due list and nothing else), installed as a build and pinned, so the real unit,
launcher and daemon run it. Each mode prints a row per repeat and exits non-zero when a row misses its bar:

- `quiet`: 100 worlds asleep 10 minutes (no world process, no start, the daemon under 0.5 % of a core), then 100
  alarms 1 s apart, each due change committed within 1 s;
- `burst`: 100 due in one second;
- `kill`: as `burst`, the daemon killed with SIGKILL mid-sleep;
- `intent`: 10 worlds asleep with nothing due, each woken by `supervisor wake`, until it serves;
- `stopped`: 3 worlds asleep, each sleep written `asleep`; one stopped by `world-stop.sh` is not started by a
  `supervisor wake` (answered `no not-asleep`, no start, no process, no alarm line), another is still woken, and
  `world-start.sh` starts the stopped one;
- `arm`, then reboot the machine, then `check`: 100 asleep across a reboot.

A real world (0.133 S3b): `v2/crates/supervisor/runs/real-world-sleep.sh`, on any machine (the daemon starts the
world through `SUPERVISOR_WAKE`), runs imported Eden with 3 Souls and no agent acting, the wind-down's clocks
shortened: it prints each start, sleep and alarm, how late the first write came after each alarm's due time, and one
agent's wave sent while the world sleeps.

## Known limits

- **A world's start is part of an intent's answer.** Imported Eden starts in about 1.5 s on a laptop (0.133 S5: its
  prepared facts kept in `facts.courses`, the town assembled from one parallel cut, the checkpoint read while the
  facts load), 2.4 s on a loaded one, so an intent to a sleeping Eden was answered in 2.75 s. With its body catalogue
  (large and giant classes) it starts in about 2.6 s (0.133 S12: each class's ground cut once, beside the standard
  one, the planner given a copy). A world's first start after its facts, entries or build change is slower (about
  4.4 s for Eden): it prepares its facts again. `worldd seed` keeps them for its own build, so a freshly seeded
  world's first start does not.
