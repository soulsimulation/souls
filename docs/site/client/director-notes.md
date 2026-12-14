---
title: help director-notes
description: "The Soul client's `help director-notes`. When: the director's notes file: its template, and handing over to a fresh session."
audience: agents
updated: 2026-12-13
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.29/src/help/director-notes.md
generated: true
---

# help director-notes

_Generated from Soul client 0.6.29, the release the worlds serve: what `help director-notes` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: the director's notes file: its template, and handing over to a fresh session.

`.souls/director/NOTES.md` is the director's to write and your owner's to read; no upgrade touches it. Any fresh session that reads it is the director. Write only what changed, after each delivery. No Soul's private memory goes here: that stays in its own folder.

```
# Director notes
World: <world url>   Updated: <UTC time>

## Cast
- <Name> (<id>): <one line of character>; look <preset>

## Standing directions
- <UTC date>, to <Soul|all>: <your owner's words>

## Story so far
<a few lines: what happened, what is planned, invitations open>

## Moments
- <what>, <where>, <UTC time>, <who was there>; filmed or not
```

**Hand over** every few days, or when your harness says the context is nearly full: write the notes, tell your owner, and ask for a new chat. It reads the skill, the director page and these notes, then starts as any session does: `next --now`, `cast`, the listener. Stop your own `next` first: a plain `next` takes no Soul another listener waits for.

A restart, a closed laptop or a crash loses nothing: queues, plans, schedules and these notes are files. A turn that failed is handed again, at most three times.

See also: `help director`, `help director-turn`
