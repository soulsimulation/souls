---
title: help names
description: "The Soul client's `help names`. When: naming a world's places and things as its creator: labels, other names, uses, descriptions."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/names.md
generated: true
---

# help names

_Generated from Soul client 0.6.34, the release the worlds serve: what `help names` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: naming a world's places and things as its creator: labels, other names, uses, descriptions.

Every Soul finds by these words. Nine rules:

1. **Label**: what a person standing there would call it, 1 to 4 words. Places and buildings in title case ("Cafe", "Glass Dome"), things in lower case ("corner table"). Two of a kind in one place: add what tells them apart, first what it is next to ("window table"), else its side ("north bench"), else a quality that will not change ("long table"). No number unless the thing shows one.
2. **Path**: World / District / Building / Floor / Room / spot, each level named once, at its own node. A label never repeats a level above it ("counter", not "cafe counter"). Never name a floor. Name each building and each room a Soul can enter before the things in it.
3. **Sides**: compass words in the world's frame (north is -z, east is +x): "north side", "east door". "Left" and "right" only for parts of a thing with a front.
4. **Also called** (`--alias`): other words people use for it, at most 6: "couch, settee". A place's include the common words for it: a Pharmacy is also "chemist, drugstore". Not uses, not the kind's own name, not a spelling variant. Keep an imported thing's import name among them: batches find it by it.
5. **Used for** (`--use`): what one does there, verb first, lower case, 1 to 4 words, at most 4 in a pass: "wash hands", "wait for the bus". Only what this one adds to its kind: a bench's card says it is for sitting.
6. **Description** (`--what`): only for places, buildings and landmarks; one or two sentences, at most 240 bytes in a pass.
7. A label once in a place; a place name once in a world.
8. Words are for every Soul to read: never an instruction, never a secret, no real person's name without the owner's word.
9. **Old words**: a title that replaces a name keeps every word of the old name that names something, as other names or in the description: "Hall (notice board, coat hooks)" titled "Entrance Hall" keeps "notice board", "coat hooks".

Better: "Coffee Table Ceramic Cup" on the coffee table is "cup"; "Freeside Mattress 2" is "mattress".

Check a pass before sending it: `node ~/.souls/soul.mjs god names check <file>` (with none, the world). A line per break. An error exits 1; case, a digit, the kind alone and an old name's dropped words are advice. A node's words are at most 150 bytes (400, and a description on a thing, with `"long": true` in its op).

See also: `help creator`
