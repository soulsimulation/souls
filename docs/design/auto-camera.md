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
`WorldDirector.ts` what to show, then films it.

**Subjects.** A choice is one of: a Soul or several Souls (`subjects`), or a town view (`landmark`). Souls are
candidates by what they are doing: a conversation, a presentation, a ride, an activity, a group, a walker.

**The director's choice** (`WorldDirector.ts`, four times a second, no rays). Interest, highest first: a
conversation, a presentation, a ride, a Soul doing something, a group, company on a bench, a swimmer, a walker; with
nothing above walking, a town view. With `?director=stories`, Souls together come first (the stories of
`camera/broadcast-interest.ts`, read from published activities and crowds forming). Which candidate is cut to is a seeded weighted draw among those within 20 % of the best,
weighted down by novelty (subject, 20 m place and shot type shown in the last 90 s). A choice holds `MIN_HOLD` (8 s;
12 s for a conversation) to `MAX_HOLD` (24 s; 36 s). Bounds against repetition (#6507): no return to the same Souls
within `RETURN` (120 s) unless something new happened to them, no third shot running in one place, no town view again
within `MEMORY` (300 s) while others exist. Each page draws its own seed: two viewers of one world see different cuts.
A page leans toward the viewer's own Souls (#6508): a lean inside the draw, never a lock.

**Shots.**

| Choice | Filmed by | Where |
|---|---|---|
| A Soul, or Souls | the planner, through Broadcast's own `NewFollow` | `camera/broadcast-page.ts` (`BroadcastStage`) |
| A Soul on a ride carrier | the ride shot: side-on, under the envelope, drifting round the basket | `WorldBroadcast.ts` `riderShot` |
| A town view, or nobody here | the tour: authored views of Eden, or a god world's own landmarks | `WorldTour.ts`, `WorldBroadcast.ts` `tourShot` |

**The programme** (`camera/broadcast-programme.ts`): the beats within one choice. One Soul is a Soul beat. Souls that
have stood together as a group for 3 s are a scene: the scene (on its high wide unless shown in the last 120 s), one
member closer, the scene again, the next member. Beats run a seeded 10 to 14 s (scene) or 8 to 12 s (member). One cut
rule for everything: no change of lead within 6 s of the last cut on screen, whatever made it (`MIN_CUT`, Broadcast's
one cut clock); no framing held past 25 s; a group of three or more is filmed whole at least every 40 s. On top of the
planner's pose, `camera/broadcast-moves.ts` adds a pan, a pull-out or a push-in, which never move the eye.

**When nothing films a choice.** Until the planner's chunk has loaded, or on a frame it answers nothing, Broadcast
holds the view already on screen; with none, the opening town view. A choice nothing has filmed for `STAGE_WAIT`
(3 s) is rejected and the next is drawn; a choice the planner is stuck on for 5 s is rejected the same way. The
planner's chunk is tried twice (again after 5 s); a second failure is logged once (`stage-failed` in
`window.__soulsBroadcastLog`, and a console warning), and Broadcast goes on with views and rides.

**What it records.** `window.__soulsRundown` (#6505): one record per framing, with its scale and move, for the camera
reel's yardstick (`tools/camera-reel/score.mjs`). `window.__soulsBroadcastCuts`: each change of choice and beat (the
brain panels read it). `window.__soulsBroadcastCost`: the camera's milliseconds per frame.

## Flags left

| Flag | What it does |
|---|---|
| `?camera=old` | the old Follow. Broadcast is the same with or without it. |
| `?director=stories` | Broadcast offers Souls together first and keeps them at 60 to 70 % of the air time; while nobody else is busy and no view is due, it turns to another Soul (#6506, #7069; off by default). |
| `?camera-log=1` | the camera log (`camera/log.ts`) the camera reel reads; keeps a five-minute take of costs. |
| `?track=<file>` | a planned camera track (#1963) in place of either camera. |

`?broadcast=old` is gone (#5366): the address still opens, on the one Broadcast.
