# The automatic camera as built

How the page's two automatic cameras, Follow and Broadcast, choose and film their shots. This page describes the tree;
code wins where they differ. The camera only observes: it reads the frame the page draws and moves nothing in the world
([the camera and the page](../architecture/camera-and-page.md)).

## Follow

Follow films one Soul the viewer chose. The default is the planner (`apps/web/src/camera/follow-page.ts` over
`camera/planner/`, its own lazy chunk). The planner commits to a shot defined in the subject's own frame (a bearing, a
distance, a height, a lens: `planner/shots.ts`), scores about 240 candidates a few times a second on the space map
(`camera/space-map/`, built in a worker from the stream), always holds a successor, and changes shot ahead of a
failing view rather than after it. The rig (`camera/executor.ts`) carries the camera every frame and keeps the cut
limiter. The page feeds it the Soul's place and its next second from the chunks, its partners and its ride from the
world's published facts (`camera/world-facts.ts`, `camera/rides.ts`), and the rooms' outlines (`camera/interior.ts`).

`?camera=old` keeps the old Follow (`WorldFollow.ts`: candidates on a sphere scored by `shot-score.ts`, eased by
`camera-spring.ts` and `WorldFollowMotion.ts`). It changes Follow only.

## Broadcast

Broadcast films the world with nobody's hand on the camera. It has one path (#5366): `WorldBroadcast.ts` asks
`WorldDirector.ts` what to show, then films it. The live director's tranche (#6505 to #6513) built it as it is below.

**Where it runs.** The director runs in each page, from what the page already draws and the world's public facts
(published activities, speech, rides, changes, things made or placed, arrivals). The world publishes nothing for it,
and nothing it decides goes back to the world. Each page draws its own seed from its clock, so two viewers of one
world see different cuts, and two takes of one scene differ by design.

**Stories and tiers** (`camera/broadcast-interest.ts`, `camera/broadcast-events.ts`):

