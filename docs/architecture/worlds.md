# Worlds and the launcher

The god routes and command this page names (`/v1/god/*`, `eden-god`) are the old engine's and are retired; a world on
the new engine serves none of them. Its creator's path is in [god mode](godmode.md).

A world is one world-server process (`apps/server/src/main.ts`) with its own database, clock and log. What kind of world
it is comes from configuration:

| Setting | Effect |
|---|---|
| `WORLD_KEY` | `toy`, `mars`, `littlemartians`, `eden` select authored worlds with their own content; any other key is an entity world on the green field |
| `ENABLE_WORLD_ENGINE=1` | God mode and the entity world model (on for every non-authored key) |
| `ENGINE` | `mars` (the vendored Mars engine) or `toy` (default) |
| `WORLD_ID`, `WORLD_PATH`, `PUBLIC_URL` | Identity and public address; the world derives its base URL from `PUBLIC_URL` + `WORLD_PATH` |
| `MIND_DRIVER` | `edge` (default) or `central`; see [brain](brain.md) |
| `GENESIS_FILE` | A template the world is built from on first boot |

**A Soul left alone** (wind-down/1, `apps/server/src/edge/ledger/body-rule.ts`, #2295). A Soul's body moves only when
its agent acts, until its agent has been silent for an hour (listening, reading and acts marked `reflex: true` are not
acts). Then the world walks it out of town, a slow walk every few minutes and after half an hour a shuffle to the nearest
open ground outside the built area, each a logged `edge-body` decision on a tick that follows from the log alone. There it
lies down and sleeps, at most 50 minutes after the walk began, until its agent acts again.

## Visitor controls

The world navbar groups controls on the left; the account/sign-in control stays on the right. Explore (magnifier,
⌘K / Ctrl+K) and owner-only God mode (bolt, ⌘G / Ctrl+G) retain their shortcuts and accessible names. Narrow screens
wrap the left group without hiding controls.

Up to three available account Souls appear inline beside New Soul. Four or more become one overlapping avatar pile;
its menu contains every available owned Soul and New Soul. Selecting a Soul opens its card and follows it, and moves
it first in the account/world's browser-local selection history. Unselected Souls use the server's stable order;
opening the menu does not change history. Server ownership and current availability filter every displayed avatar.
New Soul has one controller outside the account-keyed avatar group; only its entry is rendered in the inline or
menu slot. An open prompt survives delayed account data and a change between those layouts. The controller resets
on a real provider-identity change, so a previous account’s window code cannot carry into another account.

The split camera control shows Broadcast, Free or Following a Soul (and loading/recorded state where applicable).
Its main segment switches Broadcast → Free or returns Free/Following → Broadcast in one click. The chevron offers
explicit modes and Camera controls, including the existing movement guide, reset and device fullscreen option.
Dragging, zooming and movement keys retain their existing camera behavior.
Follow is coupled until the viewer pulls the camera out (#1316, `WorldFollow.ts`). Coupled, the camera finds a clear
view of the Soul, coming in close or following it into a house, on eased glides (no cut except an explicit jump such as
a new Follow). A zoom out or a drag round decouples it: it keeps the viewer's angle and distance, carried along with the
Soul, and occlusion never pulls it back in, also around a balloon basket or other ride. Zooming in stays coupled. A
short cue says so, and Follow again (the chevron menu or the Soul's card) couples it.
`?camtrace` on a world page (#1317, `camera-trace.ts`, its own chunk, loaded only then) records what the camera did and
why: per changed frame the mode, target, the pose asked for and the pose drawn, and while following the rule that moved
it (`held`, `user`, `collision`, `opening`, `search`, `glide`, `speed-cap`) with its parameters, plus the viewer's
wheel, drag, touch and movement keys. Times are `performance.now()` ms. A small panel lists each automatic move that
overrode the viewer's input in the last 2 s (more than 0.25 m or 3° off what they asked) and downloads the trace as
JSONL. It also meters the follow camera (#2201): the milliseconds and sightline rays of each frame's `follow.resolve`,
with their median and p95 in the panel and as the download's closing `cost` record. Nothing leaves the page unless the
viewer downloads it.
Free has no wall near the map's edge: a lost-camera guard (`WorldRtsCamera.keepPivotInBounds`) keeps the eye within one
far-zoom limit (320–1,400 m) of the world's ground rectangle, far beyond the map; where the pivot sits does not matter.
On a touch screen in Free (`apps/web/src/touch/WorldTouchFree.ts`), a touch that starts in the lower-left 45 % of the
view spawns a floating stick that walks the eye; one finger elsewhere looks in place, a pinch glides toward the point
between the fingers, a two-finger vertical drag rises or lowers, and a double-tap flies there. Each gesture feeds the
existing `WorldRtsCamera` path (WASD, Q/E, right-drag, wheel, double-click), so the same guard holds. A finished touch
look always commits its new pivot, kept within that guard's rectangle. Follow and Broadcast keep OrbitControls' touch
orbit and pinch. While the stick is available, a faint dashed ring marks its home in the lower left (#1387): a drag from
the ring moves, and a drag anywhere else turns. The ring is hidden while the floating stick is up, and in Follow and
Broadcast, where no stick exists. The first-run hint uses the same words.
On a touch screen, one tap on a Soul's body or name plate follows it at once, through the same `flyToSoul` glide as the
card's Follow button; the Soul's card collapses to a bottom chip (`SoulChip.tsx`: name, status line, Card). While
following, a fast one-finger sideways flick (`touch/soul-swipe.ts`: over 60 px, under 400 ms) goes to the next (left)
or previous (right) Soul here; slower drags still orbit. The order is a ring made on a swipe only: the followed Soul,
then the others by the director's interest score, then by distance. A tap on the ground while following hands you the
camera (Free) and glides it to that point (`WorldRtsCamera.flyToGround`). In Broadcast a touch screen's chip reads
"Now showing <name>" with a Follow button. Mouse clicks keep the card-and-button flow.
Name plates show selectively (#2195, `WorldCardSight.ts`) and fade in and out. Your own Souls show whenever they are in
view and not behind scenery; from a high or far camera they show anyway, emphasised. Other Souls are quieter, much
quieter when asleep, idle or a zombie, and hide behind scenery, well behind the camera's focus, or beyond a reach that
grows with the camera's height. A hovered, selected or grouped Soul's plate always shows. A plate hangs under its body,
just outside the selection ring; a seated Soul's plate sits over its head instead, so Souls side by side on a bench keep
their own names (`WorldLabels.ts` `seatedPlate`).
A press, long-press, double-tap or drag anywhere on a world page never selects text or shows a tap highlight. The
selection, callout and highlight are off on the page, its menus, its modal dialogs and the boot arrival (#1386). Fields,
code and the copyable start prompt keep their text. The first touch of a page on a touch screen shows three glyphs
(stick, drag, pinch; `touch/hints.tsx`). They stay up for at least 4 s whatever the person does, then fade on the next
drag, second finger or tap, or by themselves at 10 s (#1388). Once they have been up for 4 s, the device remembers them
in `localStorage` (`sim.touch-hints`). `?shot`
and automation (`navigator.webdriver`) never show it. `?hints=1` overrides `navigator.webdriver` only, for recording
proof of the hint. While a world page is visible, it holds a screen wake lock (`wake-lock.ts`, #1390), so a phone
does not dim while someone watches. It lets the lock go when the page is hidden and asks again when the page is shown.
After 30 minutes with no input it also lets go, and the next input asks again. Where the API is missing or the request
is refused, it does nothing. Phones get the camera menu as a bottom sheet (Broadcast, Free, Follow for a selected Soul or Stop
following, Camera controls, Fullscreen) clear of `env(safe-area-inset-*)`. A device with `navigator.vibrate` ticks for
12 ms when Follow starts and when a fly-to arrives (`touch/haptics.ts`).

Audio opens independent Sound effects and Music switches plus a radio station selector. Stations curate the existing
score playlist: All music, Quiet & ambient, Electronic and Upbeat. Choosing a station while music is off remembers
it without starting playback. Previous and next buttons around the track's name change the piece. With music on,
the new piece plays from its start; with music off, it is only selected and plays when music is turned on (#1393). The
Music switch shows what is actually sounding: Off, Starting…, On, or **Tap to play** when the browser held the music
back. That happens when `play()` was refused or a context stayed suspended or interrupted, as on iOS after the page was
in the background. The speaker button then carries an amber dot. Any tap resumes the contexts and retries from the same
place. A held-back piece is never counted as a broken file (#1389). Preferences persist in the browser; the existing file/synthesis playback, positional
world sounds, ducking and tab audio focus remain in use. Only one Souls tab sounds at a time: the newest one seen,
focused or touched. It keeps sounding while hidden, so switching to another site or app changes nothing you hear (#2467). Muting effects silences world sounds while leaving music's
switch independent. A previously saved master mute migrates to both switches off, preserving silence. Menus support Tab, arrow keys, Escape, outside clicks and touch.

## The world launcher (`tools/world-launcher`)

`launcher.mjs` runs many worlds behind one address. In production it is served at the root of
`https://soul.game` (`--base /`); locally it listens on port 4980 and starts worlds on ports 5101–5149.

- **Homepage and list.** `GET <base>/` serves the web app's world list; `<base>/__sim/worlds.json` lists worlds and
  `<base>/__sim/templates.json` the templates.
- **Creating a world.** `POST <base>/__sim/worlds` with a signed-in session. The launcher checks account limits, allocates
  a slug and directory, starts the child with the creator as `WORLD_OWNER_ID` and the chosen template as `GENESIS_FILE`, and
  claims the world for its creator.
- **Proxying.** `<base>/w/<slug>/*` is proxied to the child (HTTP, SSE and WebSocket). A request to a sleeping world
  starts it.
- **World time never stops (#2235).** A world's clock keeps wall pace whether anyone watches or not: no slower clock
  when unwatched, and no idle freeze or idle exit by default (`--sleep-ms`, `SIM_WORLD_IDLE_EXIT_MIN`, both 0), because
  no world can yet prove that nothing but pure time would pass while it slept.
  - **Every registered world keeps living.** The launcher boots, every 15 s, one registered world with no process: never
    booted since the launcher started, put to sleep to make room, or crashed past its restarts. It goes most recent
    first, and only into free room: under `--max-running`, with the host above `--min-free-mb` and at least 768 MB left
    under the unit's MemoryHigh (`ChildPool.roomFor`); a keep-alive boot never evicts and is not a use (the least
    recently used order stays the visitors'). A world whose takeover from the previous launcher failed is passed over. A visitor's boot still evicts the
    least recently used idle world when the registry does not fit, and that world waits, owing its time, until a round
    finds room. Crashed worlds restart with backoff, and a world held by the breaker stays held.
  - **A still world leaves memory (#2299; `--unload-still 1`, off by default; `--unload-still 0` is the behaviour
    above. Without the arg the launcher takes it from `<data>/launcher-settings.json`, which a release writes with
    `unload_still`: [release](../release.md#the-release-workflow)).** Every 15 s the launcher reads each running
    world's `GET /__sim/still` (the contract in #2241) and unloads, by its ordinary clean stop, a world that is still,
    whose horizon (`untilWallMs`) is at least 10 minutes away or `null`, that no request other than a resident read or a
    passive one (an act, a god call, a page) reached for 10 minutes, with no visitor or god connection open, nothing but
    resident reads in flight, and up for at least 30 s. Before every stop the launcher reads `/__sim/still` again and
    records the horizon in `<data>/horizons.json` (a world that is not still, or does not say, such as one unloaded to
    make room, is recorded as due at once: its alarm loads it as soon as there is room, in the background rank, one a
    second, never unloading another world for it, and its `live` poll is answered as an unloaded world's (#2475)). An unloaded world is never booted by the keep-alive, and loads on an act, a
    god call, a visitor's connection or a page, and by its alarm 30 s before `moveWallMs` or `untilWallMs`, listener or
    not (#2367): the horizon holds every deadline, a personal reminder's (`edge.reminder.*`) and a plan step's among
    them, so they are met on time by the world running. Deadlines that fall together load in deadline order, each
    earlier by the queue behind it (4 loads at once at the pool's measured load time), before its deadline only into
    room (or unloading one world for it a pass), and a world so loaded is not unloaded to make room until 5 s after its
    deadline, so early loads never unload one another (#2490). The alarms are rebuilt from `horizons.json` at the launcher's start. Resident reads never
    get 503 from an unloaded world: `live` is the caller's last picture with its clock moved on by wall time; a
    long-poll (`inbox/listen`, `wait`, `events`) asking from the cursor it held when the world unloaded is held and
    answered "nothing new" at its deadline, or handed to the world if it loads meanwhile; any other cursor, or a poll
    with no picture kept, loads the world. Not yet: memory admission (#2233) and the load queue (#2304).
    **Measured (#2301, one run, 48-CPU runner, fake minds, `--worlds-mem-mb 6250`):** 100 small and 4 Eden-class worlds,
    each with an agent acting every 2 to 10 minutes for an hour. At most 27 worlds were in memory, with about 7.5 GB in the
    launcher's process tree (p50). Each world spent a median of 21 % of the hour in memory (Eden-class worlds 24 to 35 %).
    Loading added a median of 3.4 s to an act (p95 8.3 s, longest 36 s). The run used 2 processor cores at the median
    and 6 at most. 33 of 1,006 acts were refused with `world.capacity`: the memory was full and no world was quiet
    enough to unload. 28 minutes after the agents fell silent, every world was out of memory, and the launcher alone held
    117 MB. Three worlds jumped and unloaded reached the same state hash as a twin ticked straight through from genesis.
    In the same run, 18 of the 22 reminders that were set were still undelivered 8 minutes after they fell due while
    their worlds were unloaded. A world's alarm load was not seen.
  - **A still world's clock is jumped, not stepped (#2298; `SIM_SKIP=0` ticks every world as before).** One function
    moves a world's time, live and after any gap: `WorldHost.advanceStep(target)`. When `stillUntil()` says still, the
    engine skips (`skipToV1`) to the tick before the earlier of the horizon and the target, and the ordinary tick runs the
    landing tick, listeners, log and all; otherwise one ordinary tick runs. Deadlines are asked again after every jump.
    Live, a still world only counts the ticks it owes on each frame. Once it has jumped and nobody watches, it sleeps
    (#2384): its frame timer stops and one timer is set for the wall time of its horizon, where it lands exactly. A
    request (`settle`), a viewer's connection or any queued input wakes it first, and it owes the wall time it slept as
    ticks. While it sleeps the load monitor counts it as owing nothing and keeps its tick age fresh, so healthz, live.json
    and the launcher do not read it as stalled; the real-time keeper reads the wall's tick (`wallTick`). Before its first
    jump it jumps every 1.5 s (`jumpCap`, 30 ticks), and every half second on a broadcast boundary while a viewer is
    connected (so batches and the sky go out as before); inputs drain at the landing tick. A landing sends the batch, heartbeat and
    kernel view the ticks it covered would have, and the load monitor counts it as due that many intervals on. At a landing with nothing logged since, the durable clock frontier and the periodic snapshot are not written
    again, and the wall anchor is not re-saved while still (the last pair still gives the ticks owed); all are written as
    the stillness ends or the world stops. A periodic snapshot a landing owes is captured on the next turn, at the same
    tick, never skipped (#2406): the landing's own turn stays short. `GET /__sim/still` also reports `ticksComputed`, `ticksJumped`, `jumps` and
    `lastHorizon`. A Soul whose needs still add up every tick (before need-anchor/1, #2296) keeps its world ticking.
  - **A silent world's timers do nothing (#2303).** A world is silent while it has been still since its last jump and no
    viewer is connected (`WorldHost.silent()`). Then the wall timers around it return at once: the plan runner, the
    reminders pump and the comms sweep until the world reaches the deadline they reported in the horizon (so it lands
    there and they run), the real-time keeper until its daylight-saving deadline falls, and brain maintenance, pairing
    expiry, auto-portraits, the take archive and the hub's sweeps and viewer stats altogether. The watchdog writes
    `live.json` every 10 s instead of every 2 s (the launcher calls it stale after 30 s; a main thread stuck for over
    5 s is reported at the full pace). The take recorder keeps the first chunk of a still stretch (the still poses, for
    a replay) and writes no other until the world moves or is watched. The hourly backup is skipped when nothing has
    written to the database since the last one (`total_changes()`, or, before this process's first backup, the newest
    backup file is newer than the database and its log); retention is unchanged.
  - **Gaps are caught up exactly.** Some gaps no world can avoid: restart, deploy, eviction, crash. Across
    them, the world advances every tick it missed (jumping where it is still, above), from the wall anchor in
    `<DATA_DIR>/clock-wall.json` (`apps/server/src/clock-catchup.ts`). The engine, needs and day reach the state a world
    ticked through the gap would have reached. Listener state kept in memory or on the wall clock does not yet: the edge
    ambient-life idle clock and the body rule's timers (#2236).
  - **A world says whether it is still, and until when (#2297).** `GET /__sim/still` on the world's own port, from
    loopback and never forwarded (the launcher only), answers the #2241 contract `{ still, tick, wallMs, untilTick,
    untilWallMs, moveTick, moveWallMs }` from `WorldHost.stillUntil()`. Still means the engine is still (held activities
    only, #2294), nothing is queued or being written, no catch-up runs and no part of the world is busy. `untilTick` is the
    earliest deadline any part reports from stored state (`HostListener.stillness`): held ends and programme waits, a held
    gaze, the body rule's next wind-down step, the day turn and moments, light changes, garden drying, invitations,
    follows and placed items, standing agreements, calendar items and presentations, conversation timeouts, the steward's
    digest slot, reminders, plan steps and the zone's next daylight-saving change (wall times at the admin's rate).
    `moveTick` is the earliest at which the world itself moves a body (a held end or the body rule). The still check (`SIM_STILL_CHECK=1`, off in production; `still-until.test.ts`) asserts on every tick inside a
    claimed horizon that the log did not grow, the world RNG did not draw and the engine state hash changed only in its
    clock fields.
  - **A catching-up world still answers.** Its port opens during the catch-up. Reads are answered at once, with the
    ticks still owed: header `x-sim-catching-up`, and `catchingUp.ticksOwed` in `/healthz`. Writes wait in arrival order
    and are dispatched one at a time after the catch-up, each once the one before it is answered (at most 2 s each). A
    write whose client gave up while it waited is dropped, and a stop during the catch-up answers the writes still
    waiting 503.
- **Real time (#1649; on by default, `SIM_REAL_TIME=0`, `false` or `off` turns it off as the rollback switch).** A god world's clock is the real time in the world's
  own time zone (`time.timeZone`, an IANA name): one world hour is one real hour, and the date and time of day are the
  local wall time there. The engine never reads a wall clock: the server logs the day clock as a `dayConfig` rules event
  whose origin makes the engine read local time (`apps/server/src/god/real-clock.ts`), and logs a new one only at boot,
  on a zone change, or when a watched world has drifted a minute from the wall. A world without a zone is given one at
  its first real-time boot, recorded as one engine edit: `mars-college-2026` and `mars-college-2027` America/Los_Angeles,
  `rna-studio` Europe/Lisbon, every other world America/New_York. The same edit sets `time.clock: 'real'`.
  Everything that reads the world day follows the one clock: the engine's `env.datetime` (perception, light labels,
  schedules and the calendar, mandates, the ledger's clock), needs (a real day long), weather durations (real minutes)
  and the viewer's sun, which on real time is an equator sun on the local clock (daylight about 06:00 to 18:00, all
  year; `apps/web/src/sun-site.ts`). Authored worlds without a god (eden, mars, littlemartians run by `main.ts`) keep
  the local time of their migration zone through the same keeper. Old-world forks served by `tools/core` are out of scope.
  A re-alignment only moves the clock's origin (`realign`), so the day's state (last day turn, event, quiet) is kept.
  When daylight saving ends, the local clock, and so the world's, goes back an hour once.
- **Time setter on real time.** `POST /v1/god/env` on a production world (the deploy's marker `SIM_STAGE`: the keeper
  takes it from its unit, `sim-worlds@<stage>`, or its stage link's name, and the launcher passes it to every world;
  `production` and `legacy` are production. It fails closed: with no stage known, as under an older keeper that
  `activate.sh --reload` keeps running, the launcher marks a world without dev auth `production`, and a world with no
  `SIM_STAGE` is production unless `DEV_AUTH=1` or its `PUBLIC_URL` is local or unset) refuses `timeOfDay`
  (`time.real-clock`: preview another hour in the viewer or with `look --hour`) and a speed (`timeScale` > 0,
  `time.accelerated-production`); pausing (`timeScale: 0`) and resuming (`realTime: true`) stay allowed. On a dev world
  a set hour or speed puts the world on the dev-only accelerated clock (`time.clock: 'accelerated'`, as playtests need);
  `realTime: true` puts it back. `POST /v1/god/act` holds the same rule for a `world` op's time (`clock: 'accelerated'`,
  `set` or `dayTicks` on a production world: `time.accelerated-production`). With the flag off again, a migrated world's
  `time.clock` is cleared at boot so nothing reads a clock it does not run.
- **The cut-over: existing data (#1649 part 4).** A world that ran on the accelerated clock (one world day per real
  hour) is hundreds of world days in; on real time its day and date are the local ones, so the day number goes back once,
  when its clock first comes onto real time (`apps/server/src/god/clock-cutover.ts`, run by the clock keeper after that
  clock event applies). The mapping: history (timeline rows, receipts, journals, the ledger's recorded `worldDay`) keeps
  the clock reading it was recorded with; pending world-clock reminders keep their time of day and their distance in
  world days (due tomorrow at 18:00 stays due tomorrow at 18:00, local); age-counting day stamps (poster records' `day`,
  a fading chalk drawing's `state.day`) move back with the day number, so each keeps its age (never below day 0), as one
  recorded engine edit; calendar items are scheduled by tick, so an upcoming one starts at the same real moment;
  real-clock and delivered reminders are untouched; nothing is deleted. The clock event names the cut-over
  (`dayConfig.cutOver`, carried on by later clock events), and each part records that it ran (the reminder rows with a
  marker row in one transaction, `edge_clock_cutover_v1`; the stamps as an engine edit whose note names the cut-over
  tick), so a mapping that failed or was cut short by a restart is finished at the next boot, and never runs twice. A
  world paused on the accelerated clock keeps that day count (and its needs keep the accelerated day) until it runs
  again, and the cut-over happens then. A dev world switched back to the accelerated clock is not mapped back.
  Schedules a Soul's own agent keeps on its side (world minutes in its own files) are not the server's to map.
  Rollback (`SIM_REAL_TIME=0` and a restart): a god world goes back to the accelerated clock at boot, with the date and
  time of day continuous, but mapped reminders and stamps keep their new values. An authored world without a god
  (`main.ts` with no world engine) that already has the real-time day clock keeps it: `LivingWorld.install` leaves an
  existing clock alone and no keeper re-aligns it, so it runs real-length days from its last origin. Launcher worlds all
  run with the world engine and a god, so this exception is for authored worlds served by `main.ts` directly.
  Reminders made after the cut-over are already in the new count and are left alone (by their creation tick); a poster
  or chalk drawing made between the cut-over and a retried stamp move is moved too and may read as old. A dev world
  switched to the accelerated clock before a failed mapping was retried drops that cut-over.
- **Choosing and changing the zone (#1649 part 3).** The New world dialog has a time zone field, prefilled with the
  creator's browser zone; the launcher refuses an invalid one (`time.zone-invalid`), keeps it on the registry row and
  passes it to the world as `WORLD_TIME_ZONE`, which the first real-time boot records as `time.timeZone` (before the slug
  defaults). The owner changes it with `POST /v1/god/env {timeZone}`: one `world` op, in the ledger and undoable; an
  invalid zone is `time.zone-invalid`, a co-builder token `cobuilder.scope` (or `cobuilder.disabled`), a helper token
  `helper.scope`. The clock re-aligns to the new local time at once. `GET /v1/god/status` reports the zone, so the
  launcher's list (`worlds.json` `timeZone`) follows an owner's change, and the viewer's time panel names it. When the
  shown clock jumps 20 world minutes or more while live, the viewer eases the sky and lights to the new time over about
  4 s (`apps/web/src/clock-ease.ts`); scrubbing history, reduced motion and `?shot` pages cut instead.
- **Registry.** `<data>/worlds.json` records each world (slug, owner, template, flags). Reserved slugs include `toy`,
  `mars`, `littlemartians`, `eden`, `assets`, `api`, `god` and `launcher`.
- **Thumbnails.** Each `worlds.json` row carries `thumbnail` (a URL or `null`) and `thumbnailSource` (`owner`,
  `template` or `null`). The owner, or a site owner from the Picture button on `/__sim/health`, sets the picture with a 16:9 JPEG
  ([API](api.md#world-owner-api-served-by-the-launcher)). It is checked and stripped by the upload gate in
  `apps/server/src/moderation/` (including the site admin's vetoes, which also stop a stored or default picture from
  being listed or served) and stored as `<data>/worlds/<slug>/thumbs/<sha>.jpg`, so it moves with the world on
  archive and restore. A world without one shows its template's default, `worlds/templates/thumbs/<template>.jpg`
  (`empty.jpg` for the empty plain), which is media pulled from the asset CDN and not kept in git. When neither
  exists, the row has no picture. Both kinds are served immutable under content-hashed URLs
  (`<base>/__sim/thumbs/<slug>/<sha>.jpg`, `<base>/__sim/thumbs/_template/<sha>.jpg`). Setting or clearing a
  thumbnail never wakes the world (`tools/world-launcher/thumbnail.mjs`). Each card on the root page shows the picture in a
  lazy-loaded 16:9 frame (`LauncherHome.tsx`). The owner's agent takes one with `eden-god thumbnail` (god SKILL.md, "Thumbnail").
- **Owner and operator API.** Handoff, archive and unlisting, and the loopback-only `op.mjs` commands: see
  [API](api.md#world-owner-api-served-by-the-launcher).
- **Keeper.** `keeper.mjs` holds the public port and hands over between launcher generations one world at a time, with
  the first world as a canary and rollback on failure. Release mechanics are in [release](../release.md).

### What a child runs with

`children.mjs` builds each child's environment: `ENGINE=mars`, `ENABLE_WORLD_ENGINE=1`, `BRAIN_MODE=fake` with empty
provider keys, `SEED_NATIVES=0`, `SOUL_LIFECYCLE=1`, `EDGE_FADING=1`, Clerk sign-in
(`AUTH_PROVIDER=clerk`, `ACCOUNT_AUTH_REQUIRED=1`, `ACCOUNT_REGISTRY_PATH`), the world's identity and paths, the
served skill and CLI files, the site relay settings (`SIM_SITE_URL`, `SIM_SITE_KEY`), and the Eyes settings when the
launcher's own environment sets them (see [Souls](souls.md#eyes)).

### Account limits

The launcher counts the worlds each signed-in account owns before allocating anything (`creation-policy.mjs`):

| Flag | Default | Meaning |
|---|---|---|
| `--max-worlds-per-account` | 5 | Worlds one account may own |
| `--new-account-hours` | 24 | How long an account counts as new (from its first sign-in on this launcher) |
| `--new-account-world-limit` | 2 | Total cap while new |
| `--new-account-create-limit` | 1 | Worlds created per window while new |
| `--new-account-window-minutes` | 60 | That window |

Refusals: 409 `account-world-limit`, 429 `new-account-velocity` with `Retry-After`. A god label (`godName`) already
shown on another account's world is refused with 409 `god-name-taken`.

### The original worlds

The original `eden`, `mars` and `littlemartians` worlds run as **forks** under the launcher (`fork-world.mjs`): a copy
of that world's data served at `<base>/w/<key>` with Clerk sign-in, its own account registry, edge minds and the fake
brain. A fork's boot must never shrink its history or change its Soul rows.

## Travel between worlds

A Soul can visit another world of the same launcher site (`apps/server/src/travel/`, mounted on worlds with god mode
and the edge API). Its **home world** stays the authority on where it is.

1. The origin checks the request and marks the Soul `departing`.
2. It sends a small **passport** (name, description, owner, portable body look, recent travel log) through the
   launcher's loopback relay (`/__sim/site/relay`) to the destination's `/v1/site/arrive`.
3. The destination reuses the Soul's earlier local incarnation or creates one through the normal lifecycle, and returns
   a new Soul token for the agent.
4. The origin marks its incarnation `away` and tells the home world. On refusal or timeout nothing moves.

Each world keeps its own history; only the passport moves. A god may close a world to visitors
(`POST /v1/god/visitors {open:false}`, refusal `travel.closed`); leaving and coming home always work. The CLI's
`travel <world>` and `travel home` switch the agent's folder to the new world.

A body made from an admitted definition (an upload, or a shared authored preset such as Pip or the centaur) travels as
a reference (`{ref: body_<sha>}`), never as its home URL (#795). The destination resolves it with the same rules as
`PUT /v1/edge/body {ref}`: the owner's own or a published definition, not withdrawn, a body type that world admits.
Bytes it lacks are pulled through the site path once the arriving Soul can change bodies (sha256 verified,
re-admitted, two pulls per owner per minute). Putting the body on is bounded: at most 12 s after the Soul is ready, of
which the pull gets at most 8 s, so arrival answers well inside the launcher relay's 55 s abort. A pull that runs out of
time is refused `body.source-slow`; it may still finish in the background and cache its verified bytes for a later
`PUT {ref}`, but it never puts the body on. A refused reference never refuses the trip: the Soul's body there is
unchanged (the default look for a first visit), and its travel log names the code. Travel pulls count against a per-owner budget, separate from
the per-Soul budget of `PUT {ref}`.
