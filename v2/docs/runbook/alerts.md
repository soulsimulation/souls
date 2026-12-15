# Alerts: someone is told when a world is in trouble

Engine v2 O15 (#2808), memory M10 (#5490), restarts (#5640). A watcher off the machine messages the owner when an
awake world's clock stops, its lag grows, the machine is gone, the machine's memory nears its cap, the kernel ends a
world for memory, a world restarts and nobody planned it, or a world keeps restarting: one message for an event; for
trouble that lasts, one when it starts, one when it ends, nothing in between. It reports; it restarts nothing (the
supervisor restarts worlds, [world-restarting.md](world-restarting.md)). **A restart is a fault to explain, never the
fix.**

## The two halves

- **The look, on each machine:** `v2/tools/ops/watch/look.mjs` answers `GET /ops/watch` from files only, so no look
  wakes a world. It reads the worlds this machine knows of, the supervisor's record of each (O1), each world's health
  file (O4, written every 2 s by a thread that outlives a stuck clock) and the directory's alarm record (O2,
  `alarms/<machine>`): a world the directory calls asleep is healthy, and so is a stopped one (a planned stop). With
  `WATCH_TOKEN` set in its environment, a look needs that token as a bearer. It also reports the memory of the slice
  the worlds run in (`--cgroup`, default `/sys/fs/cgroup/souls.slice`): its anonymous bytes (`memory.stat` anon,
  what the worlds themselves hold) against its cap (`memory.max`), the slice's kill counter (`memory.events`
  oom_kill), and for each world its own counter, its last `exit oom-kill` and its starts in the last 15 minutes, from
  the supervisor's restart record (`health/<world>.log`). A world's own counter is 0 again after each restart
  (systemd makes its cgroup afresh), so the restart record is what names a world the kernel ended. From the same
  record it gives each world's unplanned starts (below), every one the record holds. Each world carries
  its public name when the front door's routes (`--routes`, default `/var/lib/souls/routes/worlds.json`) list it.
  `--no-mark` leaves `watcher.json` alone.

  ```text
  WATCH_TOKEN=... node v2/tools/ops/watch/look.mjs --root /var/lib/souls/worlds --port 8091
  ```

