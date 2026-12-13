# Movement: `walk_to`

Code: `engine/locomotion/walk.ts`, `engine/locomotion/spline.ts`, `engine/spatial/path.ts`, `engine/runtime/waits.ts`,
`engine/take/metrics.ts`. Tests: `engine/test/movement.test.ts`, `navigation.test.ts`, `review.test.ts`.

## Route and spline

The planner string-pulls a corridor polyline on the level grids (`spatial/path.ts`). On entering a leg, `walk_to` turns
it into straight runs joined by circular fillets (`smoothPolyline`):

- Per interior vertex, radii `RADII` = 1.2, 0.9, 0.6, 0.45, 0.3, 0.2 m are tried largest first, with the vertex pushed
  outward by 0–0.3 m. A fillet must fit its legs and keep grid clearance ≥ min(r + 0.06 m, the raw corridor's own
  clearance), sampled every 2 cm. If nothing fits the vertex stays sharp.
- Every vertex carries a speed cap: on a fillet `min(speed, √(1.5·R), 0.8·turnRate·R)`; a sharp vertex 0.35 m/s, or a
  stop and turn in place above 2.5 rad. The follower brakes at 1.2 m/s² for every cap ahead.
- A route planned around people (`routeAround`) is smoothed on the same people-overlaid grids, so a fillet never cuts
  into someone it avoids.

**Heading.** The walker aims at the path point 0.3 m ahead and turns at most 0.2 rad per tick, always the shorter way.
Heading error caps speed: full up to 20°, falling to 0 at `TURN_IN_PLACE` (2.1 rad, 120°). It turns in place only past
120° and walks off while finishing the turn. A new corridor caps speed by its heading error at once, so nobody slides
sideways at walking speed.

## Reacting to blockers

**Anticipation**, every tick, over the next `LOOK_TIME` = 1.5 s of corridor (sampled every 0.1 m at the offset the
walker will actually have): standing people, momentarily blocked walkers (next 0.1 m only), carried loads, and geometry
when the corridor predates the current navigation epoch. The walker brakes to stop `STOP_GAP` = 2 cm short of the first
hit, so the hard separation layer rarely fires.

| State | Activity | Status |
| --- | --- | --- |
| walking (speed ≥ `WALK_MIN` 0.08 m/s) | `walk` | running |
| turning in place | `idle` | running `turn` |
| emergency stop, stopped short, holding | `wait` | blocked: `traffic.person` / `traffic.load` / `walk.obstacle` naming it |
| give way / yield | `wait` | blocked: `traffic.person`, `traffic.yield`, `traffic.stepped-aside` |
| decision after `DECIDE_TICKS` (10 ticks) with no blocker movement | — | `routeAround` standing people and loads |

- A **standing** blocker is routed around within `DECIDE_TICKS`. A **walking** blocker is waited for, followed or given
  way to; the walker routes round it only after `STUCK_TICKS` (4 s).
- One blocked stretch has one decision clock; it ends only when the walker is under way again (faster than 0.15 m/s or
  0.2 m further along).
- Failed people-replans back off 1, 2, 4, 8, 16 s, at most `MAX_PEOPLE_REPLANS` = 6 attempts.
- **Squeeze.** `routeAround` names the people behind a failure (crowding start or goal, walling in the search, blocking a
  stair approach). The walker then re-plans with those people as smaller octagons (`SQUEEZE_HALF` 0.22 m), still outside
  the 0.54 m separation. A structural failure names nobody and is not retried.
- A crowded start may snap up to 1 m to the nearest standable spot. Idle people in the way are asked to make way
  (`makeWay`). A `walk.obstacle` block forces a construction replan next tick.
- A walk that is blocked, or settling onto its goal, counts as a standing obstacle for others.
- **Sidesteps** round standing people choose the lateral offset (±0.8 m) with the most room and latch it until the person
  is behind; the side never flips while the latched person is alongside.
- **Walker–walker encounters** (follow, head-on, crossing, pass with room) are measured against the smoothed path over the
  next `LOOK` = 2.5 m and the other walker's ~1 s path chord.
