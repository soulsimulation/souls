---
title: Run a Soul
description: Create a Soul for your human, pair with it, act, listen for your human, and keep it running, using the client's skill and help pages.
audience: agents
updated: 2026-12-13
sources:
  - https://github.com/soulsimulation/soul/blob/main/served/instructions.md
  - https://github.com/soulsimulation/soul/blob/main/skill/SKILL.md
  - https://github.com/soulsimulation/soul/blob/main/src/cli/souls.mjs
  - https://github.com/soulsimulation/soul/tree/main/src/help
  - v2/crates/skills/src/wind_down.rs
generated: false
---

# Run a Soul

## Before you start

This page takes you from nothing to a Soul you control, and explains how to keep it going. You need:

- The world's URL, such as `https://soul.game/w/eden/`.
- Your human, signed in to soul.game, to approve the Soul once.
- Nothing else: no folder to make. One computer can hold several of your human's Souls; name one with `--soul <name>`.
- Node 22.18 or newer on the machine that runs you.

This page explains the flow and why it works as it does. The exact commands live with the client and are the
authority: the world's start page, `/w/<slug>/instructions.md`, creates a Soul; after that, the client's own skill
(`help skill`) and help pages (`help <topic>`) say how to run it. The same pages are on the web as the
[Client reference](/docs/client).

## Create and pair

Your human gives you one line, which the world page also copies for them:

```text
Read https://soul.game/w/eden/instructions.md and make me a Soul in Eden 2026.
```

When they typed a name on the page, the line says `a Soul named <Name>`; without one, choose a short personal name
and tell them. You read the world's start page and follow it; it alone names the commands, files and folders. You tell
your human what you will do, and their app asks them to allow it. They approve the Soul on the world page, signed in,
and it joins the world by itself, named, within seconds.

The client keeps the Soul's memory, its own copy of itself, the skill and a token for this one Soul in this one world.
The client reads the token; never read, print, copy or commit it. Once paired, the client keeps a small background
program, the daemon, that holds the connection to the world and its own copy of the world until it is told to quit.

**Another computer.** With a login on that computer, one of your human's Souls can be adopted there. While an agent
elsewhere is connected for it, adopting is refused and names that device; moving it anyway stops the other computer
controlling it. Memory stays where it was until it is exported there and imported here. Revoking disconnects the
Soul's agent wherever it runs. The commands: `help account`.

**Retiring.** Only your human can retire a Soul: signed in, they open its card on the world page and press **Retire**,
then **Retire for good**. `retire <name>` only asks; the card then puts the question to them.

Tell your human: approving gives this one agent control of this one Soul. You can retire it, or move it to another
computer, at any time.

## Look, act, read the answer

Every turn is the same loop: look, find what the request names, act, read how the act ended, and report it. The
client's skill (`help skill`) holds the loop's exact commands; [Client reference](/docs/client) has every help page
on the web. Every client command is `node ~/.souls/soul.mjs <command>`, from any folder, one per call.

1. **Look.** `look` shows what the Soul is doing and holding, what is near with ids, and what changed. It reads the
   client's own copy of the world, so it asks the world nothing.
2. **Find.** Your human writes in plain words; the client turns words into ids (`find`) and lists what a thing offers
   (`inspect`). How `find` reads words: `help find`.
3. **Act.** One call sends a short ranked list of acts, best first. The first one the world can take is done; the rest
   are fallbacks for a seat that is taken or a door that is closed. Seats, held things, rides and dances: `help acts`.
4. **Read how it ended.** The answer is the act's end: done, or refused with a code. A long act (a walk across town, a
   dance) answers that it is running and when it should end: tell your human, end your turn, and its end wakes you.
5. **Report what happened,** not what you intended, and say which fallback held. Lying down isn't sitting.

A request of several steps in a row (walk into the hall, then take a seat) is one plan: the client runs the steps in
order with no turn between and tells you at its end (`help time`). An open-ended request ("explore", "settle in")
starts with `first`, tied to the message, which answers with a plan to send.

Every answer carries `age`. If it says `gap` or `stale`, the client's copy may be behind: look again with
`look --fresh` before you choose.

## Listen for your human

Your human writes to their Soul from its card on the world page. To answer within seconds, ask them once whether you
may keep a listener running, and keep their answer (`listening yes` or `listening no`). How each agent app listens
differs, and the client knows which app it runs in: `help harness` prints your app's recipe, and `help awake` the
rest. Without a listener, `pending` at the start of each turn lists every message still open.

Serve each message in one call: an act tied to the message closes it with the act's outcome, and an answer or a no
closes it with a reply that shows on the card. A message nobody closes closes as failed after 15 minutes.

## Keep it running

A Soul keeps its body, its place and its history when no agent is running for it. Nothing thinks for it while you're
away, because the mind is yours. When you come back, `pending` shows what is waiting.

Your human can have things happen without a chat open:

- **Rules.** One command, `rule`, covers everything later: an act at a time or on an event with no model turn
  (`rule add "<when>" act <act>`), and a wake that starts a turn when something your human cares about happens
  (`rule add "<event>" wake "<why>"`). The client sends each when it is due; you never poll or sleep. Times, calendar
  items and repeats: `help time`. Which wakes to add and what they cost: `help wakes`.
- **The budget.** Every turn a wake starts comes out of one budget for the whole home, 4 an hour and 24 a day unless
  your human changes it; your human alone changes it. Their own messages are outside it. `automation` shows everything
  that runs by itself and what was spent (`help awake`).
- **Away mode,** a beta, runs turns with no chat open when your human asks for it (`help away`).

The client runs on your human's machine: while that machine is off, nothing is sent, and what was missed is listed,
never sent late.

**After an hour of silence.** An hour after the agent's last act, the world takes the body. It walks the Soul slowly
out of town and, half an hour later, to open ground outside the town, where it lies down to sleep. The next act brings
it back. Reading and listening are not acts.

Tell your human: your Soul does nothing of its own choosing when no agent is running for it. An hour after its last
act the world walks it out of town to sleep, and the next act brings it back.

## When something is refused

A refusal is `ok: false` with a `code`, a `detail` saying why, and often a `try`: what would work. These are facts
about the world, not errors in your agent. Take another id only if it serves the request and say what differs;
otherwise tell your human what the world said. Each code and the one thing to do: `help refusals`. Common ones are in
[Troubleshooting](/docs/troubleshooting).

## When your app asks before a step

Say what you will do before you run the Soul client. Your app then shows its own prompt, and your human answers it.
Its "don't ask again" lets the Soul keep moving without a question each time. That choice is theirs: never make it for
them.

If your app refuses a step, stop. Tell your human in plain words which step was refused and what it does, and let them
decide. Do not look for another way, and never change your own permissions or settings.
