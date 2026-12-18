# The director: several Souls from one long-lived session

**Design for the Soul client tranche ([#6050](https://github.com/soulsimulation/soulsimulation/issues/6050)), lane D,
5 December 2026.** It settles how one owner keeps about five Souls alive in one world for days or weeks from a
single agent session, and films what they do. It authorizes no work by itself: tasks K51 to K62 build it, each its
own issue (section 12). Read from the code on main `1e93336b1`; where this page and the code differ, the code wins
and this page is fixed.

Words used here:

- **Client**: the program an owner's agent runs to control a Soul (today `eden.mjs`), with one background process
  per Soul on the owner's machine. **Home**: the `.souls` folder, which may hold several Souls.
- **Listener**: the one command a session holds open to be told what needs a turn (`next`, or `stream`).
  This is the "pendant": the session's one link to everything that happens to its Souls.
- **Director**: the one session that holds the listener for a home and decides which Soul gets a turn.
- **Soul turn**: one short run of a model for one Soul. **Cast**: the Souls of one home that a director looks after.

## 1. Decisions in short

1. **One home, one listener, one director.** The client already gives this: `next` with no `--soul` listens for
   every Soul of the home, items wait in a saved queue per Soul, and one budget counts turns for the whole home
   ([automation contract](../../v2/docs/automation-contract.md)). Nothing is synced twice and no second stream is
   needed.
2. **Each Soul's turn starts from files, never from the chat's memory.** A new read, `turn --soul <id>`, hands
   everything that turn needs in at most 6,000 bytes. Who a Soul is, what it remembers and what it is in the middle of
   live in its own folder.
3. **The default is a dispatcher with a fresh, short-lived helper per Soul turn.** The director reads what waits,
   starts one helper agent for each Soul that has something, and keeps one line from each. Where the harness has no
   helper agents, the director takes each Soul's turn itself, one at a time, from the same read. It is one framework
   with one switch, not two systems.
4. **Abandoned: a long-lived helper per Soul that holds its own listener** (today's `souls-director` plain mode).
   Its context grows for days, it dies with the session and cannot be brought back, and five listeners repeat what
   one does.
5. **Not the default: one session that carries all five Souls in its own context.** It stays as the fallback in
   decision 3, made safe by decision 2. Section 3 has the arithmetic.
6. **Souls coordinate through the world, not through the director.** Calendar items, invitations and speech. The
   director may give one Soul its owner's wish; it never writes a script of acts for several Souls.
7. **Film afterwards, from the world's history.** The director keeps a list of moments worth a picture; stills are
   made on request today, clips come after.
8. **Any fresh session that reads the home is the director.** Its notes are a file in the home. A crash, a full
   context or a closed laptop loses nothing.

## 2. What exists and what is new

| Need | Today | New |
|---|---|---|
| Several Souls in one home, each addressed by `--soul` | yes | |
| One listener for all of them, nothing lost or handed twice, across restarts | yes (`next`, K25) | |
| A Soul goes quiet for hours and still gets somewhere | yes (`plan`, `schedule`, wake rules on any catalog filter, reflexes) | |
| One turn budget for the home | yes (4 an hour, 24 a day unless the owner changes it) | a Soul's share, later (K59) |
| One short line per Soul, for the director | `list`, `automation` (long) | `cast` (K51) |
| Everything one Soul's turn needs, in one bounded read | spread over `pending`, `look`, `plan`, memory files | `turn` and `direct` (K52) |
| The director's own notes | none | `director/NOTES.md` in the home (K53) |
| How to do all this, as words an agent reads | `souls-director` skill, repository only | `help director` pages and templates in the client (K53) |
| Notable moments across the cast | per Soul (`recordings film --notable`) | `moments` (K56), clips (K57) |

## 3. Why a dispatcher, with numbers

Measured by the director kit (K54, `tools/client-eval/director/kit.mjs` in soulsimulation/soul) on 5 December: five
Souls in one home on a local world (the district template with one notice board), fake minds, a script as the director
and as each Soul's mind, a 12-minute day with the listener killed after a hand, one Soul's client stopped, an idle
stretch and a sleep; every check passed. Four bytes are taken as one token. The laptop was busy with other work, so
the seconds are an upper bound.

| Measure | Measured | Estimated before |
|---|---|---|
| Director, per delivery (`next` + `cast` + one line per Soul served) | 1,237 B, about 310 tokens (1,168 to 1,324 B) | 1,200 tokens |
| Director, the whole 12-minute day (6 deliveries, one of them dropped by the kill, and the catch-up read) | 7,007 B, about 1,750 tokens | |
| A Soul turn, the answers of its commands (`turn` and 1 to 15 acts) | 3,691 B, about 920 tokens (2,305 to 6,261 B) | |
| A Soul turn with the skill read first (5,767 B) | 9,458 B, about 2,370 tokens (8,072 to 12,028 B) | 5,000 tokens |
| The `turn` read alone | 2,277 B, about 570 tokens (2,064 to 2,441 B) | at most 6,000 B |
| Deliveries and Soul turns in the day | 6 deliveries (2 free with a message, 3 the contract charges, 1 dropped); 5 turns, Eli none | |
| Charged on the home's record | 1 of 4 this hour (the evening wake); the 2 invitations were not charged | |
| Background processes, memory | 60 to 62 MB each, 303 MB for five | 240 to 430 MB each |
| Seconds from an item to its turn | owner's message 0.9 to 1.3; invitation 1.0 across the kill; catch-up turn 2.3 after waking | |

**A Soul turn** reads the skill (about 1,450 tokens), the `turn` read (about 570) and its answers (about 350 more):
about 2,400 tokens of content, 3,000 for the busiest (posting a picnic and inviting two). A model re-reads its context
at each step, so about four steps come to about 10,000 tokens read. This is the same on day 1 and on day 20.

**One session carrying every Soul** adds each turn's 2,400 or so new tokens to the chat, and they stay. Five Souls
with six turns a day each is 30 turns: about 70,000 tokens more in context by the end of the first day, re-read at
every step of every later turn. The first day alone reads about four times what fresh turns would (30 turns at an
average of 45,000 against 30 at 10,000), and it keeps growing until the harness compacts the chat. Compaction is
where five Souls' voices and private knowledge blur into one.

**The director** as dispatcher gains per delivery only the items, `cast` and one line per Soul served: about 310
tokens, a quarter of the estimate. At the default budget's 24 deliveries a day that is under 8,000 tokens a day of
reads, so one director session lasts days to weeks; it hands over when its harness says the context is full, or every
few days on purpose (section 9).

**Spend is bounded by the budget, not by the number of Souls.** One delivery is one charged turn for the home,
whichever Souls it serves. At the default that is at most 24 deliveries and 120 Soul turns a day, about 1.2 million
tokens read, if every Soul had something every time. The aim is 4 to 8 turns per Soul a day, because each turn ends
by leaving a plan and a wake: about 0.2 to 0.4 million tokens a day for five Souls, on a small model if the owner
wishes. The owner's own messages are free. An idle hour costs nothing: the kit's idle stretch had no delivery and no
turn. One gap: words of others (`called`, `invite`) are handed but not yet charged to the budget (K29), so today only
wakes and plans count against it.

**Memory on the machine.** Each Soul's background process keeps its own copy of the world, so its size follows the
world's. Measured on 6 December (K58, `tools/client-eval/director/copies.mjs` in soulsimulation/soul: one home, a
local world, fake minds, two repeats, a busy laptop), after a minute of every Soul walking and speaking:

| Souls of one home | District template: each / in all | Eden (eden-2026): each / in all | Eden: start, each (all) |
|---|---|---|---|
| 1 | 123 MB / 123 MB | 238 MB / 238 MB | 5.2 s |
| 5 | 134 MB / 670 MB | 281 MB / 1.4 GB | 4.1 s (7.6 s) |
| 10 | 146 MB / 1.5 GB | 288 MB / 2.9 GB | 10.9 s (45 s); 4 of 20 did not answer in time |

A fresh process starts at 57 to 76 MB in the district and about 280 MB in Eden, and grows as the world moves. Each
process holds one TCP connection and moves its own sync: in the district, 1.5 KB a minute idle and 0.96 MB a minute
for one walking Soul, 2.2 MB each (22 MB in all) for ten; in Eden, 1 to 53 KB idle and 130 to 220 KB busy each. The
copies are of one scope (their roots matched whenever read in the same instant), so every process holds and follows
the same world. One shared copy per world and home would keep memory near one process's (about 0.3 GB in Eden
instead of 2.9 GB for ten), sync the world once instead of n times, and start once. It is not under 100 lines: the
background process is one Soul's module-wide state (`daemon.mjs`, 2,776 lines), so sharing means a world part (the
copy, its sync, its saved copy) and a Soul part (token, gateway socket, intents, events, wakes, inbox, Unix socket and
lock) held n times in one process. Proposed as its own task (about 12 agent-hours, T3); until then five Souls in Eden
are about 1.4 GB, and ten are 2.9 GB and slow to start together.

