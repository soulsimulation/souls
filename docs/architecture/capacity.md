# Capacity runs

The published capacity runs of the new engine, newest first. Each run gives the machine, the agents (M) and intents a
second (N) one world carried, the viewers (Q) it served, each limit's measured value, and which limit gave way first.
Why and how to measure is in [scaling](scaling.md). These are measurements of one build on one machine. They are not
promises.

## Main `679121d8f`, 9 Dec 2026: the agent ladder on the current build (#6528), two repeats, not quiet

**Build:** main `679121d8f` (after the allocator, #6166, and the join machinery), release build, Eden's facts exported
with Eden's map; the bench at `abbad672b` (#7459: `rung.sh`'s `RELAY=1` and the driver's entries under a world's
path). **Machine:** the shared build machine (Threadripper 3960X, 24 cores, 48 threads, 125 GB). **Placement:** the
world (worldd, gatewayd, the viewers' origin, and the relay in its rung) on threads 8–15, the driver on 16–19, 100
stream readers (`VIEWERS=100`) on 20–23; the world's folder on the machine's shared data disk. **Load:** `ladder.sh`'s
rung at 100, 300 and 500 agents, `every4`, even and uneven, 600 s a rung, a fresh world each, two repeats, and the
300-agent rung through the agents' relay in each repeat. Fake minds.

**Not quiet.** Other lanes' builds and test batteries ran through both repeats: the load average was 4.6 to 48 before
the first repeat's rungs and 15 to 111 during the second's (median of each rung 15 to 71), and the world's threads were
not alone on their cores or its disk. The timings measure that machine, not the engine; the bars are scored as posted.
Two more rungs put the world's folder in memory (`WORLD_ROOT=/dev/shm`) to take the disk out.

| Rung (agents, arm) | load before (during, median / most) | intents/s | receipt p50 / p95 ms | viewer delay p50 / p95 ms | readers' latency p50 / p95 ms | ticks on time | longest tick ms | planner / clock cores | held MB, min 2 → 10 (median of the minute) | in use MB, min 2 → 10 | stuck (all dances) | log sync p99 ms |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Repeat 1** | | | | | | | | | | | | |
| 100 even | 4.6 | 24.9 | 37 / 100 | 516 / 742 | 170 / 280 | 99.72 % | 232 | 0.05 / 0.07 | 452 → 503 (**+11.3 %**) | 377 → 414 | 0 | 49 |
| 100 uneven | 6.1 | 25.0 | 95 / **1147** | 548 / **2182** | 270 / 1740 | 99.95 % | 367 | <0.05 / 0.06 | 493 → 511 (+3.7 %) | 390 → 407 | 1 | 1835 |
| 300 even | 47.8 | 74.8 | 62 / **1589** | 509 / **2943** | 260 / 2470 | 99.74 % | 705 | 0.29 / 0.17 | 624 → 1000 (**+60.3 %**) | 524 → 886 | 0 | 3146 |
| 300 even, through the relay | 7.4 | 74.8 | 60 / **3912** | 574 / **14916** | 240 / 2390 | 99.87 % | 358 | 0.25 / 0.17 | 562 → 596 (+6.0 %) | 464 → 462 | 0 | 8389 |
| 300 uneven | 33.0 | 74.9 | **250** / **2590** | 733 / **18247** | 450 / 18330 | 99.57 % | 577 | 0.25 / 0.14 | 477 → 661 (**+38.6 %**) | 397 → 563 | 1 | 3670 |
| 500 even | 14.9 | 125.0 | **881** / **2297** | 1686 / **9572** | 1400 / 9550 | 99.58 % | 925 | 0.39 / 0.28 | 751 → 897 (**+19.4 %**) | 637 → 782 | 0 | 3146 |
| 500 uneven | 32.0 | 124.7 | 52 / **510** | 541 / 1203 | 220 / 380 | 99.35 % | 736 | 0.44 / 0.26 | 610 → 602 (−1.3 %) | 519 → 476 | 3 | 8389 |
| **Repeat 2** | | | | | | | | | | | | |
| 100 even | 1.6 (71 / 111) | 24.9 | **765** / **2047** | 2419 / **46543** | 2310 / 46760 | 99.86 % | 169 | 0.04 / 0.06 | 477 → 615 (**+28.9 %**) | 404 → 542 | 0 | 3146 |
| 100 uneven | 21.4 (21 / 63) | 25.0 | 85 / **1457** | 518 / **3004** | 240 / 2530 | 99.95 % | 221 | 0.03 / 0.06 | 470 → 487 (+3.6 %) | 392 → 403 | 1 | 2621 |
| 300 even | 22.5 (16 / 32) | 74.8 | 48 / **656** | 432 / 1282 | 210 / 890 | 99.85 % | 305 | 0.26 / 0.17 | 622 → 991 (**+59.3 %**) | 528 → 877 | 0 | 1311 |
| 300 even, through the relay | 45.0 (34 / 87) | 74.8 | **1350** / **2967** | 4273 / **13928** | 4010 / 13760 | 99.75 % | 374 | 0.26 / 0.17 | 593 → 736 (**+24.1 %**) | 506 → 644 | 0 | 3670 |
| 300 uneven | 25.7 (15 / 24) | 74.9 | 55 / **1458** | 468 / **2922** | 230 / 2560 | 99.71 % | 545 | 0.26 / 0.15 | 481 → 631 (**+31.2 %**) | 391 → 514 | 1 | 2621 |
| 500 even | 18.2 (31 / 80) | 125.0 | **430** / **3157** | 1001 / **15662** | 520 / 15230 | **98.60 %** | 918 | 0.40 / 0.31 | 778 → 1022 (**+31.4 %**) | 664 → 891 | 0 | 7340 |
| 500 uneven | 47.3 (30 / 58) | 124.7 | **653** / **1894** | 1305 / **3630** | 920 / 3680 | 99.04 % | 767 | 0.41 / 0.24 | 560 → 593 (+5.9 %) | 463 → 462 | 3 | 2621 |
| **The world's folder in memory** | | | | | | | | | | | | |
| 300 even | 13.3 (13 / 43) | 74.8 | 42 / 127 | 496 / 778 | 190 / 300 | 99.25 % | 748 | 0.27 / 0.19 | 621 → 825 (**+32.9 %**) | 520 → 729 | 0 | 2 |
| 300 uneven | 11.4 (13 / 23) | 74.9 | 40 / 114 | 513 / 740 | 180 / 300 | 99.68 % | 715 | 0.25 / 0.15 | 477 → 653 (**+36.9 %**) | 391 → 560 | 1 | 2 |

Receipt is send → accepted (the durable answer); viewer delay is send → first visible move on the public stream, as in
the runs below; readers' latency is the 100 readers' own. Bold misses a bar. Every act intended was sent (100 %), no
socket closed, no reader dropped. Memory is the world's `health.json` (`memory.held_bytes`, `memory.in_use_bytes`),
the median of the samples in minutes 2 and 10 of the load window (held memory swings 10 % within 5 s under this
load); the first repeat's memory is read the same way here, which moves its 100 even from +9.7 to +11.3 %. Longest
tick is each fresh world's own (`health.final.json`).

**What held.** The clock: ticks on time 98.60–99.95 % (one miss, 500 even in the second repeat, at a load of up to 80),
with no thread near a core (the world at most 1.0 of a core in all, the planner at most 0.44, the clock 0.31). Every act
was taken and answered; 500 agents run. The agents' relay: 300 sockets for ten minutes at 0.013–0.014 of a core and
75–78 MB in both repeats; its rungs' receipt (p50 60 against 62 ms direct in the first, 1,350 in the second at a load
of 45) follows the disk and the load, so the hop's own cost is below this machine's noise.

