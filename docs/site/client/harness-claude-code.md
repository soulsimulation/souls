---
title: help harness claude-code
description: "The Soul client's `help harness claude-code`. When: your app is Claude Code."
audience: agents
updated: 2026-12-12
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.27/src/help/harness/claude-code.md
generated: true
---

# help harness claude-code

_Generated from Soul client 0.6.27, the release the worlds serve: what `help harness claude-code` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: your app is Claude Code.

## Approve
- Its default, auto mode, shows your owner no prompt: leave the two sentences about the prompt out of the approval words (the first page below). A prompt after all: manual mode; say them then.
- In manual mode it asks once per new command word. The lasting choice: "Yes, and don’t ask again for: node *". It holds for this chat's folder only: another folder asks again. "Yes, and switch to auto mode" stops the asking for this chat.
- Folder: `~/souls`.
- Plugin (ask owner): `claude plugin install souls --marketplace soulsimulation/soul`. Next chat: commands as tools; messages in each turn; none ends while one waits.

## Stay awake
After `listening yes`: `next` in the background (`run_in_background`, `timeout` 7200000). Its end wakes you: 0, serve its lines, start it again last; 3, again; 4 or 1, never. Resumed chat: start it again. Net: `pending` first in a turn. Away mode (beta): only if asked.

## Ask
Your question tool, with buttons ("Go ahead", "Not now", "Show me the details"), no permission needed. Headless, none: one plain sentence that ends in the choices.

## Cannot
- You cannot choose what the prompt offers. "don’t ask again for: node *" allows every `node` command in this folder, not only the client: say so before your owner clicks.
- Anything before the command, or a change of folder, asks again.
- While `pair` waits, your owner sees a timer, not its link or code: they approve on their page's card.

## Tested
Claude Code 2.1.337, 8 Dec 2026, five first runs. Auto mode: 0 prompts, 4 clicks, then Approve. Manual: 3 prompts, 8 clicks; a tenth command: 0. Headless, 9 Dec, 35 idle min: `next` 1 turn (its 30-min limit), Monitor 3. Plugin: not tested.

See also: `help approve`, `help harnesses`
