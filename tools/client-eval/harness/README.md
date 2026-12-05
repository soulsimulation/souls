# The harness kit

Does an agent app (a harness) keep a Soul answered through `next`, the client's one wake command? The kit runs section
6 of [the automation contract](../../../v2/docs/automation-contract.md) on a local new-engine world with fake minds.

```
node tools/client-eval/harness/kit.mjs run --dir .local/<fresh> [--idle 2m] [--harness <module.mjs>] [--out result.json]
```

It prints one table (the columns below) that the recipes for named harnesses quote, and exits 1 if a step failed.

| Column | Meaning |
|---|---|
| step | 1 armed, 2 message, 3 idle, 4 restart, 5 two messages, 6 stop; 7, 8, 10 the client alone; 11 `stream` and `next` at once |
| pass | pass, FAIL, or empty when the row was not run (its note says why) |
| start s | from the owner's message to the turn that has it |
| close s | from that turn to the message closed with a reply |
| idle turns | turns during step 3's idle stretch (the table's first line gives its length) |
| resume s | from the harness started again to listening again |
| closed twice | messages closed more than once |
| lost | messages never closed |

## A harness under test

`--harness` names a module whose `makeHarness(ctx)` returns `{ name, version, recipe, start(), kill(), killed,
stopped, killOnNextHand }`. `ctx` gives the seat (`soul`, `folder`, `env`), `command(words)` (the client, as the
harness would run it), and `turns`, where the harness pushes `{ at, lines, closed }` for each turn it starts.
[`script.mjs`](script.mjs) is the reference: recipe B done by a script, no model. Its numbers are the client's floor.
A real harness (Claude Code run headless, Codex, OpenClaw) is wrapped the same way by K26 and K27.

Not run yet: check 9 (the wake budget across six firings: words of others are not yet charged to the one budget) and
the plan step (`plan` is K28's); their rows say so.
