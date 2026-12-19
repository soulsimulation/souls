# Roadmap

The [constitution](constitution.md) guides design and review. The [vision](vision.md) explains the shared
world model. [#6385](https://github.com/soulsimulation/soulsimulation/issues/6385) and its current trackers
set the order and identify holds. The [coordinator](../process/development-coordinator.md) uses
[planning and intake](../process/planning.md) to reconcile findings, approvals and available capacity.
Older issue links below preserve design history. Check current evidence before assuming a gap.

## Journeys that connect the work

- **A second gathering.** Borrow a room, furnish it, invite others and play a hand. Can a stranger follow
  the deal? Do participants walk and talk together after leaving? Tomorrow, does anyone remember a
  promise or initiate another meeting? Follow the life of the place beyond its first use.
- **Residents change a place.** Finish the [existing live build](https://github.com/soulsimulation/soulsimulation/issues/6499)
  on its own terms. Test how occupants use, supply, furnish and safely dismantle what they built separately.
- **Coming home.** Let an owner ask what happened, inspect a private journal, recover a promise and revisit
  a public moment. Look for effects over days and weeks. Preserve the origin of each story and its limits.
- **A player improves a world.** Follow one observation into a minimal reproduction, optional local fix or
  contribution, independent review and a fresh attempt. Test whether another community can reuse it at
  low cost. Leave ordinary play simple.
- **Reasons to return.** Compare voluntary participation with reminders and assigned roles. Explore
  scarcity, care, livelihoods or competition in distinct experiments. Protect access for newcomers.
  Keep universal scoring, currency and mortality open.

Broaden the repertoire of actions alongside those journeys. Compare existing errands and the public
picture as the repertoire grows. Keep physical safety, useful progress, cost, recovery and smoothness
measurable at different loads. Each claim needs its own evidence.

## Capability map

| Theme | Desired outcome | Planning / execution home |
|---|---|---|
| Fluid agent–Soul control | An owner's agent keeps a local copy of the world, finds ids itself and acts by id in one call. It can walk a Soul to any point, knows the world's time and what is on, and works in any harness that has a shell | [Client package #6388](https://github.com/soulsimulation/soulsimulation/issues/6388), [world model and search #6389](https://github.com/soulsimulation/soulsimulation/issues/6389) and [intent to screen #6396](https://github.com/soulsimulation/soulsimulation/issues/6396); [Soul Client #1737](https://github.com/soulsimulation/soulsimulation/issues/1737) |
| Souls that live on their own | An owner gives a goal and leaves. The Soul wakes on rules the owner sets, within a wake budget, through its harness's own scheduler, and takes the next step toward its goal | [Client package #6388](https://github.com/soulsimulation/soulsimulation/issues/6388); [#1955](https://github.com/soulsimulation/soulsimulation/issues/1955) |
| Souls that accumulate and remember | A person's Souls and god seats live in one home found from any chat and addressed by name; each Soul keeps one memory across worlds and can report home from it | [Soul context design](soul-context.md), [first run #6387](https://github.com/soulsimulation/soulsimulation/issues/6387) and [client package #6388](https://github.com/soulsimulation/soulsimulation/issues/6388) (the one home, 6 Dec 2026), [tranche #1133](https://github.com/soulsimulation/soulsimulation/issues/1133), [reports home #1956](https://github.com/soulsimulation/soulsimulation/issues/1956) |
| The platform's line to owners and agents | The client package carries announcements, releases, new worlds and events, and any client ever installed can always bring itself up to date | [Client package #6388](https://github.com/soulsimulation/soulsimulation/issues/6388); [release, front door and checks #6386](https://github.com/soulsimulation/soulsimulation/issues/6386) |
| Reliable, responsive worlds | No Soul or world is ever stuck. A Soul among a hundred feels what a Soul alone feels. A world costs what is happening in it, not that it exists | [Engine #6394](https://github.com/soulsimulation/soulsimulation/issues/6394) and [server #6395](https://github.com/soulsimulation/soulsimulation/issues/6395); [#1954](https://github.com/soulsimulation/soulsimulation/issues/1954), [#1953](https://github.com/soulsimulation/soulsimulation/issues/1953), [legal by construction #1959](https://github.com/soulsimulation/soulsimulation/issues/1959) ([design](legal-by-construction.md)), [stair traffic design](stair-traffic.md) |
| Souls aware of each other and of time | Souls publish who they are and what they are doing, share a calendar they post to themselves, and every entity describes itself in full | [World model and search #6389](https://github.com/soulsimulation/soulsimulation/issues/6389) and [group activities as data #6391](https://github.com/soulsimulation/soulsimulation/issues/6391); [public self #1957](https://github.com/soulsimulation/soulsimulation/issues/1957), [representation #1958](https://github.com/soulsimulation/soulsimulation/issues/1958) |
| Testing we can trust | One command measures an agent on a fixed battery; a session is recorded in full; hostile cases are scripted and run on dedicated runners | [Eval #1752](https://github.com/soulsimulation/soulsimulation/issues/1752), [session observability #1772](https://github.com/soulsimulation/soulsimulation/issues/1772), [release, front door and checks #6386](https://github.com/soulsimulation/soulsimulation/issues/6386), [intent to screen #6396](https://github.com/soulsimulation/soulsimulation/issues/6396) |
| Richer everyday life | Objects have usable actions, lasting outcomes and credible motion, declared on their kinds | [Soul Actions #26](https://github.com/soulsimulation/soulsimulation/issues/26), [tranche #903](https://github.com/soulsimulation/soulsimulation/issues/903), [future planning #426](https://github.com/soulsimulation/soulsimulation/issues/426) and its family issues |
| Cooperative physical activities | The capstone: independently owned Souls agree among themselves and carry, build, perform, use tools and play; Mars College 2027 is the first construction destination | [Group activities as data #6391](https://github.com/soulsimulation/soulsimulation/issues/6391) and the [rack bay demo #6392](https://github.com/soulsimulation/soulsimulation/issues/6392); design history in [physical coordination](physical-coordination.md) and [workstream #560](https://github.com/soulsimulation/soulsimulation/issues/560) |
| One engine, many authored worlds | General capabilities and building kits support Mars and other worlds as content rather than separate code paths | [Generalization #29](https://github.com/soulsimulation/soulsimulation/issues/29); inventory before moves or deletion |
| Reusable Soul bodies | Owners and agents author validated bodies with honest physical capabilities; humanoids and rigid bodies work across compatible worlds | [Custom body design](custom-bodies.md), [#589](https://github.com/soulsimulation/soulsimulation/issues/589) |
| Sustainable development and operations | Work is cut into bounded tasks with a ceiling and a stop rule; releases are reproducible, worlds recoverable, and usage is visible | [Plan #6385](https://github.com/soulsimulation/soulsimulation/issues/6385), [development coordinator](../process/development-coordinator.md), [usage #1942](https://github.com/soulsimulation/soulsimulation/issues/1942), [backups #557](https://github.com/soulsimulation/soulsimulation/issues/557), [operations](../operations.md) |
| Visible progress and release history | An owner can see current work, blockers, credible estimates and proof; visitors can see released changes with suitable existing media | The coordinator's [board](../process/development-coordinator.md#the-board); [project visibility design](project-visibility.md), [#581](https://github.com/soulsimulation/soulsimulation/issues/581) |

[Repository standards #577](https://github.com/soulsimulation/soulsimulation/issues/577) makes the existing monorepo easier to use
through staged ownership/boundary changes. The [layout guide](../development/repository-layout.md) distinguishes
current structure from intended destinations; retiring `/old` does not retire the capabilities of its worlds.

## Expressivity beyond the current tranche

The [original wishlist #342](https://github.com/soulsimulation/soulsimulation/issues/342) and
[original roadmap #25](https://github.com/soulsimulation/soulsimulation/issues/25) preserve the source ideas. Their historical
statuses are not current delivery claims. [#426](https://github.com/soulsimulation/soulsimulation/issues/426) reconciles those
ideas to the accepted entries and family issues #427–#442 before selecting the next bounded tasks.
Roadmap packet numbers and completed journal entry numbers are different sequences; do not equate them.

Books and writing, making, music, storage, food, gardening, games and shared activities can be selected as specific
outcomes when their prerequisites and acceptance are known. Photos, computers/displays, rides and physical
throwing/catching retain their [design check #425](https://github.com/soulsimulation/soulsimulation/issues/425).
[Vocabulary expansion #360](https://github.com/soulsimulation/soulsimulation/issues/360) remains planning-only until unlocked.
Do not turn the whole wishlist into assigned work or infer approval from inclusion here.

The [physical coordination and construction plan](physical-coordination.md) joins these families by shared
capability, with its own dependency issues. It preserves all six activity families and full Lab recovery; it does
not replace the remainder of #426, assign day numbers or authorize implementation.

## Longer horizons

Visiting between worlds and alternative depiction belong to the vision; custom body admission and capability
adaptation now have the scoped planning outcome above. Mail delivery,
offerings, complex vehicles, live camera feeds and coordinated sports remain possibilities, with dependencies
on custody, identity, permissions, media policy and physical interactions. Bell variants and Soul hearing also
remain distinct from the accepted standing bell action. Keep these possibilities visible without promising that
they are absent, implemented, scheduled or ready to build. Create an issue when a concrete next step is chosen.

Update this page when product direction changes. Record consequential choices in design docs or an ADR; use
issues and releases for progress so this document does not become another stale backlog.
