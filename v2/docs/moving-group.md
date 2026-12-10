# One moving group

Engine v2 E23 (#2736). The one mechanism behind carrying together (B9, B14), pushing and wheeling (E5), walking
together (E9), driven vehicles (E12) and rides (N12): several bodies and things move as one, each keeping its place,
with one of them steering. Those six tasks build on this page and define no group of their own. Code:
`v2/crates/replica/src/group/` (types, the check, the fixtures and their tests). It rests on T2
([world-model.md](world-model.md)), T4 ([pose.md](pose.md)), T1 ([zones.md](zones.md)) and B5's joint activities.

## The group

1. **A group is a node whose frame moves, with one owner of its motion** (T4 rule 7): its own mover, or a track (a
   ride). For carrying, pushing and walking together the node is the joint activity's (B5); for a vehicle or a ride
   it is the thing itself. **A group is not a record.** It is read from what is already stored: the node, its
   children, the member links to it and its kind. Nothing about it is stored twice.
2. **A rider** is the group's child at a fixed pose: a carried or pushed load, a body in a vehicle's slot, a body on
   a ride. Its T2 parent is the group's node and its owner is the slot, so it moves with the frame and nothing writes
   it while the group moves. Things on a rider (contents of a pushed thing) are the rider's children, not members.
   A vehicle's or a ride's rider stands from its thing's slot point (field 13). An activity's node whose kind gives
   it a slot (a carry's) says where it holds each slot's rider itself (`replica::activity::F_RIDES`, field 15 of an
   activity's node: `[[slot, x, y, z], ...]`, mm in its own frame), in the change that makes it: a rider's pose is the
   node's pose, then that point, then the rider's own. The engine holds such a rider in the node's own frame, so each
   point is its origin; a reader composes from the field, and places nothing in the slot of a node that has none (one
   made before the field existed, until its members leave). An activity's node never carries field 13: the ground
   reads what stands at one of those points as fixed geometry (`sim::ground::scene::carried`), and its rider is
   carried.
3. **A walker** is linked to the group's node (B5's membership link, `souls:member`, when the group is an activity),
   keeps its own parent and its own mover, and steers toward its **place**, a point in the group's frame. The place
   is a target, never a constraint. A walker is never the group's child: its pose would be rewritten on every step
   (`walker-is-child`).
4. **Nothing has two parents** (T2 rule 2). A carried load is the activity's child and its carriers are linked; it is
   in nobody's hand slot. A rider whose parent is not the group's node, or a rider of two groups, is refused as
   `member-two-parents`.
5. **Joining is consent.** A body becomes a walker only through B5's join, and a rider only by its own boarding or
   sitting (or, for a thing, by being put there). Being near a group never makes anyone a member.

## The steerer

6. **Exactly one steerer.** A walker that steers is the **leader**: the frame follows its own walk. A rider that
   steers is the **driver**: its intents route the frame, not its body. Or the group's **track** owns the frame and
   no member steers. Two are refused as `group-two-steerers`, none as `group-no-steerer`. The steerer is a role of
   the activity, the occupant of the kind's drive slot, or the track; never a field naming another body.

## The outline

7. **The outline is what the route check sweeps** before the first step: **rigid**, a footprint in the group's frame
   (half its length and half its width, in µm) swept along the route, members included; or **loose**, the walkers'
   own bodies, who fall into single file in member order at a narrow place and open out after it.

## Leaving

8. **A Soul leaves a group whenever it chooses; a leave is always accepted.** The kind states what follows, and a
   group whose kind states nothing is refused as `group-no-leave-rule`:
   - **close up**: the rest close up and go on (walking together);
   - **stop and set down**: the group stops, and what it moves is set down where it stands, one change of parent to
     the node it is in, at rest (carrying, pushing). A carry lowers its load there on a short track of its node first
     (#5067, `sim::activity::carry::Hoist`), so the change of parent happens where the load already is; a lift is the
     same track upward, from where the load lay;
   - **at a stop**: the leaver is let go at the next stop, which the kind states is reached within a bounded time
     (vehicles, rides). Getting on and off is a link to the ground beside it, usable while it stands still.

## Across edges and restarts

9. **A group crossing a node's edge is one paired transfer** for its node (T1), never one per member: riders go with
   their parent; walkers cross as themselves.
10. **A group survives a restart as nodes and links.** Its skills are handed their intents again (K13); no skill state
    is stored.

## The fixtures, and the six tasks

The check (`Scene::check`) refuses, group by group: `group-no-leave-rule`, `group-two-steerers`, `group-no-steerer`,
`member-two-parents`, `walker-is-child`. The five fixtures pass it.

| Fixture | Riders | Walkers | Steerer | Outline | Leaving | Tasks, and what differs |
|---|---|---|---|---|---|---|
| `carried-load` | the 2 m load | two carriers at its ends | leader (front) | rigid 3.3 × 0.56 m | stop and set down | **B9**: as is. **B14**: the same group; the load's pose along the route is searched at planning and the carriers' places follow from it (they swing about their grips) |
| `pushed-thing` | the thing | the pusher, behind its grip | leader | rigid 2.7 × 0.9 m | stop and set down | **E5**: one walker; the grip is a point of the kind; wheeled is the same at a higher speed, its contents the thing's children |
| `pair-side-by-side` | none | two, 0.4 m each side | leader | loose | close up | **E9**: places beside or behind by number; single file at a narrow link; the leader slows for the slowest, never stops |
| `rowed-with-passenger` | rower (drive slot), passenger | none | driver | rigid 3 × 1.2 m | at a stop | **E12**: the group is the vehicle; its mover runs on its own kind of region (water, or ground without stairs) |
| `ride-on-track` | one body | none | track | rigid 2 × 1.5 m | at a stop | **N12**: the track is a formula of world time; riders' stored poses never change while it moves; boarding waits for the stop |

**Walking hand in hand (0.135 R1)** is `pair-side-by-side` for a hold of two: the first member to walk leads, and the
other walks to its place, the width of the kind's two stands to the side it stood on, square to the way the leader
last walked, by its own `souls:follow` order with a place beside (`skills::close::Follow::beside`). The place is a
target: a walker more than 1.5 m from it for 2 s lets go (`souls:follow-lost-place`). Its leave rule is the hold's:
either member's leave, the other's own walk or act, or a restart (moves are not stored) ends it for both.

**Carrying together** is `carried-load` with every carrier a walker: when a lifted carry's front walks, it leads,
and every other carrier that is not moving on its own (no move, no order of its own) walks with it by its own
`souls:follow` order, keeping its place in the carry's frame as an offset from the front on the plan (parameter 4,
`[x, z]` µm, `skills::close::Follow::at`): the back the carry's span behind the front, a side where it stood at the
lift or take (worldd's `keep_carry_orders`, the engine's `carry_follows`). So one walk moves the crew: separate agents
need not set off within the 0.7 s a 1 m stretch allows.

**The crew turns with its front.** A front's walk that names the carry's heading at its goal (the walk's parameter 3,
`[x, z]`, from the back toward the front: the client's `carry to <crew> <bay> <slot>` and `carry to <crew> the loading
spot` send it, so a load goes into a slot or a bay square), or that goes to a pose of the way a lift found (0.135 R2:
the walker's own end of it within 0.1 m of the walk's goal: the front's point for the front, the back's for the back, none
for a side, #5791), turns the group: each order also names the goal and the place's offset there
(parameter 5, `[goal x, goal z, x, z]`, `Follow::turning`), and the place swings about the front by the share of the way
to the goal the front has walked, keeping its length, at most a jog's pace along its chord (`skills::close::SWING`), so
a large turn on a short walk is a pivot that goes on after the front stops; the carrier is fed its place's own pace, so
it keeps up as the place swings. A walk that ends short of its goal (a granted spot) finishes its turn where the front
stands, the same way. A front's new walk takes the places again when it or the walk before turns the crew; a straight
one keeps them. The turn's sweep is not checked before it starts: each step is C7's check, so a load swung into a post
is set down there (`souls:carry-blocked`). A walk that names no heading and goes to no pose leaves the load turned as it
is.


**Bound while loaded (#5373).** From the lift (or take) until the load rests or is seated, a carrier walks only with
its crew: a walk that names the crew (walk parameter 4, the crew's id: the client's `carry to`) leads it, whoever of
the crew sends it ("the front" above is that leader), and one sent by another member while it goes is already done
(`souls:already-done`). Any other walk or act is refused `in-a-crew`, try `activity:leave`. With the crew's goal
(`F_GOAL`), one who did not open the crew walks it only to within the load's length and 2 m of the goal's slot. The leave
rule is the carry's: a side's leave with the load's crew left closes up, its order cancelled; a carry that breaks off
(`souls:partner-left`, `souls:carriers-apart`, `souls:carry-blocked`) stops the front's walk with that reason and
cancels the walkers' orders, so the whole group stops with one reason. A restart sets the load down (C3) and cancels the
orders.
A load a restart set down (#5665) leaves no walk running: the front's walk, sent again by its gateway after the
restart, is refused (`in-a-crew` while the load goes down, `crew.load-set-down` once it is down), each saying the load
was set down by the world, with `try: activity:leave <crew>`; the crew's own next lift, take, put or set-down ends that.
A crew's set-down whose load would rest on a body outside the crew (its outline where it would lie, each body by its
own class's radius) is refused `edit.would-bury` before the load moves (#7129): the crew keeps holding, and the refusal
names who stands there and the next step (ask them to stand clear, or carry it elsewhere, then `carry:set-down` again).
A member's leave that would break the carry off is judged the same way (#7250), and waits rather than being refused:
where the load would come straight down, a body outside the crew keeps the leave pending and the crew holding; the
leave is asked again each tick and goes through once the place is clear. A side carrier the carry goes on without does
not wait. The break-offs the world starts itself are judged the same way (#7259): carriers apart, a blocked step, a
part brought back to carriers who are apart, and a carry found riding after a restart. While a body outside the crew
stands where the load would come down, the carry is kept, its load held where its last sample had it (or where it was
found); it never steps while kept, is judged again each tick, and breaks off as it would have once the place is clear.
A carrier gone from the world (a retire, a Soul whose client is gone) is not kept while its load can come down:
nobody holds its end (#7270). With a body outside the crew where it would land, it is set down on the nearest clear
ground beside: no body in it (its carriers' too), reached straight across at the height it is held without meeting a
fixed box at that height or a body not already under it, searched outward from there in rings 100 mm apart out to the
load's own length. It goes across first, then straight down; the world says why and how far aside. With no such ground
it stays where it is, unsupported, judged again each tick, and the world says so by name (`carry.no-clear-ground`); a
last carrier gone leaves it there on the ground, out of the crew. Each time a carry is kept, the world says why on the
crew (`souls:set-down-waiting`: `edit.would-bury`, the break-off it waits on, who stands there, and the leaver for a
leave), again only when who stands there changes.

**Never rested where it would cut a Soul off (#7353).** Before a load goes down (a set-down asked, a carrier gone, a
break-off, led or not, a member's leave), its landing at each place is judged off the clock by its own guard, as a judge-only part: straight
down, then for a carrier gone the four nearest clear places beside, in order. The crew holds the load meanwhile, and
a last member's leave waits for the answer as it waits for a lowering. A set-down asked that would be refused is
refused by the guard's rule (`edit.would-cut-off`, naming the Soul); with no place clear, a carrier gone takes the
no-clear-ground path above, said the same way. A break-off that stops a led walk (carriers apart, a blocked step)
stops it at once with its reason and words, the load kept held until its landing is judged clear; refused, the crew
keeps holding it, told why, and a walk of the crew carries it on (#7408). The world is not still while a landing is
judged, so its answer is read without another act to wake it. A last carrier retiring while its landing is still
judged leaves nobody to hold it: it comes straight down as before when no body outside the crew is under it. A load
lowered and waiting for its landing's commit is on the walkers' map at once, so nobody walks through it.

**Held up, not dropped (#5441).** A carrier's place is kept straight from its leader, with no route of its own, so one
whose straight way meets a fixed box (the stand a frame was taken from, a post) is held against it while the leader walks
on. When a carrier is more than half a metre off its place (`engine::HELD_UP`, half of `STRETCH`: an end's distance from
the other against the span at the lift or take, a side's drift from its place) and further off than when the walk began,
the leader's walk stops, refused `souls:crew-held-up`, and the carriers' orders are cancelled (`Engine::held_up`, read in
worldd's `keep_carry_orders`). Nothing is set down: the crew keeps holding its load, and any member may walk it another
way or leave. The refusal names the carrier, how far off its place it is, where it stands and where its place is, the
thing in its straight way (or `nothing in its way`), and the next step: a metre square to the load either side of the
leader, clear of that thing, then on. Past 1 m the carry still breaks off `souls:carriers-apart` as above, with the same
facts in its refusal, where the load was set down and `next: part take <crew> <part>`; its `souls:carry-set-down` adds
fields 4 (the carrier), 5 (how far off its place, µm) and 6 (the thing in its way, absent when none).

**Seated parts are in the crew's way (#5571).** A part lower than a step where it lies (a beam, a 2x4, a rail) has no
walk outline of its own, so seated in a slot at knee or chest height it is in no walker's map. A creator's live place
of one, with no boxes given, gives it its kind's bounds as its boxes (#6022, `buildsafe::stand_as_kinds`): the ground
judges them where the part rests, so on the floor it is walked over and seated at a body's height walkers go round it.
The engine reads each part seated in a slot its holder gives a point for, with no boxes of its own or only the bounds box a
live place gives it (boxes a creator gives mean what they say), by its kind's bounds (`engine::Seated`):
each carry step checks the load against them with the rest of its ground's geometry, and a crew walk is held up
(`souls:crew-held-up`, the load still held) when a carrier, looked 0.1 s ahead on its walk (`engine::SEATED_AHEAD`, no
further than the leader's goal), would newly meet one within a body's height. The refusal says `<carrier> would walk
into <part>, seated in <holder>` and names points a metre or two aside whose ways keep bodies and load clear. A carrier
that starts beside or inside a seated part may walk out of it. When the leader's walk names a goal (a slot's mouth, say),
every point named after a hold-up or a `souls:carry-blocked` also leaves the load's way on to that goal clear, the load
turned with the leader as a crew walk turns it (`engine::swing_clear`); besides the points aside, points a metre to
three short of the goal or beside its line are tried. With none such, the points whose step alone is clear are named.


**Others keep apart from a carried load.** The walkers' map learns where a load rests only when it is set down or
seated, so while it is carried it stands among the bodies a walker keeps apart from (`sim::host::Carried`, the route
skill's `Ask::Near`): points across its outline as held, at most 0.4 m apart and drawn in a walker's own space from
its edge, moving with it, so a walker never passes between them and goes round it as round a row of standing bodies.
Its own carriers do not see it.

No task needs a seventh idea: each is one of these with its own data (places, outline, speed, region, stops).

## What would quietly break this

- **A walker made the group's child.** The group would rewrite its pose each step and its mover would fight it.
- **A load in a carrier's hand and in the group.** Two parents: the hand and the frame would each move it.
- **A second steerer.** A leader and a driver, or a member and a track, would each route the frame.
- **A group stored as its own record.** It would disagree with the tree and links it is read from.
- **Per-member transfers at an edge.** A frame half in one zone and half in another.
- **A group that holds a leaver.** Gene's rule: a Soul leaves whenever it chooses.
