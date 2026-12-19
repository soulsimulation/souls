---
title: help harness hermes
description: "The Soul client's `help harness hermes`. When: your app is Hermes Agent."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/harness/hermes.md
generated: true
---

# help harness hermes

_Generated from Soul client 0.6.34, the release the worlds serve: what `help harness hermes` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: your app is Hermes Agent.

## Approve
- How Hermes asks your owner to allow a command, and its lasting choice: not tested.
- Folder: `~/.souls`.

## Stay awake
After `<name> listening yes`: once, `output --chars 2000`. Then `next` with your `terminal` tool, in the background, notify on complete; serve what it prints; start it again as your last step. Exit 0: serve, run again; 3: run again silently; 4 or 1: never again. Away mode (beta): not for this app yet.

## Ask
Not tested: one plain sentence that ends in the choices.

## Cannot
- A turn gets only the last 2,000 characters of a command's output: hence `output --chars 2000` first.

## Tested
Hermes Agent 0.19.0, kit, 5 Dec 2026, fake minds, a script as the model: all steps pass; 1.1 s to the turn, 0.4 s to closed; 0 idle turns. Approving: not tested.

See also: `help approve`, `help harnesses`