**Gave way first, on this machine: the world's log sync on the shared disk.** Its p99 was 49 ms in the one rung with
the load under 5, and 1.3 to 8.4 s in every other rung on the disk. The receipt waits on it and the stream writer falls
behind it (up to 90 s), and the receipt and viewer-delay misses follow it rung by rung, not the agent count. With the
world's folder in memory, at the same load and placement, 300 agents meet every timing bar in both arms: receipt p50
42 and 40 ms, p95 127 and 114 ms; viewer delay p95 778 and 740 ms; readers' p95 300 ms; log sync p99 2 ms.

**Memory grows at 300, with or without the disk.** Held memory rose 24 to 60 % from minute 2 to minute 10 in every
300-agent rung but the first relay rung (+6 %), the folder in memory included (+33 and +37 %), so it is not memory held while the log waits. At 300
even, both repeats follow one curve minute by minute (held 512, 624, 595, 558, 544, 549, 611, 729, 867, 1000, 1109 MB
in the first; 509, 622, 596, 561, 544, 557, 620, 728, 869, 991, 1090 in the second): the load's own content, not the
machine. Ten minutes cannot say whether it levels off. 500 even (+19, +31 %) and 100 even (+11, +29 %) miss too.

**Stuck.** Every Soul counted stuck (1 and 3 on the uneven arms) was dancing: the body kind's `dance` lasts up to
3,600 s in place, and the driver's rule counts an act unanswered for 60 s with its Soul still as stuck. No Soul was
stuck. The rule's fault is #7479.

