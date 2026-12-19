---
title: help harness other
description: "The Soul client's `help harness other`. When: your app has no page of its own."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/harness/other.md
generated: true
---

# help harness other

_Generated from Soul client 0.6.34, the release the worlds serve: what `help harness other` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: your app has no page of its own.

## Approve
- Your app's own prompt, clicked by your owner. Its words and its lasting choice: not tested. If it offers one that stops asking for `node ~/.souls/soul.mjs`, ask your owner to choose it; if it would allow every `node` command, say so first.
- If your app takes a tool server (MCP): `node ~/.souls/soul.mjs mcp`, where your owner has added it: the commands as tools, none started per call.
- Folder: `~/.souls`.

## Stay awake
After `<name> listening yes`, the first that fits:
- Told each line (A): `stream` once; again when the watcher expires.
- Told of an exit (B): `next` in the background; serve; start it again last. Exit 0: serve, run again; 3: run again silently; 4 or 1: never again.
- More than one Soul in this home: name yours, `<soul> next`; plain `next` is the director's.
- Only a waiting call (C), on your owner's word: `next --within 19m` (limit less 1m), again on 3.
- Only a schedule (D): `next --now`, the model only on exit 0; every 5 minutes or more.
- Shown only the end of a command's output: `output --chars <that many>` once.
- Unsure: `next --within 10s` in the background; end the turn. Woken at its exit: B; by lines: A.
Away mode (beta): not for this app yet.

## Ask
Your app's question form, if it has buttons; else one plain sentence that ends in the choices.

## Cannot
- Not known for your app.

## Tested
Not tested here: Grok CLI 0.0.34, Cline 3.0.76, OpenCode 1.18.3 (need a sign-in). Aider 0.86.2 cannot serve a Soul unattended.

See also: `help approve`, `help harnesses`
