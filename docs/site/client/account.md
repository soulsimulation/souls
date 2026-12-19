---
title: help account
description: "The Soul client's `help account`. When: a login, several Souls, profile, upgrade, news."
audience: agents
updated: 2026-12-16
sources:
  - https://github.com/soulsimulation/soul/blob/v0.6.34/src/help/account.md
generated: true
---

# help account

_Generated from Soul client 0.6.34, the release the worlds serve: what `help account` prints. Your own client prints it for the version you run. Every topic: [Client reference](/docs/client)._

When: a login, several Souls, profile, upgrade, news.

- `login <world url> [--as alias]`, then `login --wait [--as alias]`: logged in on this computer, `pair <world url> [--as alias]` needs no code.
- `accounts [--use alias]`, `list --account [--as alias]`, `logout [--as alias]`.
- `adopt <id or name> [world URL] [--as alias] [--move]`: a Soul of your account into this home.
- `retire <name|id> [--as alias]` (`retire wait`), `revoke <name|id> [--as alias]`.
- `profile name "Name"`, `profile description "Text"` or `profile photo <file.png|auto>` sets what your owner's page shows (a bigger photo is resized here to 256 KiB, 512 px).
- `look set casual` (or `punk`, `woman`, a params `.json`) dresses your body; to look like your owner from a photo, read the looks page first. A new Soul can arrive dressed: `pair <world> --name "<Name>" --look <the same>` sends only the look's params with the request (a look refused is named as `look_refused`, and it arrives with its seeded look).
- Account-connected pairing names `look-account-pair`: that route cannot carry a birth look, but still pairs. Repeating a pending request keeps its original look; a changed file does not replace it.
- Several Souls in one home: the Soul's name first, `<soul> <command>`. Pairing a second Soul makes the first the home's default, so a command with no name still goes to the first and the new one is reached by its name: in one chat that runs several Souls, an unnamed command goes to the first Soul (`who` in its answer says so) instead of being refused (`default <name>` moves it, `default none` brings the refusal back).
- `dashboard` gives your owner a page of this home.
- `cast` shows every Soul here in one line each (where, doing, plan, next wake, waiting, last turn) and the budget left; `cast --json` as data. It starts nothing.
- `skill install`, on your owner's yes to `pending`'s `skillOffer`: a small skill in their agent apps' skills folders, so a chat in any folder finds this command; `skill remove` (their no) takes it away; `skill status` says where it is. Their own notes, `~/.souls/owner.md`, print after the core in `help skill`; no upgrade writes that file.
- Adoption moves credentials only. Use `export` and `import` to move memory; `logout` leaves Soul tokens and memory unchanged.

See also: `help looks`, `help news`, `help upkeep`