| Tier | What | Where from |
|---|---|---|
| 1 | Souls together: a published activity that has started, with two or more members within `ACT_REACH` (10 m) of their middle; or a crowd forming (`CROWD_LEAST` 3 or more Souls within `CROWD_REACH` 6 m, in no activity, their number risen in the last `CROWD_RISE` 20 s) | `broadcast-interest.ts` |
| 2 | A Soul and a thing: a change it made, a thing it made or placed, an arrival, a going | `broadcast-events.ts` (#6510) |
| 4 | A thing alone, shown `THING_HOLD` 6 to 8 s, at most once every `THING_EVERY` 60 s, only while no tier 1 or 2 story is on and no Soul acts (`WorldDirector.ts`) | `broadcast-events.ts` |

No kind is named: what a story is worth comes from its members and its freshness.

**The heat.** A story's worth is its base plus its freshness, less its air time.
- Freshness: `FRESH_GAIN` (4) at its birth, falling to 0 over `FRESH_BIRTH` (10 s). The same again over `FRESH_DEVELOP` (6 s) when it develops: a member joins or leaves, or speaks after `SILENCE` (20 s) of quiet.
- Air time: −1 for every `SHOWN_STEP` (15 s) on screen in the last `SHOWN_WINDOW` (180 s), at most −`SHOWN_MOST` (4).
- Outside the stories, the director scores each Soul by what it is doing. Highest first: a conversation, a presentation, a ride, a Soul doing something, a group, company on a bench, a swimmer, a walker.
- Below `LANDMARK_SCORE` (2.5) nothing is happening, and a view is shown.
- Which candidate is cut to is a seeded weighted draw among those within `BAND` (20 %) of the best. Each is weighted down by novelty: its subject, its 20 m place and its shot type shown recently, decaying over `NOVELTY` (90 s).

**The scheduler's bounds** (`WorldDirector.ts`; `allowed` checks them before each draw):
- **Holds.** A choice holds `MIN_HOLD` (8 s; 12 s for a conversation) to `MAX_HOLD` (24 s; 36 s). A town view holds `LANDMARK_HOLD` (14 s). Nothing stays on its first framing `HOLD_LIMIT` (28 s) after the last cut.
- **Cuts.** No cut within `MIN_CUT` (6 s) of the last one: Broadcast's one cut clock, whatever made the cut.
- **Never repetitive** (#6507). The director keeps a memory of the last `MEMORY` (300 s) of shots.
  - No return to the same Souls within `RETURN` (120 s; `MINE_RETURN` 60 s for the viewer's own) unless something new happened to them.
  - No third shot running in one 20 m place (`PLACE_RUN`) unless tier 1.
  - No town view again within `MEMORY` while others exist.
  - A candidate that breaks a bound leaves the draw unless nothing else is in it (`bound-N waived`). Souls that come back open on a clearly different framing.
- **The floor** (with `?director=stories`). While a story is live, tier-1 shots have `FLOOR_LOW` to `FLOOR_HIGH` (60 to 70 %) of the air time over the last `FLOOR_WINDOW` (120 s).
- **Tier 2.** A fresh tier-2 story takes the camera once the shot on screen has run `TIER2_AFTER` (3 s), Souls together's close beat or not, and the cut clock (`MIN_CUT`) allows (#6513).
- **Rides.** A ride takes at most `RIDE_SHARE` (25 %) of any `RIDE_WINDOW` (60 s), and starts only with room for `MIN_HOLD`.
- **No views while Souls act** (#6513, the owner's pick after the side-by-side on PR 7774). While a story is live and a Soul acts, no town view and no thing alone is shown after the opening: the Souls are what Broadcast films. The bridge view of #6511 (`VIEW_EVERY`, `BRIDGE_HOLD`, `VIEW_SHARE`, `WIDE_RECENT`) is left for a story live with nobody acting.
- **Wides** (#6513). Aerials and wides take at most `WIDE_CAP` (35 %) of the last `WIDE_WINDOW` (30) shots of the rundown, from the `WIDE_LEAST`-th (4) (`camera/broadcast-wides.ts`). Over it, no town view is due, and a sequence's wide step is taken at its medium (a move round the story as a pan).
- **The busiest group** (#6513). A story's heat gains `BUSY_LEAN` (0.35) per member past the first.
- **The quiet world.** With no live story for `QUIET_AFTER` (20 s), views hold while they have had under `QUIET_SHARE` (60 %) of the last `QUIET_WINDOW` (120 s), up to `QUIET_RUN` (40 s) at a time. Walkers take turns in between (`CAST_HOLD` 18 s).

**The bias toward the viewer's own Souls** (#6508). It is a lean inside the draw, never a lock.
- A candidate with one of the viewer's Souls weighs 1 + `MINE_LEAN` × (1 − their share of the Souls present).
- Each of their Souls is checked in on `MINE_FIRST` (20 s) after it first appears, then every `MINE_EVERY` (180 s), for 8 to 12 s.
- There is no check-in when the viewer owns more than half the Souls present.
- All of it stops while their Souls have had `MINE_CAP` (35 %) of the last `MINE_WINDOW` (180 s).
- A page with no Souls of its viewer runs exactly as the plain programme.

**Shots.**

| Choice | Filmed by | Where |
|---|---|---|
| A Soul, or Souls | the planner, through Broadcast's own `NewFollow` | `camera/broadcast-page.ts` (`BroadcastStage`) |
| A move round a story | the group tracker: an orbit, dolly, crane or push (#6577) | `broadcast-tracking.ts` |
| A Soul on a ride carrier | the ride shot: side-on, under the envelope, drifting round the basket | `WorldBroadcast.ts` `riderShot` |
| A view, or nobody here | the tour | `WorldTour.ts`, `WorldBroadcast.ts` `tourShot`, views from `camera/broadcast-views.ts` |

**The sequences** (`camera/broadcast-sequences.ts`, the default since #7010). Every beat names a scale (W the whole group or place, M Souls at 25 to 60 % of the frame's height, C head and shoulders) and a movement (still, pan, push-in, pull-out, or a move round the story).

Souls together (a scene: a group that has stood `age` 3 s), the two shot tables' first:

| Step | Scale | Move | On | Seconds |
|---|---|---|---|---|
| establish | W | pull-out (a move round the story for 3 or more Souls, or two more than 3 m apart, once a visit) | the group | 6 to 10 |
| medium | M | pan | the group | 8 to 14 |
| close | C | push-in, held to the end of a spoken line (at most 30 s) | whoever speaks or acts now | 6 to 10 |
| cutaway | C | still | a listener, else an onlooker within 10 m | 4 to 6 |
| angle | M | still, from a clearly different side | the same Soul | 8 to 14 |

After the last step the sequence goes on from the close. When the story ends while it is filmed, a closing pull-out wide (W, 6 to 10 s) follows, and the choice is spent.

One Soul (the event sequence):

| Step | Scale | Move | On | Seconds |
|---|---|---|---|---|
| soul | M | still (the planner travels with a walker) | the Soul | 8 to 14 |
| act | C | push-in, only on an act, 2 s or more into a beat | the Soul | 6 to 10 |
| thing | W | pull-out, from a fresh angle | the Soul with the thing it uses | 8 to 14 |
| place | W | still, from a fresh angle (a tier-2 story only, once) | the place the change lit or opened | 5 to 8 |

Rules that hold across both tables:
- A step whose facts do not hold (no one to film, Souls just left, a third shot at one scale in a row) is skipped, never waited for.
- Lengths are drawn from the seed within each range.
- No framing is held past `hold` (25 s).
- A group of three or more is filmed whole at least every `whole` (40 s).
- Souls that left the screen are not filmed again within `again` (120 s). A choice with nothing new left is spent, except Souls together, who go on from a fresh angle while their story lasts.
- `?shots=timetable` films with the older timetable (`camera/broadcast-programme.ts` `PROGRAMME`): the scene, one member closer, the scene again, the next member.

**Trajectories** (#6512, `TRAJECTORY` in `broadcast-programme.ts`).
- A walker with room beside its next `stretch` (12 m), at `distance` (5 m) off, as the view rose shows, gets a travelling shot: a track, lead or trail, never the move of the shot before. A walker with no room gets a lead.
- A still subject on a medium beat of `medium` (10 s) or more, or after two still shots, gets an arc.
- There are never more than two still shots in a row, and no move type twice in a row.
- On top of the planner's pose, `camera/broadcast-moves.ts` adds the beat's pan, pull-out or push-in, which never move the eye.

**Where views come from** (`camera/broadcast-views.ts`, #6511). One list from three sources:
- The world's named places and landmarks: Eden's town views, a god world's own, its `hints.views`.
- An aerial over each cluster of Souls: 3 or more on a 30 m grid, from the side with the lowest skyline and the deepest background, never into the sun. Its id is `area:<cell>`, so the memory tells areas apart.
- The world itself: an orbit over what is built where a world has no named place, and a view of each of its largest built places. So every world has at least one view.

At night only views with a Soul within `VIEW_NEAR` (30 m) are drawn, when any has one, lit things first.

**When nothing films a choice.**
- Until the planner's chunk has loaded, or on a frame it answers nothing, Broadcast holds the view already on screen; with none, the opening town view.
- A choice nothing has filmed for `STAGE_WAIT` (3 s) is rejected and the next is drawn. A choice the planner is stuck on for 5 s is rejected the same way.
- The planner's chunk is tried twice (again after 5 s). A second failure is logged once (`stage-failed` in `window.__soulsBroadcastLog`, and a console warning), and Broadcast goes on with views and rides.

**What it records.**
- `window.__soulsRundown` (#6505): one record per framing, with its tier, why, Souls, scale, move, beat and whether a Soul of the viewer's was in it. The camera reel's yardstick reads it (`tools/camera-reel/score.mjs`; the numbers and their targets are in `tools/camera-reel/README.md`).
- `window.__soulsBroadcastCuts`: each change of choice and beat (the brain panels read it).
- `window.__soulsBroadcastCost`: the camera's milliseconds per frame.

## Flags left

| Flag | What it does |
|---|---|
| `?camera=old` | the old Follow. Broadcast is the same with or without it. |
| `?shots=timetable` | Broadcast covers a choice by the older timetable (`PROGRAMME`) instead of the sequences. |
| `?director=stories` | Broadcast offers Souls together first and keeps them at 60 to 70 % of the air time; while nobody else is busy and no view is due, it turns to another Soul (#6506, #7069; off by default). |
| `?camera-log=1` | the camera log (`camera/log.ts`) the camera reel reads; keeps a five-minute take of costs. |
| `?track=<file>` | a planned camera track (#1963) in place of either camera. |

`?broadcast=old` is gone (#5366): the address still opens, on the one Broadcast.
