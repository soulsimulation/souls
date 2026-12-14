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

On the world machine `souls-usage.timer` runs it each day at 01:30 UTC (#8161, `v2/tools/ops/units/souls-usage.service`):
first the v2 roll-up of yesterday into `/var/lib/souls/usage.sqlite`, then the counts into
`/var/lib/souls/usage-counts/<day>.json`, reading the launcher's roll-up (if the machine has one; it rolls up hourly) and
the directory's `accounts.sqlite`. The install lays and starts it, and each release's placement step lays its units
again and starts the timer if it is not running. `systemctl list-timers souls-usage.timer` shows its last and next run;
`journalctl -u souls-usage.service` its output. Without ssh, the `ops-check` workflow's `usage-counts` check, run from
main, says only whether a recent file is there (`present`, `stale` or `absent`). By hand, after the day's roll-ups (default day: yesterday):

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
| `soul_hours` | per Soul, the UTC hours of the day that held at least one answered intent (a receipt or a refusal), summed over Souls |
| `funnel` | of the accounts paired by the end of the day: `paired`, `first_act` (acted on or after their first pairing day), `active_after_1_day`, `active_after_7_days`, `active_after_30_days` (active one, seven or thirty days or more after it); `null` without the directory |
| `worlds` | per world that had activity: `engine`, `world`, `acts`, `agents_active`, `soul_hours` (`null` when its roll-up keeps no hours) |
| `worlds_skipped` | worlds a roll-up could not read that day (their activity is missing, not zero) |
| `sources_missing` | sources that were not given, not found or could not be read |
| `soul_hours_missing` | sources read whose roll-up keeps no hours (the launcher's, for the old engine's worlds), so their Souls add nothing to `soul_hours` |

**Soul-hours** come from the v2 roll-up's `hours` column: for each Soul and day, how many of the 24 UTC hours had a
receipt or a refusal in the gateway's receipts. A store made before the column gains it when the roll-up next opens
it; its earlier days hold 0.

**Active (a running agent)** means the agent sent at least one intent the world answered that day, a receipt or a
refusal. Agent connections are not recorded anywhere, so an agent that was connected but sent nothing is not counted.

## Privacy

- No identifier of a person, Soul, agent, device or pairing code reaches the file. The roll-ups' own stores keep
  their account ids, as before; the counts file does not.
- Human and funnel counts are global only. Per world there are only acts, active agents and Soul-hours, and a
  per-world count under 5, zero included, is written `<5`.
- An account counts once in the human counts whichever worlds it acted in. Accounts of the old engine's worlds and of
  v2 worlds are counted as separate people when their ids differ.

## Future work (not built)

- `tokens_self_reported`: an opt-in field for token use that an owner's agent reports about itself, summed per day.
  It would be off by default, kept on the server like the rest, and never asked of an agent that has not opted in.

Tests: `v2/tools/ops/health/usage-counts.test.mjs`.
