# Worlds and the launcher

Every world runs on the new engine (`v2/`): one `worldd` process per world, kept by the supervisor, with its own log,
clock and folder; the Soul gateway (`gatewayd`) and the directory (`directoryd`) serve its agents and its accounts.
The engine's own pages say how a world works:

| What | Page |
|---|---|
| What a world holds, and how things relate | [world model](../../v2/docs/world-model.md) |
| World time: one line that never stops, a tick rate that can change | [time](../../v2/docs/time.md) |
| The log, what is durable, one writer per world | [durability](../../v2/docs/durability.md) |
| What viewers and the history player receive | [views](../../v2/docs/views.md) |
| A quiet world leaving the machine and catching up exactly | [sleep and wake](../../v2/docs/runbook/sleep-and-wake.md) |
| A world restarting, archived, moved | [restarting](../../v2/docs/runbook/world-restarting.md), [archive](../../v2/docs/runbook/world-archive.md), [move](../../v2/docs/runbook/move-a-world.md) |

Its creator's path is in [God Mode](godmode.md). A local world: [development](../development.md).

## Visitor controls

The world navbar groups controls on the left; the account/sign-in control stays on the right. Explore (magnifier,
⌘K / Ctrl+K) and owner-only God Mode (bolt, ⌘G / Ctrl+G) retain their shortcuts and accessible names. Narrow screens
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

`launcher.mjs` serves the page (`apps/web`) and the home page at the root of `https://soul.game`, and binds each
world's page to the new engine (`cutover.mjs`; `v2-switch.mjs` writes the binding). The front door
(`v2/tools/ops/proxy/soul-game.caddy`) sends a world's agents, pairing and stream to the engine and everything else
under `/w/<slug>/` to the launcher.

- **Homepage and list.** `GET <base>/` serves the web app's world list; `<base>/__sim/worlds.json` lists worlds and
  `<base>/__sim/templates.json` the templates. `crawl.mjs` serves `/robots.txt` and `/sitemap.xml`.
- **Creating a world.** New world, signed in: the launcher checks account limits (below), allocates a slug and records
  the world in the directory with its creator.
- **Registry.** `<data>/worlds.json` records each world (slug, owner, template, flags). Reserved slugs include `toy`,
  `mars`, `littlemartians`, `eden`, `assets`, `api`, `god` and `launcher`.
- **Thumbnails.** Each `worlds.json` row carries `thumbnail` (a URL or `null`) and `thumbnailSource` (`owner`,
  `template` or `null`). The owner, or a site owner from the Picture button on `/__sim/health`, sets the picture with a 16:9 JPEG
  ([API](api.md#world-owner-api-served-by-the-launcher)). It is checked and stripped by the launcher's upload gate
  (`tools/world-launcher/moderation/`, including the site admin's vetoes, which also stop a stored or default picture
  from being listed or served) and stored as `<data>/worlds/<slug>/thumbs/<sha>.jpg`, so it moves with the world on
  archive and restore. A world without one shows its template's default, `worlds/templates/thumbs/<template>.jpg`
  (`empty.jpg` for the empty plain), which is media pulled from the asset CDN and not kept in git. When neither
  exists, the row has no picture. Both kinds are served immutable under content-hashed URLs
  (`<base>/__sim/thumbs/<slug>/<sha>.jpg`, `<base>/__sim/thumbs/_template/<sha>.jpg`). Setting or clearing a
  thumbnail never wakes the world (`tools/world-launcher/thumbnail.mjs`). Each card on the root page shows the picture in a
  lazy-loaded 16:9 frame (`LauncherHome.tsx`).
- **Owner and operator API.** Handoff, archive and unlisting, and the loopback-only `op.mjs` commands: see
  [API](api.md#world-owner-api-served-by-the-launcher).
- **Keeper.** `keeper.mjs` holds the public port and hands over between launcher generations. Release mechanics are
  in [release](../release.md).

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
