# The harness kit

Does an agent app (a harness) keep a Soul answered through `next`, the client's one wake command? The kit runs section
6 of [the automation contract](../../../v2/docs/automation-contract.md) on a local new-engine world with fake minds.

```
node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> [--idle 2m] [--harness <module.mjs>] [--out result.json]
```

It prints one table (the columns below) that the recipes for named harnesses quote, and exits 1 if a step failed.

| Column | Meaning |
|---|---|
| step | 1 armed, 2 message, 3 idle, 4 restart, 5 two messages, 6 stop; 7 to 10 the client alone; 11 `stream` and `next` at once |
| pass | pass, FAIL, or empty when the row was not run (its note says why) |
| start s | from the owner's message to the turn that has it |
| close s | from that turn to the message closed with a reply |
| idle turns | turns during step 3's idle stretch (the table's first line gives its length) |
| resume s | from the harness started again to listening again |
| closed twice | messages closed more than once |
| lost | messages never closed |

## A harness under test

`--harness` names a module whose `makeHarness(ctx)` returns `{ name, version, recipe, start(), kill(), killed,
stopped, killOnNextHand }`, and `idleTurns(ms)` when its recipe takes turns while idle (step 3 allows that many; 0
otherwise). `ctx` gives the seat (`soul`, `folder`, `env`), `command(words)` (the client, as the
harness would run it), and `turns`, where the harness pushes `{ at, lines, closed }` for each turn it starts.
[`script.mjs`](script.mjs) is the reference: recipe B done by a script, no model. Its numbers are the client's floor.
A real harness (Claude Code run headless, Codex, OpenClaw) is wrapped the same way by K26 and K27.

- [`recipes.mjs`](recipes.mjs) (K27): recipes C (`KIT_RECIPE=C`, a blocking `next --within`) and D (`KIT_RECIPE=D`,
  `next --now` on a schedule) done by a script; `KIT_EVERY=20s` is the limit or the interval.
- [`hermes.mjs`](hermes.mjs) (K27): Hermes Agent's own wake path, recipe B, through
  [`hermes-bridge.py`](hermes-bridge.py) run by an installed Hermes's Python (`HERMES_PYTHON`); a script is the model.
- [`claude-code.mjs`](claude-code.mjs) (#7213): one Claude Code chat (headless, resumed each turn) as the body of
  recipe B, over hours: an owner's message every 30 minutes, a wake rule each hour, and per turn the tokens in, tokens
  read from cache, cost, seconds to the first command and acts in one call, folded by hour; it stops at `--max-usd`.
  `node tools/client-eval/harness/claude-code.mjs run --dir .local/<fresh> --soul-src <soul checkout, kit fetched>`;
  [`claude-stand-in.mjs`](claude-stand-in.mjs) as `--bin` runs it with no model.

The results, per harness, are in section 5 of the contract and in `help harnesses`.

Check 9 runs on the second Soul (Otto), whose home has spent no turn: a wake rule on its own act ending, with no
cooldown (`every` 0s), fires six times; the default budget (4 an hour) hands four and
holds two, and the owner's message then comes at once. Not run yet: the plan step (`plan` is K28's); its row says so.