- **The watcher, off the machine:** `v2/tools/ops/watch/watch.mjs`, run every five minutes by this repository's
  scheduled workflow, [`.github/workflows/watch.yml`](../../../.github/workflows/watch.yml), on a GitHub-hosted
  runner. A watcher on the machine would die with it, and this one needs no machine at all. It asks the one instance,
  `m1` (`v2/tools/ops/watch/instances.production.json`), and keeps its state between runs in the Actions cache
  (`watch-state-<run id>`: world ids, check names and counters, nothing secret). With no state (the first run, or an
  evicted cache) it does what a first run does: it tells what is in trouble now and only learns the counters.

  **How late a message can be:** GitHub keeps the schedule about twice a day, so a timer on the world machine asks for
  each run ([the beat](#the-beat)): trouble that lasts is told within about six minutes. While that timer is stopped
  only GitHub's own schedule is left, and a message can be hours late.

  **It needs no secret set by hand (#5640).** The look's token: the repository secret `WATCH_TOKEN` when the owner has
  set one; else the job, which runs in the `production` environment for its deploy key (as `offsite-backup.yml`
  does), reads `WATCH_TOKEN` from the host's `/etc/souls/watch.env` (the file `souls-watch-look.service` reads) at
  each run: `v2/tools/ops/watch/look-token.sh`, one ssh call that reads that one line and nothing else. The value is
  masked (`::add-mask::`) before anything else and reaches the later steps only through `$GITHUB_ENV`; neither it nor
  the host is printed. Its log line is `token: the repository secret`, `token: read from the host's watch env file`, or
  `token: none (...)` with the reason; with no token a run prints `watcher: not configured` and ends green. Where the
  messages go: the Discord channel when the repository secret `WATCH_DISCORD_WEBHOOK` is set, else the repository's
  open issue `Souls watcher` (below). If the `production` environment gains a required reviewer, every scheduled run
  waits for it; the repository secret `WATCH_TOKEN` alone does not avoid that, since the job is in the environment.
  Its log and summary are public: a scheduled run prints counts only (`{"at":…,"looks":3,"down":0,"sent":0}`:
  looks answered, checks down, messages sent), never a message, the token or the webhook.

  - See its runs: `gh run list --workflow watch.yml`; one run's log: `gh run view <id> --log`.
  - Send the test message: `gh workflow run watch.yml --ref main -f mode=test` (the channel or the issue gets `Souls
    watcher: test message from the scheduled workflow`; the run is red when it is not delivered).
  - Read production without a shell there: `-f mode=facts` (the slice's memory and cap, one row per world) or
    `-f mode=restarts -f since=2026-12-01T00:00:00Z` (each world's unplanned restarts since then, by reason), then
    `gh run view <id> --log`: the table is in the job summary and, for a reader not signed in to GitHub (an agent), in the step's log. Both send nothing and change nothing. A world is named by its
    slug only when the public world list has it; any other is `unlisted-<n>`.
  - If the front door answers the runner 403 or a challenge page, the first message is `instance m1: HTTP 403`: the
    owner allows automated readers on `/ops/watch`; nothing in the workflow works around it.

  `instances.json` is `{"instances": [{"name": "<short name>", "url": "https://<machine>/ops/watch", "token_env":
  "<VAR>"}]}`; the token lives in that environment variable, never in the file.

## What is trouble

| code | an awake world whose... |
|---|---|
| `down` | health file is missing or older than 10 s: the process is gone or frozen |
| `stalled` | health file was rewritten between two reads 2.5 s apart and no tick was counted |
| `lag` | oldest queued item is older than the declared bound, 5 s (`--lag-bound-ms`; a tick's budget is 50 ms) |
| `restart-loop` | supervisor gave up serving it: five starts in five minutes |
| `stream` | public stream (`health.json` `stream.state`) is `stopped`, still `recovering` more than 5 minutes after its last start, or `degraded` (its recovery refused, tried again) for more than 15 minutes, timed by the watcher from the run that first saw it (#8431): the world answers but no viewer sees it. The message names the fault |
| `restarting` | started three times or more in the last 15 minutes (a world killed every few minutes never reaches `restart-loop`) |
| `late ticks` | ticks on time under 99 % between two runs, on two runs in a row (#6527): from the world's own counters (`health.json` `ticks.count` and `over_budget`); a run whose counters fell, a restart, is skipped |

The instance itself is trouble when its look does not answer in 8 s, or answers anything but a list of worlds, and
`memory` when the slice's anonymous bytes are 85 % of its cap or more (`--memory-pct` on the watcher, which judges it,
so a drill lowers it without touching the machine).

`killed` is an event, not a state: when the slice's kill counter or a world's rose since the last run, or a world's
restart record has a newer `exit oom-kill`, one message says so, with the world's name, and nothing follows it. A
watcher's first run only learns the counters, so an old kill is never told.

### The machine itself (#6378)

The look also reads, without starting, stopping or waking anything: one `systemctl show` of the machine's units
(`services`), the free space of the file system that holds the worlds root (`disk`), and the slice's task counter and
cap (`tasks`, `pids.current` and `pids.max`). A unit should be up when it is one of `souls-directory`,
`souls-agents`, `souls-origin`, `souls-alarms` or `souls-mcp` and its unit file is enabled, or when it is
`souls-gateway@<world>` for a world that is awake or asleep (a sleeper's gateway holds its intents and asks for the
wake). A stopped world's gateway, a disabled unit and a unit systemd does not know are not checked. Where there is no
`systemctl` (a laptop), or with `--no-services`, `services` is null and nothing is told of them. The watcher judges:

| code | when | what the owner does |
|---|---|---|
| `service down` | a unit that should be up is not `active` on all three looks (a state: one message, one on its end) | `systemctl status <unit>` and `journalctl -u <unit> -n 50` on the machine: read why it stopped. A gateway down means no agent reaches that world; the directory down means no pairing, sign-in, mailbox or new world; the relay (`souls-agents`) down means no agent reaches any created world |
| `service restarting` | a unit's restart counter (`NRestarts`) rose by 3 or more since the last run (an event, said once). A release restarts the directory and the origin once each, under the bar; a counter that falls (a unit stopped and started by hand) is learned, not told | the same: its journal says why it keeps ending |
| `disk` | free bytes under 10 % of the total on all three looks (`--disk-pct` on the watcher; a state) | find what grew (`du -xh -d1 /var/lib/souls`); archive a world or clear old run outputs. A world that cannot write ends `disk-failed (exited 87)` |
| `full` | no room for one more world by the directory's own rule (#5491): the slice's anon × 5/4 + a new world (1 GiB, `--new-world-gb`) × 5/4 + a reserve (2 GiB, `--reserve-gb`) over its memory cap, or its tasks + 45 over its task cap (a state) | on every machine: new worlds are being refused with "Every machine is full", and the message says to add a machine; on one machine while another has room: new worlds go to the next one. Add a machine, or archive a world nobody uses, or follow the scaling plan ([world-restarting.md](world-restarting.md)) |

A message is a reason to look, never to restart: the watcher restarts nothing, and a restart by hand hides the cause.
`-f mode=facts` prints each service's row, the disk's free share, the tasks and `room for N more worlds`; a gateway is
named by its world's public name.

## Unplanned restarts

`unplanned restart` (#5640) is an event too. The supervisor's restart record (`health/<world>.log`, its last 200
lines) is the only source. **A start is judged by how the run before it ended:**

| the record says, before the start | the start is |
|---|---|
| `stop`: a release's or an operator's stop | planned |
| `asleep`: a sleep (exit 75), so the start is its wake (#6377) | planned |
| `exit timeout (killed KILL)` of a run that had served: a planned stop that took over 10 s, so systemd killed it | planned |
| nothing: the record's first line | not counted |
| `exit exit-code (exited 101)`, `exit signal (dumped SEGV)`, ...: a crash | unplanned |
| `exit tick-stalled (exited 86)`: a wedged clock | unplanned |
| `exit disk-failed (exited 87)`: the disk refused a write | unplanned |
| `exit oom-kill (killed KILL)`: a memory kill | unplanned |
| any other `exit`: frozen (`watchdog`), a start that ran out of time (`timeout`), no build, ... | unplanned |
| `start` or `ready`, so `no end recorded`: the machine stopped without stopping its worlds, or the end was not written | unplanned |

A new build that crashes during its own deploy is a crash, so it counts; the deploy's own restarts don't.

**One unplanned restart sends one message**, with the world's name, the exit code or signal, and when it ended and
started again. A memory kill's message is `killed`, as before, and it gets no second one. A world so slow to start that
its `down` check fails on all three looks also gets that message and its end, as before. **A loop sends only what it
did before** (`restarting`, `restart-loop`): a loop is three starts or more in 15 minutes, at least two of them
unplanned. Its first restart or two can come before it is a loop, and each is told. Once it is a loop, its restarts
wait for the `restarting` message, and are told one by one if that message never comes. The watcher's first run only
learns the restarts. A look from before #5640 doesn't give them, so nothing is told until its machine has the release
that updates the look, and no older restart is told then.

**How many, and why, since a release:** run this on the machine, with the time the release began. Where the look is
installed, run its copy, `/usr/local/lib/souls/watch/watch/look.mjs`, instead. It prints JSON. It opens no port, writes
nothing and wakes no world.

```text
node v2/tools/ops/watch/look.mjs --restarts --root /var/lib/souls/worlds --since 2026-11-30T12:00:00Z
```

For each world it gives `unplanned` (the count), `reasons` (the count of each) and `restarts` (when each ended and
started again, and why). Without `--since` it reads the whole record. `"complete": false` means the record is full and
begins after `--since`, so the count is "at least". `"unplanned": null` means there was no record to read: not known,
never 0. With no worlds at all, or a time it can't read, it fails (exit 2). Also, `--root` can be a folder that holds
only a copy of the machine's `health` folder.

**What the record can't show:** a world that ends by itself with exit code 0, or by a SIGTERM from outside systemd, is
written as `stop`, so it isn't counted. A planned stop that goes wrong in another way (a failed write as it stops, or a
stop during start-up that takes over 10 s) is written as that failure, so it is counted.

## When a message is sent

Each run looks three times, 10 s apart. A check failing on all three looks is down; passing on all three, up;
anything else keeps what it was. So:

- an unplanned restart is told by the next run, or the one after that when it waits for `restarting`;
- the next scheduled run that observes lasting trouble or recovery on all three looks reports it. Delivery also
  depends on when GitHub starts the run;
- a deploy's restart heals inside 20 s and is told nothing; a planned stop and a sleeping world are healthy;
- one message per change: a run's new troubles in one message, its recoveries in another, nothing while a check
  stays down. A message that fails to send is sent again on the next run.

## Where messages go

- `--sink github-issue`: the delivery when no webhook is set (#5640): a comment on this repository's open issue titled
  `Souls watcher`, found by its title as the nightly report finds its issue (`.github/scripts/nightly-report.mjs`); the
  first message opens it, and closing it starts a new one on the next message. `GH_TOKEN` (the workflow's token, with
  `issues: write`) and `GITHUB_REPOSITORY` from the environment. **An issue is public**, so this sink is public: a run
  names each world as `-f mode=facts` does (`--world-list`: its slug only when the public world list has it, else
  `unlisted-<n>`, or `world-<n>` when the list cannot be read), a gateway by its world's public name, and every
  message loses any world id (`a world` for one no longer on the machine), IP address, URL and absolute path
  (`publicText`, `scrubAddresses` in `watch.mjs`). The canary's messages go through the same sink.
- `--sink discord-webhook`: the delivery (Gene, 29 Nov: alerts go to Discord), a post to one Discord channel's
  webhook. The URL is read at each send from the file `DISCORD_WEBHOOK_FILE` names (one line, mode 600, as the
  operator's `notify` keeps its channels), else from `DISCORD_WEBHOOK_URL`; never from the repository, never printed.
- `--sink dry`: prints each message it would send, and counts it delivered.
- `--sink discord-dm`: a bot's direct message to the owner, `DISCORD_BOT_TOKEN` and `DISCORD_USER_ID` from the
  environment.
- `--sink file:<path>`: one JSON line per message, for tests.

## Setting up the look and delivery

On a new host, the release owner provides `/etc/souls/watch.env` with a generated `WATCH_TOKEN`, readable only
by root. The release installs and starts `souls-watch-look.service` on hosts with that file. The unit reads the
token from the file. Enable the unit at boot on the host. The checked-in front-door configuration routes
`/ops/watch` to the look.

Use the scheduled workflow's test mode to verify delivery. Check that the test message reaches the configured
Discord channel or the **Souls watcher** issue. The local proof run below exercises the alert and recovery
sequence with stand-in worlds.

## Seeing the watcher itself

A watcher that dies is silent. Each look writes `$WORLDS_ROOT/watcher.json` (`at_unix_ms`), and the site owner's
health page (O21, `/ops/health`) shows it in each world's Watcher row: a time more than a couple of minutes old means
the watcher has stopped looking. The watcher's own last run is in its state file (`last.at`, what it saw, what it
sent).

## The beat

GitHub's own schedule dropped most runs (#7089: three in 30 hours), so the world machine asks for them (#8104).
`v2/tools/ops/watch/beat.mjs`, started by two systemd timers there:

| timer | when | what it does |
|---|---|---|
| `souls-watch-ask.timer` | every five minutes, on the five | asks GitHub for one run of `watch.yml` (`workflow_dispatch`, mode `watch`). A refusal is an exit 1 and one line in its journal, `the watch run was not accepted: HTTP <n>` |
| `souls-watch-hear.timer` | every minute | reads when a watch run last succeeded. Over 15 minutes ago: one message, `Souls alert: the watch has stopped`. Fresh again: one `Souls recovered: the watch runs again`. Nothing in between; a message not accepted is sent again the next minute |

**The last success.** A watch run that ended well has the look write down the time (`POST /ops/watch` with the look's
token; the run's log says `success recorded on m1: yes`). `GET /ops/watch?last` gives it to anyone, with no token and
nothing about any world: `{"last_success_ms": <unix ms or null>, "now_ms": <unix ms>}`. The hearing timer reads it on
loopback.

**What the beat cannot tell.** Both timers run on the world machine, so a machine that is down or hung tells nobody. A
check that runs somewhere else reads the same address through the front door: [the outside check](#the-outside-check)
(#8112).

**Where its message goes.** To the watcher's own channel (the Discord channel, or the issue `Souls watcher`), by asking
for a run of `watch.yml` in mode `silent` or `back`: the machine's token can start runs and nothing else. So with GitHub
starting no runs, or the token expired, that message cannot leave. To send it straight from the machine, put the Discord
channel's webhook on one line in `/etc/souls/watch-webhook` (root, mode 600) and run the install again; it says which way
the messages go.

**The token.** A fine-grained GitHub token with only "Actions: read and write" on this repository, alone on one line in
`/etc/souls/watch-dispatch.token` (root, mode 600; `WATCH_TOKEN_FILE` names another path at the install). systemd hands it to
the two services; no environment, argument or log holds it. It was made on 13 Dec 2026 for 90 days, to about 13 Mar 2027:
**renew it before then**, by replacing the file's one line. The next run reads the new one; nothing is restarted.

**Install, stop, remove.** On the world machine, as root, once the release with #8104 is on it (the install refuses when
the look is older):

```text
bash /usr/local/lib/souls/watch/watch/beat.sh install   # lays the units, asks for one run, then starts both timers
bash /usr/local/lib/souls/watch/watch/beat.sh status    # when each timer runs next, and the last lines of both
bash /usr/local/lib/souls/watch/watch/beat.sh stop      # asks for no more runs; the silence is told after 15 minutes
bash /usr/local/lib/souls/watch/watch/beat.sh start     # asks again
bash /usr/local/lib/souls/watch/watch/beat.sh remove    # undoes the install: both timers, their services, what was heard
```

For a pause that tells nobody, `remove`, then `install`. `stop` lasts until a reboot. A release refreshes the scripts;
when it changes one of the four unit files, run `install` again.

**When the message comes:** `status` first. `HTTP 401` is the token (expired or replaced wrongly), `HTTP 403` or `429` is
GitHub refusing, `HTTP 422` is a changed `watch.yml`. With the asking accepted, read the runs (`gh run list --workflow
watch.yml`): red or waiting ones say why. Runs that are green with `success recorded on m1: no (...)` mean the front door or
the look did not take the time. If GitHub ever refuses a run every five minutes for good (12 an hour is far under its
limits), the fallback is `watch.mjs` run from the same timer; it is not built.

After more than 30 minutes of silence the watcher's next run also says so itself ([the daily line](#the-daily-line-6527)).

**Checks:** `node --test v2/tools/ops/watch/beat.test.mjs` (the 20-minute stop, on a stepped clock), and
`v2/tools/ops/watch/beat-linux.sh` (install, stop, start and remove on real systemd, with a stand-in for GitHub; the
workflow `watch-beat-linux`).

## The outside check

The beat's timers and every other watch run on the world machine, so a machine that is down, hung or out of memory
tells nobody until GitHub next starts a run (#8112). The outside check runs somewhere else: a scheduled worker at the
CDN provider already in use, `souls-outside-check`, every five minutes (`v2/tools/ops/outside/`). Each run looks at
what anyone outside sees:

- the home page (`https://soul.game/`) answers 200;
- Eden's public stream pointer (its bootstrap names the stream) is under 60 s behind now (#8040's rule, shared with the
  release's look);
- the watcher's last success (`/ops/watch?last`, [the beat](#the-beat)) is under 15 minutes old.

Two failed looks in a row send one message, `Souls alert (outside check): soul.game does not answer from outside`, with
one line for each problem. The first good look after that sends one `Souls recovered (outside check)`. Nothing in
between. A message not delivered is sent again at the next run. The messages go where the watcher's go: the issue
`Souls watcher` (a fine-grained token with only "Issues: read and write" on this repository, held by the provider as the
worker's secret `GITHUB_TOKEN`), or the watcher's Discord channel when it is given a webhook instead. Its state, the
failed looks so far and whether they were told, is one key in the KV namespace `souls-outside-check-state`.

**Deploy, stop, remove.** With `CLOUDFLARE_API_TOKEN` (an API token on the account with "Workers Scripts: Edit" and
"Workers KV Storage: Edit") and `CLOUDFLARE_ACCOUNT_ID` in the environment, and for `deploy` and `start`
`OUTSIDE_GITHUB_TOKEN_FILE` naming the file with the issue token (or `OUTSIDE_DISCORD_WEBHOOK_FILE` the webhook's):

```text
bash v2/tools/ops/outside/deploy.sh check    # bundles the worker without deploying it; needs no credentials
bash v2/tools/ops/outside/deploy.sh deploy   # makes the KV namespace once, deploys, sets the secret
bash v2/tools/ops/outside/deploy.sh stop     # keeps the worker but takes away its schedule: no looks, no messages
bash v2/tools/ops/outside/deploy.sh start    # gives the schedule back
bash v2/tools/ops/outside/deploy.sh remove   # deletes the worker and its KV namespace
bash v2/tools/ops/outside/deploy.sh tail     # its log, live: one line a run, `outside check: ok` or the problems
```

Without the script, the provider's dashboard stops it the same way: the worker `souls-outside-check`, Settings,
Triggers, remove the cron. A stop is silent: nothing says the check has stopped.

**When the message comes:** its lines say what failed. All three with `no answer` means the site does not answer at
all: the front door or the machine; start with [the machine](#seeing-the-watcher-itself) and the host's own console.
Only the pointer means Eden's world is down or stuck. Only the watcher's last success means the watch itself has
stopped, and [the beat](#the-beat) says why.

**Checks:** `node --test v2/tools/ops/outside/check.test.mjs` (A1: a stand-in site with its pointer blocked gives one
alert at the second look, ten minutes in, and one recovery, run through the worker's own entry on a stepped clock).

## The daily line (#6527)

**The daily line is the watcher's heartbeat. A morning without it means the watcher is not running**: look at the
watch workflow's runs (`gh run list --workflow watch.yml`) before anything else. The watcher went silent on 4 Dec and
nobody was told; silence is never health.

**The watcher tells its own silence too.** A run that comes more than 30 minutes after the one before
(`SILENT_MS`; the schedule is every 5 minutes, and GitHub starts runs up to 15 minutes late) first sends
`Souls watcher: it was silent, so trouble in that time was not told as it came`, with each gap from and to (kept and
sent again until delivered); its log says `"silent_min"`. The daily line's second line says how the watcher ran
since the last daily line: `watcher: <n> runs since <time>; silent <total> over 30 min, the longest <gap> from <time>`.
A day of 5-minute runs is about 288; a handful means GitHub dropped the schedule, and that day's numbers were looked at
that many times only. A watcher that never runs again sends nothing at all: only the missing morning line tells that.

The first run on or after 07:00 UTC (`--daily-hour`) sends one message, once a day (the day posted is kept in the
state; a message not delivered is sent again by the next run). That run's log says `"daily":1`. The day's sums are
made on the machine, by the look, from the supervisor's restart record alone (`look.mjs` `daily()`, each row's `day`:
the 24 hours before the look). For each world:

- **up**: the share of time up, `up / (day − asleep − stopped)`. Up is from a `ready` to the next `stop`, `exit` or
  `asleep`. A start's way to its `ready`, and the time after a crash, are down. `stopped or asleep all day` has no share.
- **unplanned**: starts nobody planned, with their reasons, as the table above judges them. `at least` when the
  record (200 lines) is full and begins inside the day, so it may have dropped lines.
- **planned**: starts after a stop (a release's, an operator's), and their seconds from the stop to the next `ready`:
  what a release costs each world. A release's restart is accepted for alpha and counted here.
- **ticks on time**: the share of ticks within their budget, summed over the watcher's runs since the last daily
  message. `-` when no run saw it tick twice.
- **memory**: what the world holds (its health file's `held_bytes`, else its unit's anon) against its unit's cap
  (`memory.max`).
- **asleep**: the share of the day asleep on purpose, not downtime. Until #6377 writes `asleep` in the restart record,
  a sleep is a `stop` and its time shows as stopped.
- **dollars**: yesterday's (the UTC day before the look, `cost_usd_day`, [read the cost](read-the-cost.md)), with
  "(example price)" while `prices.json` holds no invoice; `not metered` when the meter has no day file. Never 0.

For each machine: the services seen down since the last daily message (#6378), the disk's free space and about how
many days until it is full (from the free space the last daily message saw), and the room for more worlds. Below it,
the same sums over the last seven days posted. When the message would pass Discord's cut, it names the machines and the
worlds not at 100 % and ends with `and N worlds at 100 %`.

Read the same table without a message: `gh workflow run watch.yml --ref main -f mode=daily`, then `gh run view <id>`.
It sends nothing; a world is its slug when the public world list has it, else `unlisted-<n>`; ticks on time there are
since each world's process started.

## The canary

The watcher says a process is alive; the canary (#6532, `v2/tools/ops/watch/canary.mjs`) says a Soul can connect and
act right now, and how long that takes. It is the second job of the watcher's scheduled workflow
(`.github/workflows/watch.yml`, the same schedule line, `2-59/5 * * * *`), off the machine, through the public address:
one marked test Soul of the unlisted world `release-probe`, with no mind, that says nothing. Each run fetches the
released client as a new person does (`<world>/soul.mjs`, else `eden.mjs`, checked against its `.sha256`) into the
canary's Souls folder, writes the Soul's two home files (`config.json`, `credentials.json`) there from the secret
`CANARY_SOUL`, and runs the client in that folder: the client in the canary's Souls folder is given as
`--client "$HOME/souls/soul.mjs"`. The steps, each with a 60 s limit and the whole run under 4 minutes, so runs never
stack: `start`; `status` each second until it says connected, synced and in the world (`signin_s`); `act wave --wait`
(`receipt_s`); `quit`, always, so each run measures a fresh connection.

Each run appends one line to `canary.jsonl` (kept eight days in the Actions cache, `canary-state-*`): `at`, `ok`, the
step that failed and its refusal's name, `signin_s`, `receipt_s`, the client's version, the version the world serves,
the world's build, and `woke: true` when the look (`WATCH_TOKEN`) said the world was asleep at the start (it then
measures the wake too). The run's public log is one line of counts; each run's job summary has the day so far (UTC),
the same as `node v2/tools/ops/watch/canary.mjs --day <YYYY-MM-DD> --out canary.jsonl`: runs, failures, median and
worst seconds to the receipt, and the share of runs that woke the world. The last run of a day has the whole day.

### Making the test Soul (once, the owner)

One command on the owner's own computer does all of it but the approval. Run it in a checkout of this repository,
with Node 22.18 or later and `gh` signed in with the admin right on the repository:

```bash
v2/tools/ops/watch/canary-soul.sh
```

It fetches the released client from `release-probe` into a new private folder and checks its `.sha256`, asks the
ordinary pairing for a new Soul named Canary, and prints one line to paste on the production machine. That line
approves the request as an operator test Soul ([test-souls.md](test-souls.md)) at the directory's loopback address,
which it reads from `/etc/souls/directory.args`. Operator approval is refused anywhere but that address
(`operator.direct-only`), so this step needs a shell on that machine. Back on the owner's computer the script waits
(up to 15 minutes), starts the Soul, checks it stands in the world and waves once (`"phase":"done"`), and ends it. It
then puts the Soul's home files into `CANARY_SOUL` (`canary.mjs --pack` piped into `gh secret set`, never printed). It
asks for the Discord webhook for `WATCH_DISCORD_WEBHOOK` (read without echo; Enter skips it), removes the folder and
starts one run of `watch.yml`. That run's `canary` job prints one line with `"ok":true`.

Its messages go where the watcher's go: the Discord channel when `WATCH_DISCORD_WEBHOOK` is set, else the issue
`Souls watcher`. Without `CANARY_SOUL` it prints `canary: not configured` and ends green. `--pack` refuses to print to a terminal. To retire the Soul:
`node v2/tools/ops/test-soul retire <soul> --directory "$DIRECTORY_ORIGIN"` and `gh secret delete CANARY_SOUL`.

### What its messages mean

Two failed runs in a row send one message; the first good run after them sends one; nothing in between. A message
that could not be sent is sent on the next run. A failed run is a reason to look, never to restart anything: a
restart by hand hides the cause.

| message | what failed | where to look |
|---|---|---|
| `... the last failed at fetch: http-404` (or another `http-<n>`) | the client is not served at the world's address | the front door's routes for `/w/release-probe/` (#6338 to #6342 were this) |
| `... at fetch: checksum` | the served client is not the bytes its `.sha256` names | the served set on the machine (`/usr/local/lib/souls/client`) |
| `... at start: <refusal>` | the client could not start or sign in; `token.refused` means the Soul was retired or its token revoked | the directory and the gateway; a retired Soul is made again (above) |
| `... at status: not-connected` | the client never connected in 60 s | the gateway of `release-probe`, the front door's socket route, and whether the world woke (the watcher's messages) |
| `... at status: not-in-world` or `syncing` | connected, but its body is not in its copy in 60 s | the world's log; a body gone from the world |
| `... at act: <refusal>` | the world refused the wave by that name | the world's log for that refusal |
| `... at act: timeout` or `still-running` | the wave's receipt did not end in 60 s | a stalled world (the watcher's `stalled` or `lag`) |
| `... at quit: <refusal>` | the client's background process did not end | the client's release (it ended with the runner) |
| `Souls recovered: the canary Soul acts on production again (...)` | a good run after a told failure, with its two times | nothing |

## The hourly check

The canary reuses a paired Soul; nothing else tries what a new person does first. The hourly check (#8113,
`v2/tools/ops/watch/door.mjs`) does, once an hour, from the watcher's workflow:

- **sign-in:** the marked test person signs in to Eden's page by a one-time ticket (`tools/release/test-person.mjs`, as
  `first-day.yml` does), and the directory gives that sign-in its view token;
- **pairing:** a new Soul's pairing request is made at the directory, its poll says it waits, and it is withdrawn
  (`/v1/pair/decline`), every time, also when a step after the request failed. Nothing is approved, so no Soul is
  made. A request whose answer was lost is asked again with `replaces`, which refuses the first `superseded`;
- **each listed world** (the public list only): its bootstrap names its stream, the stream's pointer is served, and its
  gateway answers the hello and the view token (`view.started`, or `token.refused` where the test person owns no
  Soul). A view socket watches and never acts, and wakes no world.

**When.** Each scheduled watch run keeps the time of the last ask in its state (`door.asked_at`) and, once 58 minutes
have passed, asks GitHub for one run of `watch.yml` in mode `door` (its own concurrency line, `watch-door`). So it holds
whether runs come every five minutes or GitHub drops some, and a check that hangs or fails is its own red run, never
a late or red watch run. `gh workflow run watch.yml --ref main -f mode=door` runs one now.

**The test person is shared** with the release's look and the first-day walk (concurrency group `test-person`). The
check does not join that group (a queued run there would replace a waiting walk): while a run of `release.yml` or
`first-day.yml` is in progress it skips the sign-in and pairing for that hour, and its line says so; a skip is not a
failure. It never signs the test person out (its own browser session simply ends), and changes no Soul or world of
it. The listed worlds are read either way, without a view token when there is none.

**Messages.** Two failed checks in a row send one message through the watcher's sink, the first good check after them
one more, for each subject: the sign-in and pairing, each listed world, and the list itself. A world that leaves the
list is forgotten without a word. Each run's job summary has the day's table (`door.mjs --day`, from `door.jsonl`,
eight days in the Actions cache `door-state-*`); a day of it is what #8113's A2 asks for.

| message | what failed | where to look |
|---|---|---|
| `- a new person cannot get in: sign-in: the provider refused a sign-in token (...)` | the ticket was not minted | the provider's key and the test person's id in the `production` environment |
| `... sign-in: still signed out after 30 s` or `the provider's script did not load` | the page's sign-in | the page's sign-in on the real address, as a person tries it |
| `... sign-in: the directory's view token answered <n>` | signed in at the provider, refused by the directory | the directory's sign-in (`/v1/account/*` behind the front door) |
| `... pairing request: the directory answered ...` or `its poll answered ...` | a new Soul cannot ask to pair | the directory's pairing routes (`/v1/pair/*`) |
| `... withdraw: the decline answered ...` | the request was left waiting (it only shows to the runner's address, and expires) | the directory's decline |
| `- <world>: its bootstrap answered <n>`, `its stream's pointer ...`, `its gateway ...` | that listed world cannot be watched or reached | the front door's routes for the world, its gateway, the watcher's own messages for it |
| `- the public world list could not be read` | `/__sim/worlds.json` | the launcher |

Without `CLERK_SECRET_KEY` and `SIM_FIRST_DAY_USER` (the `production` environment's) the job prints
`door: not configured` and ends green. **Checks:** `node --test v2/tools/ops/watch/door.test.mjs` (stand-ins only).

## The proof run

`node v2/tools/ops/watch/drill.mjs --dir <empty folder>`, about 8 minutes on any machine: two test instances with
stand-in worlds, the watcher each minute with the file sink. It prints each message's delay from its event and the
silences, and exits non-zero when a message is missing, late (over 120 s) or extra. With `--memory`, about 4.5
minutes: one instance whose slice files and restart records are written as the kernel and the supervisor write them;
it passes on exactly four messages: `memory`, `killed` with the world's name, `restarting`, and the memory's recovery.
The fast checks are `node --test v2/tools/ops/watch/watch.test.mjs`.