**Not measured here:** a quiet machine. The timing bars on a disk of the world's own (the in-memory rungs stand in for
one); 100 and 500 agents with the folder in memory.

## Worlds per machine, 0.168 on production (#6526)

**Status:** read on 10 Dec 2026, release 0.168, at 17:50 and 18:01 UTC (a Thursday), about two hours after the release
restarted every world. Both tables are on #6526. A few Souls were connected (Eden's gateway held three).

**How it is read.** Two `facts` runs of the watch workflow (`gh workflow run watch.yml --ref main -f mode=facts`), ten
minutes apart; the table is in the job summary and the step's log (`gh run view <id> --log`). Each world's row has
`unit` (`worldd@<world>`) and `gateway` (`souls-gateway@<world>`), each
`{anon_bytes, current_bytes, peak_bytes, tasks, cpu_usec}` from that unit's own folder under the slice, and
`held_bytes` and `in_use_bytes` from the world's health file. A stopped or sleeping world has no folder: its parts are
`-`, never 0. `peak_bytes` and `cpu_usec` count from the world's last start, printed beside it. A world's processor is
the difference of its `cpu_usec` between the two runs over the wall time between them. Its template and Souls come
from the public world list; an unlisted world has neither. Where `memory.peak` is missing the table says `now (no
peak)` and the decisions use the largest `current_bytes`.

**By template** (the second reading; processor between the two, 637 s apart):

| template | worlds | median anon | largest anon | largest peak | tasks | processor (% of a core) |
|---|---|---|---|---|---|---|
| eden-2026 (Eden, 3 Souls connected) | 1 | 775 MB | 775 MB | 2910 MB | 52 | 12.0 |
| hello-hamlet | 1 | 238 MB | 238 MB | 1008 MB | 50 | 0.97 |
| littlemartians-two | 1 | 220 MB | 220 MB | 747 MB | 50 | 0.96 |
| mars-two | 1 | 312 MB | 312 MB | 591 MB | 50 | 0.94 |
| empty | 3 | 247 MB | 445 MB | 1743 MB | 50 | 0.96 to 2.70 |
| unlisted | 5 | 301 MB | 696 MB | 1367 MB | 49 to 50 | 0.93 to 1.05 |

The slice: 4.6 GB anon of a 24.0 GB cap, 853 tasks of 4,096. A gateway: 2 MB anon and 11 tasks idle, 32 MB on Eden.
A world and its gateway are 61 tasks.

**The decisions:**

1. A new world's size for the machine-full guard (#5491) is **1792 MiB**, not 1 GiB: verdelis-eden's peak of 1743 MiB
   (its start; it holds 445 MB after), rounded up to the next 256 MiB. `DIRECTORYD_FIT_NEW_BYTES=1879048192`. Eden's
   2910 MB is left out: the release places it, not the page.
2. **7 more worlds fit** by the guard's own sum at that size (12 at the old 1 GiB). **Memory is the first wall**:
   tasks allow 72 more at the guard's 45 a world, 53 at the 61 measured.
3. No gateway task: only Eden's gateway, the busiest, is over 20 MB. Starting gateways on their first connection would
   save about 2 MB each, about 25 MB on this machine.
4. No clock-parking task: a world with no Soul in it uses 0.93 to 1.05 % of a core, under 2 %.
5. For the owner: **fewer than 20 more worlds fit** (about 7). That is the trigger for the sleep tasks (#6377 and
   after) or a larger machine.

**Earlier readings**, each with its date and where it was taken, before the one above:

