# Mars labels (K19, #6070)

The owner's names for Mars, from the draft on #6070 that he approved ("use the draft", 5 December 2026), as a
creator's script that applies them to any Mars world.

- [`labels.json`](labels.json): the labels. `places` are named places (`name-place`, K14), `parts` labelled parts of
  a model (`label`, K15), `about` the owner's words on rows the world already has, and `not_applied` what the draft
  lists but this file leaves out, each with why.
- [`labels.mjs`](labels.mjs): applies them, run in the creator's home:

  ```
  SOULS_HOME=<the creator's home> node worlds/patches/mars-labels-20261205/labels.mjs --dry-run
  SOULS_HOME=<the creator's home> node worlds/patches/mars-labels-20261205/labels.mjs
  ```

  Things are found by their template names on the creator's copy, never by id, so the same file serves a Mars world
  seeded from `worlds/templates/mars-two.json` and one imported from it. A name that matches nothing or several things
  is reported and skipped. A second run finds every place and part `already` and sets the same aliases again.

What it does to rows the world already has: their titles stay (the search test set pins them, and K17's batch titles
them from the template); the owner's name for each goes first among its aliases, then the draft's aliases, then the
template's own name; a description is set only where the row has none. The kitchen's window had no name, so it is
titled "Serving hatch".

Taken from the draft's own defaults on its five open questions: the cinema is the auditorium; the patio is the fire
bowl corner; the tool camp fridge is not applied (no fridge in Tool Camp's model or placements); the kitchen's
commercial fridge is "Kitchen fridge" and no fridge is given the alias "the fridge"; the mural is not applied (its
wall is unknown). Mimos's aliases "tea room" and "study lounge" are dropped: on the building they outrank its own
rooms of those names.

Applying it to the production world is the release owner's step, with the owner's yes. The search runner applies it
to its local Mars world (`labels` in `tools/client-eval/search/queries.json`).
