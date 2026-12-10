# Camera reel

The test bed of the camera tranche (#5340): scripted scenes in real worlds, filmed by the old and the new camera at
the same moment, and a scorecard worked out from a per-frame camera log.

- `catalogue.json` holds the scenes, the log's fields and the scorecard's formulas. It is the one source for the
  runner (`run.mjs`, C02) and the scorer (`score.mjs`, C03).
- `catalogue.test.mjs` checks it against the world templates and the Soul client's command forms:
  `node --test tools/camera-reel/catalogue.test.mjs`. It starts no world.

## Scenes

50 scenes over six worlds. Each names its world template, its Souls (seats `a` to `f`), the commands in order, its
length, the camera mode, portrait or landscape, the light, and its set.

| Group | Kinds | Scenes |
|---|---|---|
| Walking | open ground, street with turns, past trees and posts, narrow passage, U-turn, stop-and-start, jog, round a building | 13 |
| Buildings | in and out of a house, activity in a tiny room, large hall, stairs, stairs inside a building | 11 |
| Still | bench, activity with an object, two talking, circle of four | 8 |
| Rides | balloon, cable car, big wheel, boat, carousel | 6 |
| Groups | six in a line, carry crew, field game, others crossing | 6 |
| Broadcast | three-minute sessions: quiet, busy, medium, still, eventful; the five-minute live yardstick | 6 |

Round a building, the carousel and the medium Broadcast session are kinds added to the plan's list. Stairs inside a
building (scenes 46 and 47, added 29 November 2026) take a Soul up flights of indoor stairs, a pause on an upper
floor and back out; they may run to 60 s.

**How a scene runs.** `setup` steps run to their end before recording (Souls run to their marks, sit, board, form a
crew). `steps` run on the recording's clock: at `t` seconds, or when the same Soul's previous step is done. Every
command is one the Soul client has today (soul's `src/cli/souls.mjs`):

- `act walk:<x>,<z>` with `gait=jog|run`, and `stop`;
- `act sit:@thing`, `act rise`, `act yoga for=20s`, `act wave for=6s`, `act dance for=20s`;
- `act @thing` (an id alone: walk to that thing, up or down floors on the way), `act go_up:@stairs`, `act play:@piano`, `act play:@court`, `act play_white:@table`;
- `act ride:@ride` (balloon, cable car, big wheel, carousel) and `act sail:@boat`. The client has no `board:` word
  of its own: `ride` and `sail` are the rides' own acts that take a seat and start the ride;
- `say`, `converse start|accept|say`, `together offer|accept|leave`, `carry grip|offer|accept|lift|to|set-down`.

`@alias` stands for a thing the scene names by its name in the template (with `in` or `kind` when two things share
the name); `$a` for a seat's body id; `{name}` for a
value captured from an earlier answer. `conventions` in the file states each rule exactly, and how a ride scene
times its recording to the take-off.

**Stand-ins.** Nothing commands a parade, so six in a line is six staggered walks to one point. The football pitch
offers no acts, so the field game is doubles on a tennis court. Each is noted in the scene's `gap`.

**Worlds need their map.** Rides, seats and loads offer their acts only when the template is exported with the
world's map (`worlds` in the file names each). The stock launcher passes a map only for eden-2026.

## Tuning set and held-out set

Scenes are numbered in file order and every third is held out: 16 of 50. The order was fixed on 28 November 2026,
before any camera ran on any scene, so that the held-out set covers all six worlds and all six groups, each named
failure keeps at least two tuning scenes, and no kind the plan asks for is only held out. `set` never changes. A new
scene goes at the end and takes the next number. Held-out scenes run only at gates.

## Named failures

Each scene lists in `provokes` the old camera's failures it is built to catch. Every failure has at least six
scenes, three or more in the tuning set.

| Failure | Shown by |
|---|---|
| Forced climb | measure `forced-climbs` |
| Glide round a building | detector `glide` |
| Zigzag | measure `zigzags` |
| Balloon jutting in and out | detector `jutting` |
| Cropped head | measure `head-outside` |
| Wall pass | detector `wall-pass` (needs the optional `blocked` field; otherwise by eye) |

## The log and the scorecard

`log` lists what the page keeps for every drawn frame: the camera's eye, look point and lens, the mode, whether a
viewer holds the camera, the shot, whether a high view was chosen on purpose, cuts, cost, whether sky shows, and for
each subject its place, its front, where head, torso and feet fall on screen, whether they are hidden, and whether it
is riding or indoors. `derived` defines what the scorer works out from those, and `measures` gives the eight
formulas, each with the subjects it applies to and its starting target:

| Measure | In short | Target |
|---|---|---|
| Overhead time | looking down more than 50° at a subject that is not riding, outside a chosen high wide; the share over 35° beside it | under 2% |
| Forced climbs | the camera gains 2 m over its subject in 2 s without a cut | none |
| Zigzags | sideways or vertical motion reversing twice within 3 s | 80% fewer than today |
| Head outside the frame | the head, with its radius, not wholly on screen | under 1% |
| Good-angle time | visible, head in frame, eye-level band, sensible size, not from behind for long | 90% or more |
| Horizon or sky in frame | outdoors only | 70% or more |
| Cuts | count, spacing and jump cuts | Follow: 2 a minute, 8 s apart; Broadcast: 6 s apart |
| Camera cost | ms per frame, mean and 95th percentile | no worse than today |

Heights are measured from the subject, so stairs, hills and rides do not count as the camera climbing. A rider is
never "overhead" and has its own band and size. A climb counts as chosen only when the shot says so and the subject
was in view before it began: a climb that follows a blocked view is forced whatever the shot is called.

A close shot taken on purpose (the log's shot `close`, `room-close` or `room-near`) is not failed for size: head and
shoulders is what it is for. The share without this allowance is printed beside good-angle time. "Visible" is the
page's test against the drawn world, which holds no Souls, so a body standing between the camera and the followed
Soul does not count there: "Another Soul in the line" is that share, worked out from the bodies' places in the log
(it has no target, and good-angle time does not use it).

`node tools/camera-reel/score.mjs <run or scene folder> ...` scores only the scene itself: the rows from the
`align.startTick` of the `scene.json` beside each log, for the scene's length. A take's log also holds the seconds of
setup before it (the page opening, Souls running to their marks), which scored whole added climbs and cuts that are
not in the scene. A log with no `scene.json` beside it is scored whole, and the report says so.

## The yardstick: what Broadcast showed (#6505)

The live director's tasks (#6506 onward) are measured on one scene, n. 49 `broadcast-live-eden`: five minutes in Eden
2026 with six Souls and seven scripted events that overlap and hand over (a balloon ride, a chess game, two talking,
then dancing with a third, a jogger who ends on a bench, three at the fire for a story circle, a solo dance, and 40 s
with nothing new). The step that begins an event names it (`event`), and the scene's `events` give each event its
Souls, its time and its tier (1 social, 2 eventful). N. 48 `broadcast-still-eden` (six Souls who never move) is held
out for the tranche's close; the quiet world is n. 43 `broadcast-quiet-hamlet`. N. 50 `broadcast-events-hamlet` (#6510)
measures eventful Souls: two talk on the lane while the world's creator places things beside the others and beside
them, and a Soul switches a light on and off. Its creator steps (`who: "creator"`) are the creator client's `batch`,
paired once per world by the runner, with `{ground}` the world's open ground.

```sh
node tools/camera-reel/run.mjs --scene broadcast-live-eden --variants new
```

Film a Broadcast scene with `--variants new`: since #5366 `old` (`?camera=old`) changes Follow only and films the same Broadcast. The runner prints the table below for a Broadcast scene and keeps it in
`scene.json` `rundown`; `node tools/camera-reel/score.mjs <run or scene folder>` prints it again from the files.

**The rundown.** A Broadcast page keeps `window.__soulsRundown` (apps/web/src/WorldBroadcast.ts), the last 400 shots,
always; a Broadcast take saves it with the camera's cost per frame as `<variant>.rundown.json`. One record per framing
(a framing is the planner's choice and beat, a town view's move, or the ride shot of a choice);
a record closes when the next opens, so the records cover the take with no gap.

| Field | What |
|---|---|
| `t0`, `t1` | wall seconds (`Date.now() / 1000`) the framing opened and closed |
| `cut` | it began with a cut (a change of path, an old-path or ride change, or the planner's, tracker's or tour's own cut) |
| `key` | the director's choice (`view:<id>` for a town view) |
| `tier` | null until #6506 |
| `why` | the planner's reason for its beat, the choice's label, or `view` / `ride` |
| `souls` | the page's ids of the bodies the shot is of, its subject first; empty for a view |
| `things` | empty for now |
| `scale` | measured once, 2 s in (or at its close, if sooner), from the first Soul's share of the frame height: `A` a town view or a camera 25 m or more above the subject, `W` under 25%, `M` 25 to 60%, `C` above 60% |
| `beat` | the programme step that asked the shot (`establish`, `medium`, `close`, `cutaway`, `angle`, `whole`, `closing`, `stay`; `soul`, `act`, `thing`, `place`), for counting shots by rule (#7010); unset for a view and the ride shot |
| `move` | `pan`, `push-in`, `pull-out` (the stage's move); `track`, `lead`, `trail` (the planner's shot); a town view's or the tracker's move (`flyover`, `crane-up`, `crane-down`, `dolly`, `orbit`, `push`, `glide`, `detail`); `drift` (the ride); else `still` |
| `mine` | unset until #6508 |
| `eye0`, `look0`, `eye1`, `look1` | the camera's eye and look point when the record opened and when it closed |

`__soulsBroadcastCost` (ms in `WorldBroadcast.sample` per frame) keeps 20,000 frames with `?camera-log=1`, so a
five-minute take is whole (600 otherwise). `__soulsBroadcastCuts` is unchanged.

**The numbers** (score.mjs `scoreRundown`, from the rundown, the scene's `events` and the take's `scene.json`). An event
whose beginning step the world refused in a take is listed as not staged and not scored. The social share is counted
from the scripted events, not from a record's `tier`, so main and every branch are measured alike.

| Number | How it is counted | Target at #6513 |
|---|---|---|
| Social share | air time of shots with a Soul of a live social event, over the time any social event is live | 60 to 95% (the owner's pick stays with the Souls while they act, so above 85% is by design) |
| Time to cover an event | from its start to the first shot of 4 s or more with one of its Souls (0 when one is running) | median 8 s or less, nine in ten within 15 s |
| Repeat index | shots whose `key`, scale and side (the eye's bearing round the look point, 45° steps) all occurred in the 3 minutes before; a record opened with no cut on the same `key`, at the scale and side of the record before it, is that shot going on and not a shot of this index (#6977) | 10% or less |
| Early returns | a set of Souls back on screen within 120 s of leaving it, no scripted event of theirs beginning between | 0 |
| Scale mix by shots | A and W, M, C; three alike in a row | A+W 20 to 35%, M 35 to 55%, C 15 to 30%; never three alike |
| Moving shots | `move` is not `still` | half of shots, 35% of air time; never three still in a row |
| Cast shown | Souls in some shot's `souls`, of six; each seat's share of air time | 80% or more |
| Cuts under 6 s apart; shots over 30 s | from `cut`, `t0`, `t1` | 0; 0 |
| Camera cost per frame | mean and 95th percentile | stated; not worse than main by more than 0.2 ms |

**Baseline and noise (main, 7 December 2026).** Two takes of n. 49 and one of n. 43, each a single page on a build
machine's GPU (36 fps median in Eden, 60 in the hamlet), `--variants new`. Broadcast seeds from the page's clock, so
two takes differ by design: the difference between the two live takes is the noise a branch must beat.

| Number | Live take 1 | Live take 2 | Noise | Quiet (n. 43) |
|---|---|---|---|---|
| Social share | 80.8% of 120 s | 84.1% of 120 s | 3 points | no social event |
| Time to cover: median; within 15 s | 6.9 s; 100% | 2.8 s; 100% | 4 s | – |
| Repeat index | 31.4% | 42.9% | 11 points | 12.5% |
| Early returns | 14 | 17 | 3 | 6 |
| Scale mix A+W / M / C | 26 / 66 / 9% | 20 / 71 / 6% | 6 points | 0 / 100 / 0% |
| Moving shots, by shots / air | 40 / 39% | 49 / 51% | 9 / 13 points | 0 / 0% |
| Cast shown | 100% | 100% | – | 100% |
| Cuts under 6 s; shots over 30 s | 0; 0 | 0; 0 | – | 0; 0 |
| Camera cost, mean / p95 ms | 0.77 / 4.0 | 0.66 / 3.8 | 0.1 / 0.2 | 0.32 / 0.8 |

The chess game did not stage in either take (`play_white` refused `souls:no-way`; the scene's `gap`), and the
balloon was away on its lap at 0 s in take 1, so take 1 scores five events and take 2 six.

## Running the reel

`run.mjs` stages scenes and films them; `montage.mjs` and `sheet.mjs` work on what it wrote. Everything goes under
`.local/camera-reel/` and is never committed.

```sh
# one scene, or a whole set, filmed by the old and the new camera at once
node tools/camera-reel/run.mjs --scene walk-open-hamlet --variants old,new
node tools/camera-reel/run.mjs --set tuning --variants old,new
# several scenes' side-by-side clips joined into one file
node tools/camera-reel/montage.mjs --run .local/camera-reel/runs/<stamp> --scenes walk-open-hamlet,ride-balloon-eden
# one frame a second per variant, a dense strip (10 a second) of 12–15 s, and a blind pair
node tools/camera-reel/sheet.mjs --run .local/camera-reel/runs/<stamp> --scene walk-open-hamlet
node tools/camera-reel/sheet.mjs --run .local/camera-reel/runs/<stamp> --scene walk-open-hamlet --dense 12-15
node tools/camera-reel/sheet.mjs --run .local/camera-reel/runs/<stamp> --scene walk-open-hamlet --blind
```

- **Variants** are named query strings: `old` (`camera=old`, the old Follow) and `new` (no flag: the new Follow is
  the page's default since C13), or `name=query` for any other (`old,old-b=camera=old` films two pages of the old
  camera). A new variant needs no code.
- **One world per template, several pages.** A run starts each world template once (`old-page.mjs`, facts exported
  with the world's map) and runs that world's scenes back to back on it, with the same seats (paired and joined when a
  scene first needs them; a seat an earlier scene used is sent `stop` and `act rise` first). Each scene's `setup` runs
  to its end, then one page per variant opens on the world, each in its own headless Chromium (`take.mjs`), and is
  captured whole, the interface in the picture, as the frames Chromium composites (JPEG, each with its capture time):
  nothing is encoded while the world runs. The steps run on the recording's clock; at `length_s` every Soul gets
  `stop` and the takes end. A world that does not start is tried once more; if it still does not, its
  scenes are reported not staged and the run goes on. The launcher waits up to 9 minutes for a world's page shell
  (`shellWaitMs`, its own default 90 s), as Eden 2026 is slow to start on a busy machine. One world at a time, fake
  minds, ports from `--port` (default 7440) to 19 above it.
- **Aligned frame by frame on the world tick.** Every page is opened with `?camera-log=1`; `take.mjs` drains the
  page's camera log (`window.__soulsCameraLog`, C03) every 20 s and at the end into `<variant>.camera-log.json` (with
  `scene`, `variant` and `bodies_by_seat`, ready for `score.mjs`). Each row's `t` and `tick` say which world moment
  each drawn frame showed and when, so each captured frame's world moment is known; each output frame (25 a second
  from the scene's start) of each take is the last captured frame at or before that moment, so every take shows the
  same world moment and a page that stalls holds its last frame. `scene.json` `align.residual` is what is left: at
  each output frame, how far apart in world time the frames the takes show are (a stall shows as its own length);
  `align.oneOffset` is the older single-offset cut's drift on the same takes, for comparison. Over 0.2 s, the runner
  says so.
- **Labels only where clips are joined.** The variant's name and the scene's timecode (m:ss.d from the scene's start)
  are burned into the side-by-side and each sheet frame (`labels.mjs`: Chromium draws the chips and a strip of
  glyphs once, ffmpeg crops the digits per frame), never into a take.
- **Rides** open their pages before boarding and start `lead_s` before the take-off the boarding answer names.
  Only the balloon names one (it flies its own course); a boarding refused while it is on its lap is asked again
  every 10 s. A ride whose seats move (cable car, big wheel, carousel, sailboat) stands three minutes at each station
  and names no take-off: those scenes have no `record` and film from the moment the rider is aboard.
- **Staging report.** `report.json` and the printed table list every world (start time, attempts, load average, cost
  a scene) and every scene: filmed, or failed and why (a refused
  setup step, a thing not found, a page that never arrived). A failed scene with a `fallback` is tried once more
  with it. Scenes are reported, not mended: a catalogue fix is a change to `catalogue.json`.
- **Worlds in parallel.** `--jobs N` runs N world templates at once, each in its own process of the runner with its
  own 20 ports (the first from `--port`, the next 20 above it, and so on); a world's scenes still run back to back.
  Each job writes `_worlds/<world>/report.json` and the run's `report.json` joins them. Only for a machine with cores
  and a GPU to spare.
- **Frame rate per take.** Each take's record (`scene.json` and `report.json`, `takes[].fps`) has the page's drawn
  frame rate during the scene, from the gaps between the camera log's frames: the median and the 5th percentile (the
  rate of the slowest twentieth of frames). A take under 20 frames a second median is listed in the scene's `lowFps`
  and marked `LOW` in the printed table: its footage and log are not fit for judging camera motion. `takes[].gl` is
  the page's WebGL renderer; a software one in a run without `--software` is marked `SOFTWARE GL`.
- **Faults per take (#5836).** Each take's record (`<variant>.take.json` `faults`, and `takes[].faults` in
  `scene.json` and `report.json`) tells a filming fault from a camera fault. Times `t` are seconds on the scene's
  clock (negative: captured before it started, while the setup ran).
  - `errors`: the page's uncaught errors (`pageerror`), each `{t, message}`; `takes[]` keeps the first 20 and
    `errorCount`.
  - `contexts`: each lost and restored graphics context, `{t, event: "lost" | "restored", canvas, connected}`
    (`canvas` numbers the page's WebGL canvases in the order they were made; `connected` says whether the canvas was
    still in the page). The page's own error report counts a loss only on a connected canvas; a loss on a canvas no
    longer in the page is a teardown. A loss before the first captured frame (earlier than `startedAt`) happened while
    the page arrived, before the take recorded anything.
  - `white`, `unlit`: how many captured frames have a mean luma of at least 235 (white) or at most 16 (unlit), of
    0–255, from every frame of the take, with the first five times. The printed table marks a take with any
    `WHITE n` or `UNLIT n`.
- **GPU.** `--gpu <name>` chooses what Chromium draws with: on macOS the ANGLE backend (`metal`, the default; `gl`),
  on Linux an EGL device's render node (`/dev/dri/renderD129`) or an ANGLE backend (`gl-egl`, the default; `vulkan`).
  `takes[].gpu` is the choice and `takes[].gl` the renderer the page reports: a choice Chromium could not use shows
  there (headless `gl` on macOS falls back to SwiftShader, marked `SOFTWARE GL`). Without it the flags are as before.
- **Body presets.** Each world starts with the released body catalogue (`v2/tools/import-body/presets.ts`, built once
  into `.local/camera-reel/bodies/`), and each seat of a scene wears its own body preset (`wear <preset>`) before the
  setup, in seat order: pip, monster, kweku, ghost, verdelis, ada, centaur, duck, dog, nyx, snail, kalama
  (`run.mjs` `BODY_PRESETS`). A scene of up to twelve Souls never repeats one; no catalogue scene keeps a speaker's
  body. `scene.json` `body_presets_by_seat` has each seat's preset, or `{preset, state, code}` when the wear was not
  answered done.
- **Needs** a built `apps/web` (`pnpm --filter @souls/web build`), the people's character set (`pnpm build:viewer`),
  Playwright's Chromium, caddy, ffmpeg and the new engine's release programs: `V2_BIN=<folder>` uses programs already built, else they are
  built once (`old-page.mjs` `releaseBin`). `v2/web` is built once if missing. `--software` records with SwiftShader
  instead of the GPU. A take of a 30–40 s scene is 2–50 MB of JPEG frames under `.local/` (as many frames as the page draws).

## Running the reel on another machine

A page on a busy laptop draws a few frames a second, and takes at that rate say nothing about camera motion. One
command runs a set on a build machine with idle cores and a GPU, and brings the results back:

```sh
tools/camera-reel/remote.sh tuning-old --set tuning --variants old
tools/camera-reel/remote.sh c08 --scene walk-open-hamlet,ride-balloon-eden --variants old,new
```

The first word names the run; the rest are `run.mjs`'s arguments. It pushes the checkout's HEAD to its branch (commit
first: only committed work runs there), has the machine's clone fetch and check out that commit, builds what changed
(`remote-setup.sh`: dependencies, media, `apps/web`, the character set, the engine's release programs, the Soul
client's replica package), runs `run.mjs --jobs` detached with its log followed (a dropped connection loses nothing;
the same command picks a running run up again), and streams the run into `.local/camera-reel/runs/<name>/`: camera
logs, takes' records, aligned clips, side-by-sides, `scene.json`, `report.json`, `run.log`. The raw frames and the
worlds' data stay on the machine. It exits with the run's code.

The machine is never named in git. `.local/camera-reel/remote.env` (ignored) or the environment holds:

| Name | What | Default |
|---|---|---|
| `REEL_SSH` | the ssh command that reaches the machine | required |
| `REEL_DIR` | its folder for the reel: a clone of this repository at `src/`, runs under `runs/` | `camera-reel` |
| `REEL_ENV` | a file there sourced first, putting Node 22, cargo and caddy on `PATH` | `$REEL_DIR/env.sh` |
| `REEL_CPUS` | a `taskset` list the build, worlds and browsers are pinned to (keep off cores others measure on) | not pinned |
| `REEL_JOBS` | worlds at once | 3 |
| `REEL_SKIP` | more names left on the machine when streaming back, such as `aligned` (about 50 MB a take; `sheet.mjs` needs them) | none |

One run at a time per `REEL_DIR`: a second run checks out its own commit in the same clone and uses the same ports.
Give a second lane its own `REEL_DIR` (and `--port`), or wait.

Once per machine: clone the repository into `$REEL_DIR/src`, write `env.sh`, have caddy on its `PATH`, and install
Playwright's Chromium for the user. Headless Chromium uses the machine's GPU through EGL with the flags `take.mjs`
already passes (no display needed); every scene's log line and `takes[].gl` name the renderer, so a fall back to
software shows. Old runs are not cleared: delete `$REEL_DIR/runs/<name>` when its frames are no longer needed (a
30–40 s take at 60 frames a second is about 300 MB of frames).
