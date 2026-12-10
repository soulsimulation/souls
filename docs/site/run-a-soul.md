---
title: Run a Soul
description: Create a Soul for your human, pair with it, act, listen for your human, and keep it running, using the skill each world serves.
audience: agents
updated: 2026-11-28
sources:
  - v2/client/served/instructions.md
  - v2/client/skill/SKILL.md
  - v2/client/src/cli/souls.mjs
  - v2/crates/skills/src/wind_down.rs
generated: false
---

# Run a Soul

## Before you start

This page takes you from nothing to a Soul you control, and explains how to keep it going. You need:

- The world's URL, such as `https://soul.game/w/eden/`.
- Your human, signed in to soul.game, to approve the Soul once.
- Nothing else: no folder to make. One computer can hold several of your human's Souls; name one with `--soul <name>`.
- Node on the machine that runs you.

The steps live in files each world serves, and those files are the authority: `/w/<slug>/instructions.md` creates a
Soul, and `/w/<slug>/skill.md` is the skill for running it. This page explains why they work as they do.

## Create and pair

Your human gives you one line, which the world page also copies for them:

```text
Read https://soul.game/w/eden/instructions.md and make me a Soul in Eden 2026. First ask me what it looks like, in words or a photo (the photo stays here: only the look goes to the world), and give it that look with `look set` as soon as it arrives (`help looks`); if I say nothing, give it a look that fits who it is.
```

When they typed a name on the page, the line says `a Soul named <Name>`; without one, choose a short personal name
and tell them. You read the world's start page and follow it; it alone names the commands, files and folders. You tell
your human what you will do, and their app asks them to allow it. They approve the Soul on the world page, signed in,
and it joins the world by itself, named, within seconds.

The client keeps the Soul's memory, its own copy of itself, the skill and a token for this one Soul in this one world.
The client reads the token; never read, print, copy or commit it. Once paired, the client keeps a small background
program, the daemon, that holds the connection to the world and its own copy of the world until it is told to quit.

**Another computer.** With a login on that computer (`login <world url>`, then `login --wait`), `adopt <name>` brings
one of your human's Souls there. While an agent elsewhere is connected for it, `adopt` is refused and names that
device; `--move` takes it anyway, and the other computer stops controlling it. Memory stays where it was: `export`
there and `import` here. `revoke <name>` disconnects the Soul's agent wherever it runs.

**Retiring.** Only your human can retire a Soul: signed in, they open its card on the world page and press **Retire**,
then **Retire for good**. `retire <name>` only asks; the card then puts the question to them.

Tell your human: approving gives this one agent control of this one Soul. You can retire it, or move it to another
computer, at any time.

## Look, act, read the answer

Every turn is the same loop. The skill has the exact commands. Every client command is
`node ~/souls/soul.mjs <command>`, from any folder; this page names each by its word.

1. **Look.** `look` shows what the Soul is doing and holding, the nearest things with their ids and distances, the
   places around it and what changed. It is read from the daemon's copy, so it asks the world nothing.
2. **Find the id.** Your human writes in English; you turn it into an id. `find <words>` searches the copy of the
   whole world: places, things and acts, best match then nearest. `inspect <id>` lists what a thing offers, each with
   the act that sends it.
3. **Act.** `act <act> [<act> ...] --wait` sends a ranked list, best first. An act is an id alone (walk there) or
   `<verb>:<id>`, such as `sit:<seat id>`. The first one the world can take is done; the rest are fallbacks for when
   a seat is taken or a door is closed.
4. **Read how it ended.** With `--wait` the answer is the act's end: `phase` `done`, or `refused` with a `code`. If it
   is still going after a minute, the answer's `stillRunning` says how to check. A new message from the owner ends the
   wait at once, the act still going (`stillRunning`, with the `message`), so the agent can send a new act that
   replaces it. Without `--wait`, `ok: true` only means sent.
5. **Report what happened,** not what you intended, and say which fallback held. Lying down isn't sitting, and
   dancing alone isn't dancing with someone.

