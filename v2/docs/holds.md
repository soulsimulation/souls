# When work stops on a shared build

Proposal for #4055. A stalled attempt should end within **120 world seconds** of its last
progress. A part can still need hands under it. A stranger can still occupy the only approach.
In either case the world must say what is blocked, preserve support and let independent work proceed.

## How holds work today

Paths start in `v2/crates`. Creator edit claims play no role.

* **Hand.** In `sim/src/slots/hands.rs`, `Holding::take`, `put` and `contact` transfer a thing
  into or out of a body slot. A put or accepted give can free it. Another Soul cannot take it.
  Leaving an activity or restarting leaves that parent and slot intact.
* **Crew.** In `worldd/src/engine.rs`, `Engine::act_on` admits Take, Lift, Put and SetDown.
  Naming a goal gives no grip. The carried load rides in the crew's slot. `holds_on` reads the
  grips. `carrier_leaves` can release a spare side carrier. Losing a required carrier calls for
  lowering. In `sim/src/activity/carry/mod.rs`, `Carry::set_down`, `release` and `lower` bring
  the load to rest. A blocked landing can keep it held and Leave pending.
* **Raised but unseated.** In `worldd/src/engine/raise.rs`, `raise_busy` can park a part
  standing in its crew's grip when seating stalls. `member_part` in `worldd/src/steps.rs`
  skips it. A crew member can retry Raise or request Lower through `raise_again`. After restart
  `raise_resumed` turns a recognized interrupted raise into lowering.
* **Seated support.** Put can end a carry while `hold_standing` records continuing grips.
  In `sim/src/structure/mod.rs`, `Assembly::holders` counts started holds and kept shares.
  `Assembly::held_up` checks required holders or bracing. `Structure::check` checks the proposed
  change. Only joints declared for that pair count (`Assembly::joint`, `Structure::joint_link`).
* **Joined work.** In `worldd/src/steps.rs`, `Engine::member_builds` assigns workers per pass.
  `build_stations` picks stock and stations. `start_work` excludes competing assignments and
  records the child crew's load and goal under the original joins. Leaving before pickup can
  clear both. Seating or set-down ends the goal. `release_workers` tries safe departures from
  completed children. Direct Join or Accept cannot replace a child holder (`member.join-parent`).
  `holder_leave_step` can try Unseat or Lower under the pending Leave's own intent.
* **Ground.** `Bodies::take_places_by` in `worldd/src/bodies.rs` walks members under their joins.
  `Spots::write_sized` in `sim/src/spots/mod.rs` grants standing places. A grant can lapse on a changed
  or ended order, a blocked route or restart. `Town::spots` in `sim/src/walk/town.rs`
  still accounts for an idle body there. An approach can wait indefinitely.

After 120 world seconds of reported absence, `Away::gone` in `worldd/src/away.rs` triggers
`Engine::gone`. It tries to end memberships without moving bodies. A share or necessary holder
can remain. Online holds have no general deadline. `Engine::restore` rebuilds activities and goals,
`restore_member_leaves` restores pending requests and `Engine::tick` tries to lower riding loads.
In `sim/src/activity/offer.rs`, `Activities::offer`, `renewed` and `lapse` limit one proposal
to five initial lifetimes. Fresh offers get fresh deadlines.

## Proposed rule

Require explicit enrollment in shared work for the joined parent or direct crew. Publish terms
and verify the sender's consent before an invitation and each worker's before participation
or pickup. Recheck access and ownership. A kind or goal alone never establishes consent.
Ordinary carry, private goods and hand slots keep their rules. If they obstruct a build,
time only the blocked work.

Start at the first attempt at a required place or acquisition of a hold. Use only world time.
Track each plan place across retries and part across handoffs. While active, credit each
physical milestone once in order, from arrival at required stations through pickup, seating
and each required joint. Repeating actions, changing workers or goals and restarting earn
no time. Keep timing necessary support after seating. Determine readiness from actual state.

Include the deadline in `Engine::next_due` so sleeping worlds wake. In `Engine::tick` before
`member_builds`, check committed progress even if queued requests would skip that pass.
On the first tick due, end the stalled attempt. Later bracing can allow release but never
extend an expired deadline. Recovery takes priority over fresh work on that hold.

1. Stop the approach and let its grant lapse. Clear unused child assignments and release idle
   workers through normal checks. Commit release of the assignment and all its holds before
   starting a fresh attempt. Also require changed eligibility or a newly clear approach.
   Try each eligible alternative once, then pause until its prerequisites change.
2. At the first safe checkpoint release spare grips or start checked lowering. For a parked
   raise, use checked Lower. Keep real holders until supported independently or at committed
   rest. Check reach, support, collision clearance and escape throughout. Never invent a
   holder, share, absence or Leave, move a stranger or require an edit. Retry on clearance,
   new support or a returned decision. Honor Leave as soon as safe, even before expiry.
3. For 120 s after automatic set-down, refuse those workers a new pickup of that part except
   for necessary support or recovery. Grant no reservation. Limit shared build invitations to
   one per sender and recipient per rolling 120 s. Resolve room recipients first and refuse
   overlaps before delivery.

Log deadlines, progress, expiry, failed alternatives and outcomes with identities and reasons.
Checkpoint and replay these and admission windows. Revalidate and commit recovery once.
The world owns expiry. Member steps retain their join cause. Leave keeps its cause and receipt.
Notify holders and affected workers once per change within their visibility. Name the part or
place, remaining hold and an admitted next step. During a pickup delay replace `Engine::bound`'s
“lift it again” advice with the retry time or Leave naming the live parent for joined members
or live crew for direct members. If blocked, give the trigger, such as “Leave is pending.
Still holding this load. The world will retry when the landing clears.”

Permanent obstruction can prevent completion. On a timber shade as on a rack, blocking the
last approach cannot cancel earlier support. The [joined build rules](../../docs/architecture/group-builds-v1.md) still apply.

## Five proposed hostile cases for #4056

Times are world seconds from the last progress, rounded to the first due tick.

1. **Hoard stock.** Two idle direct crews hold separate shared loads. With clear ground and
   immediate approval, both start lowering at 120 and rest by 122. Neither can retake its
   load for 120 more seconds. A shortage due to a personal hand is reported by 120 without seizure.
2. **Never release.** Keep the only required standing holder online. At 120 report the need
   once and retain every necessary grip. Complete the declared bracing at 150. Release the
   spare hold by the next tick without dismantling anything.
3. **Flood offers.** Send 100 valid build invitations from one sender to one recipient in 60 s,
   alternating room and direct offers. Deliver only the first. Without acceptance the recipient
   occupies zero roles. The original work deadline stands.
4. **Block a spot.** Stand on the sole station without a grant. By 120 end the approach with a
   reason, zero overlap and no forced movement. After voluntary clearance retry on the next pass.
5. **Starve pickup.** Keep sending direct requests after child assignment. Restart at 119.
   With no pickup underway, clear the unused assignment exactly once at the original 120.
   Replay yields the same release, no pickup and no duplicate join.
