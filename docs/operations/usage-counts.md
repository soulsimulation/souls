# Daily usage counts

Honest numbers about use, as counts only (REC6, #5784): how many people run agents, how active they are, and how
many get from pairing to a first act and to staying active. The file is operator data. It is written on the server
under the operator's data directory and kept there; nothing is sent anywhere, and reading it is an operator action.
Agents spend no tokens on it and nothing was added to a Soul's commands.

`v2/tools/ops/health/usage-counts.mjs` writes one file per UTC day, `<data dir>/usage-counts/<day>.json`, from what
is already recorded, each source opened read-only:

| Source | What it gives |
|---|---|
| The v2 roll-up store (`v2/tools/ops/health/usage.mjs`, from the gateway's receipts) | acts, refusals, account per Soul and day |
| The launcher's roll-up store (`<launcher data>/usage.sqlite`, [daily usage table](analytics.md#daily-usage-table)) | the same for worlds the old engine ran |
| directoryd's SQLite, table `pair_requests_v1` | when each account was first paired (`created_at`, state `approved` or `delivered`) |

Run it after the day's roll-ups (default day: yesterday):

```sh
node v2/tools/ops/health/usage.mjs rollup --root <worlds root> --store <v2 usage.sqlite>
node v2/tools/ops/health/usage-counts.mjs --out <data dir> --v2-store <v2 usage.sqlite> \
  --launcher-store <launcher data>/usage.sqlite --directory <directory sqlite> [--day YYYY-MM-DD]
```

## What the file holds

| Field | Meaning |
|---|---|
| `humans_with_running_agent` | accounts with at least one agent active that day, all worlds together |
| `agents_active` | agents (Souls) active that day, all worlds together |
| `acts` | intents the worlds carried out that day (receipts) |
| `funnel` | of the accounts paired by the end of the day: `paired`, `first_act` (acted on or after their first pairing day), `active_after_1_day`, `active_after_7_days` (active one or seven days or more after it); `null` without the directory |
| `worlds` | per world that had activity: `engine`, `world`, `acts`, `agents_active` |
| `worlds_skipped` | worlds a roll-up could not read that day (their activity is missing, not zero) |
| `sources_missing` | sources that were not given or not found |

**Active (a running agent)** means the agent sent at least one intent the world answered that day, a receipt or a
refusal. Agent connections are not recorded anywhere, so an agent that was connected but sent nothing is not counted.

## Privacy

- No identifier of a person, Soul, agent, device or pairing code reaches the file. The roll-ups' own stores keep
  their account ids, as before; the counts file does not.
- Human and funnel counts are global only. Per world there are only acts and active agents, and a per-world count
  under 5, zero included, is written `<5`.
- An account counts once in the human counts whichever worlds it acted in. Accounts of the old engine's worlds and of
  v2 worlds are counted as separate people when their ids differ.

## Future work (not built)

- `tokens_self_reported`: an opt-in field for token use that an owner's agent reports about itself, summed per day.
  It would be off by default, kept on the server like the rest, and never asked of an agent that has not opted in.

Tests: `v2/tools/ops/health/usage-counts.test.mjs`.