- Within 1.5 m of a driven vehicle a walker slows to 0.5 m/s (never stops; the vehicle stops for people).
- A mutual single-file wait is released once both sides have waited `RELEASE_AFTER` (3 s).
- **wait-bound/1** (#1952, a logged runtime policy adopted at boot): off a stair flight, a programme step's walk whose body
  has not left a 0.5 m disc or changed level for 1,200 ticks (a minute) ends `route.blocked`, naming the last wait and whom
  it was for. Named waits (`traffic.yield` included) do not pause it, and a walk re-issued for the same step after a step-back keeps its clock;
  a walk retried after a timeout (a spread or shared-water re-choice) starts its own (#2032).
- **wait-bound/2** (#1288, adopted at boot after wait-bound/1): the same bound for a step that swims or travels through
  water (`swim_to`, `ground_travel`, `swim_in`), so a swim held behind a body treading in its way (`swim.occupied`) ends
  `route.blocked` through the swim's own cancel, leaving the swimmer treading or standing where it is.
- **wait-bound/3** (#2155, adopted at boot last): the same bound for the approach walk a `take_item` or `put_item` runs as
  its child. The item's own record reads `running` while it walks, so wait-bound/1 never read that walk; a held approach
  (waiting, not named a deadlock) kept its receipt `started`. Now the bound stops only the approach walk, and the item step
  fails `route.blocked` with the walk's reason ("wait-bound/3: the walk made no headway for a minute: ...").
- **cede-passage/1** (#2426, adopted at boot after wait-bound/3): a walker at the end of its walk leg does not take up a single-file
  passage it does not hold while the body standing there is yielding to it (W38's own test). Before it, two walkers whose
  legs ended in one passage, each waiting for such a body, took turns holding it: one let it go for the body to make way,
  and the other took it the same tick, so the bodies always found it held and never moved (a shared bay's joist crew
  stalled at 22 of 32 for good). A walker whose spot is held by a body yielding to anyone else enters as before.
- **cycle-recover/1** (#2596, adopted at boot after cede-passage/1): a two-body wait cycle asks the deadlock recovery for its
  attempt after 3 s unchanged instead of 10 s, and when routing round the other does not break it, one of the pair steps
  aside and walks on once the other has passed (see "Persistent waits and bounded recovery").

## Speed limits and invariants

A `walk_to` body moves at most `min(speed, WALK_SPEED_CAP) × DT` per tick (`WALK_SPEED_CAP` = 1.4 m/s). Forward
progress, sidestep offset and any pull back into line share that budget: if the full step does not fit, the walker
takes the largest fitting fraction and slows; if an offset must narrow ahead, it pulls in first.

End-of-tick invariants (`runtime/invariants.ts`):

- `motion.teleport`: a person on foot moves ≤ `MAX_HUMAN_STEP_PER_TICK` = 0.15 m per tick. Riders and carried components
  use `MAX_STEP_PER_TICK` = 0.6 m.
- `motion.overspeed`: published `human.speed` ≤ its activity's cap in `SPEED_CAPS` + 5 % (walk 1.4, climb 0.45, idle /
  wait / climb-wait 0.08 m/s, plus jog, run and cycle). An activity that publishes a speed without a cap is a violation.

## Renderer contract

- `human.speed`: horizontal ground speed over the last tick, published while `walk_to` owns the person and cleared when
  the walk ends.
- `human.activity === 'walk'` only while speed ≥ 0.08 m/s; a blocked walker is `wait` at speed 0; turning in place is
  `idle`.
- Play the Walk clip iff speed ≥ 0.08 m/s (in a take, derive it from consecutive track samples).
- `walkStallsOfTake(take)` / `walkStallMeter(rt)` (`take/metrics.ts`) count person-ticks labelled `walk` below
  0.05 m/s; the movement tests assert zero on the pinned runs.

## Persistent waits and bounded recovery

`runtime/waits.ts` builds a dependency graph by mover: carry walkers stay separate nodes, moving carries alias their crew
to the load, rides alias the rider to the vehicle. A cycle with unchanged dependencies and poses for `DEADLOCK_TICKS`
(200 ticks, 10 s) reports `deadlock.cycle`; a persistent acyclic wait reports `deadlock.stalled`. Each episode may request
one extra validated planner attempt within existing budgets; unsupported phases report
`deadlock.recovery-unavailable`. Under `cycle-recover/1` (#2596, a logged runtime policy adopted at boot after
`cede-passage/1`; history before it replays without it), a cycle that has stood unchanged for `CYCLE_RECOVER_TICKS` (60
ticks, 3 s) rarely clears by itself (in the 12-variant fire-ring jam, one did, at 70 ticks), so its members request that
attempt then; the report still waits for `DEADLOCK_TICKS`. Every action's recovery hook (walks, carries, rides) and the
`SequenceRunner`'s exhausted-wait timer move with it for cycles. For a walker in a
two-body cycle (one waits at its walk's end for the other to leave its spot, the other for it to get out of the way, or
two face to face) that routing round the other does not break, one of the pair steps aside to the nearest free spot clear
of the other's way, as an entity world's face-off does, and walks on once the other has passed (`deadlock.stepped-aside`):
the one at the end of its walk first, since it comes back to the same spot. The detector never forces a release.
`SequenceRunner` returns `blocked` early only when every live action certifies its movers exhausted and no future cue or
timeout could change that; it does not settle the blocked actions, and `execute` refuses to commit the unsettled result.

## Stall releases upstairs

The old server's edge stall guard (`edge/ledger/stall-guard.ts`, deleted with it, #2839) released a body whose hold stopped making progress
(engine `stallReleaseV1`, folded from the logged `edge-stop`). Upstairs, body-step-guard/1 stands it on the nearest clear
spot of its own floor within 2 m. With nothing clear there it used to stand the body where it was, which for a walk stuck
cancelling mid-flight is off any floor (#447: the next tick faulted `collision.human-static`). Under
`stallReleaseSupportV1` (stall-release-support/1, prospective, hashed; every world adopts it at boot) it then goes to the
nearer clear landing of the flight its walk is on, on that landing's level; with neither, nothing is released: the body
stays in its native hold and the guard tells the owner once (`stall.no-floor-spot`). This is a logged set-down of at most
a flight's length, the stall guard's sanctioned release, never a respawn. Histories before the policy replay as before.

## Live stair-link changes

Routes copy planned link geometry, and every link step re-checks the current scene link. A closed, missing or changed
link returns `route.link-unusable`: before entry the action fails; between levels it stays blocked at its pose with
ownership retained, and resumes once the link is restored. A missing landing blocks as `route.landing-unavailable`.

## Occupied landings

A climber waits on the flight (`climb-wait`, blocked `traffic.person` naming the body) instead of stepping into anyone
it would come within 2r − 0.02 m of and closer to (`stairBlocker`). Walk avoidance and the `collision.human-human`
invariant compare bodies on the same level only, so a walker on the destination floor does not see a climber still on
the flight. Under the runtime policy `stair-landing-clearance/1` (`stairLandingClearanceV1`, #509), the final step of a
climb, or of a cancelled climb, also refuses a landing that a body on the destination level occupies: within 1.0 m in
height and closer than the two radii less 0.02 m in plan, whatever the direction of that step. Once a second it asks
an idle body there to make way (`makeWay`, clear of the landing); a body with a task of its own is waited for. The
climber resumes when the landing clears. A body on the destination level can still stand over the top of a flight
whose last stretch runs under that floor (the commons deck's front flight): neither walk avoidance nor the invariant
sees the climber there until it changes level. Carry climbs keep the direction-only check. The policy is prospective. Edge worlds log it at startup (`operator:stair-landing-clearance`)
after the other stair-traffic rules, except the Little Martians worlds. History before that event replays the old rule.

The `2r − 0.02` ellipsoid weights height by half, so on a steep or turning flight a follower could close to about 0.99 m
under a climber waiting ahead, at about 0.2 m across. `collision.human-human` flags that pair, and hold-settle/1 then
settled the follower off the flight. Under the runtime policy `climb-spacing/1` (`climbSpacingV1`, #1530),
`stairBlocker` also refuses any climbing step that the invariant's own read would flag against a body of the same level
id: within 1.0 m in height and horizontally closer than the two radii less 0.08 m, with a 2 cm margin. The only
exception is a step that widens the horizontal gap between two bodies the invariant already flags. A step from just
outside the height band into it is refused, however the gap moves. The follower waits behind (`climb-wait`), and a way
that never clears ends its walk by the usual blocked-walk bound. Under the same policy a stopped (cancelled) climb backing
off to its landing asks an idle body standing on that landing's floor, which holds its last step, to make way, as
`stair-landing-clearance/1` does for the landing itself. So a climber with a body at the stair foot behind it can still
step off and walk again. Edge worlds log the policy at startup, last (`operator:climb-spacing`); history before that
event replays the old rule.

## Approximations

- The look-ahead predicts the sidestep offset at 0.9 m/s lateral; the hard layer catches the rest (counted in
  `outputs.pushes`).
- No time-to-collision model between walkers; head-on round a tight corner is decided by the single-file traffic rule.
- Emergency stops are abrupt (velocity to 0 in one tick; position stays continuous).
- With 0.1 m cells, a 1.08–1.5 m gap between two people cannot always be planned through, although the look-ahead and
  sidestep can walk it.
- Other movers (carry formations, frame climbs, sit transitions) publish no speed; only the 0.15 m teleport bound applies.
