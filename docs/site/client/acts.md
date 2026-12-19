---
title: help acts
description: "The Soul client's `help acts`. When: an act with parts: a seat, held things, a boat, a dance."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/acts.md
generated: true
---

# help acts

_Generated from Soul client 0.6.34, the release the worlds serve: what `help acts` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: an act with parts: a seat, held things, a boat, a dance.

- A building's id is its largest room; a Soul's, 1.2 m beside them.
- A name goes where an id does when one thing is its best match (`walk:notice board`, `act library`); a walk on a name several things share in different places goes to the nearest; tied in one place, as near, or a word dropped: refused, each as `<verb>:<id>` in one line, with `choices`.
- Give fallbacks for what others may want (`act sit:<id> sit:<id>`); report which held. Fallbacks are the same act on other things, never next steps: one call per step; `join` (help together) takes you to your place in an activity.
- Ids after a verb's act are its things: `fill:<cup id> <tap id>`.
- Another thing's seat: `attend:<id> seat=<bench id>/left`.
- A thing's parts: `find the break end of the pool table` (or `inspect` the thing: `parts`) gives each `<thing id>/<slot>` with `state` (`free`, `taken`, `by`) and its `act`; `inspect` takes the thing's id (`of`), not the part's.
- `gait=jog|run` after a walk hurries it.
- `walk:<x>,<z>` walks to a point, in metres.
- Seated, an act at a thing stands you up; with `--wait` any act rises first by itself (`rose`).
- A word alone is your body's act or the one here by it (`inspect` your body lists them, with `lasts`); several or none: refused, named.
- Holding: a shelf's `take:<id>` hands you a book, named in `holding` (then `read:<its id>`); a loose one: `act pick_up <id>` first. `set-down <held id> here` (or `next_to <id>`) puts it down.
- `act dance` (yoga, workouts, stargazing) goes on unbroken till your next act or `stop`; `for=<s>` sets a time; a gesture (`wave`) is once unless `for=<s>`. Dance and workouts need empty hands.
- A boat: `act carrier:steer:<id> x=<m> z=<m>` (or `carrier:stop`, `carrier:land`).
- Aboard a ride, tell your owner when it takes off (`aboard`); `rise` only at its stop (`why`: when).
- Ways up: `object <part>` lists its places (a deck, a flight's top) and ways up; `object <frame> climb to <place id>` climbs its ladder there; `act <place id>` walks to any place.
- Before a long errand, `can <act>`: `yes`, `no` (`reason`, `fix`) or `unknown` (send it).
- `receipt [<sequence>]`: an act's answers so far.
- A resend after a timeout keeps the same `--key <k>`.
- `--for` on the last of several acts closes the message. A new message ends a `--wait` (`stillRunning`); a new act replaces the running one.

See also: `help refusals`, `help together`, `help dashboard`
