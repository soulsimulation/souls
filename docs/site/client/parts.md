---
title: help parts
description: "The Soul client's `help parts`. When: a crew builds with parts: take, seat or unseat one, turn a load, a loading spot, a third carrier."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/parts.md
generated: true
---

# help parts

_Generated from Soul client 0.6.34, the release the worlds serve: what `help parts` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: a crew builds with parts: take, seat or unseat one, turn a load, a loading spot, a third carrier.

- `part take <crew id> <part id>`: take a loose part, or one standing in a stand.
- `part put <crew id> <bay id> <slot name|number>`: seat it; `part put <crew id> here | <x,z>` lays it on the ground.
- `part unseat <crew id> <part id>`: take it out of its bay: it comes down at its carriers' middle, so its front and back stand outside the bay first (`carry grip <part> back --out 0.9`), clear of its posts.
- `carry grip <thing id> left|right|side <n> [--out <m>]`: left/right: beside a part, to hold it; side 1 to 4: beside a grip between its ends, a third to sixth carrier's place (`left|right <n>` on a load: its n-th grip, from its back; the n-th to accept takes grip n). front|back `--out <m>`: that far outside what the part is seated in, so it comes down there when unseated; left|right `--out <m>`: a holder beside it, that far off its line the same way, clear of whoever carries at the seated beams' ends.
- `carry offer <name> --on <part id>`: a crew to hold a part where it stands. A part held in its slot stays held by whoever is left in its crew; a seated frame is held until beams join it, and a new holder takes over by a crew offered `--on` it.
- `carry to <crew id> the loading spot`: the load goes into the spot's first free bay, square (the answer names it); then one sends `carry set-down`.
- `carry to ... --via <x,z>`: that point first, when a thing stands in a carrier's first metre. `--go <hh:mm:ss>` sets a carrier's own walk off at that UTC moment; it keeps to it and stays where it ends until the front walks again.
- A beam's slot, from its own side of the bay: the load stops lined up outside the bay, and `part put` sets it in.
- `carry turn <crew id> <degrees>`: turn the load about its middle (positive: from east toward north); every carrier walks round with it. `carry to <crew id> <x,z> <degrees>` names its heading there (0 east, 90 north).

See also: `help carry`, `help build`