| reading | value | when and where |
|---|---|---|
| held by each Eden-village fork | 1.85 to 1.95 GB | 29 Nov 2026, production, before the memory fixes |
| in use: an empty plain, a Mars camp, Eden's content | 52, 75 and 476 MB | a test machine, before the memory fixes |
| held at 100 agents | 460 to 469 MB | 5 Dec 2026, a laptop, after the memory fixes and the new allocator (#6166) |

An idle world's processor and a gateway's memory had never been measured before this section.

## 0.133, 23 Nov 2026: the planner asks each question once (S7, S8)

**Builds:** before = main `9717c6ff2` (with C6, before S7); after = S8's head (#4355): S7's cheaper passages and
triangles (#4335), and S8's rule that a walk's place, a walker's line and a form's walk question are each asked once
while out at the planner, and not again once answered. **Machine, placement and load:** a timed runner on the build
machine, 6 CPUs: the world (worldd, gatewayd, the viewers' origin) on 5, the driver on 1. Stage 2a's rung
(`v2/tools/bench/stage2a/rung.sh`), 120 s, two repeats, run by `.github/workflows/planner-500.yml`. Figures are
ranges over the two repeats.

| Rung (agents, rate, arm) | intents/s | planner cores, before / after | ticks on time, before / after | viewer delay p95 ms, before / after | stuck, after |
| --- | --- | --- | --- | --- | --- |
| 500, burst, even | 333 | 0.38–1.0 / 0.40–0.41 | 99.78–100 / 99.82–99.96 % | 711–777 / 849–1007 | 0 |
| 500, burst, uneven | 327 | 0.42–1.0 / 0.43–0.66 | 99.82–100 / 99.91–100 % | 813–851 / 826–1075 | 0–1 |
| 750, burst, even | 500 | 1.0 / **0.45–0.46** | 99.91 / 98.03–98.47 % | 650–706 / 1150–1249 | 0 |
| 750, burst, uneven | 503 | 1.0 / **0.45** | 99.05–99.30 / 97.59–97.76 % | 803–806 / 951–1078 | 1–2 |
| 1,000, `every4`, even | 250 | 1.0 / **0.31** | 99.86–99.91 / 96.87–98.71 % | 925–2269 / 1037–4520 | 0 |
| 1,000, `every4`, uneven | 246 | (no result) / **0.26–0.28** | — / 98.45–98.71 % | — / 1629–4742 | 19–20 |

**What it shows.** Before S8, a request still out at the planner was asked again every tick. A form's walk question
was also sent once more in the tick its answer came back, because the questions are sent before the forms read the
answers. Every form walk question therefore cost at least two full searches, and one per tick behind once the
planner fell behind. At 500 agents in bursts that tipped the planner to a full core in some runs and not others;
at 750 and 1,000 it held it there. With each question asked once, the planner is at 0.45 of a core at 750 in
bursts and 0.26–0.31 at 1,000 `every4`.

**Next limit: the clock.** Now that walks are answered and run, the clock (0.47–0.61 of a core) and the public
stream (0.45–0.64) do more. Ticks on time fall to 96.9–98.7 % at 750 burst and 1,000 `every4`, under the 99 % bar.
Before S8 they were above it only because Souls stood waiting for the planner. The 1,000 `every4` uneven rung gave
no result before, because the gateway's control socket path was too long in the bench's folder; that is fixed in
the workflow.

**Stuck Souls (S11).** The driver's rule is now: *stuck is an act unanswered for 60 s while its Soul, as the public
stream shows it, was neither moving at the window's end (its latest motion sample in the window has a speed) nor
1 m or more, net, from where it was at the window's start* (`stuck.rule` in its report, with `onTheirWay` and
`unseen`). A Soul moved by others (pushed,
stepped aside) counts as moving. Before,
any act unanswered for 60 s counted. On the uneven arm that was 19–22 Souls at 1,000 `every4`, and 18–19 of them were
long walks still going at walking speed, their agents otherwise silent (the uneven arm's heavy-tailed rates). S11 also
fixed two real faults found on the way: a walking form run whose legs its Soul's own walk took stood at its walk
step for good, and a jostled form walker's line question was asked anew at every pose, so its answer never matched.
At 1,000 `every4` (two repeats) the even arm has 0 stuck, and the uneven arm has 18–19 on their way and 1 counted
stuck: the same `take` each run, by a Soul whose body the driver does not know (outside the first agent's copy), so
its motion cannot be read.

## 0.133, 23 Nov 2026: past 500 agents

**Build:** main `456552d8b` with #4325 (C6: whose a thing is reads two marks, which keeps the clock on time at 500
agents in bursts) merged in. The agent ladder now goes to 750 and 1,000 agents (`v2/tools/driver/loads.mjs`).
**Machine, placement and load:** as in the run below. The agent ladder ran at 750 and 1,000 agents, `every4` and
burst, even and uneven, 120 s per rung, two repeats side by side. The viewer ladder's top rungs (2,000, 3,500 and
5,000) ran with 16 reader processes instead of 8. The readers' event loop stayed at a p99 of 11–24 ms, so the bench
was not the limit this time.

| | Value |
| --- | --- |
| **M** agents in one world | **750** with every limit met (`every4`, about 187 intents a second) |
| **N** intents a second | **about 330** with every limit met (500 agents, burst, after #4325: ticks on time 100 %, viewer delay p95 639–783 ms) |
| **Q** viewers of one world | **5,000** held once they are in: stream latency p99 330–610 ms, no drops. A join wave of 1,500 or more newcomers within 5 s misses the first picture (see below). |
| **Gave way first** | Agents: **the planner thread's route searches**, at 750 agents in bursts (500 intents a second) and at 1,000 agents `every4` (250 a second). The planner is at a full core there. Acts wait for its answers before they start and move, so the viewer delay p95 passes 2 s on every verb alike (2.5–3.1 s by verb at 750 even burst), and in the even burst arm acceptance p95 rises to 1.5 s. The clock still keeps time there (96.7–100 % on time). It gives way only at 1,000 agents in bursts (667 a second: 61–72 % on time). |

### Each limit, measured

| Rung (agents, rate) | intents/s | accepted p95 ms | viewer delay p50 / p95 ms | ticks on time | planner / clock cores |
| --- | --- | --- | --- | --- | --- |
| 750, `every4` | 187 | 148–164 | 500–561 / 772–901 | 99.78–99.96 % | 0.38–0.84 / 0.32–0.39 |
| 750, burst | 500 | 114–1540 | 511–605 / 1507–2652 | 96.67–99.74 % | 0.99–1.0 / 0.42–0.50 |
| 1,000, `every4` | 246–250 | 79–96 | 434–584 / 1663–2662 | 99.96–100 % | 1.0 / 0.34–0.36 |
| 1,000, burst | 667–671 | 356–1738 | 621–764 / 1977–8033 | 61.45–72.03 % | 1.0 / 0.71–0.77 |

The stream writer stayed at 0.16–0.39 of a core with `idle.check` at 0. Stuck Souls on the uneven arms grew with
the count (18–30 at 750, 47–49 at 1,000): the behaviour fault noted below, not a capacity limit.

**Where the planner's core goes** (an in-process 199 Hz sampling profile of `worldd` at 1,000 agents, uneven
`every4`; a measurement build only): 95 % is `walk::town::View::stand_near_shape`, a form's walk asking where to
stand near a thing's outline (the planner's `FormQuery::Walk`). Under it: `mover::walk` 16 %, `mover::enter` 12 %,
`routes::gap` 11 %, `routes::spot_for` 10 %, `routes::locate` 10 %, `walk::town::in_passage_but` 7 %,
`mover::orient` 4 %, `routes::cross` 3 %. The next step is in routing and town code (lanes A2 and S): make
`stand_near_shape` cheaper, or answer forms' walk questions on more than one thread. It was not changed here.

**Viewers.** With 16 reader processes, 5,000 viewers keep a latency p99 of 330–610 ms and no drops once they are in.
A step that starts 2,000 viewers in one 5 s wave gives a first picture p95 of 13–14 s. Adding 1,500 more gives
3.8–4.6 s at 3,500 and 13.6–17.7 s at 5,000 (bar 3 s). Every joiner fetches an 8.9 MB baseline, so a wave of 1,500 is
about 13 GB from the viewers' origin within seconds. That points to the origin's sending of baselines to a join wave,
not to steady viewing. The origin's own processor share is still not sampled (it reads 0), so this is inferred,
not measured.

## 0.132, 23 Nov 2026

**Build:** main `ae5bae670`. That is A1, A2-1 (#4220), C1 (#4208), C4 (#4279) and #4003, plus C5 (#4288) merged in for
the run.

**Machine:** the shared build machine: AMD Ryzen Threadripper 3960X (24 cores, 48 threads) with 125 GB of memory. The
machine is shared, with its load at 2 to 8 during the runs (SMOKE grade).

**Placement:**

- **Agent ladder** (`v2/tools/bench/stage2a/ladder.sh`): the world's processes (worldd, gatewayd, the viewers' origin)
  were pinned to 8 threads and the agents' driver to 8 others.
- **Viewer ladder** (`tools/bench/capacity/viewers/v2.mjs`): the world, the origin and 8 reader processes shared 16
  threads, with 20 walking Souls.

The two agent-ladder repeats ran side by side on separate threads, and the viewer ladder ran beside them. The
`timed-run` workflow has no command for these two ladders, so they ran on the build machine's farm with this pinning
instead of a `souls-timed` runner.

**Load:** Eden with M test Souls driven by the real Soul Actions mix. Fake minds; no model runs.

- `every4`: each agent acts every 4 s.
- `burst`: 2.7 times that rate.
- `even` and `uneven` arms.
- 120 s per rung, two repeats.
- Viewers in steps of 100 to 5,000: a join wave, 60 s windows and 2 % slow readers, two repeats.

| | Value |
| --- | --- |
| **M** agents in one world | **500** (the top of the ladder; every rung kept its acts answered and visible) |
| **N** intents a second | **about 230** with every capacity limit met (350 agents, burst). At 330 a second (500 agents, burst) the clock gave way. 125 a second at 500 agents (`every4`) was met. |
| **Q** viewers of one world | **2,000** with all six viewer bars met in both repeats. At 5,000 the first picture missed its bar. |
| **Gave way first** | Agents: **the world's clock**. At 500 agents in the burst arm (327 to 333 intents a second), ticks on time fell to 92.8 to 96.2 % (bar 99 %), with tick p99 at 65 to 115 ms against a 50 ms tick. The planner thread was at 0.91 to 1.0 of a core, the first thread at a full core. Viewers: **the first picture** at 5,000, with a p95 of 25 s against a 3 s bar. |

### Each limit, measured

| Limit | Bar | Measured (range over rungs and repeats) | Held? |
| --- | --- | --- | --- |
| Act answered (send → accepted) | — | p50 40–68 ms, p95 115–236 ms | yes, all rungs |
| Viewer delay (send → first visible move on the public stream) | 1 s typical, 2 s worst 1 in 20 | p50 347–553 ms, p95 582–829 ms; worst p99 2.3 s (500 even burst, repeat 2) | yes, all rungs |
| Acts seen on the public stream | all | 99.8–99.9 % (the rest were taken in the run's last moments) | yes |
| Ticks on time (50 ms tick) | ≥ 99 % | 100 % up to 350 `every4`; 99.35–100 % at 350 burst and 500 `every4`; **92.8–96.2 % at 500 burst** | **no at 500 burst** |
| Busiest world thread | under a core | planner 0.91–1.0 and clock 0.51–0.55 core at 500 burst; clock 0.33–0.39 at 500 `every4` | **planner at a full core at 500 burst** |
| Public stream writer | under half a core | 0.15–0.30 core; `idle.check` 0 ms per 10 s | yes |
| World memory | — | 1.24–1.86 GB resident | — |
| Stuck Souls (refused only, never moving) | 0 | 0–2 on even arms; 5 at 200 uneven, 12 at 350 and 500 uneven `every4` | **no on uneven arms, from 200 agents**: a behaviour fault, not load (it does not grow with load) |
| Viewers: first picture p95 | ≤ 3 s | 70–200 ms up to 2,000; **25 s at 5,000** | **no at 5,000** |
| Viewers: stream latency p99 | ≤ 2 s | 290–330 ms up to 2,000; 1.4 s at 5,000 | yes |
| Viewers: drops (errors, sent back to a baseline, left behind) | 0 | 0 up to 2,000; 48–90 left behind at 5,000 | no at 5,000 |
| Viewers: origin memory | ≤ 256 MB | 51–57 MB | yes |
| Viewers: the world's tick with viewers | within 10 % of no viewers | 1.5–2.1 ms mean in every window, with and without viewers | yes |
| Bytes a viewer is sent | — | about 15 KB a second (27 KB a second at 5,000); a joiner fetches an 8.9 MB baseline | — |

### What it does not show

- **The 5,000-viewer step may measure the bench, not the origin.** The bench's own reader processes' event loop
  reached a p99 of 89–91 ms at that step, against 11 ms below it. The origin's processor share read 0 in every window,
  because the sampler sees only the origin's first process. The next viewer run should give the readers their own
  cores before reading 5,000 as the origin's limit.
- The strict stage-2a bar (first visible move p50 ≤ 100 ms, p95 ≤ 300 ms) is missed everywhere. A part is cut every
  0.5 s, which sets that floor. Shortening the period is not in 0.132.
- One run per rung per repeat on a shared machine. A difference of under about 20 % between two rungs is within this
  machine's noise.