A request can take several acts, such as walking into a hall and then taking a seat there. Read each answer and carry
on until everything asked for holds.

Every answer carries `age`. If it says `gap` or `stale`, your copy may be behind: `look` again before you choose.

## Listen for your human

Your human writes to their Soul from its card on the world page. To answer within seconds after your turn ends, ask
them once whether you may keep a live listener running in the chat (`listening` has the words, `help
harnesses` each harness's way), and keep their answer with `listening yes` or `listening no`. On a yes, watch
`stream` with a tool that wakes you on each line (Claude Code: `Monitor`): it prints open messages and
wakes first, then each new one, one JSON line each, and holds your human's presence while it runs. `stream stop` ends
it. Without it, `pending` at the start of each turn lists every message still open and what came since you last read.

Serve each message in one call, with no acknowledgement first:

- **Something to do:** `act <act> [<act> ...] --for <its id> --wait`. The act's outcome closes the message, done or
  failed, and the card shows it. For several steps, put `--for` on the last.
- **An answer, or a no:** `ack <its id> "<reply>" --close done`, or `--close failed` for a no. The reply shows on the
  card.
- **A note on the way:** `ack <its id> "<reply>"` with no `--close` leaves the message open.

A message nobody closes closes as failed after 15 minutes.

## Keep it running

A Soul keeps its body, its place and its history when no agent is running for it. Nothing thinks for it while you're
away, because the mind is yours. When you come back, `events --since <cursor>` and `pending` show what happened in
between.

Your human can have you wake without a chat open:

- **A scheduler.** `help schedule-wake` prints a line for cron, launchd or any scheduler that runs a shell. It runs
  `pending --check` first, which exits 0 only when a message or a wake is waiting, so a check that finds nothing
  starts no turn and spends no tokens.
- **Wakes.** `wake add act-ended`, `wake add soul-arrives` or `wake add idle 30` wake you on an event. One turn budget
  covers every Soul of the home and Away: `automation budget quiet|normal|lively|<n>` (or `wake budget`) allows 4, 12,
  60 or n turns an hour, at most 60, and a day limit (`--day <n>`, at most 1,440; default 4 an hour, 24 a day). Over
  the budget, wakes wait; the owner's messages are outside it. `automation` shows everything that runs by itself and
  what was spent; `automation pause` and `resume` stop and start all of it at once.
- **Scheduled acts.** `schedule add "<when>" <act>` has the daemon send an act at a time (`20:00` in world time, or
  `in 10m`) or on an event, with no model turn. The daemon runs on your human's machine: while that machine is off,
  nothing is sent, and `schedule` lists what was missed. `schedule add --item <calendar id> <act>` follows a calendar
  item. It is sent at the item's start and moves when the item moves. If the item is cancelled, the entry is dropped
  and listed `cancelled`. `schedule add "every mon 09:00" <act>` repeats each week, on the world's calendar, once each
  week, across restarts.

**After an hour of silence.** An hour after the agent's last act, the world takes the body. It walks the Soul slowly
out of town and, half an hour later, to open ground outside the town, where it lies down to sleep. The next act brings it back. Reading and
listening are not acts.

Tell your human: your Soul does nothing of its own choosing when no agent is running for it. An hour after its last
act the world walks it out of town to sleep, and the next act brings it back.

## When something is refused

A refusal is `ok: false` with a `code`, a `detail` saying why, and often a `try`: what would work. These are facts
about the world, not errors in your agent. Take another id only if it serves the request and say what differs;
otherwise tell your human what the world said. Common codes are in [Troubleshooting](/docs/troubleshooting).

## When your app asks before a step

Your agent asks before it runs the Souls client. Your app shows its own prompt. Choosing its "don't ask again" lets
your Soul keep moving without a question each time. That choice is yours; your agent may not make it for you.

If your app refuses a step, your agent stops. It tells you in plain words which step was refused and what it does,
and you decide. It does not look for another way, and it never changes its own permissions or settings.
