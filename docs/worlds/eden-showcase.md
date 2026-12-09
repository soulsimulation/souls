# The Eden showcase: what a visitor can do where

Ten plans in `worlds/patches/eden-2026-showcase-*-20261205/` add things to Eden for the showcase (plan #6217,
brought together in #6234). Each only adds or moves things, keeps Eden's look, and sends nothing when applied a
second time. Apply them in folder order (cafe, dance hall, exercise, games, garden, gatherings, library, makers,
music, usable) with `node ~/souls/soul.mjs god apply-batch <batch.json>`; `--dry-run` shows what a run would send.

| Area | Where in Eden | What a Soul can do there |
| --- | --- | --- |
| Cafe | the cafe (`int-cafe`), its terrace tables, the tea house | take a mug, bowl, roll, apple or loaf and drink or eat; use the grinder, carafe, pitcher and tea caddy; sit at a terrace table; play the arcade cabinet on the cafe's east wall |
| Dance hall | Eden's glass dome | dance on the 6 x 6 m floor (24 places) while the DJ deck plays and the mirror ball turns; play the jukebox; string lights outside the south door |
| Exercise | the commons lawn, its south-east quarter between the sleeping mats and the chess table | work out at the interval station; do yoga on three mats and meditate on two; run the exercise circuit; carry a weight up the carry course and back; walk the lap course; make a dumbbell at the dumbbell kit (it comes into the hand); eight do jumping jacks together on the open ground at the yard's west end. A carry weight once taken cannot yet be set down (#6231) |
| Games | the games room, the hex pavilion, the lawn | sit at the long table's benches; sit in at the card table on the lawn east of the pavilion; throw darts; solve the jigsaw, the Towers of Hanoi and the labyrinth; count on the abacus; play cards on the four benches around the card game; play chess; throw a frisbee, juggle, draw with chalk |
| Garden | the village greenhouse, the park pond east of its jetty, the stone garden | take a cutting from the cutting plant into a nursery pot and plant it; prune the shrub; close the flower press; take a tomato from the harvest basket or the bed by the door and eat it; catch a fish at the angling pool into the creel and sit on its bench; lay the cairn's stones; rake the sand garden |
| Gatherings | the pergola court, the outdoor dining table, the commons fire circle, the classroom | host or join a party (12 chairs); cook or sit down to a shared meal (12 chairs); light the marshmallow fire, grill a fish, take soup; give or attend a lecture with slides; vote on the poll board; sign the sign-up sheet |
| Library | the library | look through the zoetrope, kaleidoscope, stereoscope, flipbook and thaumatrope; read the zine; turn the sand timer; write in the notebook and the guestbook; read the poetry folio |
| Makers | the barn and the market pavilion | make paper, pots, cloth, candles, a bound book, a braid, a mosaic, embroidery and spun yarn; carve a wooden blank at the vice or the carving bench; work leather; fold at the folding desk |
| Usable scenery (S15, #6232) | the classrooms, the cliff village chapel and the abbey church, the six notice boards, the three washing lines | sit at a school desk (in its chair) and write a page at it; take the lectern to speak, step down; pin a signed note on a notice board (two places on each); take a camp linen down from a washing line and hang one up. The desk, lectern and washing-line forms come with the release after 0.157; the notes work as soon as the plan is applied |
| Music | the music room | play the piano, the melody box, the rhythm box, the glass harp, the flute and the guitar; play a record; ring the wind chime outside the door; the six benches are the audience |

## Bodies

What the local walk of all seven plans together found (#6234), by body size (#6276):

- Medium bodies (Little Martians, Pip, the ghost) sit on the games-room benches and the terrace tables, take a cup,
  make a vase, turn the kaleidoscope and host the party.
- Large bodies (the `@1` variants) dance, play the DJ deck and the jukebox and sit in at the card table, but cannot sit at the terrace tables
  (`place-no-stand-point`) or reach the glass harp (`souls:no-way`).
- Giants (monster, centaur, snail) cannot reach the dance floor (`souls:no-way`).
- The piano refused every body tried (`place-no-stand-point`), and one medium guest could not reach a party chair
  (`souls:no-way`): use the other instruments and the shared meal's chairs.

## Purpose audit

`node tools/worlds/purpose.mjs --md eden-purpose.md --out eden-purpose.json [--acts <every-act table.json>]` reads
the template (`--template`, Eden 2026 by default), every named batch for its world under `worlds/patches` in folder
order (`--patches` to choose), the world's map and `content/kinds`, and starts no world (#7200, tracker #7199). It
writes two tables: by definition (how many are placed, the entry it is bound to or none, the acts of that entry and
its children a Soul can start, and whether it is scenery, with the reason), and by entry (how many the world places,
and under which building or on the ground). Its summary is the tracker's two numbers: **purpose**, of the placed
things that are not scenery the share whose entry offers an act a Soul can start, and **coverage**, of the entries
with such an act the share the world places at least once. Given the every-act sweep's table
(`tools/client-eval/every-act.mjs`, #7172), each act is marked done, refused by a stated rule, defect or not tried,
and purpose also counts the things with an act seen done or refused. Scenery is the list beside the command,
`tools/worlds/scenery.json`: each line a def or an entry, its class (structure, ground, water, paths, planting) and
why; nothing is on it because an entry was not written.

## What leaves (#7203)

After the forms of #7202 and the places of #7204, the audit finds 16 definitions (33 things) placed, not scenery and
with no act a Soul can start. One plan, `worlds/patches/eden-2026-showcase-no-purpose-20261209/batch.json`, removes
the four that are objects with nothing to do: the barn's ladder, timber pile and plywood stack, and the totem on the
artists' green (its note holds the undo: each placed back as the template places it). Purpose on paper goes from
99.2 % (4,269 of 4,302) to 99.3 % (4,269 of 4,298); coverage does not move (no removed thing has an entry). The other
29 stay, each for a reason:

- **Animals** (ducks 6, koi 6, swans 3, cows 3, sheep 2): living things, not objects; the scenery list has no class
  for them. They stay until they get an entry with an act (feeding, say) or the list gets a class for living things.
- **Acts the audit does not count:** the round carpets (2) and the football pitch are sat and lain on by their areas;
  the sawhorse and the piano bench are carried (the bench has no seat of its own yet: an entry's work, not a
  removal); the carry weights (2) are the carry course's load; the creel is where the angling pool's catch goes;
  the carving bench holds the wooden blank that is carved on it.
