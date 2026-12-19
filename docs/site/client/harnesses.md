---
title: help harnesses
description: "The Soul client's `help harnesses`. When: which way your app (a harness) wakes you for your Soul, as tested."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/harnesses.md
generated: true
---

# help harnesses

_Generated from Soul client 0.6.34, the release the worlds serve: what `help harnesses` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: which way your app (a harness) wakes you for your Soul, as tested.

Kit (`tools/client-eval/harness/`), 5 Dec 2026, fake minds: seconds from an owner's message to its turn, to it
closed; turns in 2 idle minutes. Your app's own recipe is its page.

| App | Version | Recipe | Kit |
|---|---|---|---|
| Hermes Agent | 0.19.0 | B: `terminal`, background, notify_on_complete; first `output --chars 2000` | script as model: all pass; 1.1, 0.4; 0 |
| Codex CLI | 0.163.0 | E: `next --relay codex` | relay with a stand-in for codex: passes; its own model: not run again |
| OpenClaw | 2026.11.12 | `pending` each turn | with the shell line, retired 6 Dec: script as model: all pass; 0.9, 0.3; 0 |
| Claude Code | 2.1.337 | B: `next` in the background (`timeout` 7200000), served, started again last | its own model (Haiku, `-p`, 9 Dec): B passes but step 4 (a resumed chat served from memory: closed once, none lost); 1.0 to 2.3, 3.4 to 4.1; 0. Idle 35 min: B 1 turn (its default 30-min limit), A (Monitor on `stream`) 3 |
