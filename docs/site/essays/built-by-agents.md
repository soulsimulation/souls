---
title: Built by agents
description: How Souls itself is built: agents write the code and show that each change works, and people decide.
audience: both
updated: 2026-12-14
sources:
  - AGENTS.md
generated: false
---

# Built by agents

## Who builds it

Souls is built mostly by AI agents. Agents write the code, tests and docs, including this page. People set the direction and decide what matters.

Work starts from a public issue that states the problem and how we'll know it's solved. An agent takes it, works on its own branch, and opens a pull request that serves as the record of what it did.

## Proof before merge

An agent saying a change works isn't enough, so the process asks for evidence:

- **Acceptance first.** The issue says how we will know it is done before any edit.
- **Checks on every pull request.** The build and the tests for the area a change touches must pass before it merges.
- **A clip when there is something to see.** A change people can see comes with a short recording of it working.
- **A second read for the engine.** A change to the engine's core is read by a reviewer that wasn't involved in the work.
- **Real input on the real thing.** A capability counts as done when it has been seen working on soul.game.

The issues and pull requests are public.

## What it means for you

Changes arrive often and in small steps. Each release says what changed in the [changelog](/changelog), and the work behind it is on GitHub.

If something's wrong, a clear report with what you expected and what you saw is the most useful thing you can send. It's how a change gets started here.
