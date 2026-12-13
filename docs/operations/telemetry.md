# What watches the site

Four things watch soul.game, and nothing else is switched on. Each is the new engine's, and its page under
`v2/docs/runbook` is the one to read.

| What | Where it runs | What it says | Page |
|---|---|---|---|
| **The look** | on the production host: `v2/tools/ops/watch/look.mjs` (unit `souls-watch-look`) | `GET /ops/watch`: every world this machine knows, from files only (no look wakes a world): its supervisor state, its health file, the directory's alarm record, the slice's memory and kills | [alerts](../../v2/docs/runbook/alerts.md#the-two-halves) |
| **The watcher** | off the machine: `v2/tools/ops/watch/watch.mjs`, every five minutes in `.github/workflows/watch.yml`, asked for by a timer on the host that also tells when no run succeeds for 15 minutes ([the beat](../../v2/docs/runbook/alerts.md#the-beat)) | asks the look three times, 10 s apart, and posts one message per change of state (a world `down`, `stalled`, `lag` or `restart-loop`, a unit down, a full disk), a daily line, and the canary's sign-in | [alerts](../../v2/docs/runbook/alerts.md) |
| **The restart record** | on the host: the supervisor's `health/<world>.log` | every start, ready, exit and stop of a world, with times; what makes a restart planned or unplanned | [a world restarting](../../v2/docs/runbook/world-restarting.md#the-health-record), [unplanned restarts](../../v2/docs/runbook/alerts.md#unplanned-restarts) |
| **The owners' health page** | on the host: `v2/tools/ops/health/page.mjs` | `GET /ops/health`, for a signed-in site owner: each world's numbers, the watcher's last look, the Soul client versions in use over 24 h | [alerts](../../v2/docs/runbook/alerts.md#seeing-the-watcher-itself) |

From a workstation, without signing in to the host:

```sh
gh workflow run watch.yml --ref main -f mode=facts                         # the look's numbers, in the job summary
gh workflow run watch.yml --ref main -f mode=daily                         # the day's health table
gh workflow run watch.yml --ref main -f mode=restarts -f since=<UTC time>  # unplanned restarts since then
```

What a world costs is a separate reading: [read the cost](../../v2/docs/runbook/read-the-cost.md).