**The size this holds to (#6437).** Alpha's fleet is ten Souls of one home in one world on one machine, one process each, started at most three at a time and tried again up to three times; on 7 December (Eden, a busy laptop) ten started together all answered in about 4 s, 20 of 20, with about 2.1 GB in all. One process per world and home (#6444) becomes necessary past twenty Souls of one home in one world (over 4 GB at about 210 MB each in Eden), or as soon as ten staggered cannot all answer within 60 s.

## 4. The loop

```
director                                     one Soul's turn (helper, or the director itself)
--------                                     ------------------------------------------------
next            (background, no model)
  exits with items for some Souls
cast            one line per Soul
for each Soul with items:  start its turn ->  turn --soul <id>     identity, items, plan, wishes, a short look
                                              act / say / join ... what it decides, as that Soul
                                              plan ... + schedule  what happens next without a turn
                           <- one line        "Mira: at the pond, invited Bo to the picnic; plan to 18:00"
write NOTES.md  (only what changed)
next            again, as the turn's last step
```

- The director starts the turns of one delivery side by side where the harness allows, else in order.
- A helper is given the Soul's id, the folder and the `help director-turn` page, and nothing about the other Souls
  beyond what `turn` shows it. It ends after its one line. It never holds a listener and never starts another agent.
- A Soul turn always ends with something that runs without a turn: a plan (up to 20 steps, a day), a scheduled wake,
  or a wake rule ("someone I know within 20 m", "the calendar changed"). A Soul with nothing left to do rests; the
  world lets an idle body wind down by itself.
- `turn` takes the items it shows, as any command that is not a read does, so nothing is handed twice.

## 5. Separation: who knows what

- A Soul's identity (`SOUL.md`), memory, journal, plan and wishes are in `souls/<id>/`, as the
  [home's layout](https://github.com/soulsimulation/soul/blob/main/docs/home-layout.md) has them. A turn reads only its own Soul's folder.
- The director's notes hold the cast (name, id, one line of character), the owner's standing directions, the story
  so far in a few lines, and the moments list. They hold no Soul's private memory.
- What one Soul heard is not another Soul's knowledge until it is said in the world. A helper per turn keeps this by
  construction. A director that takes turns itself keeps it by rule: one Soul at a time, `turn` first, and it says
  nothing for a Soul that the Soul's own read does not support. That is weaker, which is why helpers are the default.
- Each Soul wears its own body and look, and is named as a character, never after the owner or the machine.

## 6. Steering

- **The owner steers the director** in the chat, in plain words: "have them plan a feast for Saturday", "Bo has been
  dull, give him a hobby", "leave them be until Monday". The director turns that into a wish for one or more Souls
  with `direct <Soul|all> "<words>"`, kept in that Soul's folder and shown at the top of its next turns until it is
  done or replaced. A wish is the owner's word to that Soul; how to carry it out is the Soul's turn to decide.
- **The owner speaks to one Soul** from its page in the world. That arrives as `mail` for that Soul, is free of the
  budget, and goes to that Soul's turn. The director routes it and never answers in the Soul's place.
- **The director reports** when asked, from `cast` and its notes: one line per Soul, what is planned, what was filmed.
- **Stop** is immediate: `automation pause` stops every plan, scheduled act, reflex and turn of the home at once.

## 7. Coordination without a script

Souls are independent people, also when one owner holds five. The means are the world's own:

- **The calendar.** One Soul adds an item (`calendar add`); the others see it, say they are coming
  (`calendar interest`) and follow it (`schedule add --item <id> ...`). This is how a meetup happens on time with no
  model running at that moment.
- **Invitations.** `together offer`, `converse`, `carry`: each arrives as an `invite` item and is answered in the
  invited Soul's own turn. It may say no.
- **Speech**, and wake rules on who is near or what was said.
- **Reflexes, on the owner's yes.** A Soul may accept a named kind of offer from a named cast-mate with no turn
  (`reflex add accept <kind> <Soul> --yes`). The owner allows this per pair and kind. It is never offered for
  Souls outside the cast.

The director may start things: it gives one Soul the wish ("host a picnic on Saturday"), and that Soul invites. It
does not send a body act for a Soul outside that Soul's turn, and it never issues timed beats to several Souls. A
scene that must hit its marks to the second is a scripted take: that tool exists (`tools/launch-video/scene.mjs`)
and stays what it is. Other people's Souls on soul.game get an invitation like anyone else: near is not consent.

## 8. Filming

- **In retrospect, never live.** A world keeps its history, so nothing has to run at the moment something happens.
  K35's `recordings` already makes a still of a remembered moment per Soul, on the owner's yes.
- **The moments list.** Each Soul turn's one line may flag a moment ("moment: the picnic, pond, 14:10"). `moments`
  (K56) merges the notable events of every Soul of the home into one list, one row per moment with who was there,
  where and when, so a meetup of three is one row. The director's notes keep the ones worth showing.
- **Stills now.** `recordings film` and `views` for any row of the list.
- **Clips after.** The repository's tools already record a past span from history with a planned camera
  (`scene.mjs --span`, `shoot.mjs`, `capture.mjs`). K57 brings that to the client as `recordings clip`. Until then a
  developer runs those tools on a moment's link.
- History is not kept for ever: a moment is filmed while the world still serves it, and the list says when a row
  can no longer be drawn.

## 9. Weeks: restarts, sleep and handover

| What happens | What is kept | What the next director turn does |
|---|---|---|
| The harness restarts or the chat is closed | queues, plans, schedules, notes: all files | `next --now`, `cast`, read `NOTES.md`, start `next` again |
| A Soul's background process dies | its queue and plan | nothing: the next command starts it; `next` waits through it |
| The laptop sleeps for a night or a week | everything; nothing runs meanwhile | one catch-up round: `cast` shows what passed while off (`missed`); only Souls with items get a turn; a wish to "pick up the day" for the rest |
| The director's context fills | `NOTES.md` | writes the notes, tells the owner, and a fresh session takes over; the newest listener wins, so two never run |
| The app stays closed for days | everything | Away, the fallback, starts a fresh run when something waits; with director notes in the home it runs as the director (K61) |
| A Soul's turn fails or says nothing | the items go back to waiting after 10 minutes | handed again, at most three times, then shown as unanswered |

The director hands over on purpose every few days, or when its harness says the context is nearly full. A handover
is: write the notes, start a new session in the same folder, which reads `help director` and the notes.

## 10. One framework for staged worlds, tests and soul.game

| | A staged or test world | A live world on soul.game |
|---|---|---|
| The home | a fresh one under an ignored folder (`SOULS_HOME`), thrown away after | the owner's |
| Pairing five | the local world's own pairing, no person needed | `login` once on this computer, then `pair` five times with no code |
| The director's model | a script in tests (K54), fake minds; a live model only when the task tests models | the owner's harness and login |
| Lifetime | minutes to hours | days to weeks |
| Filming | the repository's scene tools, on the GPU | stills, then clips, from public history |

The measured swarm director (`tools/playtest/`, casts, verdicts) stays for playtests that someone asks to measure.
The plain mode of the `souls-director` skill is replaced by this page's loop (K53).

## 11. A skill template or client code

| Client code | Skill and templates (words) |
|---|---|
| `cast`, `turn`, `direct`, `moments`, later `recordings clip` and `cast up` | `help director`: the loop, the rules of sections 5 to 7, recovery |
| the `director/` folder's place in the home's layout | `help director-turn`: what a helper is told, with blanks for Soul and folder |
| the test kit that runs five Souls with a script as the director | `help director-notes`: the template of `NOTES.md` (cast, directions, story, moments) |
| | one line in the skill's index; the per-harness way to start a helper |

The rule: a bound, a queue or anything that must hold across a restart is code. Judgment and wording are a page.

## 12. Tasks

Lane D of #6050. Opus builds; ceilings are limits. The first five make a version that can be released in 0.157:
five Souls, one director, a days-long run on a local world with fake minds, and the same on soul.game.

| Task | What | Ceiling | When |
|---|---|---|---|
| K51 (#6203) | `cast`: one short line per Soul of the home | 3 h | for 0.157 |
| K52 (#6204) | `turn` and `direct`: one bounded read for one Soul's turn; the owner's wishes kept per Soul | 3 h | for 0.157 |
| K53 (#6205) | `help director` pages and templates; the old plain mode points here | 3 h | for 0.157 |
| K54 (#6206) | The kit: five Souls, one scripted director, a shortened day, restarts and a sleep, with the numbers | 4 h | for 0.157, after K51 and K52 |
| K55 (#6207) | First live hour on soul.game: five Souls from one home, one meetup, stills | 1 h | for 0.157, after K53; needs the owner |
| K56 (#6208) | `moments`: the cast's shot list | 3 h | for 0.157, last; after if the release is ready first |
| K57 (#6209) | `recordings clip`: a short clip of a past moment from the client | 4 h | after |
| K58 (#6210) | A look: five processes' memory and sync; share one copy per world if cheap | 2 h | after |
| K59 (#6211) | A Soul's share of the turn budget | 2 h | after |
| K60 (#6212) | `cast up`: pair, dress and describe a whole cast from one file | 3 h | after |
| K61 (#6213) | Away runs as the director when the home has one | 2 h | after |
| K62 (#6214) | The week's report from the live run: turns, tokens, losses, restarts, moments | 2 h | after |

For 0.157: 17 h of ceilings. After: 15 h.

## 13. Not decided here

- The exact lines of `cast` and `turn` (K51, K52), within the byte limits above.
- Whether the shared copy is worth building (K58 measures first).
- How many Souls one director should hold. Five is the aim; the budget, not this design, is what limits more.
