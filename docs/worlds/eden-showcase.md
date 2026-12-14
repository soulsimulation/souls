# The Eden showcase: what a visitor can do where

Ten plans in `worlds/patches/eden-2026-showcase-*-20261205/` add things to Eden for the showcase (plan #6217,
brought together in #6234). Each only adds or moves things, keeps Eden's look, and sends nothing when applied a
second time. Apply them in folder order (cafe, dance hall, exercise, games, garden, gatherings, library, makers,
music, usable) with `node ~/.souls/soul.mjs god apply-batch <batch.json>`; `--dry-run` shows what a run would send.

| Area | Where in Eden | What a Soul can do there |
| --- | --- | --- |
| Cafe | the cafe (`int-cafe`), its terrace tables, the tea house | take a mug, bowl, roll, apple or loaf and drink or eat; use the grinder, carafe, pitcher and tea caddy; sit at a terrace table; play the arcade cabinet on the cafe's east wall |
| Dance hall | Eden's glass dome | dance on the 6 x 6 m floor (24 places) while the DJ deck plays and the mirror ball turns; play the jukebox; string lights outside the south door |
| Exercise | the commons lawn, its south-east quarter between the sleeping mats and the chess table | work out at the interval station; do yoga on three mats and meditate on two; run the exercise circuit; carry a weight up the carry course and back; walk the lap course; make a dumbbell at the dumbbell kit (it comes into the hand); eight do jumping jacks together on the open ground at the yard's west end. A carry weight once taken cannot yet be set down (#6231) |
| Games | the games room, the hex pavilion, the Canal Quarter's lawn, the sports ground | sit at the long table's benches; sit in at the card table on the Canal Quarter's lawn, across the east promenade from the pavilion; throw darts; solve the jigsaw, the Towers of Hanoi and the labyrinth; count on the abacus; play cards on the four benches around the card game; play chess; throw a frisbee, juggle, draw with chalk |
| Garden | the village greenhouse, the park pond east of its jetty, the stone garden | take a cutting from the cutting plant into a nursery pot and plant it; prune the shrub; close the flower press; take a tomato from the harvest basket or the bed by the door and eat it; catch a fish at the angling pool into the creel and sit on its bench; lay the cairn's stones; rake the sand garden |
| Gatherings | the pergola court, the outdoor dining table, the commons fire circle, the classroom | host or join a party (12 chairs); cook or sit down to a shared meal (12 chairs); light the marshmallow fire, grill a fish, take soup; give or attend a lecture with slides; vote on the poll board; sign the sign-up sheet |
| Library | the library | look through the zoetrope, kaleidoscope, stereoscope, flipbook and thaumatrope; read the zine; turn the sand timer; write in the notebook and the guestbook; read the poetry folio |
| Makers | the barn and the market pavilion | make paper, pots, cloth, candles, a bound book, a braid, a mosaic, embroidery and spun yarn; carve a wooden blank at the vice or the carving bench; work leather; fold at the folding desk |
| Usable scenery (S15, #6232) | the classrooms, the cliff village chapel and the abbey church, the six notice boards, the three washing lines | sit at a school desk (in its chair) and write a page at it; take the lectern to speak, step down; pin a signed note on a notice board (two places on each); take a camp linen down from a washing line and hang one up. The desk, lectern and washing-line forms come with the release after 0.157; the notes work as soon as the plan is applied |
| Music | the music room | play the piano, the melody box, the rhythm box, the glass harp, the flute and the guitar; play a record; ring the wind chime outside the door; with the band (#6484, #6833), lead or play in a tune at the band stand and play the drum kit; two benches facing the stand are the audience |
| Workshop (#7204) | the makers' yard, workshop 1 | withdraw the indexing head's pin, release the locking fence, unlock the telescopic trestle's collar, set the combination latch's dials, unlock the street cabinet, open the recycling bins; bore the drilling panel on the drill press, carve the radial sculpture, sieve gravel, hone the camp knife; take the lacquer brush and restore the cracked bowl at the gold seam station; take the hammer or the awl; sit on the cracked bench |
| Studio (#7204) | the makers' yard, workshop 2 | shape the clay relief, crush and grind pigment, coat and scratch a sgraffito tile, take a rubbing of the rubbing stone, cut the cutting sheet, write an intention and burn it, weave the reed basket, turn the open sign; take down the linen and hide it in the wall niche, leave a thing on the swap shelf, put one in the display case; take paper, stones, driftwood, cloth, cord, a folded bird and boat, a pressed sheet, a candle, a bound volume or a leather pouch |
| Camp (#7204) | the makers' yard, workshop 3 | clear and light the ash hearth, prepare kindling, refill and light the oil lantern, wash the mess kit, add to a cold wrap, assemble a camp chair, unroll the practice mat, patch the camp pillow, crank the crank lamp, light the candle stand, sit on the camp bench; take a ration tin, a loaf, kindling or a wrapper and stock the pantry, stow it on the provision rack, hide it in the hollow stump or hand it in at the lost and found; mend the camp tent with the awl |
| Hall (#7204) | the campus library annex's reading room, its north wall | present on the board, take a notice, show interest in the calendar entry, put up a poster, signal at the semaphore station |
| Hotel (#7204) | the first seafront hotel's lobby, its east half | ring the reception bell, open the chest of drawers, open and close the curtained window and the window with a blind, open the beach parasol, do rises on the exercise chair, play checkers, write and seal a letter, write a page of the field journal at its desk, take up a hand of cards |
| Greenhouse (#7204) | the makers' yard, greenhouse 1 | pick into the harvest basket (two together), feed the rabbit, dig and fill the earth column with the soil pail, take the garden litter |

## Every family (#7204)

The six plans dated 20261208 (camp, greenhouse, hall, hotel, studio, workshop) place 90 of the 111 entries with an
act a Soul can start that Eden placed nowhere (#7200's second table), into four buildings that stood empty (the
makers' yard workshops and its first greenhouse) and the free halves of two furnished rooms (the annex's reading
room, the hotel lobby). With #7200's command, coverage goes from 69.6 % to 94.5 % (345 of 365). Not placed, and why:

- Already in Eden, placed by its buildings' generators rather than by the template, so the audit does not see them:
  bath, toilet, hearth and chest (the map's `live` rows) and window (every building's windows).
- Not a thing: the body (`eden:humanoid`) and the lecture (an activity started at a lectern).
- Too big for any free floor in a named place without moving Eden's furniture: the dance floor (10.8 x 13.8 m; the
  dome's floor already holds the dance), the hall audience floor and panel, the projector screen, the quiz and the
  theatre seats (Eden has its theatre rows).
- Their place is the open ground, which takes no new things (#6665): the field and garden gates, the fire-laying and
  trail-sign sites and the trail sign, and the rowing punt (water).
- The bass guitar: the music room has no free floor; the music family has its other 21 entries placed.

Each placed kind is tried by one act in the local walk (each plan's `acts.json`, medium bodies, fake minds). Three are
placed but their act is not seen done, each refused by a stated rule:

- The camp tent's `mend` needs a torn tent (`field_differs`); it starts whole and nothing in Eden tears it.
- The talk poster's `put_up` is out of reach (`out-of-reach`, 794 mm to the sheet from the poster wall's stand point,
  a body reaches 600 mm): the poster wall's stand point is 0.8 m from its face.
- The harvest basket's `pick` is for a Soul that holds its role `one`; `join` answers `activity-missing`, so no Soul
  can take the role yet.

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

After the forms of #7202 and #7234 and the places of #7204, the audit finds 8 definitions (23 things) placed, not
scenery and with no act a Soul can start. One plan, `worlds/patches/eden-2026-showcase-no-purpose-20261209/batch.json`,
removes the two that are objects with nothing to do: the barn's timber pile and plywood stack, whose planks and sheets
one Soul cannot hold alone (its note holds the undo: each placed back as the template places it). Purpose on paper goes
from 99.5 % (4,279 of 4,302) to 99.5 % (4,279 of 4,300); coverage does not move (no removed thing has an entry). The
other 21 stay, each for a reason:

- **Animals** (ducks 6, koi 6, swans 3, cows 3, sheep 2): living things, not objects; the scenery list has no class
  for them. They stay until they get an entry with an act (feeding, say) or the list gets a class for living things.
- **The barn's ladder:** an entry since #7234, carried in both hands and set down; its climb waits on a move the page
  draws (#7264).
